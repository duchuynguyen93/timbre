//! Resample đa pha (windowed-sinc) theo tỉ lệ hữu tỉ. Không trạng thái: mỗi lần gọi xử lý nguyên một
//! cửa sổ, ngoài biên coi như 0. Độ trễ nhóm = nửa độ dài nhân (lọc pha tuyến tính, đã bù: mẫu ra n
//! ứng với đúng thời điểm n·from/to của đầu vào).

use std::f64::consts::PI;

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Số "zero-crossing" mỗi phía của nhân sinc (càng lớn càng sắc, càng tốn).
const ZERO_CROSSINGS: f64 = 10.0;

struct Table {
    /// Độ dài ra mỗi pha: `taps` hệ số, đầu vào lấy từ `i0 - half + 1 ..= i0 + half`.
    taps: usize,
    half: isize,
    l: u64,
    m: u64,
    w: Vec<f32>,
}

fn build(from: u32, to: u32) -> Table {
    let g = gcd(from as u64, to as u64);
    let (l, m) = (to as u64 / g, from as u64 / g);
    let scale = (to as f64 / from as f64).min(1.0);
    // Tần số cắt theo chu kỳ/mẫu đầu vào; chừa dải chuyển tiếp ~8% quanh Nyquist thấp hơn.
    let fc = 0.46 * scale;
    let hw = (ZERO_CROSSINGS / (2.0 * fc)).ceil();
    let half = hw as isize;
    let taps = (2 * half) as usize;
    let mut w = vec![0f32; taps * l as usize];
    for ph in 0..l as usize {
        let frac = ph as f64 / l as f64;
        let mut sum = 0.0;
        let row = &mut w[ph * taps..(ph + 1) * taps];
        for (j, slot) in row.iter_mut().enumerate() {
            let k = j as isize - half + 1; // vị trí tương đối so với i0
            let t = k as f64 - frac;
            let x = t / hw;
            let win = if x.abs() >= 1.0 {
                0.0
            } else {
                0.42 + 0.5 * (PI * x).cos() + 0.08 * (2.0 * PI * x).cos()
            };
            let a = 2.0 * fc * t;
            let sinc = if a.abs() < 1e-12 {
                1.0
            } else {
                (PI * a).sin() / (PI * a)
            };
            let v = 2.0 * fc * sinc * win;
            *slot = v as f32;
            sum += v;
        }
        // Chuẩn hoá độ lợi DC = 1 cho từng pha.
        for slot in row.iter_mut() {
            *slot = (*slot as f64 / sum) as f32;
        }
    }
    Table {
        taps,
        half,
        l,
        m,
        w,
    }
}

/// Đổi tốc độ lấy mẫu `from` → `to` (Hz). Số mẫu ra = `input.len() * to / from` (làm tròn xuống).
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return input.to_vec();
    }
    let t = build(from, to);
    let n_out = (input.len() as u64 * to as u64 / from as u64) as usize;
    let mut out = Vec::with_capacity(n_out);
    let len = input.len() as isize;
    for n in 0..n_out as u64 {
        let pos = n * t.m;
        let i0 = (pos / t.l) as isize;
        let ph = (pos % t.l) as usize;
        let row = &t.w[ph * t.taps..(ph + 1) * t.taps];
        let start = i0 - t.half + 1;
        let mut acc = 0f32;
        if start >= 0 && start + t.taps as isize <= len {
            let src = &input[start as usize..start as usize + t.taps];
            for (a, b) in row.iter().zip(src) {
                acc += a * b;
            }
        } else {
            for (j, a) in row.iter().enumerate() {
                let i = start + j as isize;
                if i >= 0 && i < len {
                    acc += a * input[i as usize];
                }
            }
        }
        out.push(acc);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, sr: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * f * i as f32 / sr as f32).sin())
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn length_ratio() {
        assert_eq!(resample(&vec![0.0; 4800], 48_000, 16_000).len(), 1600);
        assert_eq!(resample(&vec![0.0; 4000], 40_000, 48_000).len(), 4800);
    }

    #[test]
    fn down_keeps_in_band_sine() {
        let y = resample(&sine(1000.0, 48_000, 48_000), 48_000, 16_000);
        let want = sine(1000.0, 16_000, y.len());
        // Bỏ 200 mẫu mỗi đầu (biên), so sánh pha + biên độ.
        let err: f32 = (200..y.len() - 200)
            .map(|i| (y[i] - want[i]).abs())
            .fold(0.0, f32::max);
        assert!(err < 0.01, "sai lệch tối đa {err}");
    }

    #[test]
    fn down_rejects_out_of_band() {
        // 10 kHz ở 48 kHz phải bị chặn khi xuống 16 kHz (Nyquist 8 kHz), không gập phổ.
        let y = resample(&sine(10_000.0, 48_000, 48_000), 48_000, 16_000);
        assert!(rms(&y[200..y.len() - 200]) < 0.01);
    }

    #[test]
    fn up_40k_to_48k_keeps_sine() {
        let y = resample(&sine(3000.0, 40_000, 40_000), 40_000, 48_000);
        let want = sine(3000.0, 48_000, y.len());
        let err: f32 = (300..y.len() - 300)
            .map(|i| (y[i] - want[i]).abs())
            .fold(0.0, f32::max);
        assert!(err < 0.01, "sai lệch tối đa {err}");
    }

    #[test]
    fn dc_gain_is_one() {
        let y = resample(&vec![0.5; 9600], 48_000, 16_000);
        assert!((y[1000] - 0.5).abs() < 1e-4);
    }
}
