//! Ventana overlay y presentación en capa (maquinaria Win32 + winit).
//!
//! La ventana usa `WS_EX_LAYERED` + `UpdateLayeredWindow`: alfa por píxel en
//! CPU, sin GPU y sin sombras. Es la ruta elegida porque `softbuffer` no admite
//! canal alfa (winit #2502, #2960) y la transparencia es requisito del hito.
//!
//! **Reparto de responsabilidades (M1):** aquí vive SOLO la maquinaria —
//! ventana, DIB, presentación y la decisión de cuándo repintar (firma
//! `Scene`). Lo que se PINTA (panel, chrome, muñeco, burbuja) vive en
//! `draw.rs`: `ui.rs` pasó de ~665 a ~450 líneas al partirse (plan §2).
//!
//! Nota de plataforma: M0/M1 solo compilan en Windows, porque el presentador
//! es Win32. Las plataformas restantes añaden su presentador en su hito.

use std::mem::size_of;

// Cada bloque de `use` de aquí abajo es una dependencia de Cargo.toml; junto
// a cada uno va qué aporta (el "por qué" completo, en el plan y en la charla
// de dependencias; aquí lo justo para leer el fichero solo).

// fontdue -> TEXTO: convierte la fuente del sistema (TTF) en píxeles, glifo a
// glifo con anti-aliasing. Sin ella el prompt no sería texto, serían huecos.
use fontdue::Font;
// raw-window-handle -> PEGAMENTO: estándar para "dame el mango nativo". winit
// entrega su ventana con este tipo; nosotros del `match` sacamos el HWND.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
// tiny-skia -> DIBUJO: el lienzo (pixmap) donde `draw.rs` pinta en CPU
// (rects, alfa, trazados), sin GPU. Elegida por puro Rust y pequeña.
use tiny_skia::{Color, Pixmap};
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
    UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE,
};
// winit -> VENTANA Y EVENTOS (su porqué está en app.rs, arriba del todo): aquí
// solo usamos sus tipos de medida (dpi), monitor y ventana.
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowAttributes, WindowLevel};

// La escena (qué pintar este fotograma) se define en `draw.rs`, que es donde
// se pinta; aquí solo se compara con la anterior para no repintar.
use crate::draw::Scene;

// ── Medidas del diseño ─────────────────────────────────────────────────────
//
// Todas se escriben en PÍXELES LÓGICOS, o sea «a escala 100 %». Es como
// diseñar en centímetros y no en pulgadas: si el usuario tiene el monitor al
// 150 %, Windows multiplica después (240 lógicos × 1.5 = 360 físicos). Así el
// diseño no lleva el 1.5 escrito a mano y en otra pantalla queda igual. Las
// medidas de DENTRO del panel (margen, chrome, burbuja) viven en `draw.rs`.

/// Ancho lógico de la ventana (px al 100 % de escala).
pub const WIDTH: f64 = 240.0;
/// Alto lógico de la ventana (px al 100 % de escala).
pub const HEIGHT: f64 = 150.0;
/// Margen lógico al borde de la pantalla para colocar la mascota (esquiva la
/// barra de tareas de abajo).
const SCREEN_MARGIN: f64 = 64.0;

/// Atributos de la ventana: sin bordes, siempre encima, translúcida y fija.
pub fn window_attributes() -> WindowAttributes {
    Window::default_attributes()
        .with_title("Terminux")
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
    eprintln!("terminux: {message}");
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
    let text: Vec<u16> = format!("Terminux no ha podido arrancar.\n\n{message}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let title: Vec<u16> = "Terminux"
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
    /// Última escena que sí se presentó; `None` = ninguna todavía.
    shown: Option<Scene>,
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
            shown: None,
        })
    }

    /// Renderiza y presenta un fotograma **solo si la escena cambió** desde
    /// la última vez. Devuelve `true` si presentó: re-presentar una capa
    /// idéntica costaría CPU sin que nadie lo note (medido en M0: 2,73 % ->
    /// 0,20 % con esta guarda). El bucle de 30 fps evalúa y descarta; la
    /// animación del muñeco cambia la escena solo cuando su fase binaria
    /// cambia de verdad. Los movimientos de la ventana no ensucian la escena:
    /// los píxeles ya dibujados los conserva el SO.
    pub fn redraw(&mut self, window: &Window, scene: &Scene) -> Result<bool, String> {
        // ¿Nada que hacer? Dos condiciones en una:
        //   · `dirty` -> hay pendiente de pintar (arranque o resize);
        //   · `shown == Some(scene)` -> en pantalla ya está esta misma escena.
        // En ese caso se devuelve `false` sin tocar nada: es el ahorro de CPU.
        if !self.dirty && self.shown.as_ref() == Some(scene) {
            return Ok(false);
        }
        // Empezar de cero: borrar todo a alfa 0 (totalmente transparente);
        // después el panel, el chrome, el muñeco y la burbuja se pintan
        // encima (la pintura vive en `draw.rs`).
        self.pixmap.fill(Color::from_rgba8(0, 0, 0, 0));
        crate::draw::draw_frame(&mut self.pixmap, self.scale, self.font.as_ref(), scene);
        // Posición ACTUAL de la ventana: Windows necesita saber dónde colocar
        // el fotograma (si no, aparecería en la última posición conocida).
        let position = window
            .outer_position()
            .map_err(|error| format!("no se pudo leer la posición: {error}"))?;
        self.presenter.present(self.pixmap.data(), position)?;
        self.dirty = false;
        self.shown = Some(scene.clone());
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
            // Leer el estilo actual y asegurar DOS bits:
            //   · `WS_EX_LAYERED`: obligatorio para `UpdateLayeredWindow`
            //     (sin él, la API de capa falla);
            //   · `WS_EX_NOACTIVATE`: la mascota NUNCA roba el foco. Medido
            //     antes de añadirlo: clicar el cuerpo hacía foreground a
            //     Terminux = si estabas tecleando en el editor y clicabas al
            //     muñeco, se perdía el foco y el siguiente tecleo no iba a
            //     donde esperabas (integridad de tu trabajo). Con este bit,
            //     el foco se queda donde estaba — como en cualquier overlay.
            // Se añaden con un OR bit a bit (| pone el bit, & comprueba).
            let wanted = (WS_EX_LAYERED | WS_EX_NOACTIVATE) as isize;
            let extended = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if extended & wanted != wanted {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, extended | wanted);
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
