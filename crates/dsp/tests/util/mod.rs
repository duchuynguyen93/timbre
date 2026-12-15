#![allow(dead_code)]
//! Tiện ích test: tín hiệu tổng hợp, YIN, phổ.

use realfft::RealFftPlanner;
use std::f32::consts::TAU;
use timbre_dsp::internals::{Biquad, Butter4, Coef};
use timbre_dsp::{ChainCommand, ChainParams, LatencyMode, VoiceChain};

pub const SR: f32 = 48_000.0;

/// Xorshift đơn giản cho tín hiệu test.
pub struct TestRng(pub u64);
impl TestRng {
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

fn resonator(f: f32, bw: f32) -> (f32, f32, f32) {
    let r = (-std::f32::consts::PI * bw / SR).exp();
    let a1 = -2.0 * r * (TAU * f / SR).cos();
    let a2 = r * r;
    (1.0 - r, a1, a2)
}

/// Giọng hữu thanh tổng hợp: xung f0 qua các formant (cộng hưởng song song).
pub fn voiced(f0: f32, seconds: f32, formants: &[(f32, f32, f32)]) -> Vec<f32> {
    let n = (seconds * SR) as usize;
    let res: Vec<_> = formants
        .iter()
        .map(|&(f, bw, _)| resonator(f, bw))
        .collect();
    let mut st = vec![(0.0f32, 0.0f32); res.len()];
    let period = SR / f0;
    let mut next_pulse = 0.0f32;
    let mut out = vec![0.0; n];
    for (i, o) in out.iter_mut().enumerate() {
        let mut x = 0.0;
        if i as f32 >= next_pulse {
            x = 1.0;
            next_pulse += period;
        }
        let mut y = 0.0;
        for (k, &(g, a1, a2)) in res.iter().enumerate() {
            let s = g * x - a1 * st[k].0 - a2 * st[k].1;
            st[k].1 = st[k].0;
            st[k].0 = s;
            y += s * formants[k].2;
        }
        *o = y;
    }
    normalise_peak(&mut out, 0.4);
    out
}

/// Ba formant 700/1200/2600 Hz như plan.
pub fn vowel(f0: f32, seconds: f32) -> Vec<f32> {
    voiced(
        f0,
        seconds,
        &[
            (700.0, 90.0, 1.0),
            (1200.0, 110.0, 0.6),
            (2600.0, 160.0, 0.35),
        ],
    )
}

pub fn normalise_peak(x: &mut [f32], peak: f32) {
    let m = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if m > 0.0 {
        for v in x {
            *v *= peak / m;
        }
    }
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-12).log10()
}

/// Giọng băng rộng: hữu thanh có formant cao + phụ âm xát (nhiễu 3–12 kHz) theo âm tiết.
pub fn wideband_speech(seconds: f32) -> Vec<f32> {
    let mut v = voiced(
        140.0,
        seconds,
        &[
            (700.0, 90.0, 1.0),
            (1200.0, 110.0, 0.6),
            (2600.0, 160.0, 0.4),
            (3600.0, 200.0, 0.25),
            (4800.0, 300.0, 0.12),
        ],
    );
    let mut rng = TestRng(0x1234_5678);
    let mut hp = Butter4::highpass(3000.0);
    for (i, s) in v.iter_mut().enumerate() {
        let t = i as f32 / SR;
        // âm tiết 3 Hz: nửa đầu hữu thanh, nửa sau xát
        let ph = (t * 3.0).fract();
        let syl = if ph < 0.6 { 1.0 } else { 0.0 };
        let fric = if ph >= 0.6 { 1.0 } else { 0.0 };
        let noise = hp.process(rng.next()) * 0.35;
        *s = *s * syl * 1.0 + noise * fric;
    }
    v
}

/// Lọc thấp Butterworth bậc 8 tại fc (hai tầng bậc 4); `times` lần chồng.
pub fn lowpass8(x: &[f32], fc: f32, times: usize) -> Vec<f32> {
    let mut y = x.to_vec();
    for _ in 0..times {
        let mut a = Butter4::lowpass(fc);
        let mut b = Butter4::lowpass(fc);
        for s in y.iter_mut() {
            *s = b.process(a.process(*s));
        }
    }
    y
}

pub fn peaking(x: &mut [f32], fc: f32, q: f32, db: f32) {
    let mut b = Biquad::new(Coef::peaking(fc, q, db));
    for s in x.iter_mut() {
        *s = b.process(*s);
    }
}

