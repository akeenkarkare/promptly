//! LLM Tauri commands.
//!
//! Emits three app events:
//!   - `llm:token` — { text } streamed deltas (concat to form the answer).
//!   - `llm:done`  — { question } final marker. Renderer commits the answer.
//!   - `llm:error` — { message } stream failed mid-flight.
//!
//! Only one stream is allowed in flight; a new `ask` aborts the previous.

use futures::StreamExt;
use ollama_rs::Ollama;
use promptly_core::llm::{build_messages, ChatMessage, LlmProvider, OllamaProvider, Persona};
use promptly_store::notes::SessionWriter;
use serde::Serialize;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter};

use crate::state::AppState;

#[tauri::command]
pub async fn list_ollama_models(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<String>, String> {
    state.llm.list_models().await.map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct OllamaStatus {
    /// True if the `ollama` CLI is on $PATH.
    pub installed: bool,
    /// True if `http://localhost:11434` answers the version probe.
    pub reachable: bool,
    /// Installed local models. Empty if Ollama is unreachable or no models
    /// have been pulled.
    pub models: Vec<String>,
    /// Recommended default model the onboarding banner should auto-pull
    /// if `reachable && models.is_empty()`.
    pub recommended_pull: &'static str,
}

const RECOMMENDED_MODEL: &str = "llama3.2:3b";

#[tauri::command]
pub async fn ollama_status(
    state: tauri::State<'_, AppState>,
) -> Result<OllamaStatus, String> {
    // 1. Is the CLI installed? Cheapest signal — `which ollama`. We don't
    //    use this for any decision logic (the HTTP probe is authoritative)
    //    but it lets the onboarding banner distinguish "you need to
    //    install Ollama" from "Ollama is installed but not running".
    let installed = which_binary("ollama");

    // 2. Reachable + models in one shot. list_models swallows errors and
    //    returns Vec::new(), so we ping the version endpoint separately
    //    to distinguish "running but empty" from "not running".
    let reachable = ping_ollama().await;
    let models = if reachable {
        state.llm.list_models().await.unwrap_or_default()
    } else {
        Vec::new()
    };

    Ok(OllamaStatus {
        installed,
        reachable,
        models,
        recommended_pull: RECOMMENDED_MODEL,
    })
}

fn which_binary(name: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return true;
        }
    }
    // Common Homebrew + native install locations Tauri's $PATH may miss
    // when launched from the Finder (not a shell).
    for fallback in [
        "/usr/local/bin/ollama",
        "/opt/homebrew/bin/ollama",
        "/usr/bin/ollama",
    ] {
        if std::path::Path::new(fallback).is_file() {
            return true;
        }
    }
    false
}

async fn ping_ollama() -> bool {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(500))
        .build()
    {
        Ok(c) => c,
        Err(_) => return false,
    };
    client
        .get("http://localhost:11434/api/version")
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

#[tauri::command]
pub fn set_persona(state: tauri::State<'_, AppState>, persona: Persona) {
    *state.persona.lock() = persona;
}

#[tauri::command]
pub fn set_model(state: tauri::State<'_, AppState>, model: String) {
    *state.model.lock() = model;
}

#[tauri::command]
pub fn get_persona(state: tauri::State<'_, AppState>) -> Persona {
    *state.persona.lock()
}

#[tauri::command]
pub fn get_model(state: tauri::State<'_, AppState>) -> String {
    state.model.lock().clone()
}

