//! Local Ollama provider.
//!
//! Hits `http://localhost:11434` by default. The user can override
//! through Settings (M4); v1 is hardcoded. We use `ollama-rs`'s
//! `send_chat_messages_stream` and adapt its `ChatMessageResponseStream`
//! to a `BoxStream<Result<String>>` of incremental text deltas.

use async_trait::async_trait;
use futures::stream::{BoxStream, StreamExt};
use ollama_rs::generation::chat::{
    request::ChatMessageRequest, ChatMessage as OllamaMessage, MessageRole,
};
use ollama_rs::Ollama;

use crate::llm::{ChatMessage, LlmProvider};
use crate::{CoreError, Result};

pub struct OllamaProvider {
    client: Ollama,
}

impl OllamaProvider {
    pub fn new() -> Self {
        // `Ollama::default()` is http://127.0.0.1:11434.
        Self {
            client: Ollama::default(),
        }
    }

    pub fn with_url(host: &str, port: u16) -> Self {
        Self {
            client: Ollama::new(host.to_string(), port),
        }
    }
}

impl Default for OllamaProvider {
    fn default() -> Self {
        Self::new()
    }
}

fn to_ollama(messages: &[ChatMessage]) -> Vec<OllamaMessage> {
    messages
        .iter()
        .map(|m| {
            let role = match m.role.as_str() {
                "system" => MessageRole::System,
                "assistant" => MessageRole::Assistant,
                "tool" => MessageRole::Tool,
                _ => MessageRole::User,
            };
            OllamaMessage::new(role, m.content.clone())
        })
        .collect()
}

#[async_trait]
impl LlmProvider for OllamaProvider {
    async fn list_models(&self) -> Result<Vec<String>> {
        match self.client.list_local_models().await {
            Ok(models) => Ok(models.into_iter().map(|m| m.name).collect()),
            Err(e) => {
                tracing::warn!(error = %e, "ollama list_local_models failed; returning empty");
                Ok(Vec::new())
            }
        }
    }

    async fn stream<'a>(
        &'a self,
        model: &'a str,
        messages: Vec<ChatMessage>,
    ) -> Result<BoxStream<'a, Result<String>>> {
        let req = ChatMessageRequest::new(model.to_string(), to_ollama(&messages));
        let raw = self
            .client
            .send_chat_messages_stream(req)
            .await
            .map_err(|e| CoreError::Llm(format!("ollama stream: {e}")))?;

        // Adapt: each response has a `message.content` delta. ollama-rs
        // uses Result<_, ()> on the inner stream item, so map () → CoreError.
        let mapped = raw.map(|chunk| match chunk {
            Ok(resp) => Ok(resp.message.content),
            Err(_) => Err(CoreError::Llm("ollama stream chunk error".into())),
        });
        Ok(mapped.boxed())
    }
}
