//! Filtro de privacidad de la observación de ficheros (M2).
//!
//! Decide si una ruta que `notify` menciona puede llegar a la interfaz.
//! Es lógica pura: no abre ni lee ficheros, solo mira nombres.

#![allow(dead_code)] // lo llamará el adaptador de `notify` (Paso 3)

use notify::Watcher;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use winit::event_loop::EventLoopProxy;

/// Extensiones de código y texto que el búho puede comentar (§5.3).
///
/// Quedan fuera los formatos que pueden guardar datos del usuario (`csv`,
/// `log`, `db`, `ipynb`) y `properties`, que suele guardar contraseñas.
/// En minúsculas: la comparación normaliza antes.
const ALLOWED_EXTENSIONS: &[&str] = &[
    "md", "txt", "rst", "adoc", "toml", "json", "yml", "yaml", "xml", "ini", "cfg", "gradle",
    "proto", "rs", "c", "h", "cc", "cpp", "cxx", "hh", "hpp", "hxx", "m", "mm", "asm", "s", "java",
    "kt", "kts", "scala", "groovy", "cs", "fs", "vb", "swift", "dart", "go", "py", "pyi", "rb",
    "php", "pl", "pm", "lua", "r", "jl", "ex", "exs", "erl", "hrl", "sh", "bash", "zsh", "fish",
    "ps1", "psm1", "bat", "cmd", "js", "mjs", "cjs", "jsx", "ts", "tsx", "html", "htm", "css",
    "scss", "sass", "less", "vue", "svelte", "hs", "clj", "cljs", "elm", "ml", "mli", "nim", "zig",
    "v", "sql", "graphql", "gql", "tf", "tfvars",
];

/// Carpetas que nunca se observan (dependencias, compilados, control de versiones).
/// Se comparan nombre completo a nombre completo, nunca por subcadena.
const EXCLUDED_FOLDERS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    ".venv",
    "__pycache__",
    "coverage",
];

/// Extensiones de claves y almacenes de credenciales (§5.4).
const SENSITIVE_EXTENSIONS: &[&str] = &["pem", "key", "pfx", "p12", "kdbx"];

/// Prefijos de nombre que delatan un secreto (§5.4).
const SENSITIVE_NAME_PREFIXES: &[&str] = &[".env", "id_"];

/// Fragmentos de nombre que delatan un secreto (§5.4).
/// Son amplios a propósito: `tokenizer.rs` se descarta como falso positivo aceptado.
const SENSITIVE_NAME_FRAGMENTS: &[&str] = &["secret", "token", "credentials", "password"];

/// Decide si `path` puede llegar a la interfaz, estando dentro de `root`.
///
/// Ante cualquier duda devuelve `false`: §5.1 exige descartar lo que no se
/// puede demostrar que está dentro de la raíz autorizada.
/// `is_symlink` lo aporta el adaptador a partir de los metadatos. Un enlace
/// puede apuntar fuera de la raíz, así que no se sigue.
pub fn is_path_allowed(root: &Path, path: &Path, is_symlink: bool) -> bool {
    if is_symlink {
        return false;
    }
    let Some(names_below_root) = components_below_root(root, path) else {
        return false;
    };
    // Nunca vacío: `components_below_root` ya descarta la propia raíz.
    let Some((file_name, folder_names)) = names_below_root.split_last() else {
        return false;
    };
    let all_folders_allowed = folder_names
        .iter()
        .all(|folder| !EXCLUDED_FOLDERS.contains(&folder.as_str()) && !looks_sensitive(folder));
    all_folders_allowed && is_allowed_file_name(file_name)
}

/// Nombres de la ruta por debajo de `root`, en minúsculas.
///
/// Devuelve `None` si la ruta no está dentro de la raíz, si es la propia raíz,
/// o si contiene `..` o `.`. Comparamos componente a componente: así
/// `proyecto-viejo` no cuenta como «dentro» de `proyecto`.
fn components_below_root(root: &Path, path: &Path) -> Option<Vec<String>> {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return None;
    }
    let root_names: Vec<String> = root.components().map(lowercase_component).collect();
    let path_names: Vec<String> = path.components().map(lowercase_component).collect();
    let is_strictly_inside =
        path_names.len() > root_names.len() && path_names[..root_names.len()] == root_names[..];
    if !is_strictly_inside {
        return None;
    }
    Some(path_names[root_names.len()..].to_vec())
}

