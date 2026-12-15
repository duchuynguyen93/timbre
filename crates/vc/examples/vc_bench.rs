//! Cổng đo spike RVC: thời gian từng tầng × cỡ khối trên model thật (ContentVec, RMVPE) + generator GIẢ.
//!
//! cargo run -p timbre-vc --release --example vc_bench -- <models dir> <in.wav> <out.wav>
//!
//! <models dir> cần: contentvec-f.onnx, rmvpe.onnx, voice_fake_{cost,light}.onnx (xem README.md).
//! Biến môi trường: VC_THREADS (4) · VC_VOICE=cost|light (cost) · VC_F0=rmvpe|yin (rmvpe)
//!   VC_CPU=1 (đo thời gian CPU của luồng, dùng với VC_THREADS=1 khi máy đang tải)
//!   VC_BLOCKS="100,160,240,400" (ms) · VC_LEFT=200 · VC_RIGHT=0 · VC_SEMI=0 · VC_SECONDS=8 · VC_ENGINE=1
#![expect(clippy::print_stdout, reason = "công cụ đo in kết quả ra terminal")]
#![expect(clippy::print_stderr, reason = "công cụ đo báo lỗi ra terminal")]
#![expect(clippy::unwrap_used, reason = "công cụ đo: panic = dừng đo")]
#![expect(clippy::expect_used, reason = "công cụ đo: panic = dừng đo")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use std::time::{Duration, Instant};

use timbre_vc::resample::resample;
use timbre_vc::{APP_SR, CPU_CLOCK, F0Method, StageTimes, VcEngine, VcOptions, VcPipeline};

fn env_or<T: std::str::FromStr>(k: &str, d: T) -> T {
    std::env::var(k)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(d)
}

fn read_wav(p: &Path) -> Vec<f32> {
    let mut r = hound::WavReader::open(p).expect("mở wav");
    let spec = r.spec();
    let ch = spec.channels as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().map(|s| s.unwrap()).collect(),
        hound::SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample - 1)) as f32;
            r.samples::<i32>()
                .map(|s| s.unwrap() as f32 / max)
                .collect()
        }
    };
    let mono: Vec<f32> = raw
        .chunks(ch)
        .map(|c| c.iter().sum::<f32>() / ch as f32)
        .collect();
    resample(&mono, spec.sample_rate, APP_SR)
}

fn write_wav(p: &Path, x: &[f32]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: APP_SR,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(p, spec).expect("tạo wav");
    for &v in x {
        w.write_sample((v.clamp(-1.0, 1.0) * 32767.0) as i16)
            .unwrap();
    }
    w.finalize().unwrap();
}

