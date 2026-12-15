//! Live mic -> gain -> output passthrough, for trying the engine on real devices.
//!
//!   cargo run -p timbre-engine --example live_passthrough -- --list
//!   cargo run -p timbre-engine --example live_passthrough -- \
//!       --input "<mic>" --output "<cable or speakers>" [--monitor "<headphones>"] \
//!       --seconds 10 --gain 1.0
//!
//! Warning: with speakers as output and a mic in the room this will feed back. Use headphones.
#![expect(clippy::print_stdout, reason = "example in thông số ra terminal")]
#![expect(clippy::print_stderr, reason = "example báo lỗi ra terminal")]

use std::time::{Duration, Instant};

use timbre_engine::{
    DeviceInfo, Engine, EngineConfig, Processor, find_virtual_cable, list_inputs, list_outputs,
    looks_like_bluetooth_handsfree,
};

struct Gain(f32);

impl Processor for Gain {
    type Command = f32;
    fn process(&mut self, buf: &mut [f32]) {
        for s in buf {
            *s *= self.0;
        }
    }
    fn command(&mut self, cmd: f32) {
        self.0 = cmd;
    }
    fn set_source_rate(&mut self, hz: u32) {
        println!("source rate: {hz} Hz");
    }
    fn latency_samples(&self) -> usize {
        0
    }
}

fn print_devices(title: &str, devices: &[DeviceInfo], cable: Option<&DeviceInfo>) {
    println!("{title}:");
    if devices.is_empty() {
        println!("  (none)");
    }
    for d in devices {
        let mut flags = Vec::new();
        if d.is_default {
            flags.push("default");
        }
        if looks_like_bluetooth_handsfree(d) {
            flags.push("Bluetooth HFP?");
        }
        if cable.is_some_and(|c| c == d) {
            flags.push("virtual cable");
        }
        println!(
            "  \"{}\"  {} Hz  {} ch  [{}]",
            d.name,
            d.default_rate,
            d.channels,
            flags.join(", ")
        );
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut config = EngineConfig::default();
    let mut seconds = 10u64;
    let mut gain = 1.0f32;
    let mut list = false;
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next().unwrap_or_else(|| {
                eprintln!("{name} needs a value");
                std::process::exit(2);
            })
        };
        match arg.as_str() {
            "--list" => list = true,
            "--input" => config.input = Some(value("--input")),
            "--output" => config.output = Some(value("--output")),
            "--monitor" => {
                config.monitor = Some(value("--monitor"));
                config.monitor_enabled = true;
            }
            "--seconds" => seconds = value("--seconds").parse().unwrap_or(10),
            "--gain" => gain = value("--gain").parse().unwrap_or(1.0),
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }

    if list {
        let outputs = list_outputs();
        print_devices("Inputs", &list_inputs(), None);
        print_devices("Outputs", &outputs, find_virtual_cable(&outputs));
        return;
    }

    let mut engine = match Engine::start(config, Gain(gain)) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("cannot start: {e}");
            std::process::exit(1);
        }
    };
    engine.send(gain);
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_secs(1));
        let s = engine.stats();
        println!(
            "in {:.2} out {:.2} | rates {}/{}/{:?} | fill {:.0} ms | xruns {} dropped {} | ~{:.0} ms{}{}",
            s.in_peak,
            s.out_peak,
            s.input_rate,
            s.output_rate,
            s.monitor_rate,
            s.fill_ms,
            s.xruns,
            s.dropped,
            s.est_latency_ms,
            if s.running { "" } else { " [stopped]" },
            s.error.map(|e| format!(" error: {e}")).unwrap_or_default()
        );
    }
    engine.stop();
}
