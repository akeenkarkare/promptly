//! LLM provider trait + Ollama / BYOK cloud impls.
//!
//! Implemented in M3. Ollama via `ollama-rs`, cloud via `reqwest` SSE.

use async_trait::async_trait;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn list_models(&self) -> crate::Result<Vec<String>>;
}
