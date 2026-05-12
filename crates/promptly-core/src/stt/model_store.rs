//! Whisper model downloader.
//!
//! Models live in the OS-standard app-data dir:
//!   macOS:   ~/Library/Application Support/dev.promptly.app/models
//!   Linux:   ~/.local/share/dev.promptly.app/models
//!   Windows: %APPDATA%\dev.promptly.app\models
//!
//! Default model: `base.en` (~142 MB) — good accuracy on CPU, fits easily
//! in memory, downloads in seconds on a fast link. Users can switch in
//! Settings (M4).
//!
//! Source: huggingface.co/ggerganov/whisper.cpp (canonical for whisper.cpp ggml).

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

use crate::{CoreError, Result};

const APP_DIR: &str = "dev.promptly.app";
const HF_BASE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ModelSize {
    TinyEn,
    BaseEn,
    SmallEn,
    MediumEn,
}

impl ModelSize {
    pub fn file_name(self) -> &'static str {
        match self {
            ModelSize::TinyEn => "ggml-tiny.en.bin",
            ModelSize::BaseEn => "ggml-base.en.bin",
            ModelSize::SmallEn => "ggml-small.en.bin",
            ModelSize::MediumEn => "ggml-medium.en.bin",
        }
    }
    pub fn approx_bytes(self) -> u64 {
        match self {
            ModelSize::TinyEn => 75 * 1024 * 1024,
            ModelSize::BaseEn => 142 * 1024 * 1024,
            ModelSize::SmallEn => 466 * 1024 * 1024,
            ModelSize::MediumEn => 1_500 * 1024 * 1024,
        }
    }
}

impl Default for ModelSize {
    fn default() -> Self {
        ModelSize::BaseEn
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub size: ModelSize,
    pub path: PathBuf,
    pub bytes: u64,
}

pub struct ModelStore {
    pub root: PathBuf,
}

impl ModelStore {
    pub fn open_default() -> Result<Self> {
        let base = dirs::data_dir()
            .ok_or_else(|| CoreError::Download("no app-data dir".into()))?;
        let root = base.join(APP_DIR).join("models");
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn path_for(&self, size: ModelSize) -> PathBuf {
        self.root.join(size.file_name())
    }

    pub fn is_present(&self, size: ModelSize) -> bool {
        let p = self.path_for(size);
        std::fs::metadata(&p).map(|m| m.len() > 1024).unwrap_or(false)
    }

    /// Download the model if missing. `on_progress(bytes_done, bytes_total)`
    /// is called every ~64 KiB. Returns the on-disk path.
    pub async fn ensure<F>(&self, size: ModelSize, mut on_progress: F) -> Result<PathBuf>
    where
        F: FnMut(u64, u64) + Send,
    {
        let path = self.path_for(size);
        if self.is_present(size) {
            return Ok(path);
        }
        let url = format!("{HF_BASE}/{}", size.file_name());
        tracing::info!(%url, "downloading whisper model");

        let client = reqwest::Client::builder()
            .build()
            .map_err(|e| CoreError::Download(format!("client: {e}")))?;
        let resp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| CoreError::Download(format!("get: {e}")))?
            .error_for_status()
            .map_err(|e| CoreError::Download(format!("status: {e}")))?;

        let total = resp.content_length().unwrap_or(size.approx_bytes());
        let tmp = path.with_extension("part");
        let mut file = tokio::fs::File::create(&tmp).await?;
        let mut stream = resp.bytes_stream();
        let mut done: u64 = 0;
        let mut last_emit: u64 = 0;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| CoreError::Download(format!("stream: {e}")))?;
            file.write_all(&chunk).await?;
            done += chunk.len() as u64;
            if done - last_emit > 64 * 1024 {
                on_progress(done, total);
                last_emit = done;
            }
        }
        file.flush().await?;
        drop(file);
        tokio::fs::rename(&tmp, &path).await?;
        on_progress(done, total);
        Ok(path)
    }

    /// SHA256 of the model file — surfaced in Settings → Privacy so users
    /// can verify what they're running. Optional, slow on large models.
    pub fn sha256(&self, size: ModelSize) -> Result<String> {
        let path = self.path_for(size);
        let bytes = std::fs::read(&path)?;
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        Ok(hex::encode(hasher.finalize()))
    }

    pub fn _root(&self) -> &Path {
        &self.root
    }
}
