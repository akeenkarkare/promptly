//! Audio + STT Tauri commands.
//!
//! Emits two app events to the renderer:
//!   - `transcript:append` — one finalized utterance (TranscriptDelta).
//!   - `model:download`    — { done, total } during whisper model fetch.

use cpal::traits::{DeviceTrait, HostTrait};
use promptly_core::pipeline::{Pipeline, PipelineConfig};
use promptly_core::stt::{ModelSize, ModelStore};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct InputDevice {
    pub name: String,
    pub default: bool,
}

#[derive(Debug, Serialize)]
pub struct ModelStatus {
    pub size: ModelSize,
    pub present: bool,
    pub path: PathBuf,
    pub approx_bytes: u64,
}

#[derive(Debug, Serialize, Clone)]
pub struct DownloadProgress {
    pub done: u64,
    pub total: u64,
}

#[tauri::command]
pub fn list_input_devices() -> Result<Vec<InputDevice>, String> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();
    let devices = host
        .input_devices()
        .map_err(|e| format!("input_devices: {e}"))?;
    let mut out = Vec::new();
    for d in devices {
        if let Ok(name) = d.name() {
            let is_default = name == default_name;
            out.push(InputDevice {
                name,
                default: is_default,
            });
        }
    }
    Ok(out)
}

#[tauri::command]
pub fn get_model_status(size: Option<ModelSize>) -> Result<ModelStatus, String> {
    let size = size.unwrap_or_default();
    let store = ModelStore::open_default().map_err(|e| e.to_string())?;
    Ok(ModelStatus {
        size,
        present: store.is_present(size),
        path: store.path_for(size),
        approx_bytes: size.approx_bytes(),
    })
}

#[tauri::command]
pub async fn ensure_model(
    app: AppHandle,
    size: Option<ModelSize>,
) -> Result<PathBuf, String> {
    let size = size.unwrap_or_default();
    let store = ModelStore::open_default().map_err(|e| e.to_string())?;
    let app_for_progress = app.clone();
    let path = store
        .ensure(size, move |done, total| {
            let _ = app_for_progress.emit("model:download", DownloadProgress { done, total });
        })
        .await
        .map_err(|e| e.to_string())?;
    Ok(path)
}

#[tauri::command]
pub async fn start_capture(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    size: Option<ModelSize>,
) -> Result<(), String> {
    if state.pipeline.lock().is_some() {
        return Err("capture already running".into());
    }
    let size = size.unwrap_or_default();

    // 1) Ensure the Whisper model is on disk (download if missing).
    let store = ModelStore::open_default().map_err(|e| e.to_string())?;
    let app_for_progress = app.clone();
    let whisper_path = store
        .ensure(size, move |done, total| {
            let _ = app_for_progress.emit("model:download", DownloadProgress { done, total });
        })
        .await
        .map_err(|e| e.to_string())?;

    // 2) Resolve bundled Silero VAD model — packed via Tauri's resource_dir.
    let vad_path = app
        .path()
        .resolve("resources/silero_vad.onnx", tauri::path::BaseDirectory::Resource)
        .map_err(|e| format!("vad model path: {e}"))?;

    // 3) Boot the pipeline.
    let pipeline = Pipeline::start(PipelineConfig {
        vad_model_path: vad_path,
        whisper_model_path: whisper_path,
        capture_system_audio: true,
    })
    .map_err(|e| e.to_string())?;

    // 4) Spawn a task that forwards transcript events to the renderer.
    let transcripts = pipeline.transcripts.clone();
    let app_for_events = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut rx = transcripts.lock().await;
        while let Some(delta) = rx.recv().await {
            tracing::info!(text = %delta.text, "transcript");
            let _ = app_for_events.emit("transcript:append", delta);
        }
    });

    *state.pipeline.lock() = Some(Arc::new(pipeline));
    Ok(())
}

#[tauri::command]
pub fn stop_capture(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let mut guard = state.pipeline.lock();
    if guard.take().is_some() {
        tracing::info!("capture stopped");
    }
    Ok(())
}

#[tauri::command]
pub fn capture_status(state: tauri::State<'_, AppState>) -> bool {
    state.pipeline.lock().is_some()
}
