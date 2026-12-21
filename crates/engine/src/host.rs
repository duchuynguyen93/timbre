//! The cpal layer: builds the streams on the audio host thread and wires them to the
//! [`CaptureChain`] / [`Playout`] logic. Callbacks only convert formats and call into that logic.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, RingBuffer};

use crate::capture::CaptureChain;
use crate::convert::{Sample32, upmix_mono};
use crate::devices::{Direction, Role, default_config, device_name, pick};
use crate::engine::{EngineConfig, Route};
use crate::error::EngineError;
use crate::playout::Playout;
use crate::shared::Shared;
use crate::{MAX_BLOCK, OVERFLOW_FACTOR, Processor};

/// Frames rendered per step in the playback callback (bounds the scratch buffer).
const OUT_STEP: usize = 1024;

pub(crate) struct Opened {
    pub(crate) device: cpal::Device,
    pub(crate) name: String,
    pub(crate) config: StreamConfig,
    pub(crate) format: SampleFormat,
}

pub(crate) fn open(role: Role, name: Option<&str>) -> Result<Opened, EngineError> {
    let dir = role.dir();
    let device = pick(role, name)?;
    let dev_name = device_name(&device);
    let supported = default_config(&device, dir).map_err(|e| EngineError::DeviceConfig {
        kind: dir.label(),
        name: dev_name.clone(),
        reason: crate::error::backend_reason(&e),
    })?;
    let format = supported.sample_format();
    let config = supported.config();
    log::info!(
        "mở {}: \"{}\", {} Hz, {} kênh, {:?}",
        dir.label(),
        dev_name,
        config.sample_rate,
        config.channels,
        format
    );
    Ok(Opened {
        device,
        name: dev_name,
        config,
        format,
    })
}

pub(crate) fn on_stream_error(shared: &Shared, label: &str, e: &cpal::Error) {
    match e.kind() {
        ErrorKind::Xrun => {
            shared.xruns.fetch_add(1, Relaxed);
        }
        // Informational: the stream keeps running.
        ErrorKind::RealtimeDenied => {}
        _ => shared.fail(format!("{label} stream error: {e}")),
    }
}

pub(crate) fn unsupported(dir: Direction, o: &Opened) -> EngineError {
    EngineError::UnsupportedFormat {
        kind: dir.label(),
        name: o.name.clone(),
        format: format!("{:?}", o.format),
    }
}

fn build_input_typed<T, P>(
    o: &Opened,
    mut chain: CaptureChain<P>,
    shared: Arc<Shared>,
) -> Result<Stream, EngineError>
where
    T: SizedSample + Sample32,
    P: Processor,
{
    o.device
        .build_input_stream(
            o.config,
            move |data: &[T], _| chain.push(data),
            move |e| on_stream_error(&shared, "input", &e),
            None,
        )
        .map_err(|e| EngineError::BuildStream {
            kind: "input",
            name: o.name.clone(),
            reason: crate::error::backend_reason(&e),
        })
}

struct OutputState {
    playout: Playout<Consumer<f32>>,
    mono: Vec<f32>,
    channels: usize,
    /// Only the main output reports peak and fill.
    is_main: bool,
    shared: Arc<Shared>,
}

impl OutputState {
    fn fill<T: Sample32>(&mut self, data: &mut [T]) {
        let channels = self.channels;
        if self.is_main {
            self.shared
                .out_callback_frames
                .store((data.len() / channels) as u32, Relaxed);
        }
        for chunk in data.chunks_mut(channels * OUT_STEP) {
            let frames = chunk.len() / channels;
            let mono = &mut self.mono[..frames];
            let events = self.playout.render(mono);
            if events.xrun {
                self.shared.xruns.fetch_add(1, Relaxed);
            }
            if events.discarded > 0 {
                self.shared
                    .dropped
                    .fetch_add(events.discarded as u64, Relaxed);
            }
            if self.is_main {
                self.shared.out_peak.raise_to_peak_of(mono);
                self.shared
                    .fill_frames
                    .store(self.playout.smoothed_fill() as f32);
            }
            upmix_mono(mono, channels, chunk);
        }
    }
}

fn build_output_typed<T>(
    o: &Opened,
    mut state: OutputState,
    label: &'static str,
) -> Result<Stream, EngineError>
where
    T: SizedSample + Sample32,
{
    let shared = Arc::clone(&state.shared);
    o.device
        .build_output_stream(
            o.config,
            move |data: &mut [T], _| state.fill(data),
            move |e| on_stream_error(&shared, label, &e),
            None,
        )
        .map_err(|e| EngineError::BuildStream {
            kind: label,
            name: o.name.clone(),
            reason: crate::error::backend_reason(&e),
        })
}

