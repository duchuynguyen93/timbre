//! Đọc/ghi WAV: mọi định dạng → mono f32; ghi 16-bit.

use crate::resample::resample_mono;
use std::path::Path;
use timbre_dsp::SAMPLE_RATE;

pub struct Audio {
    pub samples: Vec<f32>,
    pub rate: u32,
}

/// Đọc WAV, downmix mono (trung bình các kênh), giữ nguyên rate.
pub fn read_wav(path: &Path) -> Result<Audio, String> {
    let mut r = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = r.spec();
    let ch = spec.channels.max(1) as usize;
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r
            .samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?,
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>()
                .map(|s| s.map(|v| v as f32 * scale))
                .collect::<Result<_, _>>()
                .map_err(|e| e.to_string())?
        }
    };
    let samples = interleaved
        .chunks(ch)
        .map(|f| f.iter().sum::<f32>() / ch as f32)
        .collect();
    Ok(Audio {
        samples,
        rate: spec.sample_rate,
    })
}

/// Đọc và đưa về 48 kHz mono.
pub fn read_48k(path: &Path) -> Result<Vec<f32>, String> {
    let a = read_wav(path)?;
    resample_mono(&a.samples, a.rate, SAMPLE_RATE)
}

/// Ghi WAV 16-bit mono 48 kHz (kẹp ±1).
pub fn write_wav(path: &Path, samples: &[f32]) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w =
        hound::WavWriter::create(path, spec).map_err(|e| format!("{}: {e}", path.display()))?;
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        w.write_sample(v).map_err(|e| e.to_string())?;
    }
    w.finalize().map_err(|e| e.to_string())
}
