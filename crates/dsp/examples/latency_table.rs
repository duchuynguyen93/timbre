//! In độ trễ Stretch (input + output) cho các cấu hình block/interval.
use timbre_dsp::internals::make_stretch;
use timbre_dsp::{LatencyMode, VoiceChain};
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
        let s = make_stretch(m).latency();
        let c = VoiceChain::new(m).latency_samples();
        println!(
            "{:?}: stretch {:.1} ms, tổng chuỗi (gồm lọc ồn) {:.1} ms",
            m,
            ms(s),
            ms(c)
        );
    }
}
