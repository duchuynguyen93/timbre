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

fn process_voice(params: ChainParams, input: &[f32]) -> Vec<f32> {
    let mut c = new_chain(params);
    let skip = c.latency_samples() + 24_000;
    let out = run_chain(&mut c, input, 480);
    out[skip..].to_vec()
}

#[test]
fn female_preset_raises_f0_by_six_semitones() {
    let input = vowel(120.0, 3.0);
    let out = process_voice(preset_params("female"), &input);
    let f0 = yin_median(&out);
    let want = 120.0 * 2f32.powf(6.0 / 12.0);
    println!("female f0 = {f0:.1} Hz, mong đợi {want:.1}");
    assert!((f0 / want - 1.0).abs() < 0.03, "f0 {f0} vs {want}");
}

#[test]
fn male_deep_preset_lowers_f0_by_four_semitones() {
    let input = vowel(120.0, 3.0);
    let out = process_voice(preset_params("male_deep"), &input);
    let f0 = yin_median(&out);
    let want = 120.0 * 2f32.powf(-4.0 / 12.0);
    println!("male_deep f0 = {f0:.1} Hz, mong đợi {want:.1}");
    assert!((f0 / want - 1.0).abs() < 0.03, "f0 {f0} vs {want}");
}

#[test]
fn natural_keeps_f0() {
    let input = vowel(120.0, 3.0);
    let out = process_voice(ChainParams::default(), &input);
    let f0 = yin_median(&out);
    println!("natural f0 = {f0:.1} Hz");
    assert!((f0 / 120.0 - 1.0).abs() < 0.02, "f0 {f0}");
}

#[test]
fn formant_shift_moves_envelope_without_changing_pitch() {
    let input = vowel(120.0, 3.0);
    let base = process_voice(ChainParams::default(), &input);
    let shifted = process_voice(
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
        "centroid {c0:.0} -> {c1:.0} Hz (+{:.1}%), f0 {f_base:.1} -> {f_shift:.1}",
        (c1 / c0 - 1.0) * 100.0
    );
    assert!(c1 / c0 >= 1.08, "centroid {c0} -> {c1}");
    assert!(
        (f_shift / f_base - 1.0).abs() < 0.03,
        "f0 {f_base} -> {f_shift}"
    );
}

#[test]
fn pitch_only_keeps_formants() {
    let input = vowel(120.0, 3.0);
    let base = process_voice(ChainParams::default(), &input);
    let up = process_voice(
        ChainParams {
            pitch_semitones: 6.0,
            ..Default::default()
        },
        &input,
    );
    let c0 = centroid(&power_spectrum(&base), 200.0, 6000.0);
    let c1 = centroid(&power_spectrum(&up), 200.0, 6000.0);
    println!(
        "pitch +6 only: centroid {c0:.0} -> {c1:.0} Hz ({:+.1}%)",
        (c1 / c0 - 1.0) * 100.0
    );
    // Formant giữ nguyên: lệch rất xa mức dịch 41% nếu formant bị kéo theo pitch.
    assert!((c1 / c0 - 1.0).abs() < 0.12, "centroid {c0} -> {c1}");
}
