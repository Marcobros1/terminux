//! Estado de la aplicación y bucle de eventos de winit.
//!
//! `App` reúne la ventana, el lienzo, el presupuesto de fotogramas, el búho,
//! la personalidad, la burbuja y el observador de ficheros (`--watch-root`).

// Medimos el tiempo con std::time para no pasar de 30 fps: cada fotograma se
// evalúa como muy pronto 33,3 ms después del anterior, y mientras tanto el
// bucle duerme (WaitUntil) en vez de girar a CPU. Sin este tope el bucle
// repintaría cada vez que Windows lo despierte.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

// winit es la librería multiplataforma (Windows/Linux/Mac) que crea las ventanas
// nativas y traduce los mensajes del sistema operativo en eventos que entiende
// Rust: sin ella habría que escribir código Win32 a mano por cada plataforma.
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::{Window, WindowId};

use crate::draw::{self, Scene};
use crate::persona::{Moment, Persona};
use crate::pet::{Pet, PetState};
use crate::ui::{self, Overlay};
use crate::watch::{self, ChangeKind, WatchEvent};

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

/// Cuánto dura el saludo de arranque en la burbuja antes de apagarse.
const GREETING_MS: Duration = Duration::from_secs(6);

/// Cuánto dura una frase de reacción (cambio de fichero o aviso de ruta).
const BUBBLE_MS: Duration = Duration::from_secs(6);

/// Cooldown entre reacciones verbales a cambios de fichero.
const VERBAL_COOLDOWN: Duration = Duration::from_secs(10);

/// Cuánto permanece el búho en `Writing` tras un cambio de fichero.
const WRITING_MS: Duration = Duration::from_secs(3);

/// Aviso de una ruta inválida o perdida (§3.2, §3.3).
const ROOT_LOST_PHRASE: &str =
    "Ya no encuentro la carpeta que me diste. Revisa la ruta y vuelve a abrirme con --watch-root.";

/// Burbuja de diálogo: un texto con hora de caducidad.
///
/// La caducidad vive AQUÍ y no en `persona.rs` porque es decisión de interfaz
/// (cuánto se ve), no de personalidad (qué se dice).
struct Bubble {
    /// Texto que se muestra (viene de `Persona::phrase`).
    text: String,
    /// Instante en el que deja de verse; antes de él, la burbuja está viva.
    until: Instant,
}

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
    /// Personalidad local: bancos de frases con rotación anti-repetición.
    persona: Persona,
    /// El búho: estados, parpadeo y animación.
    pet: Pet,
    /// Burbuja actual del búho; `None` = está en silencio.
    bubble: Option<Bubble>,
    /// Observación activa de la carpeta autorizada; `None` si no se pasó
    /// `--watch-root`. Mientras exista, el hilo de `watch` envía cambios por
    /// el proxy; al soltarse, la observación se detiene.
    watcher: Option<watch::Watcher>,
    /// Raíz pedida con `--watch-root`; `resumed` la consume al arrancar.
    watch_root: Option<PathBuf>,
    /// Proxy por el que el hilo del observador avisa a este hilo de winit.
    watch_proxy: Option<EventLoopProxy<WatchEvent>>,
    /// Momento de la última reacción verbal: cooldown entre frases.
    last_verbal: Option<Instant>,
    /// Hasta cuándo el búho permanece en `Writing` tras un cambio.
    writing_until: Option<Instant>,
    /// Última posición del ratón dentro de la ventana, en píxeles lógicos.
    ///
    /// winit entrega posición y clic en eventos distintos; guardamos la última
    /// posición para que `MouseInput` pueda resolver la zona pulsada.
    cursor: (f64, f64),
    /// Recuento de fps de las builds de debug: prueba visible del tope.
    /// `#[cfg(debug_assertions)]` = "este campo solo existe en builds de
    /// debug": el código de depuración desaparece por completo del binario
    /// de release, que es el que usa el dueño.
    #[cfg(debug_assertions)]
    fps: FpsLog,
}

