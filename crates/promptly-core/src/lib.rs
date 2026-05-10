//! Promptly core: audio capture, VAD, STT, and LLM orchestration.
//!
//! This crate is platform-agnostic. Per-OS audio capture lives in the
//! `promptly-capture-{win,mac,linux}` crates and is wired in through the
//! `SystemAudioCapture` trait (M2).

pub mod audio;
pub mod llm;
pub mod stt;
pub mod vad;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("audio: {0}")]
    Audio(String),
    #[error("stt: {0}")]
    Stt(String),
    #[error("llm: {0}")]
    Llm(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
