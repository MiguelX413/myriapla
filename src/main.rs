//! The desktop program.

// Without this, Windows opens a console beside the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fetch;
mod window;

fn main() -> Result<(), slint::PlatformError> {
    use slint::ComponentHandle;

    let (editions, versifications) = myriapla::files::load(&myriapla::files::data_folders());
    window::open(editions, versifications)?.run()
}
