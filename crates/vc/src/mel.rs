//! Tiền xử lý + giải mã cho RMVPE ONNX (`rmvpe.onnx` của RVC nhận mel [1,128,T], không nhận âm thanh).
//! Hằng số theo `infer/rmvpe.py` của RVC: sr 16 kHz, n_fft = win = 1024, hop 160, 128 mel, fmin 30,
//! fmax 8000, htk, chuẩn hoá slaney, log(clamp(mel,1e-5)); T phải là bội của 32.

use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

pub const SR: u32 = 16_000;
pub const N_FFT: usize = 1024;
pub const HOP: usize = 160;
pub const N_MELS: usize = 128;
const FMIN: f32 = 30.0;
const FMAX: f32 = 8000.0;
const BINS: usize = N_FFT / 2 + 1;

fn hz_to_mel_htk(f: f64) -> f64 {
    2595.0 * (1.0 + f / 700.0).log10()
}
fn mel_to_hz_htk(m: f64) -> f64 {
    700.0 * (10f64.powf(m / 2595.0) - 1.0)
}

/// Bộ lọc mel như `librosa.filters.mel(htk=True)` (norm slaney), dạng [N_MELS][BINS] trải phẳng.
fn mel_basis() -> Vec<f32> {
    let (lo, hi) = (hz_to_mel_htk(FMIN as f64), hz_to_mel_htk(FMAX as f64));
    let pts: Vec<f64> = (0..N_MELS + 2)
        .map(|i| mel_to_hz_htk(lo + (hi - lo) * i as f64 / (N_MELS + 1) as f64))
        .collect();
    let mut w = vec![0f32; N_MELS * BINS];
    for m in 0..N_MELS {
        let enorm = 2.0 / (pts[m + 2] - pts[m]);
        for k in 0..BINS {
            let f = k as f64 * SR as f64 / N_FFT as f64;
            let lower = (f - pts[m]) / (pts[m + 1] - pts[m]);
            let upper = (pts[m + 2] - f) / (pts[m + 2] - pts[m + 1]);
            w[m * BINS + k] = (lower.min(upper).max(0.0) * enorm) as f32;
        }
    }
    w
}

pub struct MelFrontEnd {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    basis: Vec<f32>,
    scratch: Vec<Complex<f32>>,
    spec: Vec<Complex<f32>>,
    frame: Vec<f32>,
    mag: Vec<f32>,
}

impl Default for MelFrontEnd {
    fn default() -> Self {
        Self::new()
    }
}

impl MelFrontEnd {
    pub fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N_FFT);
        // hann "tuần hoàn" như torch.hann_window.
        let window = (0..N_FFT)
            .map(|n| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * n as f32 / N_FFT as f32).cos())
            .collect();
        let scratch = fft.make_scratch_vec();
        let spec = fft.make_output_vec();
        Self {
            fft,
            window,
            basis: mel_basis(),
            scratch,
            spec,
            frame: vec![0.0; N_FFT],
            mag: vec![0.0; BINS],
        }
    }

    /// Số khung của `n` mẫu (center=True).
    pub fn frames_for(n: usize) -> usize {
        n / HOP + 1
    }

    /// Log-mel `[N_MELS][frames_padded]` (trải phẳng theo hàng mel), `frames_padded` = bội 32 ≥ số khung,
    /// phần đệm = 0 như `F.pad(mel, ..., "constant")`. Trả về (dữ liệu, số khung thật, số khung đã đệm).
    #[expect(
        clippy::expect_used,
        reason = "frame/spec/scratch dựng sẵn đúng N_FFT nên FFT không thể báo sai độ dài"
    )]
    pub fn log_mel(&mut self, audio: &[f32]) -> (Vec<f32>, usize, usize) {
        let frames = Self::frames_for(audio.len());
        let padded = frames.div_ceil(32) * 32;
        let mut out = vec![0f32; N_MELS * padded];
        let pad = N_FFT / 2;
        let n = audio.len() as isize;
        // phản xạ biên (torch.stft center=True, pad_mode="reflect").
        let at = |i: isize| -> f32 {
            let mut j = i;
            if j < 0 {
                j = -j;
            }
            if j >= n {
                j = 2 * (n - 1) - j;
            }
            audio
                .get(j.clamp(0, (n - 1).max(0)) as usize)
                .copied()
                .unwrap_or(0.0)
        };
        for f in 0..frames {
            let start = (f * HOP) as isize - pad as isize;
            for k in 0..N_FFT {
                self.frame[k] = at(start + k as isize) * self.window[k];
            }
            self.fft
                .process_with_scratch(&mut self.frame, &mut self.spec, &mut self.scratch)
                .expect("fft");
            for (m, c) in self.mag.iter_mut().zip(&self.spec) {
                *m = (c.re * c.re + c.im * c.im).sqrt();
            }
            for m in 0..N_MELS {
                let row = &self.basis[m * BINS..(m + 1) * BINS];
                let v: f32 = row.iter().zip(&self.mag).map(|(a, b)| a * b).sum();
                out[m * padded + f] = v.max(1e-5).ln();
            }
        }
        (out, frames, padded)
    }
}

