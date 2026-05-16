//! LLM providers.
//!
//! M3 ships a local-Ollama provider. Cloud BYOK providers (Anthropic /
//! OpenAI / Gemini) are reserved for a later milestone — the trait
//! shape here is intended to accept them without restructuring.

pub mod ollama;
pub mod persona;
pub mod prompt;

pub use ollama::OllamaProvider;
pub use persona::Persona;
pub use prompt::build_messages;

use async_trait::async_trait;
use futures::stream::BoxStream;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Best-effort list of model identifiers the user can pick. Returns
    /// `Vec::new()` if the provider is unreachable (Ollama down, etc.) so
    /// the UI can show "no models" without surfacing a hard error.
    async fn list_models(&self) -> crate::Result<Vec<String>>;

    /// Stream one chat completion. `messages` should be the full
    /// conversation (system + user, optionally assistant continuations).
    /// Each item in the stream is one delta — concatenate to assemble the
    /// final answer. Stream ends on natural completion or `AbortHandle`
    /// cancellation upstream.
    async fn stream<'a>(
        &'a self,
        model: &'a str,
        messages: Vec<ChatMessage>,
    ) -> crate::Result<BoxStream<'a, crate::Result<String>>>;
}
