//! Rolling transcript store + auto-suggest trigger heuristic.
//!
//! The pipeline pushes `TranscriptDelta`s here as utterances are
//! finalized. The store keeps a bounded window (default ~24 lines or
//! ~90s, whichever is smaller) so the LLM prompt has stable size. The
//! trigger heuristic looks at the newest `[them]` utterance and decides
//! whether to fire auto-suggest.

use parking_lot::Mutex;
use regex::Regex;
use std::sync::Arc;
use std::sync::OnceLock;

use crate::llm::prompt::TranscriptLine;
use crate::{Channel, TranscriptDelta};

const MAX_LINES: usize = 24;

#[derive(Default)]
pub struct TranscriptStore {
    inner: Mutex<Vec<TranscriptDelta>>,
}

impl TranscriptStore {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn push(&self, delta: TranscriptDelta) {
        let mut g = self.inner.lock();
        g.push(delta);
        // Drop oldest if over cap. Vec::drain is fine at this scale.
        if g.len() > MAX_LINES {
            let drop = g.len() - MAX_LINES;
            g.drain(0..drop);
        }
    }

    /// Snapshot of recent lines for prompt construction.
    pub fn recent_for_prompt(&self) -> Vec<TranscriptLine> {
        self.inner
            .lock()
            .iter()
            .map(|d| TranscriptLine {
                channel: d.channel,
                text: d.text.clone(),
            })
            .collect()
    }

    pub fn _clear(&self) {
        self.inner.lock().clear();
    }
}

/// True if this utterance should trigger an auto-suggest.
///
/// Conservative rules to avoid blasting the LLM at every word:
///   - Only fires for `Channel::System` (something *they* said).
///   - The text ends with `?`, OR
///   - The text matches a common interrogative pattern. Whisper often
///     drops trailing punctuation, so we can't rely on `?` alone.
pub fn should_auto_suggest(delta: &TranscriptDelta) -> bool {
    if delta.channel != Channel::System {
        return false;
    }
    let text = delta.text.trim().to_lowercase();
    if text.is_empty() {
        return false;
    }
    if text.ends_with('?') {
        return true;
    }

    interrogative_re().is_match(&text)
}

/// Compiled once; whole-program lifetime.
fn interrogative_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        // Common openers in spoken English. Anchored at start so we don't
        // false-positive on "I wonder how do you" buried mid-sentence.
        Regex::new(
            r"^(what|who|where|when|why|how|which|whose|whom|do|does|did|can|could|would|should|will|are|is|am|were|was|have|has|had|may|might|tell\s+me)\b",
        )
        .expect("interrogative regex")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(channel: Channel, text: &str) -> TranscriptDelta {
        TranscriptDelta {
            started_at: 0,
            channel,
            text: text.into(),
        }
    }

    #[test]
    fn fires_on_question_mark() {
        assert!(should_auto_suggest(&d(Channel::System, "what's your name?")));
    }

    #[test]
    fn fires_on_unpunctuated_question() {
        // Whisper-style: no trailing punctuation.
        assert!(should_auto_suggest(&d(Channel::System, "what's your name")));
        assert!(should_auto_suggest(&d(Channel::System, "can you tell me about yourself")));
        assert!(should_auto_suggest(&d(Channel::System, "how does it work")));
    }

    #[test]
    fn ignores_mic_channel() {
        assert!(!should_auto_suggest(&d(Channel::Mic, "what is this")));
    }

    #[test]
    fn ignores_statements() {
        assert!(!should_auto_suggest(&d(
            Channel::System,
            "I think that's a great idea"
        )));
        assert!(!should_auto_suggest(&d(Channel::System, "sure, let's do it")));
    }
}