fn build_output(
    o: &Opened,
    consumer: Consumer<f32>,
    target_frames: usize,
    is_main: bool,
    shared: &Arc<Shared>,
) -> Result<Stream, EngineError> {
    let label = if is_main { "output" } else { "monitor" };
    let playout = Playout::new(consumer, o.config.sample_rate, target_frames)?;
    if is_main {
        let delay = playout.resampler_delay_frames() as f32;
        shared
            .out_resampler_ms
            .store(delay * 1000.0 / o.config.sample_rate as f32);
    }
    let state = OutputState {
        playout,
        mono: vec![0.0; OUT_STEP],
        channels: usize::from(o.config.channels).max(1),
        is_main,
        shared: Arc::clone(shared),
    };
    match o.format {
        SampleFormat::F32 => build_output_typed::<f32>(o, state, label),
        SampleFormat::I16 => build_output_typed::<i16>(o, state, label),
        SampleFormat::U16 => build_output_typed::<u16>(o, state, label),
        _ => Err(unsupported(Direction::Output, o)),
    }
}

fn play(stream: &Stream, kind: &'static str, o: &Opened) -> Result<(), EngineError> {
    stream.play().map_err(|e| EngineError::PlayStream {
        kind,
        name: o.name.clone(),
        reason: crate::error::backend_reason(&e),
    })
}

/// Opens the devices and starts every stream. The returned streams must be kept alive (and
/// dropped) on the calling thread.
pub(crate) fn build<P: Processor>(
    config: &EngineConfig,
    mut processor: P,
    commands: Consumer<P::Command>,
    shared: &Arc<Shared>,
) -> Result<Vec<Stream>, EngineError> {
    let input = open(Role::Input, config.input.as_deref())?;
    let main = open(Role::MainOutput, config.output.as_deref())?;
    let monitor = if config.monitor_enabled {
        Some(open(Role::Listen, config.monitor.as_deref())?)
    } else {
        None
    };
    *shared.route.lock() = Route {
        input: input.name.clone(),
        output: main.name.clone(),
        monitor: monitor.as_ref().map(|m| m.name.clone()),
    };

    let target = config.target_frames();
    // Room for 3x target (where an over-full ring is cut back) plus a few big callbacks.
    let capacity = OVERFLOW_FACTOR * target + 8 * MAX_BLOCK + 4096;

    shared.input_rate.store(input.config.sample_rate, Relaxed);
    shared.output_rate.store(main.config.sample_rate, Relaxed);
    shared.monitor_rate.store(
        monitor.as_ref().map_or(0, |m| m.config.sample_rate),
        Relaxed,
    );

    let (main_tx, main_rx) = RingBuffer::<f32>::new(capacity);
    let mut producers = vec![main_tx];
    let mut monitor_rx = None;
    if monitor.is_some() {
        let (tx, rx) = RingBuffer::<f32>::new(capacity);
        producers.push(tx);
        monitor_rx = Some(rx);
    }

    processor.set_source_rate(input.config.sample_rate);
    let chain = CaptureChain::new(
        input.config.channels,
        input.config.sample_rate,
        processor,
        commands,
        producers,
        Arc::clone(shared),
    )?;

    let main_stream = build_output(&main, main_rx, target, true, shared)?;
    let monitor_stream = match (&monitor, monitor_rx) {
        (Some(m), Some(rx)) => Some((build_output(m, rx, target, false, shared)?, m)),
        _ => None,
    };
    let input_stream = match input.format {
        SampleFormat::F32 => build_input_typed::<f32, P>(&input, chain, Arc::clone(shared)),
        SampleFormat::I16 => build_input_typed::<i16, P>(&input, chain, Arc::clone(shared)),
        SampleFormat::U16 => build_input_typed::<u16, P>(&input, chain, Arc::clone(shared)),
        _ => Err(unsupported(Direction::Input, &input)),
    }?;

    shared.running.store(true, Relaxed);
    // Outputs first: they play silence while priming, then the mic starts feeding them.
    play(&main_stream, "output", &main)?;
    let mut streams = vec![main_stream];
    if let Some((s, m)) = monitor_stream {
        play(&s, "monitor", m)?;
        streams.push(s);
    }
    play(&input_stream, "input", &input)?;
    streams.push(input_stream);
    Ok(streams)
}
