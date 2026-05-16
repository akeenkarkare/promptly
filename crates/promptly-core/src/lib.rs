//! Promptly core: audio capture, VAD, STT, and LLM orchestration.
//!
//! Platform-agnostic. Per-OS system loopback lives behind the
//! `audio::SystemAudioCapture` trait; impls land in M2 follow-ups.

pub mod audio;
pub mod llm;
pub mod pipeline;
pub mod stt;
pub mod transcript;
pub mod vad;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("audio: {0}")]
    Audio(String),
    #[error("vad: {0}")]
    Vad(String),
    #[error("stt: {0}")]
    Stt(String),
    #[error("llm: {0}")]
    Llm(String),
    #[error("download: {0}")]
    Download(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, CoreError>;

/// Channel tag carried on every transcript line. `Mic` = "you" (the user),
/// `System` = "them" (everyone else on the call). M2-mic-only build emits
/// only `Mic`; sys loopback adds `System` in the follow-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Mic,
    System,
}

/// One transcribed utterance, emitted from the worker pool to the renderer.
#[derive(Debug, Clone, serde::Serialize)]
pub struct TranscriptDelta {
    /// Unix-millis timestamp of utterance start.
    pub started_at: i64,
    pub channel: Channel,
    pub text: String,
}
