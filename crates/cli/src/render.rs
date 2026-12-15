//! Chạy VoiceChain offline trên một đoạn tín hiệu 48 kHz mono.

use crate::resample::resample_mono;
use timbre_dsp::{ChainCommand, ChainParams, DenoiseEngine, LatencyMode, SAMPLE_RATE, VoiceChain};

/// Mô phỏng mic Bluetooth: xuống `rate` rồi lên lại 48 kHz.
pub fn degrade(input: &[f32], rate: u32) -> Result<Vec<f32>, String> {
    let down = resample_mono(input, SAMPLE_RATE, rate)?;
    let mut up = resample_mono(&down, rate, SAMPLE_RATE)?;
    up.resize(input.len(), 0.0);
    Ok(up)
}

/// Xử lý qua chuỗi; đầu ra đã bỏ phần độ trễ nên cùng độ dài và khớp thời gian với đầu vào.
/// Strong chạy tất định ngay trong `process` (chế độ offline), không cần luồng nền.
pub fn render(
    input: &[f32],
    params: ChainParams,
    mode: LatencyMode,
    engine: DenoiseEngine,
    source_rate: u32,
) -> Vec<f32> {
    let mut chain = VoiceChain::with_denoise_offline(mode, engine);
    chain.set_source_rate(source_rate);
    chain.command(ChainCommand::SetParams(params));
    let lat = chain.latency_samples();
    let mut padded = Vec::with_capacity(input.len() + lat);
    padded.extend_from_slice(input);
    padded.resize(input.len() + lat, 0.0);
    for block in padded.chunks_mut(480) {
        chain.process(block);
    }
    padded.drain(..lat);
    padded
}

/// Trộn nhiễu tổng hợp (nửa trắng, nửa hồng/quạt) vào `input` sao cho công suất tiếng
/// (chỉ tính mẫu có tiếng) / công suất nhiễu = `snr_db`. Tất định.
pub fn add_noise(input: &[f32], snr_db: f32) -> Vec<f32> {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    };
    let (mut b0, mut b1, mut b2) = (0.0f32, 0.0f32, 0.0f32);
    let noise: Vec<f32> = (0..input.len())
        .map(|_| {
            let w = next();
            b0 = 0.99765 * b0 + w * 0.099046;
            b1 = 0.963 * b1 + w * 0.2965164;
            b2 = 0.57 * b2 + w * 1.0526913;
            0.5 * w + 0.5 * (b0 + b1 + b2 + w * 0.1848) * 0.3
        })
        .collect();
    let rms = |x: &mut dyn Iterator<Item = f32>| {
        let (s, n) = x.fold((0.0f64, 0usize), |(s, n), v| {
            (s + (v as f64).powi(2), n + 1)
        });
        (s / n.max(1) as f64).sqrt() as f32
    };
    let voice = rms(&mut input.iter().copied().filter(|v| v.abs() > 1e-3));
    let nz = rms(&mut noise.iter().copied());
    let g = voice / (nz.max(1e-9) * 10f32.powf(snr_db / 20.0));
    input.iter().zip(&noise).map(|(s, n)| s + g * n).collect()
}
