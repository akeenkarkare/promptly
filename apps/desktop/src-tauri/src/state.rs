//! Shared app state held in Tauri's manager.

use parking_lot::Mutex;
use promptly_core::llm::{OllamaProvider, Persona};
use promptly_core::pipeline::Pipeline;
use promptly_core::transcript::TranscriptStore;
use promptly_store::notes::SessionWriter;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::async_runtime::JoinHandle;

pub struct AppState {
    pub pipeline: Mutex<Option<Arc<Pipeline>>>,
    pub transcript: Arc<TranscriptStore>,
    pub llm: Arc<OllamaProvider>,
    /// Aborts the currently-streaming LLM response if any. New requests
    /// cancel the previous one — only one answer in flight at a time.
    pub llm_inflight: Mutex<Option<JoinHandle<()>>>,
    /// Active persona; flipped from the renderer.
    pub persona: Mutex<Persona>,
    /// Currently selected Ollama model name. Empty string means "use the
    /// first list_local_models entry" lazily on first ask.
    pub model: Mutex<String>,
    /// User's notes folder. None = no notes file written this session
    /// (user hasn't picked a folder yet).
    pub notes_folder: Mutex<Option<PathBuf>>,
    /// Active session writer, created on capture start. Dropped on stop.
    pub session: Mutex<Option<Arc<SessionWriter>>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            pipeline: Mutex::new(None),
            transcript: TranscriptStore::new(),
            llm: Arc::new(OllamaProvider::default()),
            llm_inflight: Mutex::new(None),
            persona: Mutex::new(Persona::default()),
            model: Mutex::new(String::new()),
            notes_folder: Mutex::new(None),
            session: Mutex::new(None),
        }
    }
}
