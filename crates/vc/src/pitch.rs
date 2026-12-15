//! f0: công thức pitch coarse của RVC, dịch bán cung, và YIN tự viết làm dự phòng cho RMVPE.

const F0_MIN: f32 = 50.0;
const F0_MAX: f32 = 1100.0;

fn hz_to_mel(f: f32) -> f32 {
    1127.0 * (1.0 + f / 700.0).ln()
}

/// f0 (Hz) → pitch coarse 1..=255 theo `infer/vc/pipeline.py` của RVC (f0 ≤ 0 → 1).
pub fn f0_to_coarse(f0: f32) -> i64 {
    let (lo, hi) = (hz_to_mel(F0_MIN), hz_to_mel(F0_MAX));
    let mel = hz_to_mel(f0.max(0.0));
    let mel = if mel > 0.0 {
        (mel - lo) * 254.0 / (hi - lo) + 1.0
    } else {
        mel
    };
    let mel = mel.clamp(1.0, 255.0);
    mel.round_ties_even() as i64
}

/// Nhân f0 với 2^(semitones/12); khung vô thanh (0) giữ nguyên.
pub fn shift_f0(f0: &mut [f32], semitones: f32) {
    let k = 2f32.powf(semitones / 12.0);
    for v in f0 {
        *v *= k;
    }
}

/// YIN đơn giản trên âm 16 kHz. Trả `n/hop + 1` khung, khung i căn giữa mẫu `i*hop` (như RMVPE center=True).
/// 0 = vô thanh. Chỉ dùng làm dự phòng/so sánh; RMVPE chính xác hơn với giọng nhiễu.
pub fn yin(audio: &[f32], sr: u32, hop: usize) -> Vec<f32> {
    const THRESH: f32 = 0.15;
    let tau_min = (sr as f32 / F0_MAX).floor() as usize;
    let tau_max = (sr as f32 / F0_MIN).ceil() as usize;
    let w = tau_max * 2; // cửa sổ tích luỹ
    let frames = audio.len() / hop + 1;
    let mut out = vec![0f32; frames];
    let mut d = vec![0f32; tau_max + 1];
    let mut cm = vec![0f32; tau_max + 1];
    for (fi, slot) in out.iter_mut().enumerate() {
        let centre = (fi * hop) as isize;
        let start = centre - (w / 2) as isize;
        let get = |i: isize| -> f32 {
            if i >= 0 && (i as usize) < audio.len() {
                audio[i as usize]
            } else {
                0.0
            }
        };
        let energy: f32 = (0..w as isize).map(|j| get(start + j).powi(2)).sum::<f32>() / w as f32;
        if energy < 1e-6 {
            continue;
        }
        for (tau, dv) in d.iter_mut().enumerate().skip(1) {
            let mut s = 0f32;
            for j in 0..w - tau_max {
                let a = get(start + j as isize);
                let b = get(start + (j + tau) as isize);
                s += (a - b) * (a - b);
            }
            *dv = s;
        }
        let mut run = 0f32;
        cm[0] = 1.0;
        for tau in 1..=tau_max {
            run += d[tau];
            cm[tau] = if run > 0.0 {
                d[tau] * tau as f32 / run
            } else {
                1.0
            };
        }
        let mut tau = tau_min.max(2);
        let mut found = 0usize;
        while tau < tau_max {
            if cm[tau] < THRESH {
                while tau + 1 < tau_max && cm[tau + 1] < cm[tau] {
                    tau += 1;
                }
                found = tau;
                break;
            }
            tau += 1;
        }
        if found == 0 {
            continue;
        }
        // Nội suy parabol quanh cực tiểu.
        let (a, b, c) = (cm[found - 1], cm[found], cm[(found + 1).min(tau_max)]);
        let den = a - 2.0 * b + c;
        let off = if den.abs() > 1e-9 {
            0.5 * (a - c) / den
        } else {
            0.0
        };
        *slot = sr as f32 / (found as f32 + off);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coarse_range_and_rounding() {
        assert_eq!(f0_to_coarse(0.0), 1);
        assert_eq!(f0_to_coarse(50.0), 1); // mel == f0_mel_min → (0)*… +1 = 1
        assert_eq!(f0_to_coarse(1100.0), 255);
        assert_eq!(f0_to_coarse(5000.0), 255);
        // 220 Hz: mel = 1127*ln(1+220/700)
        let (lo, hi) = (hz_to_mel(50.0), hz_to_mel(1100.0));
        let want = ((hz_to_mel(220.0) - lo) * 254.0 / (hi - lo) + 1.0).round() as i64;
        assert_eq!(f0_to_coarse(220.0), want);
        assert!((60..=110).contains(&want), "220 Hz → {want}");
    }

    #[test]
    fn coarse_is_monotonic() {
        let mut prev = 0;
        for hz in (50..1100).step_by(5) {
            let c = f0_to_coarse(hz as f32);
            assert!(c >= prev);
            prev = c;
        }
    }

    #[test]
    fn shift_octave() {
        let mut f = [100.0, 0.0, 220.0];
        shift_f0(&mut f, 12.0);
        assert!((f[0] - 200.0).abs() < 1e-3 && f[1] == 0.0 && (f[2] - 440.0).abs() < 1e-3);
    }

    #[test]
    fn yin_finds_sine() {
        let x: Vec<f32> = (0..16_000)
            .map(|i| (2.0 * std::f32::consts::PI * 200.0 * i as f32 / 16_000.0).sin() * 0.5)
            .collect();
        let f = yin(&x, 16_000, 160);
        assert_eq!(f.len(), 101);
        let mid = f[50];
        assert!((mid - 200.0).abs() < 2.0, "yin ra {mid}");
    }

    #[test]
    fn yin_silence_is_unvoiced() {
        assert!(yin(&vec![0.0; 3200], 16_000, 160).iter().all(|&v| v == 0.0));
    }
}
