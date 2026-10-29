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

use winit::event_loop::EventLoop;

/// Punto de arranque. Devuelve `Result` para que cualquier fallo de sistema
/// (sin entorno gráfico, etc.) salga como error en vez de petar sin más.
/// `Box<dyn Error>` es «un error de cualquier tipo», la forma genérica de
/// decirlo en Rust.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `?` = si `new` falla, salgo de `main` con ese error (no hace `match`).
    let event_loop = EventLoop::new()?;
    let mut app = app::App::new();
    // `run_app` entrega el control al bucle de eventos: DESPIERTA con cada
    // ratonazo, resize o temporizador y llama a `App` (ApplicationHandler).
    // Esta línea NO vuelve hasta que `event_loop.exit()` se pida dentro de
    // App: todo el programa vive ahí dentro.
    event_loop.run_app(&mut app)?;
    Ok(())
}
