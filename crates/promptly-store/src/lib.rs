//! Notes + RAG store: per-session Markdown writer (M3) and SQLite + sqlite-vec
//! schema for cross-session retrieval (M5+ surface; M3 ships schema only).
//!
//! Embeddings via `fastembed` (BGE-small-EN, 384-dim) — added in M3.

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;
