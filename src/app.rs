//! Estado global de la app y bucle de eventos (winit).
//!
//! `App` es la única fuente de verdad del estado (sin singletons ni globales
//! sueltos): aquí viven la ventana, el lienzo y el presupuesto de fotogramas.
//! Cuando en M2 llegue el observador de ficheros, su canal de eventos se
//! conectará a este mismo `App`.

use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Window, WindowId};

use crate::ui::{self, Overlay};

/// Tope de fotogramas por segundo: 30 basta para parpadeos suaves y es el
/// criterio del hito — el bucle nunca debe ir más rápido. En `u64` para poder
/// calcular el intervalo en una constante.
const MAX_FPS: u64 = 30;

/// Intervalo mínimo entre fotogramas (1 s / 30 = 33,3 ms).
const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / MAX_FPS);

/// Cada medio segundo cambia el estado del cursor de terminal (1 Hz de ciclo).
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
        let half = BLINK_PERIOD.as_millis();
        let cursor_on = self.started.elapsed().as_millis() % (2 * half) < half;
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
        #[cfg(not(debug_assertions))]
        let _ = presented;
        #[cfg(debug_assertions)]
        self.fps.tick(presented);
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // `resumed` puede volver a llamarse tras suspender: solo se abre una ventana.
        if self.window.is_some() {
            return;
        }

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
        if let Err(error) = overlay.redraw(&window, true) {
            ui::fatal(&format!(
                "no se pudo presentar el primer fotograma: {error}"
            ));
            event_loop.exit();
            return;
        }

        window.set_visible(true);
        window.request_redraw();
        self.overlay = Some(overlay);
        self.window = Some(window);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                // Arrastre con el gesto nativo del SO: sin código de ratón a mano.
                if let Some(window) = self.window.as_ref()
                    && let Err(error) = window.drag_window()
                {
                    ui::log(&format!("no se pudo arrastrar: {error}"));
                }
            }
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
            WindowEvent::Occluded(occluded) => {
                // Se conserva aunque Windows casi no lo emita: en las demás
                // plataformas será la señal de pausa.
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

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let hidden = self.is_hidden();
        #[cfg(debug_assertions)]
        self.fps.pause(hidden);
        if hidden {
            // Oculta: sin temporizador ni redibujos, la CPU cae a cero hasta el
            // próximo evento (que llegará al restaurar o destapar la ventana).
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        let now = Instant::now();
        if self.budget.due(now) {
            window.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.budget.next_deadline(now)));
    }
}

/// Presupuesto de fotogramas: reparte el tiempo para no pasar del tope de fps.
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
        self.last.is_none_or(|last| now >= last + self.interval)
    }

    /// Anota que en `now` se ha pintado un fotograma.
    fn mark(&mut self, now: Instant) {
        self.last = Some(now);
    }

    /// Instante en el que vuelve a tocar pintar (nunca en el pasado).
    fn next_deadline(&self, now: Instant) -> Instant {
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
