//! Whisper transcription + model downloader.

pub mod model_store;
pub mod whisper_worker;

pub use model_store::{ModelInfo, ModelSize, ModelStore};
pub use whisper_worker::WhisperWorker;
