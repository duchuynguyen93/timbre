mod util;
use timbre_dsp::*;
use util::*;

fn bare_clear(source: BandSource) -> ChainParams {
    ChainParams {
        clear: ClearMicParams {
            enabled: true,
            source,
            amount: 1.0,
            nasal_cut_db: 0.0,
            mud_cut_db: 0.0,
            presence_db: 0.0,
            air_db: 0.0,
            eq_gains_db: [0.0; 7],
        },
        ..Default::default()
    }
}

/// Chạy BWE trên giọng băng rộng đã lọc thấp 3.8 kHz (`times` lần Butterworth bậc 8).
/// Trả (4-8k trước BWE, 4-8k sau BWE, lệch RMS), mức so với 4-8k của bản băng rộng gốc (dB).
fn bwe_levels(times: usize) -> (f32, f32, f32) {
    let wide = wideband_speech(8.0);
    let narrow = lowpass8(&wide, 3800.0, times);
    let mut c = new_chain(bare_clear(BandSource::Narrow4k));
    let lat = c.latency_samples();
    let out = run_chain(&mut c, &narrow, 480);

    let skip = 24_000;
    let e_wide = band_energy(&power_spectrum(&wide[skip..]), 4000.0, 8000.0);
    let e_narrow = band_energy(&power_spectrum(&narrow[skip..]), 4000.0, 8000.0);
    let e_out = band_energy(&power_spectrum(&out[skip + lat..]), 4000.0, 8000.0);
    let rms_ratio = db(rms(&out[skip + lat..]) / rms(&narrow[skip..out.len() - lat]));
    (
        10.0 * (e_narrow / e_wide).log10(),
        10.0 * (e_out / e_wide).log10(),
        rms_ratio,
    )
}

#[test]
fn bandwidth_extension_restores_high_band() {
    // Butterworth bậc 8 đúng như spec.
    let (before, after, rms_ratio) = bwe_levels(1);
    println!(
        "bậc 8:  4-8 kHz so với băng rộng gốc: trước {before:.1} dB, sau {after:.1} dB; RMS ra/vào {rms_ratio:+.2} dB"
    );
    assert!((-20.0..=-3.0).contains(&after), "4-8k sau BWE = {after} dB");
    assert!(
        after > before + 4.0,
        "BWE phải nâng 4-8k: {before} -> {after}"
    );
    assert!(rms_ratio.abs() <= 3.0, "RMS lệch {rms_ratio} dB");
}

#[test]
fn bandwidth_extension_restores_high_band_steep_filter() {
    // Bậc 16 (hai tầng bậc 8): 4-8 kHz gần như trống trước BWE, giống codec thật.
    let (before, after, rms_ratio) = bwe_levels(2);
    println!(
        "bậc 16: 4-8 kHz so với băng rộng gốc: trước {before:.1} dB, sau {after:.1} dB; RMS ra/vào {rms_ratio:+.2} dB"
    );
    assert!(before < -25.0, "narrow vẫn còn {before} dB");
    assert!((-20.0..=-3.0).contains(&after), "4-8k sau BWE = {after} dB");
    assert!(rms_ratio.abs() <= 3.0, "RMS lệch {rms_ratio} dB");
}

#[test]
fn clear_mic_disabled_adds_nothing() {
    let wide = wideband_speech(3.0);
    let narrow = lowpass8(&wide, 3800.0, 1);
    let mut p = bare_clear(BandSource::Narrow4k);
    p.clear.enabled = false;
    let mut c = new_chain(p);
    let lat = c.latency_samples();
    let out = run_chain(&mut c, &narrow, 480);
    let e = band_energy(&power_spectrum(&out[24_000 + lat..]), 4000.0, 8000.0);
    let e_in = band_energy(&power_spectrum(&narrow[24_000..]), 4000.0, 8000.0);
    assert!(10.0 * (e / e_in).log10() < 3.0);
}

fn detect(times: usize) -> (f32, f32) {
    let wide = wideband_speech(8.0);
    let narrow = lowpass8(&wide, 3800.0, times);
    let mut c = new_chain(bare_clear(BandSource::Auto));
    c.set_source_rate(48_000);
    let st = c.status();
    let _ = run_chain(&mut c, &narrow, 480);
    (st.detected_cutoff_hz.load(), st.effective_cutoff_hz.load())
}

#[test]
fn auto_detects_narrow_cutoff() {
    // Lọc 3.8 kHz dốc (bậc 16): mô phỏng mic băng hẹp đã chạy qua codec.
    let (det, eff) = detect(2);
    println!("bậc 16: cutoff dò được {det:.0} Hz, effective {eff:.0} Hz");
    assert!((3000.0..=4800.0).contains(&det), "detected {det}");
    assert!((3000.0..=4800.0).contains(&eff), "effective {eff}");
}

#[test]
fn auto_with_gentle_filter_is_reported() {
    // Bậc 8 thoải hơn: ngưỡng -45 dB rơi xa hơn fc. Chỉ in số liệu và kiểm giới hạn rộng.
    let (det, eff) = detect(1);
    println!("bậc 8:  cutoff dò được {det:.0} Hz, effective {eff:.0} Hz");
    assert!((3000.0..=9000.0).contains(&det), "detected {det}");
}

#[test]
fn auto_uses_source_rate_for_bluetooth() {
    let mut c = new_chain(bare_clear(BandSource::Auto));
    c.set_source_rate(8_000);
    let st = c.status();
    let mut buf = vec![0.0f32; 480];
    c.process(&mut buf);
    assert!((st.effective_cutoff_hz.load() - 3800.0).abs() < 1.0);
    c.set_source_rate(16_000);
    c.process(&mut buf);
    assert!((st.effective_cutoff_hz.load() - 7600.0).abs() < 1.0);
}

#[test]
fn calibration_flags_a_1khz_bump() {
    let base = wideband_speech(10.0);
    let mut bumped = base.clone();
    peaking(&mut bumped, 1000.0, 1.0, 8.0);

    let run = |sig: &[f32]| -> [f32; 7] {
        let mut c = new_chain(ChainParams::default());
        let shared = c.calibration();
        c.command(ChainCommand::StartCalibration { seconds: 6.0 });
        assert_eq!(shared.state(), CalibrationState::Running);
        let _ = run_chain(&mut c, sig, 480);
        assert_eq!(
            shared.state(),
            CalibrationState::Done,
            "progress {}",
            shared.progress()
        );
        shared.gains_db()
    };
    let flat = run(&base);
    let bump = run(&bumped);
    println!("gain hiệu chỉnh (không bướu): {flat:.1?}");
    println!("gain hiệu chỉnh (bướu 1 kHz +8 dB): {bump:.1?}");
    assert!(bump[3] < -1.0, "băng 1k phải âm: {}", bump[3]);
    assert!(bump[3] < flat[3] - 1.0);
    assert!(bump.iter().all(|g| (-6.0..=6.0).contains(g)));
}

#[test]
fn calibration_can_be_cancelled_and_fails_on_silence() {
    let mut c = new_chain(ChainParams::default());
    let shared = c.calibration();
    c.command(ChainCommand::StartCalibration { seconds: 1.0 });
    c.command(ChainCommand::CancelCalibration);
    assert_eq!(shared.state(), CalibrationState::Idle);
    c.command(ChainCommand::StartCalibration { seconds: 1.0 });
    let silence = vec![0.0f32; 48_000 + 480];
    let _ = run_chain(&mut c, &silence, 480);
    assert_eq!(shared.state(), CalibrationState::Failed);
}
