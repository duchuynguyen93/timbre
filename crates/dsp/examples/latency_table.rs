//! In độ trễ Stretch (input + output) cho các cấu hình block/interval.
#![expect(clippy::print_stdout, reason = "example in bảng ra terminal")]

use timbre_dsp::{DenoiseEngine, LatencyMode, VoiceChain};
use timbre_stretch::Stretch;

fn main() {
    let sr = 48_000.0f32;
    println!("{:<22} {:>8} {:>8}", "cấu hình", "mẫu", "ms");
    let ms = |n: usize| n as f32 * 1000.0 / sr;
    for (b, i) in [(960, 240), (1440, 360), (1920, 480), (2880, 720)] {
        let l = Stretch::new(b, i).latency();
        println!(
            "{:<22} {:>8} {:>8.1}",
            format!("block {b} / interval {i}"),
            l,
            ms(l)
        );
    }
    let l = Stretch::preset_cheaper(sr).latency();
    println!("{:<22} {:>8} {:>8.1}", "preset_cheaper", l, ms(l));
    let l = Stretch::preset_default(sr).latency();
    println!("{:<22} {:>8} {:>8.1}", "preset_default", l, ms(l));
    println!();
    for m in [
        LatencyMode::Low,
        LatencyMode::Balanced,
        LatencyMode::Quality,
    ] {
        for e in [DenoiseEngine::Light, DenoiseEngine::Strong] {
            let c = VoiceChain::with_denoise_offline(m, e).latency_samples();
            println!(
                "{m:?}/{e:?}: tổng chuỗi (gồm lọc ồn) {c} mẫu = {:.1} ms",
                ms(c)
            );
        }
    }
}
