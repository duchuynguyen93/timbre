//! Chuỗi dựng đúng như app (`with_denoise` + SetParams + warm_up, khối nhỏ như luồng audio)
//! phải thật sự đổi cao độ với preset đổi giọng, ở cả ba chế độ độ trễ và hai bộ lọc ồn.

mod util;

use timbre_dsp::*;

/// f0 bằng tự tương quan chuẩn hoá trong khoảng 60..500 Hz.
fn f0(x: &[f32]) -> f32 {
    let sr = SAMPLE_RATE as f32;
    let (lo, hi) = ((sr / 500.0) as usize, (sr / 60.0) as usize);
    let n = x.len() - hi;
    let mut rs = Vec::with_capacity(hi - lo);
    for lag in lo..hi {
        let mut num = 0.0f32;
        let mut e1 = 0.0f32;
        let mut e2 = 0.0f32;
        for i in 0..n {
            num += x[i] * x[i + lag];
            e1 += x[i] * x[i];
            e2 += x[i + lag] * x[i + lag];
        }
        rs.push(num / (e1 * e2).sqrt().max(1e-9));
    }
    // Lag nhỏ nhất gần bằng đỉnh: tránh nhảy quãng tám xuống (2×chu kỳ cũng tương quan cao).
    let peak = rs.iter().copied().fold(f32::MIN, f32::max);
    let lag = (1..rs.len() - 1)
        .find(|&i| rs[i] >= 0.9 * peak && rs[i] >= rs[i - 1] && rs[i] >= rs[i + 1])
        .unwrap_or(0);
    sr / (lo + lag) as f32
}

#[expect(clippy::unwrap_used, reason = "id preset có sẵn, thiếu là test hỏng")]
fn preset(id: &str) -> ChainParams {
    builtin_presets()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
        .params
}

#[test]
fn live_chain_shifts_pitch_for_male_deep() {
    let input = {
        let mut v = util::vowel(200.0, 3.0);
        util::normalise_peak(&mut v, 0.3);
        v
    };
    let in_f0 = f0(&input[48_000..96_000]);
    for mode in [
        LatencyMode::Low,
        LatencyMode::Balanced,
        LatencyMode::Quality,
    ] {
        for engine in [DenoiseEngine::Light, DenoiseEngine::Strong] {
            let mut chain = VoiceChain::with_denoise_offline(mode, engine);
            chain.command(ChainCommand::SetParams(preset("male_deep")));
            chain.command(ChainCommand::SetBypass(false));
            chain.warm_up();
            let out = util::run_chain(&mut chain, &input, 480);
            let got = f0(&out[96_000..144_000]);
            let want = in_f0 * 2f32.powf(-4.0 / 12.0);
            assert!(
                (got / want - 1.0).abs() < 0.06,
                "{mode:?}/{engine:?}: vào {in_f0:.1} Hz, ra {got:.1} Hz, mong {want:.1} Hz"
            );
        }
    }
}
