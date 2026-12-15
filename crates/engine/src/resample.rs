//! Fixed-ratio mono resamplers on top of rubato's sinc resampler. Every buffer is allocated at
//! construction; `feed` / `render` never allocate.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Async, FixedAsync, Resampler, SincInterpolationParameters, WindowFunction};

use crate::error::EngineError;

/// Chunk length: about 5 ms at the relevant rate.
fn chunk_frames(rate: u32) -> usize {
    (rate as usize / 200).max(16)
}

fn make_sinc(ratio: f64, chunk: usize, fixed: FixedAsync) -> Result<Async<f32>, EngineError> {
    let params = SincInterpolationParameters::new(128, WindowFunction::BlackmanHarris2);
    Async::<f32>::new_sinc(ratio, 1.0, &params, chunk, 1, fixed)
        .map_err(|e| EngineError::Resampler(e.to_string()))
}

/// Streaming `rate_in` -> `rate_out` converter fed with arbitrary-length slices; output is handed
/// to a callback in pieces.
pub struct MonoResampler {
    inner: Async<f32>,
    pending: Vec<f32>,
    filled: usize,
    out: Vec<f32>,
}

impl MonoResampler {
    pub fn new(rate_in: u32, rate_out: u32) -> Result<Self, EngineError> {
        let chunk = chunk_frames(rate_in);
        let inner = make_sinc(
            f64::from(rate_out) / f64::from(rate_in),
            chunk,
            FixedAsync::Input,
        )?;
        let out = vec![0.0; inner.output_frames_max()];
        Ok(Self {
            inner,
            pending: vec![0.0; chunk],
            filled: 0,
            out,
        })
    }

    /// Group delay in output frames.
    pub fn delay_frames(&self) -> usize {
        self.inner.output_delay()
    }

    /// Consumes `input`, calling `emit` with every block of resampled output that becomes ready.
    pub fn feed(&mut self, mut input: &[f32], mut emit: impl FnMut(&[f32])) {
        while !input.is_empty() {
            let need = self.inner.input_frames_next();
            let take = (need - self.filled).min(input.len());
            self.pending[self.filled..self.filled + take].copy_from_slice(&input[..take]);
            self.filled += take;
            input = &input[take..];
            if self.filled < need {
                break;
            }
            self.filled = 0;
            let out_cap = self.out.len();
            let nout = {
                let Ok(inp) = InterleavedSlice::new(&self.pending[..need], 1, need) else {
                    continue;
                };
                let Ok(mut outp) = InterleavedSlice::new_mut(&mut self.out, 1, out_cap) else {
                    continue;
                };
                match self.inner.process_into_buffer(&inp, &mut outp, None) {
                    Ok((_, nout)) => nout,
                    Err(_) => 0,
                }
            };
            if nout > 0 {
                emit(&self.out[..nout]);
            }
        }
    }
}

/// Pull-style converter `48 kHz -> device rate`: the caller asks for output frames and supplies
/// input through a fetch callback.
pub struct PullResampler {
    inner: Async<f32>,
    in_buf: Vec<f32>,
    stage: Vec<f32>,
    stage_pos: usize,
    stage_len: usize,
}

impl PullResampler {
    pub fn new(rate_in: u32, rate_out: u32) -> Result<Self, EngineError> {
        let chunk = chunk_frames(rate_out);
        let inner = make_sinc(
            f64::from(rate_out) / f64::from(rate_in),
            chunk,
            FixedAsync::Output,
        )?;
        let in_buf = vec![0.0; inner.input_frames_max()];
        let stage = vec![0.0; inner.output_frames_max()];
        Ok(Self {
            inner,
            in_buf,
            stage,
            stage_pos: 0,
            stage_len: 0,
        })
    }

    /// Group delay in output frames.
    pub fn delay_frames(&self) -> usize {
        self.inner.output_delay()
    }

    pub fn reset(&mut self) {
        self.inner.reset();
        self.stage_pos = 0;
        self.stage_len = 0;
    }

