//! Silero v5 VAD via onnxruntime.
//!
//! v5 quirk: the model wants a 576-sample window at 16 kHz, not 512.
//! That's a **64-sample "context"** carried forward across calls,
//! prepended to the next 512 samples of audio. Without it, the model
//! sees discontinuities at every chunk boundary and returns near-zero
//! probability forever. The upstream Python OnnxWrapper handles this
//! transparently; the ONNX itself does not.
//!
//! ONNX I/O (verified):
//!   input "input": f32[1, 576]   (64 ctx + 512 audio)
//!   input "state": f32[2, 1, 128]
//!   input "sr":    i64 (rank-0 scalar)
//!   "output":      f32[1, 1]
//!   "stateN":      f32[2, 1, 128]

use ndarray::{Array0, Array2, Array3};
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::Tensor;
use std::path::Path;

use crate::{CoreError, Result};

/// Audio samples per call.
pub const FRAME_SIZE: usize = 512;
/// Context samples carried across calls (16 kHz; the 8 kHz variant uses 32).
const CONTEXT_SIZE: usize = 64;
/// Combined window the model actually consumes.
const WINDOW_SIZE: usize = FRAME_SIZE + CONTEXT_SIZE;
pub const SAMPLE_RATE: i64 = 16_000;

pub struct SileroVad {
    session: Session,
    state: Array3<f32>,
    context: [f32; CONTEXT_SIZE],
}

impl SileroVad {
    pub fn from_file(model_path: &Path) -> Result<Self> {
        let session = Session::builder()
            .map_err(|e| CoreError::Vad(format!("builder: {e}")))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| CoreError::Vad(format!("opt level: {e}")))?
            .with_intra_threads(1)
            .map_err(|e| CoreError::Vad(format!("threads: {e}")))?
            .commit_from_file(model_path)
            .map_err(|e| CoreError::Vad(format!("load model: {e}")))?;

        Ok(Self {
            session,
            state: Array3::<f32>::zeros((2, 1, 128)),
            context: [0.0; CONTEXT_SIZE],
        })
    }

    pub fn reset(&mut self) {
        self.state.fill(0.0);
        self.context = [0.0; CONTEXT_SIZE];
    }

    /// Returns speech probability in [0, 1] for one 512-sample audio chunk @16 kHz.
    pub fn infer(&mut self, samples: &[f32; FRAME_SIZE]) -> Result<f32> {
        // Build the 576-sample window: [context (64) | audio (512)].
        let mut window = [0.0f32; WINDOW_SIZE];
        window[..CONTEXT_SIZE].copy_from_slice(&self.context);
        window[CONTEXT_SIZE..].copy_from_slice(samples);

        let input = Array2::from_shape_vec((1, WINDOW_SIZE), window.to_vec())
            .map_err(|e| CoreError::Vad(format!("shape: {e}")))?;
        let sr = Array0::<i64>::from_elem((), SAMPLE_RATE);

        let input_t = Tensor::from_array(input)
            .map_err(|e| CoreError::Vad(format!("tensor input: {e}")))?;
        let state_t = Tensor::from_array(self.state.clone())
            .map_err(|e| CoreError::Vad(format!("tensor state: {e}")))?;
        let sr_t = Tensor::from_array(sr)
            .map_err(|e| CoreError::Vad(format!("tensor sr: {e}")))?;

        let outputs = self
            .session
            .run(ort::inputs![
                "input" => input_t,
                "state" => state_t,
                "sr"    => sr_t,
            ])
            .map_err(|e| CoreError::Vad(format!("run: {e}")))?;

        let prob = outputs
            .get("output")
            .ok_or_else(|| CoreError::Vad("missing output".into()))?
            .try_extract_array::<f32>()
            .map_err(|e| CoreError::Vad(format!("extract output: {e}")))?
            .iter()
            .copied()
            .next()
            .unwrap_or(0.0);

        // Save the new state for next call.
        let new_state_view = outputs
            .get("stateN")
            .ok_or_else(|| CoreError::Vad("missing stateN".into()))?
            .try_extract_array::<f32>()
            .map_err(|e| CoreError::Vad(format!("extract stateN: {e}")))?;
        let new_state: Vec<f32> = new_state_view.iter().copied().collect();
        if new_state.len() != 2 * 1 * 128 {
            return Err(CoreError::Vad(format!(
                "stateN unexpected len {}",
                new_state.len()
            )));
        }
        self.state = Array3::from_shape_vec((2, 1, 128), new_state)
            .map_err(|e| CoreError::Vad(format!("state shape: {e}")))?;

        // Carry the last 64 audio samples as context for the next call.
        self.context.copy_from_slice(&samples[FRAME_SIZE - CONTEXT_SIZE..]);

        Ok(prob)
    }
}
