//! Resample arbitrary-rate mono f32 audio to 16 kHz for the VAD + Whisper.
//!
//! We use `rubato::SincFixedIn` because the input chunk size from cpal is
//! variable but the *ratio* (in_rate / 16000) is fixed. `SincFixedIn` lets
//! us feed any number of input samples and pull back the resampled output
//! buffer per call. Quality is "Cubic" — fast, audibly fine for STT.

use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

use crate::{CoreError, Result};

pub const TARGET_RATE: u32 = 16_000;

pub struct Resampler16k {
    inner: SincFixedIn<f32>,
    in_rate: u32,
    /// Pending input samples buffered when the source pushes fewer than
    /// `inner.input_frames_next()` at a time.
    leftover: Vec<f32>,
}

impl Resampler16k {
    pub fn new(in_rate: u32) -> Result<Self> {
        if in_rate == TARGET_RATE {
            // Caller can short-circuit; we still expose a no-op resampler so
            // the pipeline shape stays uniform.
        }
        let params = SincInterpolationParameters {
            sinc_len: 128,
            f_cutoff: 0.95,
            interpolation: SincInterpolationType::Cubic,
            oversampling_factor: 128,
            window: WindowFunction::BlackmanHarris2,
        };
        let inner = SincFixedIn::<f32>::new(
            TARGET_RATE as f64 / in_rate as f64,
            2.0, // max_resample_ratio_relative
            params,
            1024, // chunk_size
            1,    // channels (mono)
        )
        .map_err(|e| CoreError::Audio(format!("rubato new: {e}")))?;
        Ok(Self {
            inner,
            in_rate,
            leftover: Vec::with_capacity(4096),
        })
    }

    pub fn in_rate(&self) -> u32 {
        self.in_rate
    }

    /// Feed mono f32 samples; returns all 16 kHz output produced this call.
    /// Buffers leftover input across calls.
    pub fn process(&mut self, samples: &[f32]) -> Result<Vec<f32>> {
        if self.in_rate == TARGET_RATE {
            return Ok(samples.to_vec());
        }

        self.leftover.extend_from_slice(samples);
        let chunk = self.inner.input_frames_next();
        let mut out: Vec<f32> = Vec::with_capacity(samples.len() / 2 + 8);

        while self.leftover.len() >= chunk {
            let input: &[f32] = &self.leftover[..chunk];
            let result = self
                .inner
                .process(&[input], None)
                .map_err(|e| CoreError::Audio(format!("rubato process: {e}")))?;
            out.extend_from_slice(&result[0]);
            self.leftover.drain(..chunk);
        }
        Ok(out)
    }
}
