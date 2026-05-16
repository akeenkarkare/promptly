//! Notes Tauri commands. Folder picking happens in the renderer via
//! `tauri-plugin-dialog`; this module just stores the result and exposes
//! the current session file path.

use serde::Serialize;
use std::path::PathBuf;

use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct NotesStatus {
    pub folder: Option<PathBuf>,
    pub current_session: Option<PathBuf>,
}

#[tauri::command]
pub fn get_notes_status(state: tauri::State<'_, AppState>) -> NotesStatus {
    let folder = state.notes_folder.lock().clone();
    let current_session = state.session.lock().as_ref().map(|w| w.path().to_path_buf());
    NotesStatus {
        folder,
        current_session,
    }
}

#[tauri::command]
pub fn set_notes_folder(
    state: tauri::State<'_, AppState>,
    folder: PathBuf,
) -> Result<(), String> {
    if !folder.is_dir() {
        return Err(format!("not a directory: {}", folder.display()));
    }
    *state.notes_folder.lock() = Some(folder);
    Ok(())
}
