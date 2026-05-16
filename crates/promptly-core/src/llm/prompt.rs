//! Build the chat-message list for one LLM call.
//!
//! Layout (always):
//!   1. system  — persona-defined behavior.
//!   2. user    — recent transcript window + the trigger question.
//!
//! Keeping it to two messages avoids any conversation-history bookkeeping
//! in v1. Each LLM call is independent. Cross-turn memory would imply a
//! per-session chat log; that's M5 territory.

use crate::llm::{ChatMessage, Persona};
use crate::Channel;

/// One transcript line as the renderer / store sees it. Subset of
/// `TranscriptDelta` because the builder doesn't need timestamps.
pub struct TranscriptLine {
    pub channel: Channel,
    pub text: String,
}

/// Build the two-message chat list for an LLM call.
///
/// `recent` should be the rolling transcript window (most-recent first
/// or last is fine — we feed it as-is in chronological order). `trigger`
/// is the explicit question or auto-suggest prompt (`None` means
/// "respond to the latest thing they said").
pub fn build_messages(
    persona: Persona,
    recent: &[TranscriptLine],
    trigger: Option<&str>,
) -> Vec<ChatMessage> {
    let mut user = String::new();
    user.push_str("Recent transcript (chronological):\n");
    if recent.is_empty() {
        user.push_str("(no transcript yet)\n");
    } else {
        for line in recent {
            let tag = match line.channel {
                Channel::Mic => "[you]",
                Channel::System => "[them]",
            };
            user.push_str(tag);
            user.push(' ');
            user.push_str(line.text.trim());
            user.push('\n');
        }
    }
    user.push('\n');

    match trigger {
        Some(q) => {
            user.push_str("Question from the user: ");
            user.push_str(q.trim());
        }
        None => {
            user.push_str("Suggest what the user [you] should say next.");
        }
    }

    vec![
        ChatMessage {
            role: "system".into(),
            content: persona.system_prompt().to_string(),
        },
        ChatMessage {
            role: "user".into(),
            content: user,
        },
    ]
}
