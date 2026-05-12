//! End-to-end pipeline: mic capture → resample → VAD → whisper → transcript.
//!
//! cpal `Stream` is `!Send` on the macOS coreaudio backend, so we own it on
//! a dedicated thread that we park until shutdown. The `Pipeline` handle
//! stored in Tauri state is `Send + Sync`.
//!
//! Startup order matters: we load the VAD ONNX session and start the
//! consumer thread *before* opening cpal. Otherwise cpal's high-priority
//! callback floods the channel during ort's cold load (~1–3 s on macOS)
//! and we drop the first few seconds of audio.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, Mutex};

use crate::audio::{mic::MicCapture, resample::Resampler16k};
use crate::stt::WhisperWorker;
use crate::vad::{Segmenter, SileroVad};
use crate::{Channel, CoreError, Result, TranscriptDelta};

/// ~40 s of 10ms cpal callbacks. Sized so a cold ort/whisper init can't
/// saturate it before the consumer is ready.
const MIC_CHANNEL_CAPACITY: usize = 4096;

pub struct Pipeline {
    stop: Arc<AtomicBool>,
    pub transcripts: Arc<Mutex<mpsc::Receiver<TranscriptDelta>>>,
}

pub struct PipelineConfig {
    pub vad_model_path: PathBuf,
    pub whisper_model_path: PathBuf,
}

impl Pipeline {
    pub fn start(cfg: PipelineConfig) -> Result<Self> {
        let (mic_tx, mic_rx) =
            crossbeam_channel::bounded::<crate::audio::mic::MicFrame>(MIC_CHANNEL_CAPACITY);
        let (transcript_tx, transcript_rx) = mpsc::channel::<TranscriptDelta>(64);

        // Heavy init *before* opening any audio device.
        let worker = WhisperWorker::spawn(cfg.whisper_model_path, transcript_tx)?;
        let vad = SileroVad::from_file(&cfg.vad_model_path)?;

        let stop = Arc::new(AtomicBool::new(false));

        // Consumer thread first — must exist before cpal starts producing.
        let stop_pipe = stop.clone();
        std::thread::Builder::new()
            .name("promptly-pipeline".into())
            .spawn(move || {
                let mut segmenter = Segmenter::new(vad, Channel::Mic);
                let mut resampler: Option<Resampler16k> = None;
                loop {
                    if stop_pipe.load(Ordering::Relaxed) {
                        tracing::info!("pipeline thread stop signal");
                        return;
                    }
                    let frame = match mic_rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(f) => f,
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                            tracing::info!("mic channel closed");
                            return;
                        }
                    };
                    let resamp = resampler.get_or_insert_with(|| {
                        match Resampler16k::new(frame.sample_rate) {
                            Ok(r) => r,
                            Err(e) => {
                                tracing::error!(error=%e, "resampler init failed");
                                Resampler16k::new(16_000).expect("16k passthrough")
                            }
                        }
                    });
                    let resampled = match resamp.process(&frame.samples) {
                        Ok(v) => v,
                        Err(e) => {
                            tracing::warn!(error=%e, "resample failed");
                            continue;
                        }
                    };
                    let now_ms = now_ms();
                    match segmenter.push(&resampled, now_ms) {
                        Ok(utts) => {
                            for utt in utts {
                                tracing::info!(
                                    samples = utt.pcm_16k_mono.len(),
                                    started_at = utt.started_at_ms,
                                    "utterance segmented"
                                );
                                if let Err(e) = worker.try_push(utt) {
                                    tracing::warn!(error=%e, "whisper push dropped");
                                }
                            }
                        }
                        Err(e) => tracing::warn!(error=%e, "segmenter error"),
                    }
                }
            })
            .map_err(|e| CoreError::Audio(format!("pipeline thread: {e}")))?;

        // Audio thread: owns the !Send cpal stream.
        let stop_audio = stop.clone();
        let (ready_tx, ready_rx) = crossbeam_channel::bounded::<Result<()>>(1);
        std::thread::Builder::new()
            .name("promptly-audio".into())
            .spawn(move || {
                let _capture = match MicCapture::start(mic_tx) {
                    Ok(c) => {
                        let _ = ready_tx.send(Ok(()));
                        c
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                while !stop_audio.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                tracing::info!("audio thread exiting");
            })
            .map_err(|e| CoreError::Audio(format!("audio thread: {e}")))?;
        ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|e| CoreError::Audio(format!("audio thread ready: {e}")))??;

        Ok(Self {
            stop,
            transcripts: Arc::new(Mutex::new(transcript_rx)),
        })
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