/// Salience [frames][360] → f0 (Hz), 0 = vô thanh. Giống `RMVPE.to_local_average_cents` + `decode`.
pub fn decode_salience(sal: &[f32], frames: usize, thred: f32) -> Vec<f32> {
    const BINS_OUT: usize = 360;
    let cents = |i: isize| -> f32 {
        // cents_mapping của RVC được đệm 4 số 0 mỗi đầu.
        if (0..BINS_OUT as isize).contains(&i) {
            20.0 * i as f32 + 1_997.379_4
        } else {
            0.0
        }
    };
    (0..frames)
        .map(|t| {
            let row = &sal[t * BINS_OUT..(t + 1) * BINS_OUT];
            let (mut c, mut mx) = (0usize, f32::MIN);
            for (i, &v) in row.iter().enumerate() {
                if v > mx {
                    mx = v;
                    c = i;
                }
            }
            if mx <= thred {
                return 0.0;
            }
            let (mut ps, mut ws) = (0f32, 0f32);
            for i in c as isize - 4..=c as isize + 4 {
                let s = if (0..BINS_OUT as isize).contains(&i) {
                    row[i as usize]
                } else {
                    0.0
                };
                ps += s * cents(i);
                ws += s;
            }
            10.0 * 2f32.powf(ps / ws / 1200.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_and_padding() {
        let mut fe = MelFrontEnd::new();
        let (m, frames, padded) = fe.log_mel(&vec![0.0; 3200]);
        assert_eq!(frames, 21);
        assert_eq!(padded, 32);
        assert_eq!(m.len(), N_MELS * 32);
        // im lặng → log(1e-5) ở khung thật, 0 ở phần đệm.
        assert!((m[0] - 1e-5f32.ln()).abs() < 1e-4);
        assert_eq!(m[31], 0.0);
    }

    #[test]
    fn sine_lights_the_right_mel_band() {
        let x: Vec<f32> = (0..16_000)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 16_000.0).sin())
            .collect();
        let (m, _, padded) = MelFrontEnd::new().log_mel(&x);
        let col = |f: usize| (0..N_MELS).map(|k| m[k * padded + f]).collect::<Vec<_>>();
        let c = col(40);
        let best = c
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        // 1 kHz: mel htk(1000)≈1000, mel(30)≈45, mel(8000)≈2840 → band ≈ (1000-45)/(2840-45)*129 ≈ 44
        assert!((41..=47).contains(&best), "band {best}");
    }

    #[test]
    fn decode_peak_to_f0() {
        // Đỉnh ở bin 200 → cents = 20*200+1997.38 = 5997.38 → f0 = 10*2^(cents/1200) ≈ 319.8 Hz.
        let mut sal = vec![0f32; 360];
        sal[200] = 1.0;
        let f = decode_salience(&sal, 1, 0.03);
        assert!((f[0] - 10.0 * 2f32.powf(5_997.379_4 / 1200.0)).abs() < 0.5);
        assert!((f[0] - 319.8).abs() < 1.0, "{}", f[0]);
        // dưới ngưỡng → 0
        sal[200] = 0.02;
        assert_eq!(decode_salience(&sal, 1, 0.03)[0], 0.0);
    }
}
