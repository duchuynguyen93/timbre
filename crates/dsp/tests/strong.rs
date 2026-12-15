//! Lọc ồn Strong (DeepFilterNet 3) so với Light (RNNoise).
mod util;
use timbre_dsp::*;
use util::*;

/// Nhiễu hồng ~1/f (Paul Kellet) mô phỏng quạt.
fn pink(n: usize, seed: u64) -> Vec<f32> {
    let mut r = TestRng(seed);
    let (mut b0, mut b1, mut b2) = (0.0f32, 0.0f32, 0.0f32);
    (0..n)
        .map(|_| {
            let w = r.next();
            b0 = 0.99765 * b0 + w * 0.099046;
            b1 = 0.963 * b1 + w * 0.2965164;
            b2 = 0.57 * b2 + w * 1.0526913;
            b0 + b1 + b2 + w * 0.1848
        })
        .collect()
}

fn white(n: usize, seed: u64) -> Vec<f32> {
    let mut r = TestRng(seed);
    (0..n).map(|_| r.next()).collect()
}

/// Trộn nhiễu sao cho công suất tiếng (chỉ tính đoạn có tiếng) / công suất nhiễu = `snr_db`.
fn mix_at_snr(clean: &[f32], noise: &[f32], snr_db: f32) -> Vec<f32> {
    let act: Vec<f32> = clean.iter().copied().filter(|v| v.abs() > 1e-3).collect();
    let g = rms(&act) / (rms(noise) * 10f32.powf(snr_db / 20.0));
    clean.iter().zip(noise).map(|(c, n)| c + g * n).collect()
}

/// SNR "đoạn có tiếng so với đoạn nghỉ" (dB): (P_tiếng - P_nghỉ) / P_nghỉ. Không dùng SNR dạng
/// sóng vì DeepFilterNet không giữ pha và chuỗi có trễ; đoạn nghỉ/tiếng lấy từ tín hiệu sạch.
/// `lat` là độ trễ của `y` so với `clean`.
fn burst_gap(clean: &[f32], y: &[f32], lat: usize) -> (f32, f32) {
    const F: usize = 480;
    let frames = (clean.len() - lat) / F;
    let e = |x: &[f32]| x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64;
    let quiet: Vec<bool> = (0..frames)
        .map(|k| e(&clean[k * F..(k + 1) * F]) < 1e-12)
        .collect();
    let (mut act, mut na, mut gap, mut ng, mut act_clean) = (0.0, 0, 0.0, 0, 0.0);
    for k in 5..frames - 5 {
        let seg = &y[k * F + lat..(k + 1) * F + lat];
        if quiet[k - 3..=k + 3].iter().all(|&q| q) {
            gap += e(seg);
            ng += 1;
        } else if e(&clean[k * F..(k + 1) * F]) > 1e-3 {
            act += e(seg);
            act_clean += e(&clean[k * F..(k + 1) * F]);
            na += 1;
        }
    }
    assert!(na > 20 && ng > 20, "thiếu đoạn tiếng/nghỉ: {na}/{ng}");
    let (act, gap, act_clean) = (act / na as f64, gap / ng as f64, act_clean / na as f64);
    let snr = 10.0 * ((act - gap).max(1e-12) / gap.max(1e-12)).log10() as f32;
    // SNR (giới hạn 60 dB cho dễ đọc) và mức tiếng còn lại so với bản sạch (dB).
    (snr.min(60.0), 10.0 * (act / act_clean).log10() as f32)
}

fn run_snr(engine: DenoiseEngine, noisy: &[f32], clean: &[f32]) -> (f32, f32) {
    let params = ChainParams {
        denoise: true,
        ..Default::default()
    };
    let mut c = chain_with(LatencyMode::Low, engine, params);
    let lat = c.latency_samples();
    let out = run_chain(&mut c, noisy, 480);
    assert!(out.iter().all(|v| v.is_finite()));
    burst_gap(clean, &out, lat)
}

