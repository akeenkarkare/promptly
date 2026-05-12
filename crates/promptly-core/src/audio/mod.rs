//! Audio capture and resampling.
//!
//! `MicCapture` is cross-platform via `cpal`. System loopback lives behind
//! the `SystemAudioCapture` trait — per-OS impls are wired in later in M2.

pub mod mic;
pub mod resample;

pub use mic::MicCapture;
pub use resample::Resampler16k;

use async_trait::async_trait;

/// Implemented per-OS for system audio loopback (M2 follow-up).
///
/// - Windows: WASAPI loopback on default render endpoint.
/// - macOS: Core Audio Taps (`CATapDescription`, 14.2+) via a Swift XPC helper.
/// - Linux: PipeWire `default.monitor` source, PulseAudio fallback.
#[async_trait]
pub trait SystemAudioCapture: Send + Sync {
    async fn start(&mut self) -> crate::Result<()>;
    async fn stop(&mut self) -> crate::Result<()>;
}
