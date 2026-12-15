mod util;
use timbre_dsp::*;
use util::*;

fn full_params(base: ChainParams) -> ChainParams {
    ChainParams {
        denoise: true,
        clear: ClearMicParams {
            enabled: true,
            ..base.clear
        },
        ..base
    }
}

fn extreme() -> ChainParams {
    ChainParams {
        input_gain_db: 24.0,
        denoise: true,
        denoise_mix: 1.0,
        clear: ClearMicParams {
            enabled: true,
            source: BandSource::Narrow4k,
            amount: 1.0,
            nasal_cut_db: 12.0,
            mud_cut_db: 9.0,
            presence_db: 9.0,
            air_db: 9.0,
            eq_gains_db: [6.0; 7],
        },
        pitch_semitones: 12.0,
        formant_semitones: 8.0,
        jitter: 1.0,
        tremolo_rate_hz: 10.0,
        tremolo_depth: 1.0,
        breath: 1.0,
        robot_mix: 1.0,
        robot_freq_hz: 200.0,
        drive: 1.0,
        walkie: true,
        eq_low_db: 12.0,
        eq_mid_db: 12.0,
        eq_mid_hz: 4000.0,
        eq_high_db: 12.0,
        reverb_mix: 1.0,
        reverb_size: 1.0,
        compress: 1.0,
        output_gain_db: 12.0,
    }
}

fn check_finite_and_bounded(x: &[f32], what: &str) {
    for (i, v) in x.iter().enumerate() {
        assert!(v.is_finite(), "{what}: mẫu {i} không hữu hạn");
        assert!(v.abs() <= 0.99, "{what}: mẫu {i} = {v} vượt 0.99");
    }
}

#[test]
fn all_presets_survive_random_block_sizes() {
    let src = wideband_speech(6.0);
    let mut rng = TestRng(99);
    let mut cases: Vec<(String, ChainParams)> = builtin_presets()
        .into_iter()
        .map(|p| (p.id, full_params(p.params)))
        .collect();
    cases.push(("extreme".into(), extreme()));
    for mode in [
        LatencyMode::Low,
        LatencyMode::Balanced,
        LatencyMode::Quality,
    ] {
        for (id, params) in &cases {
            let mut c = VoiceChain::new(mode);
            c.set_source_rate(16_000);
            c.command(ChainCommand::SetParams(*params));
            let mut out = Vec::with_capacity(src.len());
            let mut pos = 0;
            while pos < src.len() {
                let n = ((rng.next().abs() * 4097.0) as usize)
                    .min(4096)
                    .min(src.len() - pos);
                let mut buf: Vec<f32> = src[pos..pos + n].to_vec();
                c.process(&mut buf);
                out.extend_from_slice(&buf);
                pos += n.max(1).min(src.len() - pos);
                if n == 0 {
                    c.process(&mut []);
                }
            }
            check_finite_and_bounded(&out, &format!("{mode:?}/{id}"));
        }
    }
}

#[test]
fn survives_hostile_input() {
    let mut c = new_chain(extreme());
    let mut rng = TestRng(5);
    for k in 0..200 {
        let mut buf: Vec<f32> = (0..1000)
            .map(|i| match (k + i) % 97 {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => f32::NEG_INFINITY,
                3 => 1e30,
                _ => rng.next() * 50.0,
            })
            .collect();
        c.process(&mut buf);
        check_finite_and_bounded(&buf, "hostile");
    }
}

#[test]
fn switching_presets_has_no_clicks() {
    let presets = builtin_presets();
    let n = 48_000 * 12;
    let sine: Vec<f32> = (0..n)
        .map(|i| 0.05 * (std::f32::consts::TAU * 440.0 * i as f32 / SR).sin())
        .collect();
    let mut c = new_chain(ChainParams::default());
    let mut out = sine.clone();
    let mut worst = 0.0f32;
    let mut prev = 0.0f32;
    let mut idx = 0;
    for (k, chunk) in out.chunks_mut(480).enumerate() {
        if k % 50 == 0 {
            c.command(ChainCommand::SetParams(presets[idx % presets.len()].params));
            idx += 1;
        }
        c.process(chunk);
        for v in chunk.iter() {
            worst = worst.max((v - prev).abs());
            prev = *v;
        }
    }
    println!("bước nhảy lớn nhất giữa hai mẫu liên tiếp: {worst:.4}");
    assert!(worst <= 0.5);
}

#[test]
fn bypass_is_exact_delayed_input() {
    for mode in [
        LatencyMode::Low,
        LatencyMode::Balanced,
        LatencyMode::Quality,
    ] {
        let input = wideband_speech(5.0);
        let mut c = VoiceChain::new(mode);
        c.command(ChainCommand::SetParams(extreme()));
        c.command(ChainCommand::SetBypass(true));
        let lat = c.latency_samples();
        let out = run_chain(&mut c, &input, 333);
        let settle = 4800;
        let mut worst = 0.0f32;
        for i in (lat + settle)..input.len() {
            worst = worst.max((out[i] - input[i - lat]).abs());
        }
        println!("{mode:?}: latency {lat} mẫu, sai số bypass {worst:e}");
        assert!(worst < 1e-6, "{mode:?}: {worst}");
    }
}

#[test]
fn reported_latency_matches_signal_delay() {
    // Xung đơn: đỉnh ở đầu ra cách đầu vào đúng latency_samples (± vài mẫu).
    for mode in [LatencyMode::Low, LatencyMode::Balanced] {
        let mut c = VoiceChain::new(mode);
        let lat = c.latency_samples();
        let n = lat * 3 + 4800;
        let mut x = vec![0.0f32; n];
        let at = 2000;
        for (k, v) in x.iter_mut().skip(at).take(48).enumerate() {
            *v = 0.5
                * (std::f32::consts::TAU * 1000.0 * k as f32 / SR).sin()
                * (1.0 - k as f32 / 48.0);
        }
        let out = run_chain(&mut c, &x, 480);
        let peak = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .unwrap()
            .0;
        let delay = peak as i64 - at as i64;
        println!("{mode:?}: latency_samples {lat}, đo được {delay}");
        assert!(
            (delay - lat as i64).abs() <= 96,
            "{mode:?}: {delay} vs {lat}"
        );
    }
}