/// Un componente de ruta en minúsculas. Windows no distingue mayúsculas en
/// nombres de fichero, así que `Proyecto` y `proyecto` son la misma carpeta.
fn lowercase_component(component: Component) -> String {
    component.as_os_str().to_string_lossy().to_lowercase()
}

/// ¿Parece un secreto por su nombre? Recibe el nombre ya en minúsculas.
fn looks_sensitive(lowercase_name: &str) -> bool {
    SENSITIVE_NAME_PREFIXES
        .iter()
        .any(|prefix| lowercase_name.starts_with(prefix))
        || SENSITIVE_NAME_FRAGMENTS
            .iter()
            .any(|fragment| lowercase_name.contains(fragment))
}

/// ¿Es un nombre de fichero que el búho puede comentar? Mira nombre y extensión,
/// nunca el contenido. Recibe el nombre ya en minúsculas.
fn is_allowed_file_name(lowercase_name: &str) -> bool {
    if looks_sensitive(lowercase_name) {
        return false;
    }
    let extension = Path::new(lowercase_name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    ALLOWED_EXTENSIONS.contains(&extension) && !SENSITIVE_EXTENSIONS.contains(&extension)
}

/// Tipo de cambio que la interfaz distingue (§6.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChangeKind {
    Created,
    Modified,
    Removed,
}

/// Cambio ya consolidado, listo para comunicarse a la interfaz.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    pub path: PathBuf,
    pub kind: ChangeKind,
}

/// Silencio que debe pasar tras el último evento de una ruta antes de emitir (§6.2).
const QUIET_PERIOD: Duration = Duration::from_millis(300);

/// Tope de una ráfaga continua: se emite aunque el fichero siga cambiando (§12.1).
const MAX_BURST: Duration = Duration::from_secs(2);

/// Ráfaga en curso de una ruta.
struct Burst {
    kind: ChangeKind,
    first_seen: Instant,
    last_seen: Instant,
}

/// Agrupa los eventos de cada ruta en una sola emisión.
///
/// El instante llega como parámetro (`now`) para que los tests no duerman y
/// el reloj real quede en quien llama.
#[derive(Default)]
pub struct Debouncer {
    bursts: HashMap<PathBuf, Burst>,
}

impl Debouncer {
    /// Anota un evento de `path` ocurrido en `now`.
    pub fn record(&mut self, path: PathBuf, kind: ChangeKind, now: Instant) {
        match self.bursts.entry(path) {
            Entry::Occupied(mut occupied) => {
                // Crear y borrar dentro de la misma ráfaga no deja rastro:
                // el fichero nunca llegó a persistir, así que no se notifica.
                if occupied.get().kind == ChangeKind::Created && kind == ChangeKind::Removed {
                    occupied.remove();
                    return;
                }
                let burst = occupied.get_mut();
                // Un fichero creado en esta ráfaga sigue siendo «nuevo» aunque se
                // guarde después: la interfaz debe decir «ha aparecido», no «ha cambiado».
                let keeps_creation =
                    burst.kind == ChangeKind::Created && kind == ChangeKind::Modified;
                if !keeps_creation {
                    burst.kind = kind;
                }
                burst.last_seen = now;
            }
            Entry::Vacant(vacant) => {
                vacant.insert(Burst {
                    kind,
                    first_seen: now,
                    last_seen: now,
                });
            }
        }
    }

    /// Devuelve y olvida las ráfagas que ya pueden emitirse en `now`.
    pub fn take_ready(&mut self, now: Instant) -> Vec<Change> {
        let mut ready = Vec::new();
        self.bursts.retain(|path, burst| {
            let is_quiet = now.duration_since(burst.last_seen) >= QUIET_PERIOD;
            let is_too_long = now.duration_since(burst.first_seen) >= MAX_BURST;
            if is_quiet || is_too_long {
                ready.push(Change {
                    path: path.clone(),
                    kind: burst.kind,
                });
            }
            // Si la ráfaga sigue activa, se conserva; si se emite por tope,
            // la siguiente empieza desde cero en el próximo `record`.
            !(is_quiet || is_too_long)
        });
        ready
    }
}

