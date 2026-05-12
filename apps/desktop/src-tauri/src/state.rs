//! Shared app state held in Tauri's manager.

use parking_lot::Mutex;
use promptly_core::pipeline::Pipeline;
use std::sync::Arc;

#[derive(Default)]
pub struct AppState {
    pub pipeline: Mutex<Option<Arc<Pipeline>>>,
}
