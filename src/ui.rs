//! Ventana overlay, dibujo (tiny-skia + fontdue) y presentación en capa.
//!
//! La ventana usa `WS_EX_LAYERED` + `UpdateLayeredWindow`: alfa por píxel en
//! CPU, sin GPU y sin sombras. Es la ruta elegida porque `softbuffer` no admite
//! canal alfa (winit #2502, #2960) y la transparencia es requisito del hito.
//!
//! Nota de plataforma: M0 solo compila en Windows, porque el presentador es
//! Win32. Las plataformas restantes añaden su presentador en su propio hito.

use std::mem::size_of;

use fontdue::{Font, Metrics};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tiny_skia::{Color, Paint, Pixmap, Rect, Transform};
use windows_sys::Win32::Foundation::{GetLastError, HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP,
    HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, MB_ICONERROR, MB_OK, MessageBoxW, SetWindowLongPtrW, ULW_ALPHA,
    UpdateLayeredWindow, WS_EX_LAYERED,
};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes, WindowLevel};

/// Ancho lógico de la ventana (px al 100 % de escala).
const WIDTH: f64 = 240.0;
/// Alto lógico de la ventana (px al 100 % de escala).
const HEIGHT: f64 = 150.0;
/// Margen lógico entre el borde de la ventana y el panel: las esquinas quedan
/// con alfa 0 y así se ve la transparencia real del overlay.
const PANEL_MARGIN: f64 = 10.0;
/// Margen lógico al borde de la pantalla para colocar la mascota (esquiva la
/// barra de tareas de abajo).
const SCREEN_MARGIN: f64 = 64.0;
/// Tamaño lógico de la fuente del prompt.
const FONT_PX: f64 = 16.0;

/// Atributos de la ventana: sin bordes, siempre encima, translúcida y fija.
pub fn window_attributes() -> WindowAttributes {
    Window::default_attributes()
        .with_title("amiguito")
        .with_decorations(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_transparent(true)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(WIDTH, HEIGHT))
        // Invisible hasta tener el primer fotograma presentado: una ventana de
        // capa sin contenido no se ve, y así no hay destello.
        .with_visible(false)
}

/// Coloca la ventana abajo a la derecha del monitor indicado (o donde el
/// sistema la deje si no hay monitor).
pub fn place_bottom_right(window: &Window, monitor: Option<&MonitorHandle>) {
    let Some(monitor) = monitor else {
        return;
    };
    let origin = monitor.position();
    let screen = monitor.size();
    let frame = window.outer_size();
    // Margen en píxeles físicos: quien manda es `scale_factor` (1.5 al 150 %).
    let margin = (SCREEN_MARGIN * window.scale_factor()).round() as i32;
    let x = origin.x + screen.width as i32 - frame.width as i32 - margin;
    let y = origin.y + screen.height as i32 - frame.height as i32 - margin;
    // En pantallas más pequeñas que la ventana, pegada a la esquina superior.
    window.set_outer_position(PhysicalPosition::new(x.max(origin.x), y.max(origin.y)));
}

/// Carga la monoespaciada del sistema por orden de preferencia. Se lee del
/// disco local: sin red ni assets incrustados (offline-first). Si no hay
/// ninguna legible, el overlay sale sin texto en vez de no arrancar.
pub fn load_font() -> Option<Font> {
    font_candidates().iter().find_map(|path| {
        let bytes = std::fs::read(path).ok()?;
        Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
    })
}

/// Rutas de la fuente, por orden de preferencia. Consolas se lee en tiempo de
/// ejecución desde el sistema (nunca se redistribuye). En el hito de
/// plataformas se ampliará con las monoespaciadas de Linux y macOS.
fn font_candidates() -> &'static [&'static str] {
    &[
        r"C:\Windows\Fonts\consola.ttf", // Consolas: la de la consola de Windows
        r"C:\Windows\Fonts\cour.ttf",    // Courier New: respaldo clásico
        r"C:\Windows\Fonts\arial.ttf",   // Arial: mejor texto que nada
    ]
}

/// Anota en consola solo en builds de debug: en release la app no tiene
/// consola y `eprintln!` terminaría el proceso con un panic.
#[cfg(debug_assertions)]
pub fn log(message: &str) {
    eprintln!("amiguito: {message}");
}

/// Versión silenciosa para release (sin consola).
#[cfg(not(debug_assertions))]
pub fn log(_message: &str) {}

