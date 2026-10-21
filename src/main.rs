//! `amiguito` — mascota de escritorio con overlay de terminal.
//!
//! Reescritura en Rust de `amiguito.py`. M0: ventana overlay viva
//! (sin bordes, siempre encima, translúcida, arrastrable).

// En release no se abre consola: es una mascota, no una herramienta de terminal.
// Los mensajes de depuración solo existen en builds de debug (sin windows_subsystem).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod ui;

use winit::event_loop::EventLoop;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    let mut app = app::App::new();
    event_loop.run_app(&mut app)?;
    Ok(())
}
