//! Whisper transcription worker.
//!
//! Owns one `WhisperContext` and a tokio task that pulls utterances off
//! a channel, transcribes, and emits `TranscriptDelta`s. CPU-only by
//! default; Metal / CUDA / Vulkan features are toggled per-OS in
//! `whisper-rs` build flags (added later).

use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::vad::Utterance;
use crate::{CoreError, Result, TranscriptDelta};

pub struct WhisperWorker {
    tx: mpsc::Sender<Utterance>,
}

impl WhisperWorker {
    /// Boot a transcription task. `out` receives one `TranscriptDelta` per
    /// utterance. Returns the worker handle for pushing utterances.
    pub fn spawn(model_path: PathBuf, out: mpsc::Sender<TranscriptDelta>) -> Result<Self> {
        // Whisper context is heavy (~base.en: ~150 MB resident); build once.
        let ctx = WhisperContext::new_with_params(
            model_path.to_str().ok_or_else(|| {
                CoreError::Stt("non-utf8 model path".into())
            })?,
            WhisperContextParameters::default(),
        )
        .map_err(|e| CoreError::Stt(format!("ctx: {e}")))?;
        let ctx = Arc::new(ctx);

        let (tx, mut rx) = mpsc::channel::<Utterance>(8);

        tokio::task::spawn_blocking(move || {
            // spawn_blocking because whisper_rs::full() is sync + CPU-heavy.
            // We can't use that thread for await, so we drain `rx` via blocking_recv.
            while let Some(utt) = rx.blocking_recv() {
                match transcribe(&ctx, &utt) {
                    Ok(text) if !text.trim().is_empty() => {
                        let delta = TranscriptDelta {
                            started_at: utt.started_at_ms,
                            channel: utt.channel,
                            text,
                        };
                        // Use blocking_send: this thread is the sync side of an
                        // mpsc, the consumer is async on the runtime.
                        if out.blocking_send(delta).is_err() {
                            break;
                        }
                    }
                    Ok(_) => { /* empty, drop */ }
                    Err(e) => tracing::warn!(error = %e, "whisper failed"),
                }
            }
        });

        Ok(Self { tx })
    }

    pub async fn push(&self, utt: Utterance) -> Result<()> {
        self.tx
            .send(utt)
            .await
            .map_err(|_| CoreError::Stt("worker closed".into()))
    }

    pub fn try_push(&self, utt: Utterance) -> Result<()> {
        self.tx
            .try_send(utt)
            .map_err(|e| CoreError::Stt(format!("worker queue: {e}")))
    }
}

fn transcribe(ctx: &Arc<WhisperContext>, utt: &Utterance) -> Result<String> {
    let mut state = ctx
        .create_state()
        .map_err(|e| CoreError::Stt(format!("state: {e}")))?;

    let threads = (num_cpus_logical() / 2).max(2);
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(threads as i32);
    params.set_print_realtime(false);
    params.set_print_progress(false);
    params.set_print_special(false);
    params.set_print_timestamps(false);
    params.set_translate(false);
    params.set_language(Some("en"));
    params.set_suppress_blank(true);
    params.set_single_segment(true);

    state
        .full(params, &utt.pcm_16k_mono)
        .map_err(|e| CoreError::Stt(format!("full: {e}")))?;

    let n = state
        .full_n_segments()
        .map_err(|e| CoreError::Stt(format!("n_segments: {e}")))?;
    let mut out = String::new();
    for i in 0..n {
        let s = state
            .full_get_segment_text(i)
            .map_err(|e| CoreError::Stt(format!("segment {i}: {e}")))?;
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(s.trim());
    }
    Ok(out)
}

fn num_cpus_logical() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}
