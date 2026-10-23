//! Ventana overlay, dibujo (tiny-skia + fontdue) y presentación en capa.
//!
//! La ventana usa `WS_EX_LAYERED` + `UpdateLayeredWindow`: alfa por píxel en
//! CPU, sin GPU y sin sombras. Es la ruta elegida porque `softbuffer` no admite
//! canal alfa (winit #2502, #2960) y la transparencia es requisito del hito.
//!
//! Nota de plataforma: M0 solo compila en Windows, porque el presentador es
//! Win32. Las plataformas restantes añaden su presentador en su propio hito.

use std::mem::size_of;

// Cada bloque de `use` de aquí abajo es una dependencia de Cargo.toml; junto
// a cada uno va qué aporta (el "por qué" completo, en el plan y en la charla
// de dependencias; aquí lo justo para leer el fichero solo).

// fontdue -> TEXTO: convierte la fuente del sistema (TTF) en píxeles, glifo a
// glifo con anti-aliasing. Sin ella el prompt no sería texto, serían huecos.
use fontdue::{Font, Metrics};
// raw-window-handle -> PEGAMENTO: estándar para "dame el mango nativo". winit
// entrega su ventana con este tipo; nosotros del `match` sacamos el HWND.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
// tiny-skia -> DIBUJO: pinta el panel y mezcla los glifos en CPU (rects, alfa,
// trazados), sin GPU. Elegida por puro Rust y pequeña (el resto en Cargo.toml).
use tiny_skia::{Color, Paint, Pixmap, Rect, Transform};
// windows-sys -> WIN32 CRUDO: firmas de las funciones de Windows que winit no
// cubre (DIB de esta misma función, CreateDIBSection…). "sys" = FFI directo
// sin manta de seguridad -> de ahí los `unsafe` de este fichero. En Cargo.toml
// solo se activa en `cfg(windows)` y con 3 features: únicamente esas familias
// de la API, no las miles que acumula Win32.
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
// winit -> VENTANA Y EVENTOS (su porqué está en app.rs, arriba del todo): aquí
// solo usamos sus tipos de medida (dpi), monitor y ventana.
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes, WindowLevel};

// ── Medidas del diseño ─────────────────────────────────────────────────────
//
// Todas se escriben en PÍXELES LÓGICOS, o sea «a escala 100 %». Es como
// diseñar en centímetros y no en pulgadas: si el usuario tiene el monitor al
// 150 %, Windows multiplica después (240 lógicos × 1.5 = 360 físicos). Así el
// diseño no lleva el 1.5 escrito a mano y en otra pantalla queda igual.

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
        // Sin barra de título ni marco: la mascota no tiene cromo de ventana.
        .with_decorations(false)
        // Siempre por encima de las demás ventanas, pero sin robar el foco.
        .with_window_level(WindowLevel::AlwaysOnTop)
        // Habilita alfa por píxel: sin esto, la ventana sale con fondo sólido.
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
    // `let ... else`: si no hay monitor conocido, no se coloca nada y se sale.
    let Some(monitor) = monitor else {
        return;
    };
    // La esquina superior izquierda del monitor y su tamaño, todo en píxeles
    // físicos (el monitor no escala: su origen es su posición real).
    let origin = monitor.position();
    let screen = monitor.size();
    let frame = window.outer_size();
    // Margen en píxeles físicos: quien manda es `scale_factor` (1.5 al 150 %).
    // `round()` porque 64 × 1.5 = 96.0 y las posiciones son enteras; sin
    // redondear, un .5 daría tirones de un píxel al dibujar.
    let margin = (SCREEN_MARGIN * window.scale_factor()).round() as i32;
    // La cuenta de «pegar a la derecha abajo» es siempre la misma:
    //   x = inicio + anchoPantalla − anchoVentana − margen
    // Ejemplo con la pantalla real (2560×1440 al 150 %):
    //   x = 0 + 2560 − 360 − 96 = 2104    y = 0 + 1440 − 225 − 96 = 1119
    // (360×225 es la ventana 240×150 ya multiplicada por 1.5).
    let x = origin.x + screen.width as i32 - frame.width as i32 - margin;
    let y = origin.y + screen.height as i32 - frame.height as i32 - margin;
    // En pantallas más pequeñas que la ventana, pegada a la esquina superior:
    // `.max(origen)` evita coordenadas negativas que dejarían la ventana
    // medio fuera de la pantalla.
    window.set_outer_position(PhysicalPosition::new(x.max(origin.x), y.max(origin.y)));
}

