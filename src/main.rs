//! The desktop program.

// Without this, Windows opens a console beside the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fetch;
mod window;

fn main() -> Result<(), slint::PlatformError> {
    use slint::ComponentHandle;

    let folders: Vec<_> = myriapla::files::data_folders()
        .iter()
        .map(|folder| folder.join("editions"))
        .collect();
    let editions = myriapla::files::Editions::load(&folders);
    window::open(editions)?.run()
}