    /// Fills `out`. `fetch` must fill the whole slice it is given and return `true`, or return
    /// `false` when the source is dry; then the rest of `out` is zeroed and `false` is returned.
    pub fn render(&mut self, out: &mut [f32], mut fetch: impl FnMut(&mut [f32]) -> bool) -> bool {
        let mut written = 0;
        while written < out.len() {
            if self.stage_pos == self.stage_len {
                let need = self.inner.input_frames_next();
                if !fetch(&mut self.in_buf[..need]) {
                    out[written..].fill(0.0);
                    return false;
                }
                let stage_cap = self.stage.len();
                let produced = {
                    let Ok(inp) = InterleavedSlice::new(&self.in_buf[..need], 1, need) else {
                        out[written..].fill(0.0);
                        return false;
                    };
                    let Ok(mut outp) = InterleavedSlice::new_mut(&mut self.stage, 1, stage_cap)
                    else {
                        out[written..].fill(0.0);
                        return false;
                    };
                    match self.inner.process_into_buffer(&inp, &mut outp, None) {
                        Ok((_, nout)) => nout,
                        Err(_) => 0,
                    }
                };
                self.stage_pos = 0;
                self.stage_len = produced;
                if produced == 0 {
                    out[written..].fill(0.0);
                    return false;
                }
            }
            let k = (out.len() - written).min(self.stage_len - self.stage_pos);
            out[written..written + k]
                .copy_from_slice(&self.stage[self.stage_pos..self.stage_pos + k]);
            self.stage_pos += k;
            written += k;
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod test_util {
    /// Magnitude spectrum (Hann window) of a power-of-two sized block. Returns `n / 2` bins.
    pub fn spectrum(x: &[f32]) -> Vec<f64> {
        let n = x.len();
        assert!(n.is_power_of_two());
        let mut re: Vec<f64> = x
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos();
                f64::from(v) * w
            })
            .collect();
        let mut im = vec![0.0f64; n];
        // Bit reversal.
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let ang = -2.0 * std::f64::consts::PI / len as f64;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                    let (a, b) = (start + k, start + k + len / 2);
                    let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len <<= 1;
        }
        (0..n / 2).map(|i| re[i].hypot(im[i])).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test_util::spectrum;
    use super::*;

    fn run_upsample(rate_in: u32, seconds: f64) -> Vec<f32> {
        let n = (f64::from(rate_in) * seconds) as usize;
        let input: Vec<f32> = (0..n)
            .map(|i| {
                (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / f64::from(rate_in)).sin() as f32
                    * 0.5
            })
            .collect();
        let mut r = MonoResampler::new(rate_in, 48_000).unwrap();
        let mut out = Vec::new();
        // Awkward callback sizes on purpose.
        for chunk in input.chunks(333) {
            r.feed(chunk, |o| out.extend_from_slice(o));
        }
        out
    }

    fn check_upsample(rate_in: u32) {
        let out = run_upsample(rate_in, 2.0);
        assert!(out.len() > 90_000, "len {}", out.len());
        // Skip the start-up transient, analyse a power-of-two block.
        let n = 32_768;
        let block = &out[8_000..8_000 + n];
        let spec = spectrum(block);
        let bin_hz = 48_000.0 / n as f64;
        let peak_bin = spec
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        let peak_hz = peak_bin as f64 * bin_hz;
        assert!(
            (peak_hz - 1000.0).abs() < 2.0 * bin_hz,
            "peak at {peak_hz} Hz"
        );
        let nyq_in = f64::from(rate_in) / 2.0;
        let above: f64 = spec
            .iter()
            .enumerate()
            .filter(|(i, _)| *i as f64 * bin_hz > nyq_in)
            .map(|(_, m)| m * m)
            .sum();
        let total: f64 = spec.iter().map(|m| m * m).sum();
        let db = 10.0 * (above / total).log10();
        assert!(
            db < -40.0,
            "{rate_in} Hz: energy above {nyq_in} Hz is {db:.1} dB"
        );
    }

    #[test]
    fn upsample_8k_is_clean() {
        check_upsample(8_000);
    }

    #[test]
    fn upsample_16k_is_clean() {
        check_upsample(16_000);
    }

    #[test]
    fn rate_44k1_gives_right_length() {
        let out = run_upsample(44_100, 2.0);
        let expect = 96_000.0;
        assert!(
            (out.len() as f64 - expect).abs() < 400.0,
            "len {}",
            out.len()
        );
    }

    #[test]
    fn pull_resampler_streams_a_sine() {
        // 48 kHz source -> 44.1 kHz device.
        let mut pos = 0usize;
        let mut r = PullResampler::new(48_000, 44_100).unwrap();
        let mut out = Vec::new();
        let mut buf = vec![0.0f32; 441];
        for _ in 0..200 {
            let ok = r.render(&mut buf, |dst| {
                for d in dst.iter_mut() {
                    *d = (2.0 * std::f64::consts::PI * 1000.0 * pos as f64 / 48_000.0).sin() as f32;
                    pos += 1;
                }
                true
            });
            assert!(ok);
            out.extend_from_slice(&buf);
        }
        let n = 32_768;
        let spec = spectrum(&out[2_000..2_000 + n]);
        let bin_hz = 44_100.0 / n as f64;
        let peak = spec
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0 as f64
            * bin_hz;
        assert!((peak - 1000.0).abs() < 2.0 * bin_hz, "peak at {peak}");
    }

    #[test]
    fn pull_resampler_reports_dry_source() {
        let mut r = PullResampler::new(48_000, 44_100).unwrap();
        let mut buf = vec![1.0f32; 100];
        assert!(!r.render(&mut buf, |_| false));
        assert!(buf.iter().all(|&v| v == 0.0));
    }
}
