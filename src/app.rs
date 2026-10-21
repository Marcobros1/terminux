//! Estado global de la app y bucle de eventos (winit).
//!
//! `App` es la única fuente de verdad del estado (sin singletons ni globales
//! sueltos): aquí viven la ventana, el lienzo y el presupuesto de fotogramas.
//! Cuando en M2 llegue el observador de ficheros, su canal de eventos se
//! conectará a este mismo `App`.

// Medimos el tiempo con std::time para no pasar de 30 fps: cada fotograma se
// evalúa como muy pronto 33,3 ms después del anterior, y mientras tanto el
// bucle duerme (WaitUntil) en vez de girar a CPU. Sin este tope el bucle
// repintaría cada vez que Windows lo despierte.
use std::time::{Duration, Instant};

// winit es la librería multiplataforma (Windows/Linux/Mac) que crea las ventanas
// nativas y traduce los mensajes del sistema operativo en eventos que entiende
// Rust: sin ella habría que escribir código Win32 a mano por cada plataforma.
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Window, WindowId};

use crate::ui::{self, Overlay};

/// Tope de fotogramas por segundo: 30 FPS basta para parpadeos suaves y es el
/// criterio del hito — el bucle nunca debe ir más rápido. Usamos `u64` para poder
/// calcular el intervalo en una constante.
const MAX_FPS: u64 = 30;

/// Intervalo mínimo entre fotogramas (1 s / 30 = 33,3 ms).
///
/// El cálculo: `Duration` guarda tiempos en nanosegundos y 1 segundo son
/// 1_000_000_000 ns, así que ns por fotograma = 1_000_000_000 / 30 = 33_333_333
/// ns ≈ 33,3 ms. Es `u64` porque `Duration::from_nanos` recibe `u64` y las
/// constantes solo admiten operaciones constantes (por eso tampoco se puede
/// escribir `Duration::from_secs_f64(1.0 / 30.0)` aquí).
const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / MAX_FPS);

/// Cada medio segundo cambia el estado del cursor de terminal (1 Hz de ciclo).
///
/// El parpadeo se calcula con un resto (`%`): `transcurrido % 1000 ms` recorre
/// 0…999 una y otra vez; mientras sea < 500 el cursor está encendido, si no,
/// apagado. Así no hace falta guardar "cuándo toca cambiar": el propio tiempo
/// indica en qué mitad del ciclo estamos.
const BLINK_PERIOD: Duration = Duration::from_millis(500);

/// Estado completo de la aplicación.
pub struct App {
    /// Ventana overlay; `None` hasta que `resumed` la crea.
    window: Option<Window>,
    /// Dibujo y presentación en capa; nace junto con la ventana.
    overlay: Option<Overlay>,
    /// Presupuesto que reparte los fotogramas sin pasarse de 30 fps.
    budget: FrameBudget,
    /// Marca del arranque, para el parpadeo del cursor.
    started: Instant,
    /// El evento `Occluded` dice que la ventana está tapada.
    occluded: bool,
    /// Recuento de fps de las builds de debug: prueba visible del tope.
    /// `#[cfg(debug_assertions)]` = "este campo solo existe en builds de
    /// debug": el código de depuración desaparece por completo del binario
    /// de release, que es el que usa el dueño.
    #[cfg(debug_assertions)]
    fps: FpsLog,
}

impl App {
    /// Crea el estado vacío; la ventana se abre en `resumed` (así lo exige winit).
    pub fn new() -> Self {
        Self {
            window: None,
            overlay: None,
            budget: FrameBudget::new(FRAME_INTERVAL),
            started: Instant::now(),
            occluded: false,
            #[cfg(debug_assertions)]
            fps: FpsLog::new(),
        }
    }

    /// ¿Hay que dejar de pintar porque la ventana no se ve?
    fn is_hidden(&self) -> bool {
        // winit no emite `Occluded` en Windows, así que además se consulta el
        // estado real de minimizado en cada despertar del bucle.
        //
        // Lectura de esta línea para quien viene de otro lenguaje:
        //   self.occluded                     -> "si el evento dice tapada, oculta"
        //   || ...                            -> "o si pasa lo que sigue"
        //   .as_ref()                         -> Option<&Window> (pedir prestada,
        //                                        no consumir, la ventana)
        //   .is_some_and(|w| ...)             -> solo evalúa si hay ventana
        //   .is_minimized().unwrap_or(false)  -> devuelve Option<bool>; si Windows
        //                                        no sabe nada, asumimos "no minimizada" (false) y seguimos.
        self.occluded
            || self
                .window
                .as_ref()
                .is_some_and(|window| window.is_minimized().unwrap_or(false))
    }