impl App {
    /// Crea el estado sin ventana; winit la entrega más tarde en `resumed`.
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            window: None,
            overlay: None,
            budget: FrameBudget::new(FRAME_INTERVAL),
            started: now,
            occluded: false,
            persona: Persona::new(),
            pet: Pet::new(now),
            bubble: None,
            watcher: None,
            watch_root: None,
            watch_proxy: None,
            last_verbal: None,
            writing_until: None,
            cursor: (0.0, 0.0),
            #[cfg(debug_assertions)]
            fps: FpsLog::new(),
        }
    }

    /// Establece la raíz de observación pedida con `--watch-root`.
    pub fn set_watch_root(&mut self, root: Option<PathBuf>) {
        self.watch_root = root;
    }

    /// Establece el proxy por el que el observador manda eventos a winit.
    pub fn set_watch_proxy(&mut self, proxy: EventLoopProxy<WatchEvent>) {
        self.watch_proxy = Some(proxy);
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

    /// Evalúa un fotograma del presupuesto: renderiza y presenta solo si la
    /// escena ha cambiado desde la anterior; no hace nada si la ventana está
    /// oculta (con la ventana minimizada la posición que reporta Windows es basura).
    fn redraw(&mut self) {
        if self.is_hidden() {
            return;
        }
        let now = Instant::now();
        // El búho se duerme tras un minuto sin actividad; su animación sigue
        // cambiando aunque la burbuja ya haya caducado.
        self.pet.auto_sleep(now);
        // Pasados los 3 s de Writing, volver a Idle: el tecleo parpadeante para.
        if let Some(until) = self.writing_until
            && now >= until
        {
            self.writing_until = None;
            if self.pet.state() == PetState::Writing {
                self.pet.set_state(PetState::Idle, now);
            }
        }
        // La burbuja caducada desaparece: se apaga sola, sin temporizador
        // externo (comprobarlo en cada fotograma es baratísimo).
        if let Some(bubble) = &self.bubble
            && now >= bubble.until
        {
            self.bubble = None;
        }

        // ¿El cursor del terminal debe estar encendido ahora? `as_millis()`
        // devuelve los ms desde el arranque; el resto con 2×500 ms alterna:
        // 0-499 → encendido, 500-999 → apagado, vuelve a empezar.
        let half = BLINK_PERIOD.as_millis();
        let cursor_on = self.started.elapsed().as_millis() % (2 * half) < half;

        // La escena de ESTE fotograma: todo lo que define los píxeles, junto.
        // `Overlay::redraw` la compara con la anterior y, si es igual, no pinta
        // (ahí está el ahorro de CPU de M0).
        let scene = Scene {
            cursor_on,
            // Fase del muñeco calculada con el reloj del propio muñeco: dos
            // fotogramas con la misma fase = escena idéntica = sin repintado.
            pet: self.pet.visual(now),
            bubble: self.bubble.as_ref().map(|bubble| bubble.text.clone()),
        };
        // Se piden prestados a la vez dos campos distintos de `self`
        // (`window` y `overlay`): Rust lo permite porque son campos
        // diferentes, pero solo lee uno y muta el otro. `match` sobre el par
        // comprueba que ambos existen antes de usarlos (`None` = aún no
        // arrancaron y salimos sin tocar nada).
        let presented = match (self.window.as_ref(), self.overlay.as_mut()) {
            (Some(window), Some(overlay)) => match overlay.redraw(window, &scene) {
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
        // El ritmo del bucle no debe acelerarse por un error de presentación.
        self.budget.mark(Instant::now());
        // En release no hay contador de fps: solo FpsLog consume este dato.
        // `let _ =` es la forma de decir "sé que no lo uso, no me avises".
        #[cfg(not(debug_assertions))]
        let _ = presented;
        #[cfg(debug_assertions)]
        self.fps.tick(presented);
    }

    /// El usuario ha pulsado el botón izquierdo en `(x, y)` (píxeles lógicos
    /// de la ventana). Cualquier clic despierta al muñeco; solo el clic en la
    /// barra de chrome arrastra la ventana.
    fn on_click(&mut self, logical_x: f64, logical_y: f64) {
        let now = Instant::now();
        // Tocar al muñeco lo despierta si dormía (y le resetea el reloj de
        // inactividad aunque esté despierto).
        self.pet.poke(now);
        // Solo la barra de chrome es zona de arrastre: el resto de la ventana
        // en M1 no tiene nada que hacer con un clic (M2/M3 añadirán acciones).
        if !draw::is_drag_zone(logical_x, logical_y, ui::WIDTH) {
            return;
        }
        // Arrastre con el gesto nativo del SO: sin código de ratón a mano.
        // `drag_window` le dice a Windows "el usuario me arrastra por la
        // barra de título" aunque no la haya; el SO se encarga del resto.
        if let Some(window) = self.window.as_ref()
            && let Err(error) = window.drag_window()
        {
            ui::log(&format!("no se pudo arrastrar: {error}"));
        }
    }

    /// Reacciona a un cambio de fichero observado: estado Writing y frase
    /// en la burbuja (§7).
    ///
    /// Reglas (§12.1): cooldown de 10 s entre reacciones verbales; si la
    /// burbuja ya tiene texto no se interrumpe y el cambio se descarta; un
    /// cambio despierta al búho si dormía.
    pub fn on_file_changed(&mut self, path: &Path, kind: ChangeKind) {
        let now = Instant::now();

        // Cooldown de 10 s entre reacciones verbales.
        if let Some(last) = self.last_verbal
            && now.duration_since(last) < VERBAL_COOLDOWN
        {
            return;
        }

        // Burbuja ocupada (saludo u otro aviso): no se interrumpe.
        if self.bubble.is_some() {
            return;
        }

        // Un cambio despierta al búho si dormía.
        self.pet.poke(now);

        // Pasa a Writing durante 3 s; `redraw` lo devuelve a Idle al caducar.
        self.pet.set_state(PetState::Writing, now);
        self.writing_until = Some(now + WRITING_MS);
        self.last_verbal = Some(now);

        // Frase según el tipo de cambio; solo el nombre, nunca la ruta (§5.5).
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("ese fichero");
        let phrase = match kind {
            ChangeKind::Created => format!("Nuevo en el proyecto: {name}. Lo he anotado."),
            ChangeKind::Modified => format!("Has guardado {name}. Lo he visto."),
            ChangeKind::Removed => {
                format!("Se ha quitado {name}. Si fue sin querer, dime y lo vemos.")
            }
        };
        self.bubble = Some(Bubble {
            text: phrase,
            until: now + BUBBLE_MS,
        });

        // Pedir repintado para que se vea la burbuja y el nuevo estado.
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }

    /// Arranca la observación de `root` y guarda el `Watcher` vivo: al
    /// soltarlo (cerrar la app), el hilo de `watch` para.
    ///
    /// El callback vive en el hilo de `watch` y solo manda `WatchEvent` por
    /// el proxy; quien decide qué se muestra sigue siendo este hilo, en
    /// `user_event`. Un error de ruta avisa en la burbuja (§3.2); el resto
    /// solo se anota en el log de debug (§9).
    fn start_watcher(&mut self, root: &Path) {
        let Some(proxy) = self.watch_proxy.clone() else {
            ui::log("no hay proxy de eventos para el observador");
            return;
        };
        let on_change = move |change: watch::Change| {
            let _ = proxy.send_event(WatchEvent::Changed {
                path: change.path,
                kind: change.kind,
            });
        };
        match watch::start(root, on_change) {
            Ok(watcher) => {
                ui::log("observador de ficheros iniciado");
                self.watcher = Some(watcher);
            }
            Err(error) => match error {
                // Ruta no válida: frase en burbuja (decisión tomada: sin diálogo).
                watch::WatchError::RootInvalid(_) => {
                    let now = Instant::now();
                    self.bubble = Some(Bubble {
                        text: ROOT_LOST_PHRASE.to_string(),
                        until: now + BUBBLE_MS,
                    });
                }
                other => ui::log(&format!("no se pudo iniciar el observador: {other:?}")),
            },
        }
    }

    /// Guarda posición y rotación de saludos en `state.json` (si es posible).
    /// Se llama al cerrar: así la próxima vez arranca donde la dejó el dueño
    /// y saluda con la frase que TOCA (sin esto, cada arranque repetiría la
    /// primera del banco y el dueño solo vería esa).
    fn save_geometry(&self) {
        // `and_then` encadena dos Result: solo si `outer_position` salió bien
        // se usa su (x, y). Si Windows no sabe dónde está la ventana, no se
        // guarda nada (mejor no escribir que escribir basura).
        let Some(position) = self
            .window
            .as_ref()
            .and_then(|window| window.outer_position().ok())
        else {
            return;
        };
        save_state(&Saved {
            x: position.x,
            y: position.y,
            greeting: self.persona.greeting_index(),
        });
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
// importan. El tipo de evento de usuario es `WatchEvent`.
impl ApplicationHandler<WatchEvent> for App {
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
        // ¿La recordamos de la última sesión? Si `state.json` tiene datos
        // legibles, ahí arranca (y con el saludo que toca); si no (primera
        // vez, fichero roto…), abajo a la derecha y saludo número uno.
        match load_state() {
            Some(saved) => {
                window.set_outer_position(PhysicalPosition::new(saved.x, saved.y));
                self.persona.seed_greeting(saved.greeting);
            }
            None => ui::place_bottom_right(&window, event_loop.primary_monitor().as_ref()),
        }

        let mut overlay = match Overlay::new(&window) {
            Ok(overlay) => overlay,
            Err(error) => {
                ui::fatal(&format!("no se pudo preparar el lienzo: {error}"));
                event_loop.exit();
                return;
            }
        };

        // El saludo de arranque va en la burbuja, así que se prepara ANTES del
        // primer fotograma: la primera imagen que ve el dueño ya tiene al
        // muñeco hablándole. `phrase` rota su banco: cada arranque saluda distinto.
        let now = Instant::now();
        self.bubble = Some(Bubble {
            text: self.persona.phrase(Moment::Greeting).to_string(),
            until: now + GREETING_MS,
        });
        let scene = Scene {
            cursor_on: true, // primer fotograma con cursor encendido (no se nota el parpadeo)
            pet: self.pet.visual(now),
            bubble: self.bubble.as_ref().map(|bubble| bubble.text.clone()),
        };

        // Primer fotograma con la ventana aún oculta: si la presentación en
        // capa no funciona, se avisa antes de enseñar nada en pantalla.
        // (`if let Err(e) = ...` = solo entra si hubo error; el Ok se ignora.)
        if let Err(error) = overlay.redraw(&window, &scene) {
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

        // Si se pasó --watch-root, se intenta observar esa carpeta; si no
        // es accesible, la frase de aviso va a la burbuja y la ventana
        // sigue abierta (§3.2).
        if let Some(root) = self.watch_root.take() {
            self.start_watcher(&root);
        }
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
            // Antes de morir, la posición queda anotada en `state.json`.
            WindowEvent::CloseRequested => {
                self.save_geometry();
                event_loop.exit();
            }
            // winit dice "ahora toca repintar" (lo pedimos nosotros o el SO).
            WindowEvent::RedrawRequested => self.redraw(),
            // Botón izquierdo PULSADO (`Pressed`): decidimos si arrastra
            // (barra) o solo despierta al muñeco, con la última posición
            // conocida del ratón (winit no la repite aquí; ver `self.cursor`).
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let (logical_x, logical_y) = self.cursor;
                // La × de la barra CIERRA la app (guardando antes la
                // geometría), como una ventana de verdad. Se comprueba
                // ANTES de la zona de arrastre: la × está dentro de la
                // barra y el clic más cercano al borde gana.
                if draw::is_close_zone(logical_x, logical_y, ui::WIDTH) {
                    self.save_geometry();
                    event_loop.exit();
                    return;
                }
                self.on_click(logical_x, logical_y);
            }
            // El ratón se mueve dentro de la ventana: se anota su posición
            // (en píxeles FÍSICOS; el clic la divide por la escala 1.5 al
            // 150 % para compararla con el diseño lógico de `draw.rs`).
            WindowEvent::CursorMoved { position, .. } => {
                let scale = self.window.as_ref().map_or(1.0, |w| w.scale_factor());
                self.cursor = (position.x / scale, position.y / scale);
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
            _ => {} // teclado, rueda del ratón…: M1 no hace nada con ello
        }
    }

    /// Evento enviado por el hilo del observador de ficheros: lo manda el
    /// proxy, así que llega al hilo de winit y se procesa aquí.
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: WatchEvent) {
        match event {
            WatchEvent::Changed { path, kind } => self.on_file_changed(&path, kind),
            // La pérdida de la raíz en ejecución aún no se detecta (tarea
            // siguiente); el aviso ya está contemplado.
            WatchEvent::RootLost => {
                let now = Instant::now();
                self.bubble = Some(Bubble {
                    text: ROOT_LOST_PHRASE.to_string(),
                    until: now + BUBBLE_MS,
                });
            }
        }
    }

    /// Se ejecuta tras procesar cada lote de eventos: aquí se decide cuándo
    /// despierta el bucle la próxima vez. Es el "latido" de la app.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Antes de crear la ventana no existe ningún plazo que programar.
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

// Persistencia mínima de posición y rotación en `%APPDATA%\Terminux\state.json`.
//
// El formato manual mantiene M1 pequeño; serde se reserva para la configuración
// completa de M5.

/// Carpeta de datos de la app en `%APPDATA%` (si la variable existe).
fn data_dir() -> Option<std::path::PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(std::path::PathBuf::from(appdata).join("Terminux"))
}

/// Ruta completa del `state.json` (si hay carpeta de datos).
fn state_path() -> Option<std::path::PathBuf> {
    Some(data_dir()?.join("state.json"))
}

/// Lo que `state.json` recuerda entre sesiones.
#[derive(Debug, PartialEq)]
struct Saved {
    /// Posición de la ventana en píxeles físicos del escritorio.
    x: i32,
    y: i32,
    /// Por dónde debe seguir la rotación de saludos (índice del PRÓXIMO).
    greeting: usize,
}

/// Escribe `{"x":…,"y":…,"g":…}` en `state.json`. Cualquier fallo se anota y
/// se sigue: la posición es un detalle, no un motivo para no poder cerrar.
fn save_state(saved: &Saved) {
    let Some(path) = state_path() else {
        return; // sin `%APPDATA%` no hay dónde recordar (entorno raro)
    };
    // `create_dir_all` crea la carpeta y las intermedias; si ya existe, no
    // pasa nada (el error se ignora y el `write` de abajo lo dirá si hay
    // un problema de verdad).
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let json = format!(
        "{{\"x\":{},\"y\":{},\"g\":{}}}",
        saved.x, saved.y, saved.greeting
    );
    if let Err(error) = std::fs::write(&path, json) {
        ui::log(&format!("no se pudo guardar la posición: {error}"));
    }
}

/// Lee lo guardado; `None` si no existe, no se puede leer o está roto (un
/// `state.json` corrupto NUNCA impide arrancar: se va a la esquina).
fn load_state() -> Option<Saved> {
    let text = std::fs::read_to_string(state_path()?).ok()?;
    parse_state(&text)
}

/// Extrae posición y saludo de un texto tipo `{"x":123,"y":456,"g":1}`.
///
/// Tolera espacios, orden cualquiera y **faltas** (`g` ausente = 0): un
/// `state.json` de antes de este campo se lee sin problema. Devuelve `None`
/// ante cualquier sorpresa grave (`?` sobre `Option`: cada paso fallido sale
/// con `None`).
fn parse_state(text: &str) -> Option<Saved> {
    let x = number_after(text, "\"x\"")?;
    let y = number_after(text, "\"y\"")?;
    // El saludo es opcional: sin él (fichero viejo o campo ausente) se
    // empieza por el primero. `.max(0)` por si un fichero tonto trae -1.
    let greeting = number_after(text, "\"g\"").unwrap_or(0).max(0) as usize;
    Some(Saved { x, y, greeting })
}

/// Busca `key` en el texto y devuelve el primer número entero que hay tras el
/// `:` siguiente. Los dígitos y el signo `-` se acumulan; cualquier otra
/// cosa cierra el número (`end`), y si no quedó ninguno, `parse` falla.
fn number_after(text: &str, key: &str) -> Option<i32> {
    let start = text.find(key)? + key.len();
    let rest = text
        .get(start..)?
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '-')?;
    rest[..end].parse().ok()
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
                "[m1] {:.1} fps de bucle ({} fotogramas presentados)",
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
                "[m1] {}",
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

    #[test]
    fn lee_el_state_json_escrito_a_mano() {
        // El formato exacto que escribe `save_state`, con un par de
        // variantes de espaciado que el parseo debe tolerar.
        let saved = parse_state(r#"{"x":2104,"y":1119,"g":2}"#).expect("debería leerse");
        assert_eq!((saved.x, saved.y, saved.greeting), (2104, 1119, 2));
        let spaced = parse_state(r#"{ "x" : -5 , "y" : 0 }"#).expect("debería leerse");
        assert_eq!((spaced.x, spaced.y, spaced.greeting), (-5, 0, 0));
        // Sin `g` (fichero de antes de este campo) se usa el saludo 0.
        let old = parse_state(r#"{"x":10,"y":20}"#).expect("debería leerse");
        assert_eq!(old.greeting, 0);
    }

    #[test]
    fn un_json_corrompido_devuelve_none() {
        // Un fichero roto NUNCA debe poder romper el arranque: `None` manda
        // a la esquina por defecto.
        assert_eq!(parse_state(""), None);
        assert_eq!(parse_state("basura sin números"), None);
        assert_eq!(parse_state(r#"{"x":"arriba","y":"abajo"}"#), None);
        assert_eq!(parse_state(r#"{"x":12}"#), None); // sin y
    }
}