/// Chạy chain trên tín hiệu theo khối; trả về tín hiệu ra (cùng độ dài).
pub fn run_chain(chain: &mut VoiceChain, input: &[f32], block: usize) -> Vec<f32> {
    let mut out = input.to_vec();
    for c in out.chunks_mut(block) {
        chain.process(c);
    }
    out
}

pub fn new_chain(params: ChainParams) -> VoiceChain {
    let mut c = VoiceChain::new(LatencyMode::Balanced);
    c.command(ChainCommand::SetParams(params));
    c
}

/// YIN: trung vị f0 trên các khung 2048 mẫu có tiếng.
pub fn yin_median(x: &[f32]) -> f32 {
    let mut f0s = yin_track(x);
    assert!(
        f0s.len() >= 3,
        "YIN không tìm thấy f0 ({} khung)",
        f0s.len()
    );
    f0s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    f0s[f0s.len() / 2]
}

/// YIN: f0 của từng khung 2048 mẫu có tiếng, bước 1024.
pub fn yin_track(x: &[f32]) -> Vec<f32> {
    const W: usize = 2048;
    const TAU_MIN: usize = 40;
    const TAU_MAX: usize = 800;
    let mut f0s = Vec::new();
    let mut start = 0;
    while start + W + TAU_MAX < x.len() {
        let seg = &x[start..start + W + TAU_MAX];
        if rms(&seg[..W]) > 0.01 {
            let mut d = vec![0.0f32; TAU_MAX + 1];
            for tau in 1..=TAU_MAX {
                let mut s = 0.0;
                for j in 0..W {
                    let diff = seg[j] - seg[j + tau];
                    s += diff * diff;
                }
                d[tau] = s;
            }
            let mut cum = vec![1.0f32; TAU_MAX + 1];
            let mut run = 0.0;
            for tau in 1..=TAU_MAX {
                run += d[tau];
                cum[tau] = if run > 0.0 {
                    d[tau] * tau as f32 / run
                } else {
                    1.0
                };
            }
            let mut best = None;
            let mut tau = TAU_MIN;
            while tau < TAU_MAX {
                if cum[tau] < 0.3 {
                    while tau + 1 < TAU_MAX && cum[tau + 1] < cum[tau] {
                        tau += 1;
                    }
                    best = Some(tau);
                    break;
                }
                tau += 1;
            }
            if let Some(t) = best {
                // nội suy parabol
                let (a, b, c) = (cum[t - 1], cum[t], cum[t + 1]);
                let den = a - 2.0 * b + c;
                let off = if den.abs() > 1e-9 {
                    0.5 * (a - c) / den
                } else {
                    0.0
                };
                f0s.push(SR / (t as f32 + off));
            }
        }
        start += 1024;
    }
    f0s
}

/// Phổ công suất trung bình (Welch, Hann, 4096 điểm).
pub fn power_spectrum(x: &[f32]) -> Vec<f32> {
    const N: usize = 4096;
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N);
    let mut spec = fft.make_output_vec();
    let mut acc = vec![0.0f32; N / 2 + 1];
    let mut frames = 0;
    let win: Vec<f32> = (0..N)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
        .collect();
    let mut s = 0;
    while s + N <= x.len() {
        let mut fr: Vec<f32> = x[s..s + N].iter().zip(&win).map(|(a, w)| a * w).collect();
        fft.process(&mut fr, &mut spec).unwrap();
        for (a, c) in acc.iter_mut().zip(&spec) {
            *a += c.norm_sqr();
        }
        frames += 1;
        s += N / 2;
    }
    for a in &mut acc {
        *a /= frames.max(1) as f32;
    }
    acc
}

/// Năng lượng trong [lo, hi] Hz từ phổ công suất.
pub fn band_energy(spec: &[f32], lo: f32, hi: f32) -> f32 {
    let bin = SR / 4096.0;
    let (a, b) = ((lo / bin) as usize, (hi / bin) as usize);
    spec[a..=b.min(spec.len() - 1)].iter().sum()
}

/// Trọng tâm phổ (Hz) trong [lo, hi].
pub fn centroid(spec: &[f32], lo: f32, hi: f32) -> f32 {
    let bin = SR / 4096.0;
    let (a, b) = ((lo / bin) as usize, (hi / bin) as usize);
    let (mut num, mut den) = (0.0, 0.0);
    for (k, &p) in spec.iter().enumerate().take(b + 1).skip(a) {
        num += k as f32 * bin * p;
        den += p;
    }
    num / den.max(1e-20)
}