    /// Evalúa un fotograma del presupuesto: renderiza y presenta solo si algo
    /// ha cambiado desde el anterior; no hace nada si la ventana está oculta
    /// (con la ventana minimizada la posición que reporta Windows es basura).
    fn redraw(&mut self) {
        if self.is_hidden() {
            return;
        }
        // ¿El cursor del terminal debe estar encendido ahora? `as_millis()`
        // devuelve los ms desde el arranque; el resto con 2×500 ms alterna:
        // 0-499 → encendido, 500-999 → apagado, vuelve a empezar.
        let half = BLINK_PERIOD.as_millis();
        let cursor_on = self.started.elapsed().as_millis() % (2 * half) < half;
        // Se piden prestados a la vez dos campos distintos de `self`
        // (`window` y `overlay`): Rust lo permite porque son campos
        // diferentes, pero solo lee uno y muta el otro. `match` sobre el par
        // comprueba que ambos existen antes de usarlos (`None` = aún no
        // arrancaron y salimos sin tocar nada).
        let presented = match (self.window.as_ref(), self.overlay.as_mut()) {
            (Some(window), Some(overlay)) => match overlay.redraw(window, cursor_on) {
                Ok(presented) => presented,
                Err(error) => {
                    // Un fallo puntual (escritorio bloqueado, cambio de sesión)
                    // no debe matar a la mascota: se anota en debug y el
                    // siguiente fotograma reintenta.
                    ui::log(&format!("fotograma no presentado: {error}"));
                    false
                }
            },
            _ => return,
        };
        // El presupuesto se marca igual aunque no se haya presentado nada: manda
        // el ritmo del bucle, no el éxito del dibujo.
        self.budget.mark(Instant::now());
        // En release no hay contador de fps: solo FpsLog consume este dato.
        // `let _ =` es la forma de decir "sé que no lo uso, no me avises".
        #[cfg(not(debug_assertions))]
        let _ = presented;
        #[cfg(debug_assertions)]
        self.fps.tick(presented);
    }
}

// clippy pide un `Default` cuando existe un `new` sin argumentos; es el mismo
// resultado, no aporta lógica.
impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

// `ApplicationHandler` es el contrato de winit: el bucle de eventos llama a
// estos métodos en momentos concretos. Solo `resumed` es obligatorio; el resto
// tiene implementación por defecto (vacía) y aquí sobreescribimos los que nos
// importan.
impl ApplicationHandler for App {
    /// Momento en el que ya se pueden abrir ventanas (el SO está listo).
    /// Es la señal de arranque de facto: aquí se crea todo por primera vez.
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // `resumed` puede volver a llamarse tras suspender: solo se abre una ventana.
        if self.window.is_some() {
            return;
        }

        // `create_window` devuelve Result: puede fallar. Este `match` traduce
        // los dos casos — Ok -> seguimos con la ventana; Err -> avisamos al
        // usuario con un diálogo (en release no hay consola) y cerramos el
        // bucle con `exit()`.
        let window = match event_loop.create_window(ui::window_attributes()) {
            Ok(window) => window,
            Err(error) => {
                ui::fatal(&format!("no se pudo abrir la ventana: {error}"));
                event_loop.exit();
                return;
            }
        };
        ui::place_bottom_right(&window, event_loop.primary_monitor().as_ref());

        let mut overlay = match Overlay::new(&window) {
            Ok(overlay) => overlay,
            Err(error) => {
                ui::fatal(&format!("no se pudo preparar el lienzo: {error}"));
                event_loop.exit();
                return;
            }
        };