#[derive(Debug, Serialize, Clone)]
pub struct StartEvent {
    /// Trigger question, "" for auto-suggest. Lets the UI render a
    /// placeholder card before the first token lands.
    pub question: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct TokenEvent {
    pub text: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct DoneEvent {
    /// The trigger question, if any. Empty string means "auto-suggest".
    pub question: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct ErrorEvent {
    pub message: String,
}

#[tauri::command]
pub async fn llm_ask(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    question: Option<String>,
) -> Result<(), String> {
    let model = resolve_model(&state).await?;
    let persona = *state.persona.lock();
    let recent = state.transcript.recent_for_prompt();
    let messages = build_messages(persona, &recent, question.as_deref());
    let session = state.session.lock().clone();

    abort_inflight(&state);
    let handle = spawn_stream_task(
        app.clone(),
        state.llm.clone(),
        model,
        messages,
        question.unwrap_or_default(),
        session,
        persona.label(),
    );
    *state.llm_inflight.lock() = Some(handle);
    Ok(())
}

#[tauri::command]
pub fn llm_cancel(state: tauri::State<'_, AppState>) {
    abort_inflight(&state);
}

fn abort_inflight(state: &tauri::State<'_, AppState>) {
    if let Some(h) = state.llm_inflight.lock().take() {
        h.abort();
    }
}

/// Resolve the active model name, lazily picking the first available
/// Ollama model on first use.
async fn resolve_model(state: &tauri::State<'_, AppState>) -> Result<String, String> {
    let m = state.model.lock().clone();
    if !m.is_empty() {
        return Ok(m);
    }
    let models = state.llm.list_models().await.map_err(|e| e.to_string())?;
    let pick = models
        .into_iter()
        .next()
        .ok_or_else(|| "no Ollama models installed (run `ollama pull llama3.2`)".to_string())?;
    *state.model.lock() = pick.clone();
    Ok(pick)
}

/// Fire auto-suggest from the transcript path. Caller already validated
/// `should_auto_suggest`. Safe to call when Ollama is unreachable.
pub fn trigger_auto_suggest(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        use tauri::Manager;
        let state: tauri::State<AppState> = app.state();

        let model_pick = {
            let m = state.model.lock().clone();
            if !m.is_empty() {
                Some(m)
            } else {
                match state.llm.list_models().await {
                    Ok(models) => {
                        let p = models.into_iter().next();
                        if let Some(ref m) = p {
                            *state.model.lock() = m.clone();
                        }
                        p
                    }
                    Err(_) => None,
                }
            }
        };
        let model = match model_pick {
            Some(m) => m,
            None => {
                let _ = app.emit(
                    "llm:error",
                    ErrorEvent {
                        message: "auto-suggest skipped: no Ollama models installed".into(),
                    },
                );
                return;
            }
        };

        let persona = *state.persona.lock();
        let recent = state.transcript.recent_for_prompt();
        let messages = build_messages(persona, &recent, None);
        let session = state.session.lock().clone();

        abort_inflight(&state);
        let handle = spawn_stream_task(
            app.clone(),
            state.llm.clone(),
            model,
            messages,
            String::new(),
            session,
            persona.label(),
        );
        *state.llm_inflight.lock() = Some(handle);
    });
}

/// The single streaming-task implementation both `llm_ask` and
/// `trigger_auto_suggest` share. Accumulates streamed tokens, emits
/// per-chunk events, and on natural completion appends the full answer
/// to the active session notes file (if any).
fn spawn_stream_task(
    app: AppHandle,
    llm: Arc<OllamaProvider>,
    model: String,
    messages: Vec<ChatMessage>,
    question: String,
    session: Option<Arc<SessionWriter>>,
    persona_label: &'static str,
) -> JoinHandle<()> {
    tauri::async_runtime::spawn(async move {
        // Tell the UI a stream is starting *before* the first network
        // hop, so a placeholder card appears immediately instead of after
        // the model's cold-load delay.
        let _ = app.emit(
            "llm:start",
            StartEvent {
                question: question.clone(),
            },
        );

        let mut stream = match llm.stream(&model, messages).await {
            Ok(s) => s,
            Err(e) => {
                let _ = app.emit(
                    "llm:error",
                    ErrorEvent {
                        message: e.to_string(),
                    },
                );
                return;
            }
        };

        let mut buf = String::new();
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(text) if !text.is_empty() => {
                    buf.push_str(&text);
                    let _ = app.emit("llm:token", TokenEvent { text });
                }
                Ok(_) => {}
                Err(e) => {
                    let _ = app.emit(
                        "llm:error",
                        ErrorEvent {
                            message: e.to_string(),
                        },
                    );
                    return;
                }
            }
        }

        // Persist to notes if the user has an active session.
        if let Some(s) = session {
            if let Err(e) = s.append_qa(&question, &buf, persona_label, now_ms()) {
                tracing::warn!(error = %e, "notes append_qa failed");
            }
        }

        let _ = app.emit("llm:done", DoneEvent { question });
    })
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Serialize, Clone)]
pub struct PullProgressEvent {
    pub model: String,
    pub status: String,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Serialize, Clone)]
pub struct PullDoneEvent {
    pub model: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct PullErrorEvent {
    pub model: String,
    pub message: String,
}

/// Pull a model in the background, emitting `pull:progress`, `pull:done`,
/// or `pull:error` events. Returns immediately. Concurrent pulls of
/// different models are allowed (Ollama serializes them server-side); a
/// concurrent pull of the *same* model is a no-op on the Ollama side and
/// streams "already exists" quickly.
#[tauri::command]
pub fn pull_model(app: AppHandle, model: String) {
    tauri::async_runtime::spawn(async move {
        let client = Ollama::default();
        let mut stream = match client.pull_model_stream(model.clone(), false).await {
            Ok(s) => s,
            Err(e) => {
                let _ = app.emit(
                    "pull:error",
                    PullErrorEvent {
                        model: model.clone(),
                        message: e.to_string(),
                    },
                );
                return;
            }
        };

        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(s) => {
                    let _ = app.emit(
                        "pull:progress",
                        PullProgressEvent {
                            model: model.clone(),
                            status: s.message,
                            done: s.completed.unwrap_or(0),
                            total: s.total.unwrap_or(0),
                        },
                    );
                }
                Err(e) => {
                    let _ = app.emit(
                        "pull:error",
                        PullErrorEvent {
                            model: model.clone(),
                            message: e.to_string(),
                        },
                    );
                    return;
                }
            }
        }

        let _ = app.emit("pull:done", PullDoneEvent { model });
    });
}