/// Carga la monoespaciada del sistema por orden de preferencia. Se lee del
/// disco local: sin red ni assets incrustados (offline-first). Si no hay
/// ninguna legible, el overlay sale sin texto en vez de no arrancar.
pub fn load_font() -> Option<Font> {
    // `find_map` recorre la lista candidato a candidato y devuelve el primero
    // que produce `Some`. Dentro del bucle, `?` sobre un `Option` significa
    // «si esto es None, salgo de ESTA iteración con None y pruebo el siguiente».
    font_candidates().iter().find_map(|path| {
        let bytes = std::fs::read(path).ok()?; // lectura fallida -> None -> siguiente
        Font::from_bytes(bytes, fontdue::FontSettings::default()).ok() // archivo corrupto -> None
    })
}

/// Rutas de la fuente, por orden de preferencia. Consolas se lee en tiempo de
/// ejecución desde el sistema (nunca se redistribuye). En el hito de
/// plataformas se ampliará con las monoespaciadas de Linux y macOS.
fn font_candidates() -> &'static [&'static str] {
    // `&'static` = puntero a texto que vive para siempre (literal compilado),
    // sin asignar memoria en cada arranque.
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
    // Los diálogos de Win32 no quieren `&str` (bytes UTF-8): quieren UTF-16,
    // que es como Windows guarda los textos desde los años 80. Dos detalles:
    //   · `encode_utf16` convierte cada carácter a su código UTF-16;
    //   · `.chain(once(0))` añade un 0 final, que es el «fin de cadena» que
    //     espera C; sin él, el diálogo leería memoria ajena.
    let text: Vec<u16> = format!("amiguito no ha podido arrancar.\n\n{message}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let title: Vec<u16> = "amiguito"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // `unsafe` porque toca código Win32: Rust no puede verificar qué hace la
    // API de Windows dentro. Aquí los punteros están vivos y terminados en 0,
    // así que es seguro de verdad.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(), // sin ventana padre (diálogo independiente)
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
        // `Pixmap::new` devuelve `Option` (devuelve None con tamaños 0 o
        // absurdos). `ok_or_else` lo convierte en `Result` con mensaje; `?`
        // termina `new` con error si el tamaño era inválido.
        let pixmap = Pixmap::new(size.width, size.height)
            .ok_or_else(|| format!("tamaño de ventana inválido: {}×{}", size.width, size.height))?;
        Ok(Self {
            pixmap,
            presenter: LayeredPresenter::new(window, size)?,
            font: load_font(),
            scale: window.scale_factor(),
            // Recién creado: el pixmap está en blanco y aún no se ha mostrado.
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
    ///
    /// Por qué existe este «dirty»: medido en M0, presentar la MISMA imagen 30
    /// veces por segundo costaba 2,73 % de CPU. Con esta guarda solo se paga
    /// el dibujo cuando de verdad hay cambio: 0,20 %. La ventana se mueve sola
    /// (Windows conserva el píxel ya dibujado), así que moverla no la ensucia.
    pub fn redraw(&mut self, window: &Window, cursor_on: bool) -> Result<bool, String> {
        // ¿Nada que hacer? Dos condiciones en una:
        //   · `dirty` -> hay pendiente de pintar (arranque o resize);
        //   · `Some(cursor_on) == shown_cursor` -> el cursor de pantalla ya es
        //     el que toca, así que el fotograma sería idéntico al anterior.
        // En ese caso se devuelve `false` sin tocar nada: es el ahorro de CPU.
        if !self.dirty && Some(cursor_on) == self.shown_cursor {
            return Ok(false);
        }
        // Empezar de cero: borrar todo a alfa 0 (totalmente transparente);
        // después el panel y el texto se pintan encima.
        self.pixmap.fill(Color::from_rgba8(0, 0, 0, 0));
        draw_frame(&mut self.pixmap, self.scale, self.font.as_ref(), cursor_on);
        // Posición ACTUAL de la ventana: Windows necesita saber dónde colocar
        // el fotograma (si no, aparecería en la última posición conocida).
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
        // Al minimizar, Windows reporta 0×0 y `Pixmap::new` fallaría: se ignora
        // y el `is_minimized` del bucle se encarga de la pausa.
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        // Si el tamaño no cambió de verdad, no hay nada que recrear.
        if size.width == self.pixmap.width() && size.height == self.pixmap.height() {
            return Ok(());
        }
        // El pixmap y el DIB tienen el tamaño MONTADO en su memoria, así que no
        // se redimensionan: se crean otros nuevos del tamaño nuevo.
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
///
/// Glosario Win32 para quien lo ve por primera vez:
///   · **DC** (_device context_): un lienzo que Windows entiende; puede ser la
///     pantalla o una zona de memoria.
///   · **DIB** (_device-independent bitmap_): un mapa de bits guardado en
///     memoria con un orden de bytes fijo, independiente de la tarjeta gráfica.
///   · **Premultiplicado**: cada color RGB ya viene multiplicado por su propio
///     alfa en el píxel (R' = R×A/255). Lo exige la API de capa y hace la
///     mezcla más barata.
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
    ///
    // `*mut u32` es un puntero crudo: lo entrega Windows y Rust no puede
    // comprobar su vida. Solo se usa dentro de `present`, con longitud exacta.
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
            // Leer el estilo actual, y si le falta WS_EX_LAYERED, añadirlo con
            // un OR bit a bit (| pone el bit, & comprueba si está).
            let extended = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if extended & WS_EX_LAYERED as isize == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, extended | WS_EX_LAYERED as isize);
            }
        }

        // DC de pantalla: `GetDC(null)` pide el de TODA la pantalla; es el
        // «destino» donde Windows compondrá el fotograma. Se libera después.
        let hdc_screen = unsafe { GetDC(std::ptr::null_mut()) };
        if hdc_screen.is_null() {
            return Err("GetDC ha fallado".to_string());
        }
        // DC de memoria: un lienzo vacío «fuera de pantalla» donde se monta el
        // DIB antes de pasárselo a Windows. `null` = genérico (sin formato de
        // color concreto).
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
        // ALTURA NEGATIVA = el mapa empieza por la fila de ARRIBA (convención
        // de Windows: positivo = de abajo arriba, como en matemáticas). Con el
        // signo negativo el píxel 0 del buffer es la esquina superior izquierda,
        // que es como dibuja tiny-skia; sin él, la imagen saldría del revés.
        info.bmiHeader.biHeight = -(size.height as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32; // 4 bytes por píxel (B,G,R,A)
        info.bmiHeader.biCompression = BI_RGB; // sin compresión: bytes tal cual

        // `CreateDIBSection` devuelve dos cosas a la vez: el mapa de bits y,
        // a través de `bits`, un puntero directo a sus píxeles para escribir
        // sin más. Si falla, se liberan los recursos ya creados antes de salir
        // (si no, quedarían colgados hasta cerrar el proceso).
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
        // «Seleccionar» el DIB en el DC = montarlo en el lienzo: a partir de
        // ahí, lo que diga `UpdateLayeredWindow` sobre hdc_mem sale de este
        // bitmap. `previous` guarda qué había antes para poder deshacer.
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
        // 4 bytes por píxel: si las longitudes no cuadran, el dibujo y el DIB
        // son de tamaños distintos (algo se rompió antes; se detecta aquí).
        let pixels = self.size.width as usize * self.size.height as usize;
        debug_assert_eq!(rgba.len(), pixels * 4, "el fotograma y el DIB no coinciden");
        // Vista de los píxeles del DIB como enteros u32 (mismo bloque de
        // memoria, otra forma de mirarlo) para escribirlos de una tacada.
        let destination = unsafe { std::slice::from_raw_parts_mut(self.bits, pixels) };
        swizzle_bgra(destination, rgba);

        // Dónde debe aparecer la ventana en pantalla (esquina superior
        // izquierda, en coordenadas globales del monitor).
        let destination_position = POINT {
            x: position.x,
            y: position.y,
        };
        // Tamaño del fotograma que se va a colgar.
        let destination_size = SIZE {
            cx: self.size.width as i32,
            cy: self.size.height as i32,
        };
        // Origen dentro del DIB: se coge desde su esquina superior izquierda.
        let source_position = POINT { x: 0, y: 0 };
        // Cómo mezclar: `SourceConstantAlpha: 255` = sin atenuación extra (la
        // transparencia manda entera); `AC_SRC_ALPHA` = respetar el alfa de
        // CADA píxel; `AC_SRC_OVER` = pintar encima de lo que ya hay.
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // Esta es LA llamada que pinta en pantalla: Windows copia el DIB
        // (hdc_mem) a la ventana (hwnd) en la posición dada y le aplica el
        // alfa por píxel. `ULW_ALPHA` = modo «con transparencia».
        // Devuelve 0 si falla (p. ej. escritorio bloqueado); entonces se
        // pide el código de error con GetLastError para poder diagnosticar.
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

// «Si este objeto se destruye, libera lo de Windows». Rust llama a `drop` al
// final de la vida del valor (sin `close` ni `free` manual): es el patrón
// RAII. Si no estuviera, cada resize dejaría DIBs y DCs colgados en Windows.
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
    // winit es multiplataforma y su ventana «puede ser» Win32, Cocoa, etc.
    // `window_handle()` da el mango genérico; el `match` comprueba que de
    // verdad sea de Windows y si no, devuelve un error claro.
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
    // `as_chunks::<4>()` parte el byte-array en grupos exactos de 4 (R,G,B,A)
    // y devuelve el resto que sobre (0-3 bytes); con eso no hay que andar
    // calculando índices a mano. El patrón `[red, green, blue, alpha]`
    // «desempaqueta» cada grupo en sus cuatro componentes.
    let (quads, _resto) = rgba.as_chunks::<4>();
    for (pixel, [red, green, blue, alpha]) in destination.iter_mut().zip(quads) {
        // Armar el entero u32 a mano: cada `<< n` desplaza un byte a su sitio
        // (alfa al 4.º byte, rojo al 3.º…). En memoria little-endian eso se
        // guarda como B, G, R, A — exactamente el orden que pide el DIB.
        //   Ejemplo: alpha=40, red=10, green=20, blue=30 -> 0x280A141E
        *pixel = u32::from(*alpha) << 24
            | u32::from(*red) << 16
            | u32::from(*green) << 8
            | u32::from(*blue);
    }
}

/// Dibuja el contenido de M0: panel de terminal translúcido y su prompt.
fn draw_frame(pixmap: &mut Pixmap, scale: f64, font: Option<&Font>, cursor_on: bool) {
    // El pixmap ya está en píxeles FÍSICOS (lo creó winit con el tamaño real
    // de la ventana), por eso todo lo del diseño se multiplica por `scale`.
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
        // `set_color_rgba8(24, 27, 35, 232)`: negro azulado casi opaco. El alfa
        // es 232 y no 255 a propósito: deja entrever un 9 % del escritorio y
        // así el panel parece «estar sobre» la mesa, no recortado.
        paint.set_color_rgba8(24, 27, 35, 232); // negro de terminal casi opaco
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }

    // Prompt de consola: la pinta de terminal completa llega en M1.
    // `let Some(font) = font else { return }`: si no hubo fuente legible, no
    // hay texto que dibujar y se sale (el panel solo sigue en pie).
    let Some(font) = font else {
        return;
    };
    let text = if cursor_on {
        "$ amiguito_"
    } else {
        "$ amiguito"
    };
    let px = (FONT_PX * scale) as f32;
    // Dónde poner la línea base (la «mesa» sobre la que se apoyan las letras):
    //   height / 2  -> centro exacto de la ventana…
    //   + px * 0.35 -> …bajado un poco, porque los glifos ocupan casi todo
    //     hacia ARRIBA de la baseline y solo las colas bajan. Sin ese ajuste
    //     el texto se vería desplgado hacia arriba (centrado matemático, no
    //     óptico).
    let baseline = height * 0.5 + px * 0.35; // centrado óptico sobre la baseline
    draw_text(
        pixmap,
        font,
        text,
        margin + (10.0 * scale) as f32, // 10 px lógicos de aire tras el borde del panel
        baseline,
        px,
        (134, 232, 164), // verde fosforito de terminal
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
    // El «pen» (cursor de máquina de escribir) avanza carácter a carácter:
    // cada glifo se pinta donde está el pen y después se mueve su ancho.
    let mut pen = x;
    for character in text.chars() {
        // `rasterize` devuelve: métricas (dónde y cómo es el glifo) y un mapa
        // de 0-255 de «cuánta tinta» tiene cada píxel del glifo (borrosito en
        // los bordes = anti-aliasing).
        let (metrics, coverage) = font.rasterize(character, px);
        // El bitmap cuelca de la baseline: `ymin` mide el borde inferior hacia
        // arriba (negativo si el glifo baja de la línea, como las colas de g).
        // Ojo con los ejes: fontdue mide Y hacia ARRIBA como en matemáticas y
        // el pixmap hacia ABAJO como en filas de una imagen. Esta resta invierte
        // ese eje: borde superior = baseline − (altura total del glifo).
        //   Ejemplo 'A' con px=16: ymin ≈ 0, height ≈ 12 -> top = baseline − 12.
        let top = baseline_y.round() as i32 - (metrics.ymin + metrics.height as i32);
        // `xmin` es cuánto sobresale el glifo a la izquierda de su origen (las
        // itálicas o letras como 'j' tienen margen; casi siempre es 0).
        let left = pen.round() as i32 + metrics.xmin;
        blit_glyph(pixmap, left, top, &metrics, &coverage, color);
        pen += metrics.advance_width; // avanza el pen: la separación entre letras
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
        // El glifo puede sobresalir del lienzo (texto muy pegado al borde):
        // en vez de reventar el índice, se salta esa fila/columna.
        if !(0..height).contains(&y) {
            continue;
        }
        for column in 0..metrics.width as i32 {
            let x = left + column;
            if !(0..width).contains(&x) {
                continue;
            }
            // `coverage` es plano (todos los píxeles seguidos): para entrar en
            // la fila `row` y columna `column` hay que multiplicar. El ×4 es
            // porque cada píxel del destino ocupa 4 bytes (R,G,B,A).
            let alpha = u32::from(coverage[row as usize * metrics.width + column as usize]);
            if alpha == 0 {
                continue; // píxel vacío: ni se calcula nada
            }
            // src premultiplicado + dst·(1 − alfa); el píxel de destino ya
            // está premultiplicado, así que se compone sin convertir nada.
            //
            // La fómula es una media ponderada: «cuánto del nuevo color y
            // cuánto del viejo». `alpha` es 0-255, así que /255 es la
            // fracción. Con alpha=128 sale casi mitad y mitad; con alpha=255,
            // manda el nuevo color del todo (keep=0) y con 0 no se llega aquí.
            //   R_nuevo = (R_tinta × alfa + R_fondo × (255−alfa)) / 255
            let index = (y as usize * width as usize + x as usize) * 4; // fila·ancho+columna, ×4 bytes
            let keep = 255 - alpha;
            data[index] =
                (u32::from(red) * alpha / 255 + u32::from(data[index]) * keep / 255) as u8;
            data[index + 1] =
                (u32::from(green) * alpha / 255 + u32::from(data[index + 1]) * keep / 255) as u8;
            data[index + 2] =
                (u32::from(blue) * alpha / 255 + u32::from(data[index + 2]) * keep / 255) as u8;
            // El alfa del destino también se mezcla: la hoja de papel «se
            // vuelve» opaca donde cae tinta nueva.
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
        // 0x280A141E se guarda en memoria como 1E 14 0A 28 -> B,G,R,A ✓.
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
