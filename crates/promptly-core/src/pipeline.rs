//! End-to-end pipeline: mic + system audio → resample → VAD → whisper → transcript.
//!
//! Two parallel capture sources (mic via cpal, system via per-OS loopback)
//! feed independent consumer threads that share one Whisper worker.
//! cpal's `Stream` is `!Send` on macOS coreaudio, so the mic stream lives
//! on its own dedicated thread; the system-audio impl (e.g. SCStream on
//! macOS) is `Send` and held directly in this struct.
//!
//! Startup order matters: VAD + Whisper init *before* opening any device,
//! and consumer threads are spawned before producers connect — otherwise
//! a cold ort/whisper load (1–3 s) can saturate a bounded channel from
//! the cpal callback and drop the first few seconds of audio.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, Mutex};

use crate::audio::{mic::MicCapture, resample::Resampler16k, AudioFrame};
use crate::stt::WhisperWorker;
use crate::vad::{Segmenter, SileroVad};
use crate::{Channel, CoreError, Result, TranscriptDelta};

#[cfg(target_os = "macos")]
use promptly_capture_mac::SystemAudioMac;

/// ~40 s of 10ms cpal callbacks. Sized so a cold ort/whisper init can't
/// saturate it before the consumer is ready.
const AUDIO_CHANNEL_CAPACITY: usize = 4096;

pub struct Pipeline {
    stop: Arc<AtomicBool>,
    pub transcripts: Arc<Mutex<mpsc::Receiver<TranscriptDelta>>>,
    #[cfg(target_os = "macos")]
    _sys_audio: Option<SystemAudioMac>,
}

pub struct PipelineConfig {
    pub vad_model_path: PathBuf,
    pub whisper_model_path: PathBuf,
    /// Try to capture system audio (the "them" channel). If the OS denies
    /// permission or the platform is unsupported, the pipeline continues
    /// with mic only and logs a warning.
    pub capture_system_audio: bool,
}

impl Pipeline {
    pub fn start(cfg: PipelineConfig) -> Result<Self> {
        let (transcript_tx, transcript_rx) = mpsc::channel::<TranscriptDelta>(64);

        // Heavy init *before* opening any audio device.
        let worker = Arc::new(WhisperWorker::spawn(cfg.whisper_model_path, transcript_tx)?);
        // Two independent VAD sessions — segmenter holds its own state.
        let mic_vad = SileroVad::from_file(&cfg.vad_model_path)?;
        let sys_vad = if cfg.capture_system_audio {
            Some(SileroVad::from_file(&cfg.vad_model_path)?)
        } else {
            None
        };

        let stop = Arc::new(AtomicBool::new(false));

        // ---- Mic path (always on) ----
        let (mic_tx, mic_rx) = crossbeam_channel::bounded::<AudioFrame>(AUDIO_CHANNEL_CAPACITY);
        spawn_consumer("promptly-mic-pipe", Channel::Mic, mic_vad, mic_rx, worker.clone(), stop.clone())?;

        // Mic producer on a dedicated thread (cpal Stream is !Send on macOS).
        let stop_mic = stop.clone();
        let (mic_ready_tx, mic_ready_rx) = crossbeam_channel::bounded::<Result<()>>(1);
        std::thread::Builder::new()
            .name("promptly-mic-audio".into())
            .spawn(move || {
                let _capture = match MicCapture::start(mic_tx) {
                    Ok(c) => {
                        let _ = mic_ready_tx.send(Ok(()));
                        c
                    }
                    Err(e) => {
                        let _ = mic_ready_tx.send(Err(e));
                        return;
                    }
                };
                while !stop_mic.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                tracing::info!("mic audio thread exiting");
            })
            .map_err(|e| CoreError::Audio(format!("mic thread spawn: {e}")))?;
        mic_ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|e| CoreError::Audio(format!("mic thread ready: {e}")))??;

        // ---- System audio path (optional, macOS-only for now) ----
        #[cfg(target_os = "macos")]
        let sys_audio = if let Some(vad) = sys_vad {
            let (sys_tx, sys_rx) =
                crossbeam_channel::bounded::<AudioFrame>(AUDIO_CHANNEL_CAPACITY);
            spawn_consumer("promptly-sys-pipe", Channel::System, vad, sys_rx, worker.clone(), stop.clone())?;
            // capture-mac uses its own CaptureFrame to stay independent of
            // promptly-core; bridge in a tiny adapter thread.
            let (cap_tx, cap_rx) =
                crossbeam_channel::bounded::<promptly_capture_mac::CaptureFrame>(
                    AUDIO_CHANNEL_CAPACITY,
                );
            let stop_bridge = stop.clone();
            std::thread::Builder::new()
                .name("promptly-sys-bridge".into())
                .spawn(move || loop {
                    if stop_bridge.load(Ordering::Relaxed) {
                        return;
                    }
                    match cap_rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(f) => {
                            let _ = sys_tx.try_send(AudioFrame {
                                samples: f.samples,
                                sample_rate: f.sample_rate,
                            });
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return,
                    }
                })
                .map_err(|e| CoreError::Audio(format!("sys bridge spawn: {e}")))?;
            match SystemAudioMac::start(cap_tx) {
                Ok(h) => Some(h),
                Err(e) => {
                    tracing::warn!(error = %e, "system audio capture failed; mic-only");
                    None
                }
            }
        } else {
            None
        };
        #[cfg(not(target_os = "macos"))]
        {
            // Suppress unused warning on non-mac.
            let _ = sys_vad;
        }

        Ok(Self {
            stop,
            transcripts: Arc::new(Mutex::new(transcript_rx)),
            #[cfg(target_os = "macos")]
            _sys_audio: sys_audio,
        })
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Spawn a thread that drains `rx`, resamples to 16 kHz, segments with
/// `vad`, and pushes finalized utterances to `worker`.
fn spawn_consumer(
    name: &str,
    channel: Channel,
    vad: SileroVad,
    rx: crossbeam_channel::Receiver<AudioFrame>,
    worker: Arc<WhisperWorker>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let name = name.to_string();
    std::thread::Builder::new()
        .name(name.clone())
        .spawn(move || {
            let mut segmenter = Segmenter::new(vad, channel);
            let mut resampler: Option<Resampler16k> = None;
            loop {
                if stop.load(Ordering::Relaxed) {
                    tracing::info!(thread = %name, "consumer stop signal");
                    return;
                }
                let frame = match rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(f) => f,
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                        tracing::info!(thread = %name, "input channel closed");
                        return;
                    }
                };
                let resamp = resampler.get_or_insert_with(|| {
                    match Resampler16k::new(frame.sample_rate) {
                        Ok(r) => r,
                        Err(e) => {
                            tracing::error!(error = %e, "resampler init failed");
                            Resampler16k::new(16_000).expect("16k passthrough")
                        }
                    }
                });
                let resampled = match resamp.process(&frame.samples) {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::warn!(error = %e, "resample failed");
                        continue;
                    }
                };
                let now_ms = now_ms();
                match segmenter.push(&resampled, now_ms) {
                    Ok(utts) => {
                        for utt in utts {
                            tracing::info!(
                                ch = ?channel,
                                samples = utt.pcm_16k_mono.len(),
                                started_at = utt.started_at_ms,
                                "utterance segmented"
                            );
                            if let Err(e) = worker.try_push(utt) {
                                tracing::warn!(error = %e, "whisper push dropped");
                            }
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "segmenter error"),
                }
            }
        })
        .map_err(|e| CoreError::Audio(format!("consumer thread spawn: {e}")))?;
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
