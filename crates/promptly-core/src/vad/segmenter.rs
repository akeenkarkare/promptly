//! Utterance segmentation.
//!
//! Consume 16 kHz mono f32 samples, batch them into Silero 512-sample
//! windows, run VAD, and emit `Utterance`s when speech-then-silence is
//! detected.
//!
//! Tunings (from the plan):
//!   - threshold: 0.5
//!   - hangover (silence after speech to close utterance): 250 ms ≈ 8 frames
//!   - min utterance length: 600 ms
//!   - max utterance length: 20 s (force-close to keep Whisper happy)

use crate::vad::silero::{SileroVad, FRAME_SIZE};
use crate::{Channel, Result};

const THRESHOLD: f32 = 0.5;
const HANGOVER_FRAMES: u32 = 8; // 8 * 32ms = 256ms
const MIN_UTT_FRAMES: u32 = 19; // ~608ms
const MAX_UTT_FRAMES: u32 = 625; // 20s

#[derive(Debug, Clone)]
pub struct Utterance {
    pub channel: Channel,
    pub started_at_ms: i64,
    pub pcm_16k_mono: Vec<f32>,
}

pub struct Segmenter {
    vad: SileroVad,
    channel: Channel,
    buf_in: Vec<f32>,
    voiced: Vec<f32>,
    in_speech: bool,
    silence_run: u32,
    speech_frames: u32,
    start_ms: i64,
    /// Monotonic clock for stamping utterance start. Set on first voiced
    /// frame of each utterance; in `now_ms` units the caller passes in.
    last_now_ms: i64,
}

impl Segmenter {
    pub fn new(vad: SileroVad, channel: Channel) -> Self {
        Self {
            vad,
            channel,
            buf_in: Vec::with_capacity(FRAME_SIZE * 4),
            voiced: Vec::with_capacity(16_000 * 4),
            in_speech: false,
            silence_run: 0,
            speech_frames: 0,
            start_ms: 0,
            last_now_ms: 0,
        }
    }

    /// Feed mono 16 kHz samples + the *current* wall-clock millis at the end
    /// of the buffer. Returns 0+ finished utterances.
    pub fn push(&mut self, samples: &[f32], now_ms: i64) -> Result<Vec<Utterance>> {
        self.last_now_ms = now_ms;
        self.buf_in.extend_from_slice(samples);
        let mut out = Vec::new();

        while self.buf_in.len() >= FRAME_SIZE {
            let mut frame = [0.0f32; FRAME_SIZE];
            frame.copy_from_slice(&self.buf_in[..FRAME_SIZE]);
            self.buf_in.drain(..FRAME_SIZE);
            let prob = self.vad.infer(&frame)?;

            if prob >= THRESHOLD {
                if !self.in_speech {
                    self.in_speech = true;
                    self.speech_frames = 0;
                    self.silence_run = 0;
                    self.voiced.clear();
                    // Stamp utterance start at the start of the first voiced
                    // frame: now_ms - duration of pending samples.
                    let pending_samples = self.buf_in.len();
                    let pending_ms = (pending_samples as i64 * 1000) / 16_000;
                    self.start_ms = now_ms - pending_ms;
                }
                self.voiced.extend_from_slice(&frame);
                self.speech_frames += 1;
                self.silence_run = 0;

                if self.speech_frames >= MAX_UTT_FRAMES {
                    if let Some(u) = self.close_utterance() {
                        out.push(u);
                    }
                }
            } else if self.in_speech {
                self.voiced.extend_from_slice(&frame);
                self.silence_run += 1;
                if self.silence_run >= HANGOVER_FRAMES {
                    if let Some(u) = self.close_utterance() {
                        out.push(u);
                    }
                }
            }
        }

        Ok(out)
    }

    fn close_utterance(&mut self) -> Option<Utterance> {
        let frames = self.speech_frames;
        let pcm = std::mem::take(&mut self.voiced);
        let started_at_ms = self.start_ms;
        self.in_speech = false;
        self.silence_run = 0;
        self.speech_frames = 0;

        if frames < MIN_UTT_FRAMES {
            tracing::trace!(frames, "drop short utterance");
            return None;
        }
        Some(Utterance {
            channel: self.channel,
            started_at_ms,
            pcm_16k_mono: pcm,
        })
    }

    pub fn _last_now_ms(&self) -> i64 {
        self.last_now_ms
    }
}