        // Primer fotograma con la ventana aún oculta: si la presentación en
        // capa no funciona, se avisa antes de enseñar nada en pantalla.
        // (`if let Err(e) = ...` = solo entra si hubo error; el Ok se ignora.)
        if let Err(error) = overlay.redraw(&window, true) {
            ui::fatal(&format!(
                "no se pudo presentar el primer fotograma: {error}"
            ));
            event_loop.exit();
            return;
        }

        // Ya hay contenido dibujado: ahora sí se enseña la ventana (si se
        // enseñara antes, Windows podría mostrar un fotograma en blanco).
        window.set_visible(true);
        window.request_redraw();
        self.overlay = Some(overlay);
        self.window = Some(window);
    }

    /// Todos los eventos de la ventana pasan por aquí (ratón, teclado, resize…).
    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            // El SO o la app piden cerrar (p. ej. el botón de la barra de tareas).
            WindowEvent::CloseRequested => event_loop.exit(),
            // winit dice "ahora toca repintar" (lo pedimos nosotros o el SO).
            WindowEvent::RedrawRequested => self.redraw(),
            // Botón izquierdo PULSADO (`Pressed`; `..` ignora el resto de
            // campos como la posición): se activa el arrastre nativo del SO.
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                // Arrastre con el gesto nativo del SO: sin código de ratón a mano.
                // `drag_window` le dice a Windows "el usuario me arrastra por la
                // barra de título" aunque no la haya; el SO se encarga del resto.
                if let Some(window) = self.window.as_ref()
                    && let Err(error) = window.drag_window()
                {
                    ui::log(&format!("no se pudo arrastrar: {error}"));
                }
            }
            // Cambió el tamaño físico (p. ej. el usuario mueve la ventana a otra
            // pantalla con otra escala DPI: 150 % → 100 %).
            WindowEvent::Resized(size) => {
                if let (Some(window), Some(overlay)) = (self.window.as_ref(), self.overlay.as_mut())
                    && let Err(error) = overlay.resize(window, size)
                {
                    ui::log(&format!("no se pudo reajustar el lienzo: {error}"));
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                // winit envía justo después un `Resized` con el nuevo tamaño
                // físico, así que el reajuste lo hace esa rama.
            }
            // Alguien tapó o destapó la ventana (en Windows apenas se emite,
            // pero en Linux/macOS será la señal de pausa).
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                ui::log(if occluded {
                    "ventana tapada: en pausa"
                } else {
                    "ventana visible: reanudando"
                });
            }
            _ => {} // teclado, rueda del ratón…: M0 no hace nada con ello
        }
    }

    /// Se ejecuta tras procesar cada lote de eventos: aquí se decide cuándo
    /// despierta el bucle la próxima vez. Es el "latido" de la app.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // `let Some(x) = ... else { return }`: si no hay ventana aún, nada que
        // programar. (Patrón "let-else" de Rust: desempaqueta o sale.)
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let hidden = self.is_hidden();
        #[cfg(debug_assertions)]
        self.fps.pause(hidden);
        if hidden {
            // Oculta: sin temporizador ni redibujos, la CPU cae a cero hasta el
            // próximo evento (que llegará al restaurar o destapar la ventana).
            // `Wait` = duerme el hilo hasta que llegue CUALQUIER evento.
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        let now = Instant::now();
        // Si ya toca un fotograma nuevo, se pide; si no, solo se programa el
        // despertar. Así el bucle NUNCA gira esperando: duerme hasta la hora.
        if self.budget.due(now) {
            window.request_redraw();
        }
        // `WaitUntil(instante)` = duerme hasta ese instante (o hasta que llegue
        // un evento, lo que pase primero).
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.budget.next_deadline(now)));
    }
}

/// Presupuesto de fotogramas: reparte el tiempo para no pasar del tope de fps.
///
/// La idea en una frase: "último fotograma a las 10:00:00.000, intervalo de
/// 33 ms → el siguiente no toca antes de las 10:00:00.033".
#[derive(Debug)]
struct FrameBudget {
    /// Tiempo mínimo entre fotogramas.
    interval: Duration,
    /// Instante del último fotograma (`None` = aún no se ha pintado ninguno).
    last: Option<Instant>,
}

