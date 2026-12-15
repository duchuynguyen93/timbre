//! Hiệu chỉnh mic: đo phổ 7 băng octave trên khung có tiếng, ra 7 gain EQ.

use crate::biquad::{Biquad, Coef};
use crate::clearmic::{BAND_HZ, NO_BWE_HZ};
use crate::status::{CalibrationShared, CalibrationState};
use crate::util::SR;

/// Phổ giọng nói dài hạn tham chiếu (dB tương đối) theo từng băng octave.
const REFERENCE_DB: [f32; 7] = [-4.0, 0.0, -1.0, -6.0, -10.0, -13.0, -17.0];
/// Độ mạnh hiệu chỉnh và giới hạn gain.
const STRENGTH: f32 = 0.7;
const MAX_GAIN_DB: f32 = 6.0;
/// Cần ít nhất ngần này giây có tiếng mới tin kết quả.
const MIN_VOICED_S: f32 = 0.5;

pub struct Calibrator {
    bands: [Biquad; 7],
    energy: [f32; 7],
    voiced: u64,
    elapsed: u64,
    target: u64,
    running: bool,
}

impl Calibrator {
    pub fn new() -> Self {
        Self {
            bands: std::array::from_fn(|i| {
                Biquad::new(Coef::bandpass(BAND_HZ[i], std::f32::consts::SQRT_2))
            }),
            energy: [0.0; 7],
            voiced: 0,
            elapsed: 0,
            target: 0,
            running: false,
        }
    }

    pub fn start(&mut self, seconds: f32, shared: &CalibrationShared) {
        self.energy = [0.0; 7];
        self.voiced = 0;
        self.elapsed = 0;
        self.target = ((seconds.max(0.5)) * SR) as u64;
        self.running = true;
        shared.set_progress(0.0);
        shared.set_state(CalibrationState::Running);
    }

    pub fn cancel(&mut self, shared: &CalibrationShared) {
        self.running = false;
        shared.set_progress(0.0);
        shared.set_state(CalibrationState::Idle);
    }

    /// `buf` là tín hiệu sau lọc ồn; `vad` xác suất tiếng nói; `fc` tần số cắt (0 = băng đầy đủ).
    pub fn process(&mut self, buf: &[f32], vad: f32, fc: f32, shared: &CalibrationShared) {
        if !self.running {
            return;
        }
        let voiced = vad > 0.5;
        if voiced {
            for &x in buf {
                for (b, e) in self.bands.iter_mut().zip(&mut self.energy) {
                    let y = b.process(x);
                    *e += y * y;
                }
            }
            self.voiced += buf.len() as u64;
        } else {
            // Giữ trạng thái bộ lọc liên tục, không cộng năng lượng.
            for &x in buf {
                for b in &mut self.bands {
                    b.process(x);
                }
            }
        }
        self.elapsed += buf.len() as u64;
        shared.set_progress((self.elapsed as f32 / self.target as f32).min(1.0));
        if self.elapsed >= self.target {
            self.running = false;
            if (self.voiced as f32) < MIN_VOICED_S * SR {
                shared.set_state(CalibrationState::Failed);
            } else {
                shared.set_gains(&compute_gains(&self.energy, self.voiced, fc));
                shared.set_state(CalibrationState::Done);
            }
        }
    }
}

/// Từ năng lượng 7 băng ra gain dB (băng ≥ fc → 0).
pub fn compute_gains(energy: &[f32; 7], voiced: u64, fc: f32) -> [f32; 7] {
    let limit = if fc > 0.0 && fc < NO_BWE_HZ {
        fc
    } else {
        f32::INFINITY
    };
    let usable: [bool; 7] = std::array::from_fn(|i| BAND_HZ[i] < limit);
    let n = voiced.max(1) as f32;
    let meas: [f32; 7] = std::array::from_fn(|i| 10.0 * (energy[i] / n + 1e-12).log10());

    let mean = |v: &[f32; 7]| {
        let (s, c) = (0..7)
            .filter(|&i| usable[i])
            .fold((0.0, 0), |(s, c), i| (s + v[i], c + 1));
        if c == 0 { 0.0 } else { s / c as f32 }
    };
    let (m_mean, r_mean) = (mean(&meas), mean(&REFERENCE_DB));

    let raw: [f32; 7] = std::array::from_fn(|i| {
        if usable[i] {
            (((REFERENCE_DB[i] - r_mean) - (meas[i] - m_mean)) * STRENGTH)
                .clamp(-MAX_GAIN_DB, MAX_GAIN_DB)
        } else {
            0.0
        }
    });
    // Làm mượt với hàng xóm (chỉ trong các băng dùng được).
    std::array::from_fn(|i| {
        if !usable[i] {
            return 0.0;
        }
        let l = if i > 0 && usable[i - 1] {
            raw[i - 1]
        } else {
            raw[i]
        };
        let r = if i < 6 && usable[i + 1] {
            raw[i + 1]
        } else {
            raw[i]
        };
        (0.25 * l + 0.5 * raw[i] + 0.25 * r).clamp(-MAX_GAIN_DB, MAX_GAIN_DB)
    })
}
