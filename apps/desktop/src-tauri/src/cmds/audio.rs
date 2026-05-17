//! Audio + STT Tauri commands.
//!
//! Emits two app events to the renderer:
//!   - `transcript:append` — one finalized utterance (TranscriptDelta).
//!   - `model:download`    — { done, total } during whisper model fetch.

use cpal::traits::{DeviceTrait, HostTrait};
use promptly_core::llm::LlmProvider;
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

    // 4) Open a session notes file if the user picked a folder.
    let session = state
        .notes_folder
        .lock()
        .clone()
        .and_then(|folder| match promptly_store::notes::SessionWriter::create(&folder) {
            Ok(w) => Some(std::sync::Arc::new(w)),
            Err(e) => {
                tracing::warn!(error = %e, "could not open notes file");
                None
            }
        });
    *state.session.lock() = session.clone();

    // 4b) Pre-warm the LLM in the background so the first Ask doesn't
    //     pay a 5-15 s cold-load penalty. Fire and forget.
    {
        let llm = state.llm.clone();
        let model_guard = state.model.lock().clone();
        tauri::async_runtime::spawn(async move {
            let model = if !model_guard.is_empty() {
                model_guard
            } else {
                // Lazily pick the first installed model.
                match llm.list_models().await {
                    Ok(models) => match models.into_iter().next() {
                        Some(m) => m,
                        None => return,
                    },
                    Err(_) => return,
                }
            };
            if let Err(e) = llm.warm_up(&model).await {
                tracing::debug!(error = %e, "model warmup failed (non-fatal)");
            } else {
                tracing::info!(%model, "LLM warmed up");
            }
        });
    }

    // 5) Spawn a task that forwards transcript events to the renderer,
    //    feeds the rolling TranscriptStore, appends to the session file,
    //    and fires auto-suggest on qualifying `[them]` utterances.
    let transcripts = pipeline.transcripts.clone();
    let transcript_store = state.transcript.clone();
    let session_for_task = session.clone();
    let app_for_events = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut rx = transcripts.lock().await;
        while let Some(delta) = rx.recv().await {
            tracing::info!(text = %delta.text, "transcript");
            transcript_store.push(delta.clone());
            if let Some(ref s) = session_for_task {
                if let Err(e) = s.append_utterance(&delta) {
                    tracing::warn!(error = %e, "notes append_utterance failed");
                }
            }
            let trigger = promptly_core::transcript::should_auto_suggest(&delta);
            let _ = app_for_events.emit("transcript:append", delta);
            if trigger {
                crate::cmds::llm::trigger_auto_suggest(app_for_events.clone());
            }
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
    if let Some(session) = state.session.lock().take() {
        let model = state.model.lock().clone();
        let persona_label = (*state.persona.lock()).label();
        if let Err(e) = session.finalize(&model, persona_label) {
            tracing::warn!(error = %e, "notes finalize failed");
        }
    }
    Ok(())
}

#[tauri::command]
pub fn capture_status(state: tauri::State<'_, AppState>) -> bool {
    state.pipeline.lock().is_some()
}