impl FrameBudget {
    /// Crea el presupuesto con el intervalo indicado; el primer fotograma es inmediato.
    fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: None,
        }
    }

    /// ¿Toca pintar en el instante `now`?
    fn due(&self, now: Instant) -> bool {
        // `is_none_or` = "si no hay último fotograma, sí toca; si lo hay,
        // toca cuando ya pasó el intervalo". Se puede sumar un `Duration` a un
        // `Instant`: es como mover la aguja del reloj hacia delante.
        self.last.is_none_or(|last| now >= last + self.interval)
    }

    /// Anota que en `now` se ha pintado un fotograma.
    fn mark(&mut self, now: Instant) {
        self.last = Some(now);
    }

    /// Instante en el que vuelve a tocar pintar (nunca en el pasado).
    fn next_deadline(&self, now: Instant) -> Instant {
        // Sin fotograma previo: ya. Con uno: último + intervalo. El `.max(now)`
        // es una red de seguridad: si el plazo ya pasó (p. ej. el PC estuvo
        // dormido), devolvemos "ahora" para que el bucle despierte enseguida en
        // vez de quedarse dormido con una hora vencida.
        self.last.map_or(now, |last| last + self.interval).max(now)
    }
}

/// Diario de fps para builds de debug: la prueba visible de que el bucle no
/// pasa de 30 fps, de que solo se presentan fotogramas distintos y de que la
/// ventana oculta detiene todo.
#[cfg(debug_assertions)]
struct FpsLog {
    /// Inicio de la ventana de medida actual.
    window_start: Instant,
    /// Evaluaciones de bucle desde `window_start`.
    frames: u32,
    /// Fotogramas que de verdad se presentaron en ese tramo.
    presented: u32,
    /// Último estado de pausa conocido, para solo avisar al cambiar.
    paused: bool,
}

#[cfg(debug_assertions)]
impl FpsLog {
    fn new() -> Self {
        Self {
            window_start: Instant::now(),
            frames: 0,
            presented: 0,
            paused: false,
        }
    }

    /// Registra una evaluación de bucle y publica el recuento cada segundo.
    fn tick(&mut self, presented: bool) {
        self.frames += 1;
        if presented {
            self.presented += 1;
        }
        let elapsed = self.window_start.elapsed();
        // fps = fotogramas / segundos transcurridos (as_secs_f64 da los
        // segundos con decimales; sin eso sería división entera y redondearía
        // a 0 o 29). Cada segundo se publica y se reinicia la cuenta.
        if elapsed >= Duration::from_secs(1) {
            eprintln!(
                "[m0] {:.1} fps de bucle ({} fotogramas presentados)",
                f64::from(self.frames) / elapsed.as_secs_f64(),
                self.presented
            );
            self.window_start = Instant::now();
            self.frames = 0;
            self.presented = 0;
        }
    }

    /// Anota la entrada o salida de pausa (solo se avisa cuando cambia).
    fn pause(&mut self, paused: bool) {
        if paused != self.paused {
            eprintln!(
                "[m0] {}",
                if paused {
                    "pausa: ventana oculta"
                } else {
                    "reanudado"
                }
            );
            self.paused = paused;
            // Se reinicia la ventana de medida para no mezclar pausas con fps.
            self.window_start = Instant::now();
            self.frames = 0;
            self.presented = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primer_fotograma_es_inmediato() {
        let budget = FrameBudget::new(FRAME_INTERVAL);
        assert!(budget.due(Instant::now()));
    }

    #[test]
    fn no_pasa_de_los_30_fps() {
        let mut budget = FrameBudget::new(FRAME_INTERVAL);
        let start = Instant::now();
        budget.mark(start);
        // A los 30 ms aún no toca (el intervalo es de 33,3 ms).
        assert!(!budget.due(start + Duration::from_millis(30)));
        assert!(budget.due(start + FRAME_INTERVAL));
    }

    #[test]
    fn la_espera_nunca_queda_en_el_pasado() {
        let mut budget = FrameBudget::new(FRAME_INTERVAL);
        let start = Instant::now();
        budget.mark(start);
        // Tras una pausa larga el siguiente plazo ya habría pasado: el bucle
        // debe despertar ya (y con `due` cierto) para recuperar el ritmo.
        let late = start + FRAME_INTERVAL * 10;
        assert!(budget.due(late));
        assert!(budget.next_deadline(late) >= late);
    }
}
