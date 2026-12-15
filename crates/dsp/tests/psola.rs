//! Chế độ Thấp (TD-PSOLA): cao độ/formant đúng, không click ở đoạn vô thanh.
#![expect(
    clippy::print_stdout,
    reason = "test in số đo để soi khi chạy với --nocapture"
)]
#![expect(clippy::unwrap_used, reason = "hàm phụ của test: panic = test hỏng")]

mod util;
use timbre_dsp::*;
use util::*;

fn preset_params(id: &str) -> ChainParams {
    builtin_presets()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
        .params
}

fn low(params: ChainParams, input: &[f32]) -> Vec<f32> {
    let mut c = chain_mode(LatencyMode::Low, params);
    let skip = c.latency_samples() + 24_000;
    let out = run_chain(&mut c, input, 480);
    out[skip..].to_vec()
}

fn assert_f0(label: &str, out: &[f32], want: f32) {
    let f0 = yin_median(out);
    println!(
        "{label}: f0 = {f0:.1} Hz, mong đợi {want:.1} ({:+.1}%)",
        (f0 / want - 1.0) * 100.0
    );
    assert!((f0 / want - 1.0).abs() < 0.03, "{label}: f0 {f0} vs {want}");
}

#[test]
fn low_male_deep_lowers_a_105_hz_voice_by_four_semitones() {
    let out = low(preset_params("male_deep"), &vowel(105.0, 3.0));
    assert_f0("male_deep @105", &out, 105.0 * 2f32.powf(-4.0 / 12.0));
}

#[test]
fn low_female_raises_by_six_semitones() {
    for f in [105.0f32, 120.0, 180.0] {
        let out = low(preset_params("female"), &vowel(f, 3.0));
        assert_f0(&format!("female @{f}"), &out, f * 2f32.powf(6.0 / 12.0));
    }
}

#[test]
fn low_pitch_shifts_across_the_range() {
    for (f, st) in [
        (100.0f32, -7.0f32),
        (140.0, -3.0),
        (200.0, 5.0),
        (130.0, 12.0),
    ] {
        let out = low(
            ChainParams {
                pitch_semitones: st,
                ..Default::default()
            },
            &vowel(f, 3.0),
        );
        assert_f0(&format!("{f} Hz {st:+} st"), &out, f * 2f32.powf(st / 12.0));
    }
}

#[test]
fn low_natural_keeps_f0() {
    let out = low(ChainParams::default(), &vowel(105.0, 3.0));
    assert_f0("natural", &out, 105.0);
}

#[test]
fn low_formant_shift_moves_envelope_keeps_pitch() {
    let input = vowel(105.0, 3.0);
    let base = low(ChainParams::default(), &input);
    let shifted = low(
        ChainParams {
            formant_semitones: 4.0,
            ..Default::default()
        },
        &input,
    );
    let c0 = centroid(&power_spectrum(&base), 200.0, 6000.0);
    let c1 = centroid(&power_spectrum(&shifted), 200.0, 6000.0);
    let (f_base, f_shift) = (yin_median(&base), yin_median(&shifted));
    println!(
        "centroid {c0:.0} -> {c1:.0} Hz ({:+.1}%), f0 {f_base:.1} -> {f_shift:.1}",
        (c1 / c0 - 1.0) * 100.0
    );
    assert!(c1 / c0 >= 1.08, "centroid {c0} -> {c1}");
    assert!(
        (f_shift / f_base - 1.0).abs() < 0.03,
        "f0 {f_base} -> {f_shift}"
    );
}

/// Hữu thanh xen vô thanh (nhiễu xát băng <3 kHz) mỗi 0.25 s.
fn voiced_unvoiced(seconds: f32) -> Vec<f32> {
    let mut v = vowel(120.0, seconds);
    let mut r = TestRng(31);
    let noise = lowpass8(
        &(0..v.len()).map(|_| r.next() * 0.6).collect::<Vec<_>>(),
        3000.0,
        1,
    );
    for (i, s) in v.iter_mut().enumerate() {
        if ((i as f32 / SR) / 0.25) as usize % 2 == 1 {
            *s = noise[i] * 0.4;
        }
    }
    v
}

#[test]
fn low_has_no_clicks_across_unvoiced_gaps() {
    let input = voiced_unvoiced(6.0);
    let step = |x: &[f32]| x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    println!("bước nhảy của đầu vào: {:.3}", step(&input));
    for (name, p) in [
        ("female", preset_params("female")),
        ("male_deep", preset_params("male_deep")),
        (
            "jitter",
            ChainParams {
                pitch_semitones: 3.0,
                jitter: 1.0,
                ..Default::default()
            },
        ),
    ] {
        let out = low(p, &input);
        let mut worst = 0.0f32;
        for w in out.windows(2) {
            worst = worst.max((w[1] - w[0]).abs());
        }
        let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        println!("{name}: bước nhảy lớn nhất {worst:.3}, peak {peak:.3}");
        assert!(out.iter().all(|v| v.is_finite()));
        assert!(worst < 0.5, "{name}: bước nhảy {worst}");
    }
}

#[test]
fn low_latency_is_fixed_and_reported() {
    let c = VoiceChain::new(LatencyMode::Low);
    // 20 ms RNNoise + 25 ms PSOLA.
    assert_eq!(c.latency_samples(), 960 + 1200);
}

#[test]
fn low_on_real_speech_shifts_median_f0_and_keeps_level() {
    // Giọng `say -v Linh` (samples/linh.wav, gitignore): bỏ qua nếu chưa tạo.
    let Some(mut speech) = load_linh() else {
        println!("bỏ qua: chưa có samples/linh.wav");
        return;
    };
    normalise_peak(&mut speech, 0.5);
    let f_in = yin_median(&speech);
    for st in [-4.0f32, 5.0] {
        let out = low(
            ChainParams {
                pitch_semitones: st,
                ..Default::default()
            },
            &speech,
        );
        let f_out = yin_median(&out);
        let want = f_in * 2f32.powf(st / 12.0);
        let (r_in, r_out) = (rms(&speech), rms(&out));
        println!(
            "linh {st:+} st: f0 {f_in:.1} -> {f_out:.1} (mong đợi {want:.1}), RMS {r_in:.3} -> {r_out:.3}"
        );
        assert!((f_out / want - 1.0).abs() < 0.06, "f0 {f_out} vs {want}");
        assert!(
            (0.6..1.6).contains(&(r_out / r_in)),
            "mức {r_in} -> {r_out}"
        );
    }
}
