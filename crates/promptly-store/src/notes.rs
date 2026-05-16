//! Per-session Markdown writer.
//!
//! File layout:
//!
//! ```md
//! # Promptly session — 2026-05-14 14:32:15
//!
//! ## Transcript
//! - [14:32:18] [them] hey, can you walk me through that bug...
//! - [14:32:24] [you]  sure, so the way it works is...
//!
//! ## Q&A
//! ### 14:35:02 — auto-suggest (Coding Buddy)
//! ...streamed answer text...
//!
//! ---
//! Model: llama3.2:3b · Persona: Coding Buddy · Duration: 47m
//! ```
//!
//! Each `append_*` call flushes to disk so a mid-session crash still
//! leaves a usable file. Concurrent calls are serialized by an internal
//! mutex; the writer is otherwise a thin wrapper around `File`.

use chrono::{DateTime, Local, TimeZone};
use parking_lot::Mutex;
use promptly_core::{Channel, TranscriptDelta};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::Result;

pub struct SessionWriter {
    path: PathBuf,
    started_at: DateTime<Local>,
    file: Mutex<File>,
    section: Mutex<Section>,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Section {
    Header,
    Transcript,
    QA,
}

impl SessionWriter {
    /// Create a fresh per-session file under `folder/Promptly/`.
    pub fn create(folder: &Path) -> Result<Self> {
        let dir = folder.join("Promptly");
        std::fs::create_dir_all(&dir)?;
        let now = Local::now();
        let stamp = now.format("%Y-%m-%d_%H-%M-%S");
        let path = dir.join(format!("{stamp}.md"));

        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;

        writeln!(
            file,
            "# Promptly session — {}",
            now.format("%Y-%m-%d %H:%M:%S")
        )?;
        writeln!(file)?;
        file.flush()?;

        Ok(Self {
            path,
            started_at: now,
            file: Mutex::new(file),
            section: Mutex::new(Section::Header),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append one finalized utterance to the Transcript section.
    pub fn append_utterance(&self, delta: &TranscriptDelta) -> Result<()> {
        self.ensure_section(Section::Transcript)?;
        let mut f = self.file.lock();
        let ts = fmt_ts(delta.started_at);
        let tag = match delta.channel {
            Channel::Mic => "[you]",
            Channel::System => "[them]",
        };
        writeln!(f, "- [{ts}] {tag} {}", delta.text.trim())?;
        f.flush()?;
        Ok(())
    }

    /// Append one Q&A entry. `question` is the trigger ("" for auto-suggest).
    pub fn append_qa(
        &self,
        question: &str,
        answer: &str,
        persona_label: &str,
        finished_at_ms: i64,
    ) -> Result<()> {
        self.ensure_section(Section::QA)?;
        let mut f = self.file.lock();
        let ts = fmt_ts(finished_at_ms);
        let header = if question.trim().is_empty() {
            format!("### {ts} — auto-suggest ({persona_label})")
        } else {
            format!("### {ts} — \"{}\" ({persona_label})", question.trim())
        };
        writeln!(f, "{header}")?;
        writeln!(f)?;
        // Trim trailing whitespace; leave internal formatting alone (the
        // model emits well-structured markdown most of the time).
        writeln!(f, "{}", answer.trim_end())?;
        writeln!(f)?;
        f.flush()?;
        Ok(())
    }

    /// Write the closing footer. Idempotent — calling twice writes a
    /// second footer; callers should call once on session end.
    pub fn finalize(&self, model: &str, persona_label: &str) -> Result<()> {
        let now = Local::now();
        let duration = now.signed_duration_since(self.started_at);
        let mins = duration.num_minutes();
        let mut f = self.file.lock();
        writeln!(f)?;
        writeln!(f, "---")?;
        writeln!(
            f,
            "Model: {model} · Persona: {persona_label} · Duration: {mins}m"
        )?;
        f.flush()?;
        Ok(())
    }

    /// If we're transitioning into a section we haven't opened yet, emit
    /// its `## …` header. Keeps the file readable when transcripts and
    /// Q&As interleave (we always group: all transcript above all Q&A).
    fn ensure_section(&self, target: Section) -> Result<()> {
        let mut cur = self.section.lock();
        if *cur == target {
            return Ok(());
        }
        // We only go forward: Header -> Transcript -> QA -> QA. If we're
        // already past `target` (e.g. asked to write transcript after QA
        // started), append under the existing section without re-emitting
        // a header — keeps things append-only and chronologically honest.
        if section_order(target) > section_order(*cur) {
            let mut f = self.file.lock();
            match target {
                Section::Transcript => writeln!(f, "## Transcript")?,
                Section::QA => {
                    writeln!(f)?;
                    writeln!(f, "## Q&A")?;
                    writeln!(f)?;
                }
                Section::Header => {}
            }
            f.flush()?;
            *cur = target;
        }
        Ok(())
    }
}

fn section_order(s: Section) -> u8 {
    match s {
        Section::Header => 0,
        Section::Transcript => 1,
        Section::QA => 2,
    }
}

fn fmt_ts(unix_ms: i64) -> String {
    let dt = Local
        .timestamp_millis_opt(unix_ms)
        .single()
        .unwrap_or_else(Local::now);
    dt.format("%H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(channel: Channel, text: &str, ts: i64) -> TranscriptDelta {
        TranscriptDelta {
            started_at: ts,
            channel,
            text: text.into(),
        }
    }

    #[test]
    fn writes_header_transcript_and_qa() {
        let dir = tempdir();
        let w = SessionWriter::create(dir.path()).unwrap();
        w.append_utterance(&d(Channel::System, "hello there", 0))
            .unwrap();
        w.append_utterance(&d(Channel::Mic, "general kenobi", 1000))
            .unwrap();
        w.append_qa("", "you are a bold one.", "Generic", 2000)
            .unwrap();
        w.finalize("llama3.2:3b", "Generic").unwrap();

        let body = std::fs::read_to_string(w.path()).unwrap();
        assert!(body.contains("# Promptly session"));
        assert!(body.contains("## Transcript"));
        assert!(body.contains("[them] hello there"));
        assert!(body.contains("[you] general kenobi"));
        assert!(body.contains("## Q&A"));
        assert!(body.contains("auto-suggest (Generic)"));
        assert!(body.contains("you are a bold one."));
        assert!(body.contains("Model: llama3.2:3b"));
    }

    // Tiny tempdir helper to avoid pulling in the `tempfile` crate just
    // for tests. Cleans up via Drop. Not robust to panics, but fine for
    // unit tests.
    struct TempDir(PathBuf);
    impl TempDir {
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tempdir() -> TempDir {
        let p = std::env::temp_dir().join(format!("promptly-test-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}
