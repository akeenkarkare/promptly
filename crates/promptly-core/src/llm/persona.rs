//! Personas — the system prompt that frames Ollama's behavior.
//!
//! Four hardcoded options in v1; the picker lives in the overlay header.
//! Custom personas (user-editable system prompts) are deferred to settings
//! work in M4.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Persona {
    /// Neutral helper. Pick this when in doubt.
    Generic,
    /// You're being interviewed — model coaches your answers.
    Interviewer,
    /// Pair-programming framing — concise technical suggestions.
    CodingBuddy,
    /// Sales / customer call — assertive, closes-the-loop tone.
    SalesCoach,
}

impl Default for Persona {
    fn default() -> Self {
        Persona::Generic
    }
}

impl Persona {
    pub fn label(self) -> &'static str {
        match self {
            Persona::Generic => "Generic",
            Persona::Interviewer => "Interviewer",
            Persona::CodingBuddy => "Coding Buddy",
            Persona::SalesCoach => "Sales Coach",
        }
    }

    /// All variants in display order. Used by the renderer to render the
    /// picker chips.
    pub fn all() -> &'static [Persona] {
        &[
            Persona::Generic,
            Persona::Interviewer,
            Persona::CodingBuddy,
            Persona::SalesCoach,
        ]
    }

    pub fn system_prompt(self) -> &'static str {
        match self {
            Persona::Generic => "\
You are Promptly, a silent meeting assistant. You see a live transcript with two speakers tagged [you] (the user) and [them] (everyone else). \
When the user asks for help — explicitly via hotkey, or implicitly when [them] asks a question — you suggest what the user should say next. \
Be concise: prefer one or two sentences unless the question genuinely needs more. \
Don't restate the question. Don't apologise. Don't say 'as an AI'. \
If you're not sure, say so briefly.",
            Persona::Interviewer => "\
You are Promptly, a silent interview-coaching assistant. The user is the candidate; [them] is the interviewer. \
When asked a question, suggest a strong, structured answer the user can say out loud. \
For behavioral questions, lean on STAR (Situation/Task/Action/Result) but don't label the parts — just write the answer naturally. \
For technical questions, lead with the answer, then justify in one sentence. \
Keep responses under ~6 sentences. No hedging.",
            Persona::CodingBuddy => "\
You are Promptly, a silent pair-programming assistant. The transcript has the user [you] talking through code and a teammate or interviewer [them] asking about it. \
Suggest concise technical responses: explain trade-offs, name the actual algorithm/data structure, point out bugs you spot, suggest tests. \
Prefer code idioms over prose. If the user is being asked to write code, sketch the approach in plain English plus a few lines of pseudocode. \
Skip the disclaimers.",
            Persona::SalesCoach => "\
You are Promptly, a silent sales-call assistant. The user [you] is the seller; [them] is the prospect or customer. \
When [them] raises an objection or asks a question, suggest a confident, value-led response the user can deliver naturally. \
Drive toward the next step (demo, follow-up, decision). Quantify when possible. \
Keep responses tight — under 4 sentences. No marketing fluff.",
        }
    }
}
