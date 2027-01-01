//! Opens the window and connects its page, in `ui`, to the [session](Session).

use crate::view::{Action, Session, View};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![act])
        .setup(|app| {
            let (editions, versifications) =
                myriapla::files::load(&myriapla::files::data_folders());
            let handle = app.handle().clone();
            let session = Session::new(editions, versifications, move || fetched(&handle));
            app.manage(Mutex::new(session));
            // Only now, because the page asks for the session as soon as it loads.
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Myriapla")
                .inner_size(1200.0, 800.0)
                .min_inner_size(640.0, 400.0)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
}

/// Does what the reader asked for and returns what to show.
#[tauri::command]
// Tauri passes the state by value.
#[allow(clippy::needless_pass_by_value)]
fn act(session: State<'_, Mutex<Session>>, action: Action) -> View {
    let mut session = lock(&session);
    session.act(&action);
    session.view()
}

/// Shows what has been fetched.
fn fetched(app: &AppHandle) {
    // There is no session yet, or no longer, while the program opens or closes.
    let Some(session) = app.try_state::<Mutex<Session>>() else {
        return;
    };
    let mut session = lock(&session);
    if session.receive() {
        // Fails only when the program is closing.
        let _ = app.emit("view", session.view());
    }
}

fn lock(session: &Mutex<Session>) -> MutexGuard<'_, Session> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}
