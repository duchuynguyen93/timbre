//! Đo hệ số thời gian thực của VoiceChain ở preset nặng nhất.
//! `cargo run -p timbre-dsp --release --example bench_chain`
#![expect(clippy::print_stdout, reason = "bench in số đo ra terminal")]

use std::time::Instant;
use timbre_dsp::{
    BandSource, ChainCommand, ChainParams, ClearMicParams, DenoiseEngine, LatencyMode, VoiceChain,
};

fn main() {
    let seconds = 60usize;
    let n = seconds * 48_000;
    // Tín hiệu giống giọng: xung 130 Hz qua vài cộng hưởng + nhiễu nhẹ.
    let mut seed = 12345u32;
    let mut x = vec![0.0f32; n];
    let (mut s1, mut s2) = (0.0f32, 0.0f32);
    for (i, v) in x.iter_mut().enumerate() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = (seed >> 8) as f32 / (1 << 24) as f32 - 0.5;
        let pulse = if i % 369 == 0 { 1.0 } else { 0.0 };
        let y = 0.12 * pulse + 1.8 * s1 - 0.9 * s2;
        s2 = s1;
        s1 = y;
        *v = 0.5 * y + 0.01 * noise;
    }

    let heavy = ChainParams {
        denoise: true,
        denoise_mix: 1.0,
        clear: ClearMicParams {
            enabled: true,
            source: BandSource::Narrow4k,
            amount: 1.0,
            ..Default::default()
        },
        pitch_semitones: 6.0,
        formant_semitones: 2.5,
        jitter: 0.5,
        tremolo_depth: 0.3,
        breath: 0.3,
        robot_mix: 0.3,
        drive: 0.3,
        walkie: true,
        eq_low_db: 3.0,
        eq_mid_db: 3.0,
        eq_high_db: 3.0,
        reverb_mix: 0.4,
        reverb_size: 0.8,
        compress: 0.7,
        ..Default::default()
    };

    let configs = [
        (LatencyMode::Low, DenoiseEngine::Light),
        (LatencyMode::Balanced, DenoiseEngine::Light),
        (LatencyMode::Quality, DenoiseEngine::Light),
        (LatencyMode::Low, DenoiseEngine::Strong),
        (LatencyMode::Balanced, DenoiseEngine::Strong),
    ];
    for (mode, engine) in configs {
        // Strong chạy offline (chặn chờ luồng nền): thời gian đo gồm cả DeepFilterNet.
        let mut c = VoiceChain::with_denoise_offline(mode, engine);
        c.command(ChainCommand::SetParams(heavy));
        let mut buf = x.clone();
        let t = Instant::now();
        for chunk in buf.chunks_mut(480) {
            c.process(chunk);
        }
        let el = t.elapsed().as_secs_f64();
        let peak = buf.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        println!(
            "{mode:?}/{engine:?}: {seconds} s trong {el:.2} s -> hệ số realtime {:.3} (peak {peak:.2})",
            el / seconds as f64
        );
    }
}
