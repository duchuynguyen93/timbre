//! Chạy VoiceChain offline trên một đoạn tín hiệu 48 kHz mono.

use crate::resample::resample_mono;
use timbre_dsp::{ChainCommand, ChainParams, LatencyMode, SAMPLE_RATE, VoiceChain};

/// Mô phỏng mic Bluetooth: xuống `rate` rồi lên lại 48 kHz.
pub fn degrade(input: &[f32], rate: u32) -> Result<Vec<f32>, String> {
    let down = resample_mono(input, SAMPLE_RATE, rate)?;
    let mut up = resample_mono(&down, rate, SAMPLE_RATE)?;
    up.resize(input.len(), 0.0);
    Ok(up)
}

/// Xử lý qua chuỗi; đầu ra đã bỏ phần độ trễ nên cùng độ dài và khớp thời gian với đầu vào.
pub fn render(input: &[f32], params: ChainParams, mode: LatencyMode, source_rate: u32) -> Vec<f32> {
    let mut chain = VoiceChain::new(mode);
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
