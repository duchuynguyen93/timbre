//! `devices` và `live`: chạy engine thật với VoiceChain.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rtrb::{Consumer, Producer, RingBuffer};
use timbre_dsp::{ChainCommand, ChainParams, ChainStatus, LatencyMode, SAMPLE_RATE, VoiceChain};
use timbre_engine::{
    DeviceInfo, Engine, EngineConfig, Processor, find_virtual_cable, list_inputs, list_outputs,
    looks_like_bluetooth_handsfree,
};

use crate::wavio;

/// Cầu nối VoiceChain -> engine. `warm_up` chạy ở lần process đầu, trên luồng audio
/// (yêu cầu của DSP: scratch FFT của nnnoiseless cấp theo từng luồng).
pub struct ChainProcessor {
    chain: VoiceChain,
    warmed: bool,
}

impl ChainProcessor {
    pub fn new(chain: VoiceChain) -> Self {
        Self {
            chain,
            warmed: false,
        }
    }
}

impl Processor for ChainProcessor {
    type Command = ChainCommand;

    fn process(&mut self, buf: &mut [f32]) {
        if !self.warmed {
            self.chain.warm_up();
            self.warmed = true;
        }
        self.chain.process(buf);
    }

    fn command(&mut self, cmd: ChainCommand) {
        self.chain.command(cmd);
    }

    fn set_source_rate(&mut self, hz: u32) {
        self.chain.set_source_rate(hz);
    }

    fn latency_samples(&self) -> usize {
        self.chain.latency_samples()
    }
}

/// Bọc một Processor: sau khi xử lý, sao mẫu vào ring riêng để luồng chính ghi file.
/// Ring đầy thì bỏ mẫu (không bao giờ chặn callback).
pub struct Tap<P: Processor> {
    inner: P,
    tx: Option<Producer<f32>>,
}

impl<P: Processor> Tap<P> {
    /// Không ghi: `tx` là None, Tap chỉ chuyển tiếp.
    pub fn passthrough(inner: P) -> Self {
        Self { inner, tx: None }
    }

    pub fn recording(inner: P, capacity: usize) -> (Self, Consumer<f32>) {
        let (tx, rx) = RingBuffer::new(capacity);
        (
            Self {
                inner,
                tx: Some(tx),
            },
            rx,
        )
    }
}

impl<P: Processor> Processor for Tap<P> {
    type Command = P::Command;

    fn process(&mut self, buf: &mut [f32]) {
        self.inner.process(buf);
        if let Some(tx) = self.tx.as_mut() {
            for &s in buf.iter() {
                if tx.push(s).is_err() {
                    break;
                }
            }
        }
    }

    fn command(&mut self, cmd: Self::Command) {
        self.inner.command(cmd);
    }

    fn set_source_rate(&mut self, hz: u32) {
        self.inner.set_source_rate(hz);
    }

    fn latency_samples(&self) -> usize {
        self.inner.latency_samples()
    }
}

fn peak_db(p: f32) -> f32 {
    20.0 * p.max(1e-6).log10()
}

fn print_devices(title: &str, list: &[DeviceInfo]) {
    println!("{title}:");
    if list.is_empty() {
        println!("  (không có)");
    }
    for d in list {
        let mut flags = String::new();
        if d.is_default {
            flags.push_str(" [mặc định]");
        }
        if looks_like_bluetooth_handsfree(d) {
            flags.push_str(" [bluetooth-hfp]");
        }
        if find_virtual_cable(std::slice::from_ref(d)).is_some() {
            flags.push_str(" [virtual-cable]");
        }
        println!(
            "  {} | {} Hz | {} kênh{flags}",
            d.name, d.default_rate, d.channels
        );
    }
}

pub fn cmd_devices() -> Result<(), String> {
    let ins = list_inputs();
    let outs = list_outputs();
    print_devices("Thiết bị vào", &ins);
    print_devices("Thiết bị ra", &outs);
    Ok(())
}

pub struct LiveArgs {
    pub params: ChainParams,
    pub mode: LatencyMode,
    pub input: Option<String>,
    pub output: Option<String>,
    pub monitor: Option<String>,
    pub seconds: Option<f32>,
    pub bypass: bool,
    pub record: Option<PathBuf>,
}

