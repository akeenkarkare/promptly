//! Voice Activity Detection (Silero v5) + utterance segmenter.

pub mod segmenter;
pub mod silero;

pub use segmenter::{Segmenter, Utterance};
pub use silero::SileroVad;