/// Traduce un evento de `notify` al tipo que entiende el `Debouncer`.
///
/// Devuelve `None` para los eventos que no cambian la existencia ni el
/// contenido de un fichero (lecturas, otros), para que nunca lleguen a la
/// interfaz.
///
/// Un renombrado llega como dos eventos, uno por ruta: el origen ya no
/// existe (`Removed`) y el destino aparece (`Created`).
pub fn change_kind_of(event_kind: &notify::EventKind) -> Option<ChangeKind> {
    use notify::EventKind;
    use notify::event::{ModifyKind, RenameMode};

    match event_kind {
        EventKind::Create(_) => Some(ChangeKind::Created),
        EventKind::Remove(_) => Some(ChangeKind::Removed),
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => Some(ChangeKind::Removed),
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => Some(ChangeKind::Created),
        EventKind::Modify(_) => Some(ChangeKind::Modified),
        EventKind::Access(_) | EventKind::Any | EventKind::Other => None,
    }
}

/// Evento que el observador envía al hilo principal de winit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WatchEvent {
    /// Un fichero admitido cambió dentro de la raíz observada.
    Changed { path: PathBuf, kind: ChangeKind },
    /// La raíz observada dejó de existir o dejó de ser accesible.
    RootLost,
}

/// Valida que `path` exista y sea una carpeta.
pub fn check_root(path: &Path) -> Result<PathBuf, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("no se puede acceder a la ruta: {error}"))?;
    if !metadata.is_dir() {
        return Err(format!("la ruta no es una carpeta: {}", path.display()));
    }
    Ok(path.to_path_buf())
}

/// Anota un evento de `notify` en el `Debouncer` si pasa el filtro de privacidad.
///
/// Solo se graban cambios de ficheros (no de carpetas) y nunca enlaces simbólicos.
fn record_event(root: &Path, debouncer: &mut Debouncer, event: notify::Event, now: Instant) {
    if let Some(kind) = change_kind_of(&event.kind) {
        for path in event.paths {
            let is_symlink = std::fs::symlink_metadata(&path)
                .map(|metadata| metadata.file_type().is_symlink())
                .unwrap_or(false);
            if is_path_allowed(root, &path, is_symlink) {
                debouncer.record(path, kind, now);
            }
        }
    }
}