/// Avisa al usuario de un error de arranque: en release no hay consola, así
/// que se usa un diálogo de Win32. El llamante cierra el bucle después.
pub fn fatal(message: &str) {
    log(message);
    let text: Vec<u16> = format!("amiguito no ha podido arrancar.\n\n{message}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let title: Vec<u16> = "amiguito"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Lienzo del overlay: dibuja con tiny-skia/fontdue y presenta en la ventana de capa.
pub struct Overlay {
    /// Superficie de dibujo (RGBA premultiplicado, esquinas en alfa 0).
    pixmap: Pixmap,
    /// Presentación en la ventana de capa (DIB + `UpdateLayeredWindow`).
    presenter: LayeredPresenter,
    /// Fuente del sistema; `None` si no hubo ninguna legible.
    font: Option<Font>,
    /// Factor de escala actual (1.5 al 150 %): todo se dibuja en píxeles físicos.
    scale: f64,
    /// El contenido de `pixmap` aún no está en pantalla (arranque o resize).
    dirty: bool,
    /// Último estado del cursor que sí se presentó; `None` = ninguno todavía.
    shown_cursor: Option<bool>,
}

impl Overlay {
    /// Prepara lienzo y presentación al tamaño de la ventana dada.
    pub fn new(window: &Window) -> Result<Self, String> {
        let size = window.inner_size();
        let pixmap = Pixmap::new(size.width, size.height)
            .ok_or_else(|| format!("tamaño de ventana inválido: {}×{}", size.width, size.height))?;
        Ok(Self {
            pixmap,
            presenter: LayeredPresenter::new(window, size)?,
            font: load_font(),
            scale: window.scale_factor(),
            dirty: true,
            shown_cursor: None,
        })
    }

    /// Renderiza y presenta un fotograma **solo si algo ha cambiado** desde la
    /// última vez (el cursor de terminal o el tamaño de la ventana). Devuelve
    /// `true` si presentó: re-presentar una capa idéntica costaría CPU sin que
    /// nadie lo note. El bucle de 30 fps evalúa y descarta; cuando M1 anime de
    /// verdad, cada fotograma distinto se presentará dentro del presupuesto.
    /// Los movimientos de la ventana no hacen falta: los hace el SO.
    pub fn redraw(&mut self, window: &Window, cursor_on: bool) -> Result<bool, String> {
        if !self.dirty && Some(cursor_on) == self.shown_cursor {
            return Ok(false);
        }
        self.pixmap.fill(Color::from_rgba8(0, 0, 0, 0));
        draw_frame(&mut self.pixmap, self.scale, self.font.as_ref(), cursor_on);
        let position = window
            .outer_position()
            .map_err(|error| format!("no se pudo leer la posición: {error}"))?;
        self.presenter.present(self.pixmap.data(), position)?;
        self.dirty = false;
        self.shown_cursor = Some(cursor_on);
        Ok(true)
    }

    /// Reajusta lienzo y DIB si cambia el tamaño físico de la ventana (cambio
    /// de escala DPI). El tamaño 0 es una ventana minimizada: no toca.
    pub fn resize(&mut self, window: &Window, size: PhysicalSize<u32>) -> Result<(), String> {
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        if size.width == self.pixmap.width() && size.height == self.pixmap.height() {
            return Ok(());
        }
        self.pixmap = Pixmap::new(size.width, size.height)
            .ok_or_else(|| format!("tamaño de ventana inválido: {}×{}", size.width, size.height))?;
        self.presenter = LayeredPresenter::new(window, size)?;
        self.scale = window.scale_factor();
        // El lienzo nuevo está vacío: toca volver a dibujar y presentar.
        self.dirty = true;
        Ok(())
    }
}

/// Presentador Win32: DIB de 32 bits en un DC de memoria y `UpdateLayeredWindow`.
struct LayeredPresenter {
    /// Mango nativo de la ventana.
    hwnd: HWND,
    /// DC de pantalla (param. «destino» de la API); se libera al morir.
    hdc_screen: HDC,
    /// DC de memoria con el DIB seleccionado: origen de cada presentación.
    hdc_mem: HDC,
    /// El DIB; hay que sacarlo del DC antes de borrarlo (lo guarda `previous`).
    dib: HBITMAP,
    /// Objeto que estaba seleccionado antes que el DIB.
    previous: HGDIOBJ,
    /// Píxeles del DIB (0xAARRGGBB en memoria = bytes B,G,R,A premultiplicados).
    bits: *mut u32,
    /// Tamaño en píxeles físicos: coincide con el de la ventana.
    size: PhysicalSize<u32>,
}

impl LayeredPresenter {
    /// Asegura `WS_EX_LAYERED` y crea el DIB con el tamaño de la ventana.
    fn new(window: &Window, size: PhysicalSize<u32>) -> Result<Self, String> {
        let hwnd = hwnd_of(window)?;

        // `UpdateLayeredWindow` exige el estilo de capa. Si winit ya lo puso
        // (p. ej. al activar el cursor a través), volver a pedirlo no cambia nada.
        unsafe {
            let extended = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if extended & WS_EX_LAYERED as isize == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, extended | WS_EX_LAYERED as isize);
            }
        }

        let hdc_screen = unsafe { GetDC(std::ptr::null_mut()) };
        if hdc_screen.is_null() {
            return Err("GetDC ha fallado".to_string());
        }
        let hdc_mem = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        if hdc_mem.is_null() {
            unsafe { ReleaseDC(std::ptr::null_mut(), hdc_screen) };
            return Err("CreateCompatibleDC ha fallado".to_string());
        }

        // DIB de arriba abajo y 32 bits: el orden de bytes en memoria es
        // B,G,R,A, igual que espera la API de capa con alfa premultiplicada.
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = size.width as i32;
        info.bmiHeader.biHeight = -(size.height as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;

        let mut bits = std::ptr::null_mut();
        let dib = unsafe {
            CreateDIBSection(
                hdc_mem,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            )
        };
        if dib.is_null() {
            unsafe {
                DeleteDC(hdc_mem);
                ReleaseDC(std::ptr::null_mut(), hdc_screen);
            }
            return Err("CreateDIBSection ha fallado (¿sin memoria?)".to_string());
        }
        let previous = unsafe { SelectObject(hdc_mem, dib) };

        Ok(Self {
            hwnd,
            hdc_screen,
            hdc_mem,
            dib,
            previous,
            bits: bits as *mut u32,
            size,
        })
    }

    /// Presenta el fotograma (`rgba` premultiplicado) en la ventana, en la
    /// posición de pantalla indicada.
    fn present(&mut self, rgba: &[u8], position: PhysicalPosition<i32>) -> Result<(), String> {
        let pixels = self.size.width as usize * self.size.height as usize;
        debug_assert_eq!(rgba.len(), pixels * 4, "el fotograma y el DIB no coinciden");
        let destination = unsafe { std::slice::from_raw_parts_mut(self.bits, pixels) };
        swizzle_bgra(destination, rgba);

        let destination_position = POINT {
            x: position.x,
            y: position.y,
        };
        let destination_size = SIZE {
            cx: self.size.width as i32,
            cy: self.size.height as i32,
        };
        let source_position = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let updated = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                self.hdc_screen,
                &destination_position,
                &destination_size,
                self.hdc_mem,
                &source_position,
                0,
                &blend,
                ULW_ALPHA,
            )
        };
        if updated == 0 {
            let code = unsafe { GetLastError() };
            return Err(format!("UpdateLayeredWindow ha fallado (código {code})"));
        }
        Ok(())
    }
}

