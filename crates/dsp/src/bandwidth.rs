//! Dò băng thông thực của mic từ phổ dài hạn (LTAS) trên đoạn có tiếng.

use crate::util::SR;
use realfft::num_complex::Complex32;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

const N: usize = 2048;
const BINS: usize = N / 2 + 1;
/// Chu kỳ phân tích (~0.25 s).
const HOP: usize = 12_000;
/// Hằng số thời gian làm mượt LTAS ~5 s.
const TAU_S: f32 = 5.0;
const THRESH_DB: f32 = -45.0;
/// Cần ít nhất ngần này khung có tiếng mới công bố kết quả.
const MIN_FRAMES: u32 = 4;

pub struct BandwidthDetector {
    fft: Arc<dyn RealToComplex<f32>>,
    ring: Vec<f32>,
    wpos: usize,
    since: usize,
    window: Vec<f32>,
    frame: Vec<f32>,
    spec: Vec<Complex32>,
    scratch: Vec<Complex32>,
    ltas: Vec<f32>,
    smooth: Vec<f32>,
    frames: u32,
    cutoff: f32,
}

impl BandwidthDetector {
    pub fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N);
        let spec = fft.make_output_vec();
        let scratch = fft.make_scratch_vec();
        let window = (0..N)
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos())
            .collect();
        Self {
            fft,
            ring: vec![0.0; N],
            wpos: 0,
            since: 0,
            window,
            frame: vec![0.0; N],
            spec,
            scratch,
            ltas: vec![0.0; BINS],
            smooth: vec![0.0; BINS],
            frames: 0,
            cutoff: 0.0,
        }
    }

    /// Cutoff dò được (Hz); 0 nếu chưa đủ dữ liệu.
    pub fn cutoff_hz(&self) -> f32 {
        self.cutoff
    }

    /// Đưa một khối mẫu; `voiced` là hoạt động giọng nói hiện tại.
    pub fn push(&mut self, block: &[f32], voiced: bool) {
        for &x in block {
            self.ring[self.wpos] = x;
            self.wpos = (self.wpos + 1) % N;
            self.since += 1;
            if self.since >= HOP {
                self.since = 0;
                if voiced {
                    self.analyse();
                }
            }
        }
    }

    fn analyse(&mut self) {
        for i in 0..N {
            self.frame[i] = self.ring[(self.wpos + i) % N] * self.window[i];
        }
        if self
            .fft
            .process_with_scratch(&mut self.frame, &mut self.spec, &mut self.scratch)
            .is_err()
        {
            return;
        }
        let a = 1.0 - (-(HOP as f32) / (TAU_S * SR)).exp();
        let first = self.frames == 0;
        for (l, c) in self.ltas.iter_mut().zip(&self.spec) {
            let p = c.norm_sqr();
            *l = if first { p } else { *l + a * (p - *l) };
        }
        self.frames += 1;
        if self.frames >= MIN_FRAMES {
            self.update_cutoff();
        }
    }

    fn update_cutoff(&mut self) {
        let bin_hz = SR / N as f32;
        // Làm mượt theo tần số (±4 bin) để bin lẻ tẻ không đánh lừa.
        const H: usize = 4;
        for k in 0..BINS {
            let lo = k.saturating_sub(H);
            let hi = (k + H).min(BINS - 1);
            let s: f32 = self.ltas[lo..=hi].iter().sum();
            self.smooth[k] = s / (hi - lo + 1) as f32;
        }
        let k_lo = (300.0 / bin_hz) as usize;
        let k_hi = (3000.0 / bin_hz) as usize;
        let peak = self.smooth[k_lo..=k_hi]
            .iter()
            .fold(0.0f32, |m, &v| m.max(v));
        if peak <= 1e-20 {
            return;
        }
        let thr = peak * 10f32.powf(THRESH_DB / 10.0);
        let top = ((SR * 0.5 * 0.98) / bin_hz) as usize;
        let mut cut = k_hi as f32 * bin_hz;
        for k in (k_hi..=top).rev() {
            if self.smooth[k] > thr {
                cut = if k == top {
                    SR * 0.5
                } else {
                    k as f32 * bin_hz
                };
                break;
            }
        }
        self.cutoff = cut;
    }
}
