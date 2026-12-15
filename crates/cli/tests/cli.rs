#![expect(clippy::unwrap_used, reason = "hàm phụ của test: panic = test hỏng")]

use std::path::PathBuf;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_timbre-cli"))
}

fn tmp(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn write_tone(path: &PathBuf, rate: u32, channels: u16) {
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..(rate as usize * 2) {
        let s =
            (0.3 * (std::f32::consts::TAU * 200.0 * i as f32 / rate as f32).sin() * 32767.0) as i16;
        for _ in 0..channels {
            w.write_sample(s).unwrap();
        }
    }
    w.finalize().unwrap();
}

#[test]
fn presets_lists_all() {
    let out = bin().arg("presets").output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().lines().count(), 19);
}

#[test]
fn latency_prints_three_modes() {
    let out = bin().arg("latency").output().unwrap();
    assert!(out.status.success());
    let s = String::from_utf8(out.stdout).unwrap();
    assert!(s.contains("low") && s.contains("balanced") && s.contains("quality"));
}

#[test]
fn render_any_rate_and_channels_to_48k_mono() {
    let input = tmp("in_44k_stereo.wav");
    let output = tmp("out_female.wav");
    write_tone(&input, 44_100, 2);
    let st = bin()
        .args([
            "render",
            "--preset",
            "female",
            "--clear",
            "--source-rate",
            "8000",
        ])
        .arg(&input)
        .arg(&output)
        .status()
        .unwrap();
    assert!(st.success());
    let r = hound::WavReader::open(&output).unwrap();
    let spec = r.spec();
    assert_eq!(
        (spec.channels, spec.sample_rate, spec.bits_per_sample),
        (1, 48_000, 16)
    );
    assert_eq!(r.len(), 96_000);

    let stats = bin().arg("stats").arg(&output).output().unwrap();
    assert!(stats.status.success());
    assert!(
        String::from_utf8(stats.stdout)
            .unwrap()
            .contains("NaN/inf 0")
    );
}

#[test]
fn unknown_preset_fails() {
    let input = tmp("in_unknown.wav");
    write_tone(&input, 48_000, 1);
    let st = bin()
        .args(["render", "--preset", "nope"])
        .arg(&input)
        .arg(tmp("never.wav"))
        .output()
        .unwrap();
    assert!(!st.status.success());
}
