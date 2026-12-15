mod util;
use timbre_dsp::*;
use util::*;

fn noise(seconds: f32, amp: f32) -> Vec<f32> {
    let mut r = TestRng(777);
    (0..(seconds * SR) as usize)
        .map(|_| r.next() * amp)
        .collect()
}

fn process(params: ChainParams, input: &[f32]) -> Vec<f32> {
    let mut c = new_chain(params);
    let lat = c.latency_samples();
    let out = run_chain(&mut c, input, 480);
    out[lat + 12_000..].to_vec()
}

fn band_db(x: &[f32], lo: f32, hi: f32) -> f32 {
    10.0 * band_energy(&power_spectrum(x), lo, hi).max(1e-20).log10()
}

#[test]
fn clear_mic_nasal_cut_lowers_1khz() {
    let x = noise(4.0, 0.2);
    let off = process(ChainParams::default(), &x);
    let mut p = ChainParams::default();
    p.clear = ClearMicParams {
        enabled: true,
        source: BandSource::Full,
        nasal_cut_db: 8.0,
        mud_cut_db: 0.0,
        presence_db: 0.0,
        air_db: 0.0,
        ..p.clear
    };
    let on = process(p, &x);
    let d = band_db(&on, 900.0, 1100.0) - band_db(&off, 900.0, 1100.0);
    let far = band_db(&on, 6000.0, 8000.0) - band_db(&off, 6000.0, 8000.0);
    println!("nasal cut: 1 kHz {d:.1} dB, 6-8k {far:.1} dB");
    assert!((-9.0..=-6.0).contains(&d), "{d}");
    assert!(far.abs() < 0.5);
}

#[test]
fn eq3_boosts_where_asked() {
    let x = noise(4.0, 0.1);
    let flat = process(ChainParams::default(), &x);
    let eq = process(
        ChainParams {
            eq_low_db: 9.0,
            eq_high_db: -9.0,
            ..Default::default()
        },
        &x,
    );
    let lo = band_db(&eq, 40.0, 100.0) - band_db(&flat, 40.0, 100.0);
    let hi = band_db(&eq, 9000.0, 12000.0) - band_db(&flat, 9000.0, 12000.0);
    println!("eq3: low {lo:+.1} dB, high {hi:+.1} dB");
    assert!(lo > 5.0 && hi < -5.0);
}

#[test]
fn walkie_is_band_limited() {
    let x = noise(4.0, 0.2);
    let flat = process(ChainParams::default(), &x);
    let w = process(
        ChainParams {
            walkie: true,
            ..Default::default()
        },
        &x,
    );
    let low = band_db(&w, 80.0, 200.0) - band_db(&flat, 80.0, 200.0);
    let high = band_db(&w, 6000.0, 10000.0) - band_db(&flat, 6000.0, 10000.0);
    let mid = band_db(&w, 800.0, 2000.0) - band_db(&flat, 800.0, 2000.0);
    println!("walkie: low {low:.1}, mid {mid:.1}, high {high:.1} dB");
    assert!(low < -15.0 && high < -15.0 && mid > -6.0);
}

#[test]
fn reverb_has_a_tail_and_dry_signal_dies() {
    let mut x = noise(1.0, 0.3);
    x.extend(vec![0.0; 48_000]);
    let mut c = new_chain(ChainParams {
        reverb_mix: 0.6,
        reverb_size: 0.9,
        ..Default::default()
    });
    let lat = c.latency_samples();
    let out = run_chain(&mut c, &x, 480);
    let tail = rms(&out[lat + 48_000 + 4_800..lat + 48_000 + 24_000]);
    let mut c2 = new_chain(ChainParams::default());
    let dry = run_chain(&mut c2, &x, 480);
    let dry_tail = rms(&dry[lat + 48_000 + 4_800..lat + 48_000 + 24_000]);
    println!("đuôi vang rms {tail:.4} vs không vang {dry_tail:.5}");
    assert!(tail > 0.005 && tail > 20.0 * dry_tail);
}

#[test]
fn compressor_narrows_dynamic_range() {
    let mut x = vowel(120.0, 4.0);
    let half = x.len() / 2;
    for v in &mut x[half..] {
        *v *= 0.1;
    }
    let ratio = |p: ChainParams| {
        let o = process(p, &x);
        let h = o.len() / 2;
        rms(&o[..h - 12_000]) / rms(&o[h + 12_000..])
    };
    let off = ratio(ChainParams::default());
    let on = ratio(ChainParams {
        compress: 1.0,
        ..Default::default()
    });
    println!("tỉ lệ to/nhỏ: {off:.1} -> {on:.1}");
    assert!(on < 0.8 * off);
}

#[test]
fn tremolo_modulates_amplitude() {
    let x: Vec<f32> = (0..96_000)
        .map(|i| 0.3 * (std::f32::consts::TAU * 300.0 * i as f32 / SR).sin())
        .collect();
    let o = process(
        ChainParams {
            tremolo_rate_hz: 5.0,
            tremolo_depth: 1.0,
            ..Default::default()
        },
        &x,
    );
    let win = 480;
    let env: Vec<f32> = o.chunks(win).map(rms).collect();
    let (mx, mn) = env
        .iter()
        .fold((0.0f32, 9.0f32), |a, &e| (a.0.max(e), a.1.min(e)));
    println!("tremolo: rms khung max {mx:.3} min {mn:.3}");
    assert!(mn < 0.3 * mx);
}

#[test]
fn jitter_makes_pitch_wander() {
    let input = vowel(120.0, 6.0);
    let spread = |jitter: f32| {
        let o = process(
            ChainParams {
                jitter,
                ..Default::default()
            },
            &input,
        );
        let f = yin_track(&o);
        let m = f.iter().sum::<f32>() / f.len() as f32;
        (f.iter().map(|v| (v - m).powi(2)).sum::<f32>() / f.len() as f32).sqrt()
    };
    let (a, b) = (spread(0.0), spread(1.0));
    println!("độ lệch f0: jitter 0 -> {a:.2} Hz, jitter 1 -> {b:.2} Hz");
    assert!(b > a + 0.5);
}

#[test]
fn robot_changes_the_signal_and_drive_adds_harmonics() {
    let x = vowel(120.0, 3.0);
    let base = process(ChainParams::default(), &x);
    let robot = process(
        ChainParams {
            robot_mix: 1.0,
            robot_freq_hz: 80.0,
            ..Default::default()
        },
        &x,
    );
    let diff: f32 = rms(&base
        .iter()
        .zip(&robot)
        .map(|(a, b)| a - b)
        .collect::<Vec<_>>());
    assert!(diff > 0.3 * rms(&base));
    let sine: Vec<f32> = (0..96_000)
        .map(|i| 0.3 * (std::f32::consts::TAU * 500.0 * i as f32 / SR).sin())
        .collect();
    let clean = process(ChainParams::default(), &sine);
    let driven = process(
        ChainParams {
            drive: 1.0,
            ..Default::default()
        },
        &sine,
    );
    let h3 = |s: &[f32]| band_db(s, 1400.0, 1600.0) - band_db(s, 450.0, 550.0);
    println!(
        "hài bậc 3 so với cơ bản: sạch {:.1} dB, méo {:.1} dB",
        h3(&clean),
        h3(&driven)
    );
    assert!(h3(&driven) > h3(&clean) + 20.0);
}
