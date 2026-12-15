//! timbre-cli: nghe thử preset bằng cách render WAV, đo độ trễ, xem số liệu.
#![expect(
    clippy::print_stdout,
    reason = "timbre-cli là công cụ dòng lệnh: in kết quả ra stdout là chức năng"
)]
#![expect(clippy::print_stderr, reason = "timbre-cli báo lỗi ra stderr")]

mod live;
mod render;
mod resample;
mod stats;
mod wavio;

use clap::{Parser, Subcommand, ValueEnum};
use std::path::{Path, PathBuf};
use timbre_dsp::{
    BandSource, ChainParams, ClearMicParams, DenoiseEngine, LatencyMode, Preset, SAMPLE_RATE,
    VoiceChain, builtin_presets,
};

#[derive(Parser)]
#[command(
    name = "timbre-cli",
    about = "Timbre: render giọng qua preset, đo độ trễ"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Liệt kê preset dựng sẵn.
    Presets,
    /// In độ trễ từng chế độ.
    Latency,
    /// Render một file WAV qua preset.
    Render(RenderArgs),
    /// Render mọi preset + cặp Clear Mic + từng chế độ độ trễ ra thư mục.
    RenderAll { input: PathBuf, outdir: PathBuf },
    /// Liệt kê thiết bị vào/ra.
    Devices,
    /// Chạy thời gian thực: mic -> preset -> cable/loa, in số liệu mỗi giây.
    Live(LiveCli),
    /// Số liệu của một WAV (NaN, peak, RMS).
    Stats { file: PathBuf },
}

#[derive(Clone, Copy, ValueEnum)]
enum LatencyArg {
    Low,
    Balanced,
    Quality,
}