fn stats_line(s: &timbre_engine::EngineStats, status: &ChainStatus) -> String {
    let cutoff = status.detected_cutoff_hz.load();
    let cutoff = if cutoff > 0.0 {
        format!("{cutoff:.0} Hz")
    } else {
        "n/a".to_string()
    };
    format!(
        "in {:>6.1} dB | out {:>6.1} dB | rate {}->{} | fill {:>5.1} ms | xrun {} | dropped {} | latency ~{:.0} ms | cutoff {}",
        peak_db(s.in_peak),
        peak_db(s.out_peak),
        s.input_rate,
        s.output_rate,
        s.fill_ms,
        s.xruns,
        s.dropped,
        s.est_latency_ms,
        cutoff
    )
}

fn drain(rx: &mut Consumer<f32>, out: &mut Vec<f32>) {
    while let Ok(s) = rx.pop() {
        out.push(s);
    }
}

pub fn cmd_live(a: LiveArgs) -> Result<(), String> {
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = Arc::clone(&stop);
        ctrlc::set_handler(move || stop.store(true, Ordering::SeqCst))
            .map_err(|e| e.to_string())?;
    }

    let mut chain = VoiceChain::new(a.mode);
    chain.command(ChainCommand::SetParams(a.params));
    let status = chain.status();
    let proc = ChainProcessor::new(chain);

    // 10 giây đệm cho luồng chính rút ra ghi.
    let (tap, mut rec_rx) = if a.record.is_some() {
        let (t, rx) = Tap::recording(proc, SAMPLE_RATE as usize * 10);
        (t, Some(rx))
    } else {
        (Tap::passthrough(proc), None)
    };

    let cfg = EngineConfig {
        input: a.input,
        output: a.output,
        monitor_enabled: a.monitor.is_some(),
        monitor: a.monitor,
        ..Default::default()
    };
    let mut engine = Engine::start(cfg, tap).map_err(|e| e.to_string())?;
    if a.bypass {
        engine.send(ChainCommand::SetBypass(true));
    }
    println!("đang chạy, Ctrl+C để dừng");

    let started = Instant::now();
    let mut next_print = started + Duration::from_secs(1);
    let mut recorded: Vec<f32> = Vec::new();
    let mut err = None;
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(50));
        if let Some(rx) = rec_rx.as_mut() {
            drain(rx, &mut recorded);
        }
        let now = Instant::now();
        if a.seconds
            .is_some_and(|s| now.duration_since(started).as_secs_f32() >= s)
        {
            break;
        }
        if now >= next_print {
            next_print += Duration::from_secs(1);
            let s = engine.stats();
            println!("{}", stats_line(&s, &status));
            if !s.running {
                err = Some(s.error.unwrap_or_else(|| "engine đã dừng".into()));
                break;
            }
        }
    }
    engine.stop();
    if let Some(rx) = rec_rx.as_mut() {
        drain(rx, &mut recorded);
    }
    if let Some(path) = a.record {
        wavio::write_wav(&path, &recorded)?;
        println!(
            "đã ghi {} ({:.2} s)",
            path.display(),
            recorded.len() as f32 / SAMPLE_RATE as f32
        );
    }
    err.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(n: usize) -> Vec<f32> {
        (0..n).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect()
    }

    #[test]
    fn processor_runs_and_stays_finite() {
        let mut p = ChainProcessor::new(VoiceChain::new(LatencyMode::Balanced));
        for _ in 0..40 {
            let mut b = tone(480);
            p.process(&mut b);
            assert!(b.iter().all(|v| v.is_finite()));
        }
        assert!(p.warmed);
        assert!(p.latency_samples() > 0);
    }

    #[test]
    fn tap_copies_processed_samples() {
        let proc = ChainProcessor::new(VoiceChain::new(LatencyMode::Low));
        let (mut tap, mut rx) = Tap::recording(proc, 4096);
        let mut b = tone(480);
        tap.process(&mut b);
        let mut got = Vec::new();
        drain(&mut rx, &mut got);
        assert_eq!(got, b);
    }

    #[test]
    fn tap_drops_when_full_without_blocking() {
        let proc = ChainProcessor::new(VoiceChain::new(LatencyMode::Low));
        let (mut tap, mut rx) = Tap::recording(proc, 100);
        let mut b = tone(480);
        tap.process(&mut b);
        let mut got = Vec::new();
        drain(&mut rx, &mut got);
        assert_eq!(got.len(), 100);
    }

    #[test]
    fn peak_db_floor() {
        assert!(peak_db(0.0) <= -119.0);
        assert!((peak_db(1.0)).abs() < 1e-4);
    }
}
