//! Notes store.
//!
//! v1 surface: per-session Markdown file, appended-to as the meeting
//! progresses. SQLite + sqlite-vec for cross-session RAG land in M5;
//! this crate's lib.rs intentionally only carries the Markdown writer
//! so the user gets readable session files immediately.

pub mod notes;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;