/// Inicia el observador de `root` en un hilo propio.
///
/// Los cambios que pasan el filtro de privacidad se envían al hilo principal
/// de winit a través de `proxy`, como `WatchEvent`. El hilo termina cuando
/// el canal de eventos se cierra (app finalizada).
pub fn start(root: PathBuf, proxy: EventLoopProxy<WatchEvent>) -> Result<(), String> {
    let (event_tx, event_rx) = mpsc::channel();

    thread::spawn(move || -> Result<(), String> {
        let mut watcher = notify::RecommendedWatcher::new(
            move |result| {
                if let Ok(event) = result {
                    let _ = event_tx.send(event);
                }
            },
            notify::Config::default(),
        )
        .map_err(|error| format!("no se pudo crear el observador de ficheros: {error}"))?;

        watcher
            .watch(&root, notify::RecursiveMode::Recursive)
            .map_err(|error| format!("no se pudo vigilar la carpeta: {error}"))?;

        let mut debouncer = Debouncer::default();

        loop {
            let now = Instant::now();
            let mut got_event = false;

            // Drena los eventos ya recibidos sin bloquear.
            while let Ok(event) = event_rx.try_recv() {
                got_event = true;
                record_event(&root, &mut debouncer, event, now);
            }

            // Si no hubo nada, espera con tiempo de espera para hacer el
            // "tick" periódico del debouncer (emitir tras el silencio).
            if !got_event {
                match event_rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(event) => record_event(&root, &mut debouncer, event, Instant::now()),
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }

            // Emite los cambios que ya pueden comunicarse.
            let now = Instant::now();
            for change in debouncer.take_ready(now) {
                let _ = proxy.send_event(WatchEvent::Changed {
                    path: change.path,
                    kind: change.kind,
                });
            }
        }

        Ok(())
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::EventKind;
    use notify::event::{AccessKind, CreateKind, ModifyKind, RemoveKind, RenameMode};

    const ROOT: &str = r"C:\proyecto";

    #[test]
    fn traduce_creacion_modificacion_y_borrado() {
        assert_eq!(
            change_kind_of(&EventKind::Create(CreateKind::File)),
            Some(ChangeKind::Created)
        );
        assert_eq!(
            change_kind_of(&EventKind::Modify(ModifyKind::Any)),
            Some(ChangeKind::Modified)
        );
        assert_eq!(
            change_kind_of(&EventKind::Remove(RemoveKind::File)),
            Some(ChangeKind::Removed)
        );
    }

    #[test]
    fn renombrado_se_separa_en_borrado_del_origen_y_creacion_del_destino() {
        assert_eq!(
            change_kind_of(&EventKind::Modify(ModifyKind::Name(RenameMode::From))),
            Some(ChangeKind::Removed)
        );
        assert_eq!(
            change_kind_of(&EventKind::Modify(ModifyKind::Name(RenameMode::To))),
            Some(ChangeKind::Created)
        );
    }

    #[test]
    fn lecturas_y_eventos_desconocidos_no_producen_cambio() {
        assert_eq!(change_kind_of(&EventKind::Access(AccessKind::Any)), None);
        assert_eq!(change_kind_of(&EventKind::Any), None);
    }

    /// Comprueba una ruta dentro de `ROOT` que no es un enlace.
    fn is_allowed_in_root(path: &str) -> bool {
        is_path_allowed(Path::new(ROOT), Path::new(path), false)
    }

    #[test]
    fn acepta_fichero_admitido_dentro_de_la_raiz() {
        assert!(is_allowed_in_root(r"C:\proyecto\src\main.rs"));
    }

    #[test]
    fn rechaza_rutas_fuera_de_la_raiz() {
        assert!(!is_allowed_in_root(r"C:\otro\main.rs"));
    }

    #[test]
    fn rechaza_carpeta_hermana_que_empieza_igual_que_la_raiz() {
        assert!(!is_allowed_in_root(r"C:\proyecto-viejo\main.rs"));
    }

    #[test]
    fn rechaza_salir_de_la_raiz_con_componentes_parent() {
        assert!(!is_allowed_in_root(r"C:\proyecto\..\secreto\main.rs"));
    }

    #[test]
    fn rechaza_la_propia_raiz() {
        assert!(!is_allowed_in_root(ROOT));
    }

    #[test]
    fn acepta_raiz_escrita_con_otras_mayusculas() {
        let root = Path::new(r"C:\Proyecto");
        assert!(is_path_allowed(root, Path::new(r"c:\proyecto\a.rs"), false));
    }

    #[test]
    fn acepta_extension_en_mayusculas() {
        assert!(is_allowed_in_root(r"C:\proyecto\LEEME.MD"));
    }

    #[test]
    fn acepta_extensiones_de_lenguajes_habituales() {
        // Una muestra de cada familia: sistemas, scripting, web, funcional, marcado.
        let names = [
            "main.c",
            "util.cpp",
            "api.h",
            "App.java",
            "Program.cs",
            "main.go",
            "lib.rb",
            "index.php",
            "tool.py",
            "run.sh",
            "setup.ps1",
            "build.bat",
            "app.jsx",
            "view.tsx",
            "page.html",
            "style.scss",
            "Main.hs",
            "core.clj",
            "app.ex",
            "Model.kt",
            "Lib.scala",
            "page.vue",
            "schema.sql",
            "api.proto",
        ];
        for name in names {
            let path = format!(r"C:\proyecto\{name}");
            assert!(is_allowed_in_root(&path), "debería admitirse {name}");
        }
    }

    #[test]
    fn rechaza_datos_que_pueden_contener_informacion_del_usuario() {
        for name in ["datos.csv", "app.log", "copia.db", "notebook.ipynb"] {
            let path = format!(r"C:\proyecto\{name}");
            assert!(!is_allowed_in_root(&path), "debería rechazarse {name}");
        }
    }

    #[test]
    fn rechaza_extension_que_no_esta_en_la_lista() {
        assert!(!is_allowed_in_root(r"C:\proyecto\foto.png"));
    }

    #[test]
    fn rechaza_fichero_sin_extension() {
        assert!(!is_allowed_in_root(r"C:\proyecto\Makefile"));
    }

    #[test]
    fn rechaza_contenido_de_carpetas_excluidas() {
        for folder in EXCLUDED_FOLDERS {
            let path = format!(r"C:\proyecto\{folder}\x.rs");
            assert!(!is_allowed_in_root(&path), "debería excluirse {folder}");
        }
    }

    #[test]
    fn no_excluye_carpetas_que_solo_contienen_el_nombre_excluido() {
        assert!(is_allowed_in_root(r"C:\proyecto\mis_targets\a.rs"));
        assert!(is_allowed_in_root(r"C:\proyecto\builder\a.rs"));
    }

    #[test]
    fn rechaza_variantes_de_env() {
        for name in [".env", ".env.local", ".ENV.production"] {
            let path = format!(r"C:\proyecto\{name}");
            assert!(!is_allowed_in_root(&path), "debería rechazarse {name}");
        }
    }

    #[test]
    fn rechaza_claves_y_credenciales_por_nombre_o_extension() {
        let names = [
            "id_rsa.rs",
            "clave.pem",
            "server.KEY",
            "cert.pfx",
            "backup.p12",
            "vault.kdbx",
            "my_secret_notes.txt",
            "api_token.json",
            "credentials.json",
            "password_list.txt",
        ];
        for name in names {
            let path = format!(r"C:\proyecto\{name}");
            assert!(!is_allowed_in_root(&path), "debería rechazarse {name}");
        }
    }

    #[test]
    fn rechaza_tokenizer_como_falso_positivo_aceptado() {
        // Consecuencia conocida de la regla del fragmento `token` (§5.4).
        assert!(!is_allowed_in_root(r"C:\proyecto\tokenizer.rs"));
    }

    #[test]
    fn rafaga_de_cinco_eventos_produce_una_sola_emision_tras_el_silencio() {
        let start = Instant::now();
        let mut debouncer = Debouncer::default();
        let file = PathBuf::from(r"C:\proyecto\a.rs");
        for ms in [0, 40, 80, 120, 200] {
            debouncer.record(
                file.clone(),
                ChangeKind::Modified,
                start + Duration::from_millis(ms),
            );
        }
        // 200 ms después del último evento aún no hay 300 ms de silencio.
        assert!(
            debouncer
                .take_ready(start + Duration::from_millis(400))
                .is_empty()
        );
        // 300 ms después del último evento: una única emisión.
        let ready = debouncer.take_ready(start + Duration::from_millis(500));
        assert_eq!(
            ready,
            vec![Change {
                path: file,
                kind: ChangeKind::Modified
            }]
        );
        // Ya emitida, no vuelve a salir.
        assert!(
            debouncer
                .take_ready(start + Duration::from_millis(900))
                .is_empty()
        );
    }

    #[test]
    fn rafaga_continua_emite_como_maximo_cada_dos_segundos() {
        let start = Instant::now();
        let mut debouncer = Debouncer::default();
        let file = PathBuf::from(r"C:\proyecto\a.rs");
        // Un evento cada 100 ms durante 2 s: nunca hay silencio, así que el tope manda.
        for ms in (0..=2_000).step_by(100) {
            debouncer.record(
                file.clone(),
                ChangeKind::Modified,
                start + Duration::from_millis(ms),
            );
        }
        let first = debouncer.take_ready(start + Duration::from_millis(2_000));
        assert_eq!(first.len(), 1, "a los 2 s debe salir una notificación");
        // Justo después, aunque siga cambiando, no hay otra antes de 2 s más.
        for ms in (2_100..=2_900).step_by(100) {
            debouncer.record(
                file.clone(),
                ChangeKind::Modified,
                start + Duration::from_millis(ms),
            );
        }
        assert!(
            debouncer
                .take_ready(start + Duration::from_millis(2_900))
                .is_empty()
        );
        // La ráfaga nueva empezó en 2.100 ms, así que su tope vence a los 4.100 ms.
        let second = debouncer.take_ready(start + Duration::from_millis(4_100));
        assert_eq!(second.len(), 1, "2 s después del inicio de la nueva ráfaga");
    }

    #[test]
    fn creado_y_borrado_dentro_de_la_rafaga_no_notifica_nada() {
        let start = Instant::now();
        let mut debouncer = Debouncer::default();
        let file = PathBuf::from(r"C:\proyecto\temp.rs");
        debouncer.record(file.clone(), ChangeKind::Created, start);
        debouncer.record(file, ChangeKind::Removed, start + Duration::from_millis(50));
        assert!(
            debouncer
                .take_ready(start + Duration::from_millis(500))
                .is_empty()
        );
    }

    #[test]
    fn creado_seguido_de_modificado_sigue_siendo_creado() {
        let start = Instant::now();
        let mut debouncer = Debouncer::default();
        let file = PathBuf::from(r"C:\proyecto\nuevo.rs");
        debouncer.record(file.clone(), ChangeKind::Created, start);
        debouncer.record(
            file.clone(),
            ChangeKind::Modified,
            start + Duration::from_millis(100),
        );
        let ready = debouncer.take_ready(start + Duration::from_millis(400));
        assert_eq!(
            ready,
            vec![Change {
                path: file,
                kind: ChangeKind::Created
            }]
        );
    }

    #[test]
    fn modificado_seguido_de_borrado_queda_como_borrado() {
        let start = Instant::now();
        let mut debouncer = Debouncer::default();
        let file = PathBuf::from(r"C:\proyecto\viejo.rs");
        debouncer.record(file.clone(), ChangeKind::Modified, start);
        debouncer.record(
            file.clone(),
            ChangeKind::Removed,
            start + Duration::from_millis(100),
        );
        let ready = debouncer.take_ready(start + Duration::from_millis(400));
        assert_eq!(
            ready,
            vec![Change {
                path: file,
                kind: ChangeKind::Removed
            }]
        );
    }

    #[test]
    fn borrado_seguido_de_creado_queda_como_creado() {
        let start = Instant::now();
        let mut debouncer = Debouncer::default();
        let file = PathBuf::from(r"C:\proyecto\reemplazo.rs");
        debouncer.record(file.clone(), ChangeKind::Removed, start);
        debouncer.record(
            file.clone(),
            ChangeKind::Created,
            start + Duration::from_millis(50),
        );
        let ready = debouncer.take_ready(start + Duration::from_millis(400));
        // Aquí solo se gana el último tipo. Comprobar si el fichero existe de verdad
        // (y, si no, convertirlo en `Removed`) lo hace el adaptador de `notify`, en el Paso 3.
        assert_eq!(
            ready,
            vec![Change {
                path: file,
                kind: ChangeKind::Created
            }]
        );
    }

    #[test]
    fn rechaza_enlaces_simbolicos_aunque_su_nombre_sea_valido() {
        let root = Path::new(ROOT);
        assert!(!is_path_allowed(
            root,
            Path::new(r"C:\proyecto\enlace.rs"),
            true
        ));
    }

    /// Pruebas de integración con directorios temporales reales.
    mod integration {
        use super::*;

        /// Crea un directorio temporal único y devuelve su ruta.
        fn temp_dir() -> PathBuf {
            let mut dir = std::env::temp_dir();
            dir.push(format!(
                "terminux-watch-test-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).expect("debería crear el directorio temporal");
            dir
        }

        #[test]
        fn check_root_acepta_directorio_temporal_valido() {
            let dir = temp_dir();
            let result = check_root(&dir);
            assert!(result.is_ok(), "debería aceptar un directorio existente");
            assert_eq!(result.unwrap(), dir);
            let _ = std::fs::remove_dir(&dir);
        }

        #[test]
        fn check_root_rechaza_ruta_inexistente() {
            let dir = temp_dir();
            let _ = std::fs::remove_dir(&dir); // borrar para que no exista
            let result = check_root(&dir);
            assert!(result.is_err(), "debería rechazar una ruta inexistente");
        }

        #[test]
        fn check_root_rechaza_fichero_en_lugar_de_directorio() {
            let dir = temp_dir();
            let file = dir.join("un_fichero.txt");
            std::fs::write(&file, "hola").expect("debería escribir el fichero");
            let result = check_root(&file);
            assert!(result.is_err(), "debería rechazar un fichero como raíz");
            let _ = std::fs::remove_file(&file);
            let _ = std::fs::remove_dir(&dir);
        }
    }
}
