//! Số liệu nhanh của một file WAV.

use crate::wavio::read_wav;
use std::path::Path;
use timbre_dsp::internals::Butter4;

fn db(x: f64) -> f64 {
    20.0 * x.max(1e-12).log10()
}

pub fn run(path: &Path) -> Result<(), String> {
    let a = read_wav(path)?;
    let n = a.samples.len();
    let bad = a.samples.iter().filter(|v| !v.is_finite()).count();
    let peak = a.samples.iter().fold(
        0.0f32,
        |m, v| if v.is_finite() { m.max(v.abs()) } else { m },
    );
    let rms = (a
        .samples
        .iter()
        .filter(|v| v.is_finite())
        .map(|&v| (v as f64).powi(2))
        .sum::<f64>()
        / n.max(1) as f64)
        .sqrt();
    // Phần năng lượng trên 4 kHz so với tổng (chỉ có nghĩa khi rate ≥ 16 kHz).
    let hf = if a.rate >= 16_000 {
        let mut hp = Butter4::highpass(4000.0);
        let e: f64 = a
            .samples
            .iter()
            .map(|&v| (hp.process(v) as f64).powi(2))
            .sum();
        let t: f64 = a.samples.iter().map(|&v| (v as f64).powi(2)).sum();
        format!("{:.1} dB", 10.0 * (e / t.max(1e-20)).max(1e-12).log10())
    } else {
        "n/a".to_string()
    };
    println!(
        "{}: {} mẫu, {} Hz, {:.2} s | NaN/inf {} | peak {:.1} dBFS ({:.3}) | RMS {:.1} dBFS | >4 kHz {}",
        path.display(),
        n,
        a.rate,
        n as f64 / a.rate as f64,
        bad,
        db(peak as f64),
        peak,
        db(rms),
        hf
    );
    Ok(())
}