#[test]
fn strong_improves_snr_by_10_db_and_beats_light() {
    let clean = speech_like(8.0);
    for (name, noise) in [
        ("trắng", white(clean.len(), 11)),
        ("quạt (hồng)", pink(clean.len(), 22)),
    ] {
        let noisy = mix_at_snr(&clean, &noise, 5.0);
        let before = burst_gap(&clean, &noisy, 0).0;
        let (light, light_keep) = run_snr(DenoiseEngine::Light, &noisy, &clean);
        let (strong, keep) = run_snr(DenoiseEngine::Strong, &noisy, &clean);
        println!(
            "nhiễu {name}: vào {before:.1} dB, Light {light:.1} (tiếng {light_keep:+.1} dB), Strong {strong:.1} (tiếng {keep:+.1} dB)"
        );
        assert!(keep > -3.0, "{name}: Strong làm mất tiếng ({keep} dB)");
        assert!(
            strong - before >= 10.0,
            "{name}: strong {strong} vs vào {before}"
        );
        assert!(strong >= light, "{name}: strong {strong} < light {light}");
    }
}

#[test]
fn voice_chain_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<VoiceChain>();
}

fn strong_params() -> ChainParams {
    ChainParams {
        denoise: true,
        ..Default::default()
    }
}

#[test]
fn strong_survives_random_blocks_toggle_and_hostile_input() {
    let clean = speech_like(6.0);
    let noisy = mix_at_snr(&clean, &white(clean.len(), 3), 5.0);
    let mut c = chain_with(LatencyMode::Low, DenoiseEngine::Strong, strong_params());
    let mut rng = TestRng(77);
    let mut out = Vec::new();
    let (mut pos, mut k) = (0, 0);
    while pos < noisy.len() {
        let n = ((rng.next().abs() * 4097.0) as usize).min(noisy.len() - pos);
        let mut buf = noisy[pos..pos + n].to_vec();
        if k % 7 == 0 {
            c.command(ChainCommand::SetParams(ChainParams {
                denoise: (k / 7) % 2 == 0,
                denoise_mix: 0.2 + 0.8 * rng.next().abs(),
                ..Default::default()
            }));
        }
        if k == 11 {
            buf.iter_mut().step_by(5).for_each(|v| *v = f32::NAN);
        }
        c.process(&mut buf);
        out.extend_from_slice(&buf);
        pos += n;
        k += 1;
    }
    assert!(out.iter().all(|v| v.is_finite() && v.abs() < 4.0));
    // Chuyển bật/tắt phải mượt: không bước nhảy lớn bất thường.
    let worst = out
        .windows(2)
        .fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    println!("Strong ngẫu nhiên + bật/tắt: bước nhảy lớn nhất {worst:.3}");
    assert!(worst < 1.0);
}

/// Phụ thuộc thời gian thực (cần máy rảnh): chạy bằng `cargo test --release -- --ignored`.
#[test]
#[ignore = "nhạy thời gian: chỉ chạy trên máy rảnh"]
fn strong_realtime_worker_matches_offline_when_it_keeps_up() {
    let clean = speech_like(3.0);
    let noisy = mix_at_snr(&clean, &white(clean.len(), 9), 5.0);
    let mut off = chain_with(
        LatencyMode::Balanced,
        DenoiseEngine::Strong,
        strong_params(),
    );
    let want = run_chain(&mut off, &noisy, 480);
    let mut rt = VoiceChain::with_denoise(LatencyMode::Balanced, DenoiseEngine::Strong);
    rt.command(ChainCommand::SetParams(strong_params()));
    assert_eq!(rt.latency_samples(), off.latency_samples());
    let status = rt.status();
    let mut got = noisy.clone();
    let mut at_start = 0;
    for (k, chunk) in got.chunks_mut(480).enumerate() {
        if k == 20 {
            // Vài khối đầu có thể trễ (bật lần đầu: clone model + suy luận nguội) nhưng nằm
            // trong thời gian chờ trước khi trộn bản đã lọc nên không nghe thấy.
            at_start = status
                .denoise_underruns
                .load(std::sync::atomic::Ordering::Relaxed);
        }
        let t = std::time::Instant::now();
        rt.process(chunk);
        // Giả lập audio thật: mỗi khối 10 ms.
        std::thread::sleep(std::time::Duration::from_millis(10).saturating_sub(t.elapsed()));
    }
    let under = status
        .denoise_underruns
        .load(std::sync::atomic::Ordering::Relaxed);
    println!("underruns: {at_start} khi khởi động, {under} tổng, đúng nhịp thực 10 ms/khối");
    assert_eq!(under, at_start, "luồng nền trễ hạn sau khi đã nóng");
    let diff = got
        .iter()
        .zip(&want)
        .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(diff < 1e-4, "worker khác offline: {diff}");
}
