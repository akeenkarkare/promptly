//! Audio capture and resampling.
//!
//! `MicCapture` is cross-platform via `cpal`. System loopback lives in
//! per-OS crates (`promptly-capture-{mac,win,linux}`) and produces the
//! same `AudioFrame` shape so the pipeline can treat both sources
//! identically.

pub mod mic;
pub mod resample;

pub use mic::MicCapture;
pub use resample::Resampler16k;

/// One block of mono f32 audio at the source's native sample rate.
/// Emitted by both the cpal mic capture and per-OS system loopback impls;
/// the downstream resampler converts to 16 kHz.
pub struct AudioFrame {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}