impl Drop for LayeredPresenter {
    fn drop(&mut self) {
        unsafe {
            // El DIB debe salir del DC antes de borrarlo.
            SelectObject(self.hdc_mem, self.previous);
            DeleteObject(self.dib);
            DeleteDC(self.hdc_mem);
            ReleaseDC(std::ptr::null_mut(), self.hdc_screen);
        }
    }
}

/// Extrae el `HWND` de la ventana de winit.
fn hwnd_of(window: &Window) -> Result<HWND, String> {
    let handle = window
        .window_handle()
        .map_err(|error| format!("no se pudo obtener el mango nativo: {error}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get() as HWND),
        _ => Err("la ventana nativa no es Win32".to_string()),
    }
}

/// Convierte RGBA premultiplicado (tiny-skia) al orden B,G,R,A que espera el
/// DIB de 32 bits de Windows (0xAARRGGBB como entero little-endian).
fn swizzle_bgra(destination: &mut [u32], rgba: &[u8]) {
    let (quads, _resto) = rgba.as_chunks::<4>();
    for (pixel, [red, green, blue, alpha]) in destination.iter_mut().zip(quads) {
        *pixel = u32::from(*alpha) << 24
            | u32::from(*red) << 16
            | u32::from(*green) << 8
            | u32::from(*blue);
    }
}

/// Dibuja el contenido de M0: panel de terminal translúcido y su prompt.
fn draw_frame(pixmap: &mut Pixmap, scale: f64, font: Option<&Font>, cursor_on: bool) {
    let width = pixmap.width() as f32;
    let height = pixmap.height() as f32;
    // El diseño se piensa en píxeles lógicos y se multiplica por la escala
    // real (1.5 al 150 %): nadie lleva el 1.5 escrito a mano.
    let margin = (PANEL_MARGIN * scale) as f32;

    // El panel no llega a las esquinas de la ventana: ahí el alfa queda en 0
    // y se comprueba que la ventana es translúcida de verdad.
    if let Some(rect) = Rect::from_xywh(margin, margin, width - 2.0 * margin, height - 2.0 * margin)
    {
        let mut paint = Paint::default();
        paint.set_color_rgba8(24, 27, 35, 232); // negro de terminal casi opaco
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }

    // Prompt de consola: la pinta de terminal completa llega en M1.
    let Some(font) = font else {
        return;
    };
    let text = if cursor_on {
        "$ amiguito_"
    } else {
        "$ amiguito"
    };
    let px = (FONT_PX * scale) as f32;
    let baseline = height * 0.5 + px * 0.35; // centrado óptico sobre la baseline
    draw_text(
        pixmap,
        font,
        text,
        margin + (10.0 * scale) as f32, // 10 px lógicos de aire tras el borde del panel
        baseline,
        px,
        (134, 232, 164),
    );
}

/// Escribe `text` con la baseline en `baseline_y` (píxeles físicos, y hacia abajo).
fn draw_text(
    pixmap: &mut Pixmap,
    font: &Font,
    text: &str,
    x: f32,
    baseline_y: f32,
    px: f32,
    color: (u8, u8, u8),
) {
    let mut pen = x;
    for character in text.chars() {
        let (metrics, coverage) = font.rasterize(character, px);
        // El bitmap cuelca de la baseline: `ymin` mide el borde inferior hacia
        // arriba (negativo si el glifo baja de la línea, como las colas de g).
        let top = baseline_y.round() as i32 - (metrics.ymin + metrics.height as i32);
        let left = pen.round() as i32 + metrics.xmin;
        blit_glyph(pixmap, left, top, &metrics, &coverage, color);
        pen += metrics.advance_width;
    }
}

/// Pinta la cobertura del glifo sobre los píxeles ya existentes (src-over).
fn blit_glyph(
    pixmap: &mut Pixmap,
    left: i32,
    top: i32,
    metrics: &Metrics,
    coverage: &[u8],
    color: (u8, u8, u8),
) {
    let (red, green, blue) = color;
    let width = pixmap.width() as i32;
    let height = pixmap.height() as i32;
    let data = pixmap.data_mut();

    for row in 0..metrics.height as i32 {
        let y = top + row;
        if !(0..height).contains(&y) {
            continue;
        }
        for column in 0..metrics.width as i32 {
            let x = left + column;
            if !(0..width).contains(&x) {
                continue;
            }
            let alpha = u32::from(coverage[row as usize * metrics.width + column as usize]);
            if alpha == 0 {
                continue;
            }
            // src premultiplicado + dst·(1 − alfa); el píxel de destino ya
            // está premultiplicado, así que se compone sin convertir nada.
            let index = (y as usize * width as usize + x as usize) * 4;
            let keep = 255 - alpha;
            data[index] =
                (u32::from(red) * alpha / 255 + u32::from(data[index]) * keep / 255) as u8;
            data[index + 1] =
                (u32::from(green) * alpha / 255 + u32::from(data[index + 1]) * keep / 255) as u8;
            data[index + 2] =
                (u32::from(blue) * alpha / 255 + u32::from(data[index + 2]) * keep / 255) as u8;
            data[index + 3] = (alpha + u32::from(data[index + 3]) * keep / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swizzle_ordena_bgra() {
        let mut destination = [0u32; 1];
        swizzle_bgra(&mut destination, &[10, 20, 30, 40]);
        // 0x280A141E se guarda en memoria como 1E 14 0A 28 → B,G,R,A ✓.
        assert_eq!(destination[0], 0x280A_141E);
    }

    #[test]
    fn swizzle_ignora_bytes_sobrantes() {
        let mut destination = [0u32; 1];
        swizzle_bgra(&mut destination, &[1, 2, 3, 4, 5]);
        assert_eq!(destination[0], 0x0401_0203);
    }

    #[test]
    fn la_fuente_del_sistema_carga() {
        // Si algún día no hay ninguna, el overlay saldría sin texto: se prefiere
        // fallar aquí, en desarrollo, a descubrirlo en la pantalla del dueño.
        assert!(
            load_font().is_some(),
            "no se encontró ninguna monoespaciada"
        );
    }
}
