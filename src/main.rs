//! The desktop program.

// Without this, Windows opens a console beside the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fetch;
mod view;
mod window;

fn main() -> tauri::Result<()> {
    window::run()
}
