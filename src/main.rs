//! `terminux` — Terminux, The Intelligent Assistant Pet.
//!
//! Reescritura en Rust de `amiguito.py` (el nombre anterior del proyecto).
//! M0 aporta la ventana overlay; M1 añade el búho ASCII, la personalidad y su estado.

// En release no se abre consola: es una mascota, no una herramienta de terminal.
// Los mensajes de depuración solo existen en builds de debug (sin windows_subsystem).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod draw;
mod persona;
mod pet;
mod ui;
mod watch;

use std::path::PathBuf;

use winit::event_loop::EventLoop;

use crate::watch::WatchEvent;

/// Punto de arranque. Devuelve `Result` para que cualquier fallo de sistema
/// (sin entorno gráfico, etc.) salga como error en vez de petar sin más.
/// `Box<dyn Error>` es «un error de cualquier tipo», la forma genérica de
/// decirlo en Rust.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Lee `--watch-root <ruta>` si se pasó; sin él, la app no observa nada.
    let mut args = std::env::args().skip(1);
    let mut watch_root: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        if arg == "--watch-root" {
            watch_root = Some(PathBuf::from(
                args.next().ok_or("--watch-root requiere una ruta")?,
            ));
        }
    }

    // `with_user_event` habilita `EventLoopProxy` y `user_event` para que el
    // hilo del observador pueda enviar cambios al hilo principal de winit.
    let event_loop = EventLoop::<WatchEvent>::with_user_event().build()?;
    let proxy = event_loop.create_proxy();
    let mut app = app::App::new();
    app.set_watch_root(watch_root);
    app.set_watch_proxy(proxy);
    // `run_app` entrega el control al bucle de eventos: DESPIERTA con cada
    // ratonazo, resize o temporizador y llama a `App` (ApplicationHandler).
    // Esta línea NO vuelve hasta que `event_loop.exit()` se pida dentro de
    // App: todo el programa vive ahí dentro.
    event_loop.run_app(&mut app)?;
    Ok(())
}
