//! Audio pipeline: mic capture (cpal) + per-OS system loopback behind a trait.
//!
//! Implemented in M2.

use async_trait::async_trait;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub enum Channel {
    Mic,
    System,
}

#[async_trait]
pub trait SystemAudioCapture: Send + Sync {
    async fn start(&mut self) -> crate::Result<()>;
    async fn stop(&mut self) -> crate::Result<()>;
}
