//! Mic capture via cpal — cross-platform default input.
//!
//! The cpal callback must be non-blocking, so we copy frames into a
//! `crossbeam-channel` and hand off to the pipeline thread immediately.
//! Stereo input is downmixed to mono *here* because doing it in the
//! resampler costs an extra pass over the buffer.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use crossbeam_channel::Sender;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use super::AudioFrame;
use crate::{CoreError, Result};

/// Owns the cpal `Stream` — `Stream` is `!Send` on some hosts, so we keep it
/// inside this handle and stop it via Drop.
pub struct MicCapture {
    _stream: Stream,
    /// Flipped in `Drop`. The cpal callback may still fire one or two times
    /// after we close the channel; reading this lets the callback skip the
    /// "consumer too slow" warning during graceful shutdown.
    stopping: Arc<AtomicBool>,
    pub sample_rate: u32,
    pub channels: u16,
}

impl Drop for MicCapture {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Relaxed);
    }
}

impl MicCapture {
    /// Start capturing the default input device. Frames are pushed to `tx`.
    pub fn start(tx: Sender<AudioFrame>) -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| CoreError::Audio("no default input device".into()))?;

        let config = device
            .default_input_config()
            .map_err(|e| CoreError::Audio(format!("default_input_config: {e}")))?;

        let sample_rate = config.sample_rate().0;
        let channels = config.channels();
        let stream_config: StreamConfig = config.clone().into();

        tracing::debug!(
            device = %device.name().unwrap_or_default(),
            sample_rate, channels, format = ?config.sample_format(),
            "mic stream opened"
        );

        let stopping = Arc::new(AtomicBool::new(false));
        let err_fn = |err| tracing::warn!(?err, "mic stream error");

        let stopping_cb = stopping.clone();
        let stream = match config.sample_format() {
            SampleFormat::F32 => device.build_input_stream(
                &stream_config,
                move |data: &[f32], _| {
                    send_frame(data, channels, sample_rate, &tx, &stopping_cb)
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                &stream_config,
                move |data: &[i16], _| {
                    let f: Vec<f32> = data.iter().map(|s| *s as f32 / i16::MAX as f32).collect();
                    send_frame(&f, channels, sample_rate, &tx, &stopping_cb);
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_input_stream(
                &stream_config,
                move |data: &[u16], _| {
                    let f: Vec<f32> = data
                        .iter()
                        .map(|s| (*s as f32 - i16::MAX as f32) / i16::MAX as f32)
                        .collect();
                    send_frame(&f, channels, sample_rate, &tx, &stopping_cb);
                },
                err_fn,
                None,
            ),
            other => {
                return Err(CoreError::Audio(format!(
                    "unsupported sample format: {other:?}"
                )))
            }
        }
        .map_err(|e| CoreError::Audio(format!("build_input_stream: {e}")))?;

        stream
            .play()
            .map_err(|e| CoreError::Audio(format!("play: {e}")))?;

        Ok(MicCapture {
            _stream: stream,
            stopping,
            sample_rate,
            channels,
        })
    }
}

fn send_frame(
    data: &[f32],
    channels: u16,
    sample_rate: u32,
    tx: &Sender<AudioFrame>,
    stopping: &AtomicBool,
) {
    let mono = if channels <= 1 {
        data.to_vec()
    } else {
        let c = channels as usize;
        let n = data.len() / c;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let mut sum = 0.0;
            for ch in 0..c {
                sum += data[i * c + ch];
            }
            out.push(sum / c as f32);
        }
        out
    };
    if tx
        .try_send(AudioFrame {
            samples: mono,
            sample_rate,
        })
        .is_err()
    {
        // Don't warn during shutdown — the cpal callback can fire once or
        // twice after MicCapture is dropped, and that's expected.
        if stopping.load(Ordering::Relaxed) {
            return;
        }
        // Rate-limited: log only every 100 drops to avoid amplifying the
        // backpressure problem with formatting overhead.
        static DROPS: AtomicU64 = AtomicU64::new(0);
        let n = DROPS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 100 == 0 {
            tracing::warn!(drops = n, "mic frame dropped: pipeline consumer is too slow");
        }
    }
}