impl From<LatencyArg> for LatencyMode {
    fn from(l: LatencyArg) -> Self {
        match l {
            LatencyArg::Low => Self::Low,
            LatencyArg::Balanced => Self::Balanced,
            LatencyArg::Quality => Self::Quality,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum EngineArg {
    Light,
    Strong,
}

impl From<EngineArg> for DenoiseEngine {
    fn from(e: EngineArg) -> Self {
        match e {
            EngineArg::Light => Self::Light,
            EngineArg::Strong => Self::Strong,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum SourceArg {
    Auto,
    Narrow4k,
    Wide8k,
    Full,
}

#[derive(clap::Args)]
struct RenderArgs {
    input: PathBuf,
    output: PathBuf,
    /// id preset (xem `presets`); mặc định natural.
    #[arg(long, default_value = "natural")]
    preset: String,
    #[arg(long)]
    pitch: Option<f32>,
    #[arg(long)]
    formant: Option<f32>,
    /// Bật Clear Mic.
    #[arg(long)]
    clear: bool,
    #[arg(long, default_value_t = 0.8)]
    clear_amount: f32,
    #[arg(long, value_enum, default_value = "auto")]
    clear_source: SourceArg,
    /// Bật lọc ồn.
    #[arg(long)]
    denoise: bool,
    /// Bộ lọc ồn: light (RNNoise) hoặc strong (DeepFilterNet 3, trễ lớn hơn).
    #[arg(long, value_enum, default_value = "light")]
    denoise_engine: EngineArg,
    #[arg(long)]
    reverb: Option<f32>,
    #[arg(long)]
    input_gain: Option<f32>,
    #[arg(long)]
    output_gain: Option<f32>,
    /// Mô phỏng mic Bluetooth: hạ xuống rate này (vd 8000, 16000) rồi lên lại 48 kHz.
    #[arg(long)]
    source_rate: Option<u32>,
    #[arg(long, value_enum, default_value = "balanced")]
    latency: LatencyArg,
}

#[derive(clap::Args)]
struct LiveCli {
    #[arg(long, default_value = "natural")]
    preset: String,
    /// Tên thiết bị thu (khớp chính xác); mặc định của hệ thống nếu bỏ trống.
    #[arg(long)]
    input: Option<String>,
    /// Thiết bị phát chính (thường là VB-Cable).
    #[arg(long)]
    output: Option<String>,
    /// Thiết bị nghe lại (tai nghe).
    #[arg(long)]
    monitor: Option<String>,
    #[arg(long, value_enum, default_value = "balanced")]
    latency: LatencyArg,
    /// Bật Clear Mic.
    #[arg(long)]
    clear: bool,
    /// Bật lọc ồn.
    #[arg(long)]
    denoise: bool,
    /// Tự dừng sau N giây.
    #[arg(long)]
    seconds: Option<f32>,
    /// Trả tín hiệu gốc (A/B).
    #[arg(long)]
    bypass: bool,
    /// Ghi tín hiệu đã xử lý ra WAV.
    #[arg(long)]
    record: Option<PathBuf>,
}

fn cmd_live(a: LiveCli) -> Result<(), String> {
    let mut p = find_preset(&a.preset)?.params;
    if a.denoise {
        p.denoise = true;
    }
    if a.clear {
        p.clear = clear_params(BandSource::Auto, 0.8);
    }
    live::cmd_live(live::LiveArgs {
        params: p.clamped(),
        mode: a.latency.into(),
        input: a.input,
        output: a.output,
        monitor: a.monitor,
        seconds: a.seconds,
        bypass: a.bypass,
        record: a.record,
    })
}

fn find_preset(id: &str) -> Result<Preset, String> {
    let all = builtin_presets();
    all.iter().find(|p| p.id == id).cloned().ok_or_else(|| {
        let ids: Vec<_> = all.iter().map(|p| p.id.as_str()).collect();
        format!("không có preset '{id}'. Có: {}", ids.join(", "))
    })
}

fn ms(samples: usize) -> f32 {
    samples as f32 * 1000.0 / SAMPLE_RATE as f32
}

fn clear_params(source: BandSource, amount: f32) -> ClearMicParams {
    ClearMicParams {
        enabled: true,
        source,
        amount,
        ..Default::default()
    }
}

fn cmd_render(a: RenderArgs) -> Result<(), String> {
    let mut p = find_preset(&a.preset)?.params;
    if let Some(v) = a.pitch {
        p.pitch_semitones = v;
    }
    if let Some(v) = a.formant {
        p.formant_semitones = v;
    }
    if let Some(v) = a.reverb {
        p.reverb_mix = v;
    }
    if let Some(v) = a.input_gain {
        p.input_gain_db = v;
    }
    if let Some(v) = a.output_gain {
        p.output_gain_db = v;
    }
    if a.denoise {
        p.denoise = true;
    }
    if a.clear {
        let src = match a.clear_source {
            SourceArg::Auto => BandSource::Auto,
            SourceArg::Narrow4k => BandSource::Narrow4k,
            SourceArg::Wide8k => BandSource::Wide8k,
            SourceArg::Full => BandSource::Full,
        };
        p.clear = clear_params(src, a.clear_amount);
    }
    let mut input = wavio::read_48k(&a.input)?;
    let mut rate = SAMPLE_RATE;
    if let Some(r) = a.source_rate {
        input = render::degrade(&input, r)?;
        rate = r;
    }
    let out = render::render(
        &input,
        p.clamped(),
        a.latency.into(),
        a.denoise_engine.into(),
        rate,
    );
    wavio::write_wav(&a.output, &out)?;
    println!(
        "đã ghi {} ({:.2} s)",
        a.output.display(),
        out.len() as f32 / SAMPLE_RATE as f32
    );
    Ok(())
}

fn cmd_render_all(input: &Path, outdir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(outdir).map_err(|e| e.to_string())?;
    let src = wavio::read_48k(input)?;
    let write = |name: &str, x: &[f32]| -> Result<(), String> {
        let path = outdir.join(name);
        wavio::write_wav(&path, x)?;
        println!("  {name}");
        Ok(())
    };

    println!("preset ({} file):", builtin_presets().len());
    for p in builtin_presets() {
        let out = render::render(
            &src,
            p.params,
            LatencyMode::Balanced,
            DenoiseEngine::Light,
            SAMPLE_RATE,
        );
        write(&format!("{}.wav", p.id), &out)?;
    }

    println!("Clear Mic (mic Bluetooth giả lập):");
    let natural = ChainParams::default();
    for (rate, tag) in [(8_000u32, "bt8k"), (16_000, "bt16k")] {
        let degraded = render::degrade(&src, rate)?;
        let before = render::render(
            &degraded,
            natural,
            LatencyMode::Balanced,
            DenoiseEngine::Light,
            rate,
        );
        let after_params = ChainParams {
            clear: clear_params(BandSource::Auto, 0.8),
            ..natural
        };
        let after = render::render(
            &degraded,
            after_params,
            LatencyMode::Balanced,
            DenoiseEngine::Light,
            rate,
        );
        write(&format!("{tag}_before.wav"), &before)?;
        write(&format!("{tag}_after.wav"), &after)?;
    }

    println!("chế độ độ trễ (preset female):");
    let female = find_preset("female")?.params;
    for (m, tag) in [
        (LatencyMode::Low, "low"),
        (LatencyMode::Balanced, "balanced"),
        (LatencyMode::Quality, "quality"),
    ] {
        let out = render::render(&src, female, m, DenoiseEngine::Light, SAMPLE_RATE);
        write(&format!("female_latency_{tag}.wav"), &out)?;
    }

    println!("Low dùng PSOLA (nam trầm) + lọc ồn Nhẹ/Tốt (giọng + ồn tổng hợp, SNR 5 dB):");
    let male_deep = find_preset("male_deep")?.params;
    let out = render::render(
        &src,
        male_deep,
        LatencyMode::Low,
        DenoiseEngine::Light,
        SAMPLE_RATE,
    );
    write("male_deep_latency_low.wav", &out)?;
    let noisy = render::add_noise(&src, 5.0);
    write("denoise_input.wav", &noisy)?;
    let denoise_on = ChainParams {
        denoise: true,
        ..natural
    };
    for (engine, tag) in [
        (DenoiseEngine::Light, "light"),
        (DenoiseEngine::Strong, "strong"),
    ] {
        let out = render::render(
            &noisy,
            denoise_on,
            LatencyMode::Balanced,
            engine,
            SAMPLE_RATE,
        );
        write(&format!("denoise_{tag}.wav"), &out)?;
    }
    Ok(())
}

fn run() -> Result<(), String> {
    match Cli::parse().cmd {
        Cmd::Presets => {
            for p in builtin_presets() {
                println!("{:<18} {:<24} {:?}", p.id, p.name, p.group);
            }
            Ok(())
        }
        Cmd::Latency => {
            for (m, name) in [
                (LatencyMode::Low, "low"),
                (LatencyMode::Balanced, "balanced"),
                (LatencyMode::Quality, "quality"),
            ] {
                for (e, ename) in [
                    (DenoiseEngine::Light, "light"),
                    (DenoiseEngine::Strong, "strong"),
                ] {
                    let n = VoiceChain::with_denoise_offline(m, e).latency_samples();
                    println!("{name:<9} lọc ồn {ename:<7} {n:>6} mẫu = {:>6.1} ms", ms(n));
                }
            }
            Ok(())
        }
        Cmd::Render(a) => cmd_render(a),
        Cmd::RenderAll { input, outdir } => cmd_render_all(&input, &outdir),
        Cmd::Devices => live::cmd_devices(),
        Cmd::Live(a) => cmd_live(a),
        Cmd::Stats { file } => stats::run(&file),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("lỗi: {e}");
        std::process::exit(1);
    }
}