fn pct(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * q).round() as usize]
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        eprintln!("dùng: vc_bench <models dir> <in.wav> <out.wav>");
        std::process::exit(2);
    }
    let dir = PathBuf::from(&a[1]);
    let out_path = PathBuf::from(&a[3]);
    let voice = dir.join(format!(
        "voice_fake_{}.onnx",
        env_or("VC_VOICE", "cost".to_string())
    ));
    let (content, f0m) = (dir.join("contentvec-f.onnx"), dir.join("rmvpe.onnx"));
    let secs: usize = env_or("VC_SECONDS", 8);
    let mut input = read_wav(Path::new(&a[2]));
    input.truncate(secs * APP_SR as usize);
    let blocks: Vec<u32> = env_or("VC_BLOCKS", "100,160,240,400".to_string())
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    let f0 = if env_or("VC_F0", "rmvpe".to_string()) == "yin" {
        F0Method::Yin
    } else {
        F0Method::Rmvpe
    };
    let base = VcOptions {
        left_ctx_ms: env_or("VC_LEFT", 200),
        right_ctx_ms: env_or("VC_RIGHT", 0),
        intra_threads: env_or("VC_THREADS", 4),
        f0,
        ..VcOptions::default()
    };
    let semi: f32 = env_or("VC_SEMI", 0.0);
    let cpu = env_or("VC_CPU", 0) == 1;
    CPU_CLOCK.store(cpu, std::sync::atomic::Ordering::Relaxed);
    println!(
        "clock={} voice={} f0={:?} threads={} left={}ms right={}ms audio={:.1}s semi={}",
        if cpu { "CPU-luồng" } else { "treo-tường" },
        voice.file_name().unwrap().to_string_lossy(),
        base.f0,
        base.intra_threads,
        base.left_ctx_ms,
        base.right_ctx_ms,
        input.len() as f64 / APP_SR as f64,
        semi
    );
    println!(
        "{:>6} {:>7} | {:>8} {:>8} {:>8} {:>8} {:>8} {:>7} | {:>8} {:>8} | {:>6} {:>6} | {:>9} {:>9}",
        "block",
        "window",
        "resamp_i",
        "content",
        "f0",
        "voice",
        "resamp_o",
        "sola",
        "med(ms)",
        "p95(ms)",
        "RTFmed",
        "RTFp95",
        "alg_lat",
        "e2e_lat"
    );

    let mut best: Option<(f64, Vec<f32>)> = None;
    for &b in &blocks {
        let opts = VcOptions {
            block_ms: b,
            ..base.clone()
        };
        let t0 = Instant::now();
        let mut p = match VcPipeline::load(
            &content,
            &f0m,
            &voice,
            &opts,
            Arc::new(AtomicU32::new(semi.to_bits())),
        ) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("nạp model lỗi: {e}");
                std::process::exit(1);
            }
        };
        let load_s = t0.elapsed().as_secs_f64();
        let n = p.block_len();
        let mut out = Vec::with_capacity(input.len());
        let mut times: Vec<StageTimes> = Vec::new();
        for (i, chunk) in input.chunks_exact(n).enumerate() {
            let y = p.process_block(chunk).expect("process_block");
            out.extend(y);
            if i >= 3 {
                times.push(p.last); // bỏ 3 khối khởi động (cấp phát, JIT kernel)
            }
        }
        if times.is_empty() {
            eprintln!("block {b} ms: âm đầu vào quá ngắn");
            continue;
        }
        let col = |f: fn(&StageTimes) -> f64| times.iter().map(f).collect::<Vec<_>>();
        let med = |f: fn(&StageTimes) -> f64| pct(&mut col(f), 0.5) / 1000.0;
        let (tm, t95) = (med(|t| t.total), pct(&mut col(|t| t.total), 0.95) / 1000.0);
        let block_ms = b as f64;
        let alg = p.layout.algorithmic_latency() as f64 / 48.0;
        println!(
            "{:>4}ms {:>5}ms | {:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>8.2} {:>7.2} | {:>8.2} {:>8.2} | {:>6.2} {:>6.2} | {:>7.0}ms {:>7.0}ms   (n={}, nạp {:.1}s)",
            b,
            p.layout.window / 48,
            med(|t| t.resample_in),
            med(|t| t.content),
            med(|t| t.f0),
            med(|t| t.voice),
            med(|t| t.resample_out),
            med(|t| t.sola),
            tm,
            t95,
            tm / block_ms,
            t95 / block_ms,
            alg,
            alg + t95,
            times.len(),
            load_s
        );
        let stem = out_path.file_stem().unwrap().to_string_lossy().to_string();
        write_wav(&out_path.with_file_name(format!("{stem}_{b}ms.wav")), &out);
        let score = t95 / block_ms;
        if best.as_ref().is_none_or(|(s, _)| score < *s) {
            best = Some((score, out));
        }
    }
    if let Some((_, o)) = best {
        write_wav(&out_path, &o);
    }

    if env_or("VC_ENGINE", 0) == 1 {
        let b = blocks[0];
        let opts = VcOptions {
            block_ms: b,
            ..base
        };
        let mut e = VcEngine::load(&content, &f0m, &voice, opts).expect("engine");
        println!(
            "engine: block {b} ms, latency_samples={} ({:.0} ms)",
            e.latency_samples(),
            e.latency_samples() as f64 / 48.0
        );
        let chunk = 480; // 10 ms như một callback audio
        let t0 = Instant::now();
        let (mut got, mut first) = (0usize, None);
        let mut buf = vec![0f32; chunk];
        for (i, c) in input.chunks_exact(chunk).enumerate() {
            e.push(c);
            let n = e.pull(&mut buf);
            got += n;
            if n > 0 && first.is_none() {
                first = Some(t0.elapsed());
            }
            let due = Duration::from_millis(10 * (i as u64 + 1));
            if let Some(w) = due.checked_sub(t0.elapsed()) {
                std::thread::sleep(w);
            }
        }
        let c = e.counters();
        use std::sync::atomic::Ordering::Relaxed;
        println!(
            "engine real-time: ra {} mẫu, mẫu đầu sau {:?} (kể từ push đầu), khối={}, dropped_in={}, underrun={}, errors={}, max_block={:.1} ms",
            got,
            first,
            c.blocks.load(Relaxed),
            c.dropped_in.load(Relaxed),
            c.underrun.load(Relaxed),
            e.errors(),
            c.max_block_us.load(Relaxed) as f64 / 1000.0
        );
    }
}
