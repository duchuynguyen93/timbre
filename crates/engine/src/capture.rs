//! Capture side: device samples -> mono -> 48 kHz -> blocks -> `Processor` -> output rings.
//! No cpal in here, so it can be driven directly from tests. Real-time safe: no allocation, no
//! locks, no logging after construction.

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

use rtrb::{Consumer, Producer};

use crate::convert::{Sample32, downmix_to_mono};
use crate::error::EngineError;
use crate::resample::MonoResampler;
use crate::shared::Shared;
use crate::{ENGINE_RATE, MAX_BLOCK, Processor};

/// Frames downmixed per step (bounds the scratch buffer whatever the callback size is).
const MONO_STEP: usize = 1024;

/// Runs 48 kHz mono samples through the processor in blocks of at most `MAX_BLOCK`.
struct BlockRunner<P: Processor> {
    processor: P,
    commands: Consumer<P::Command>,
    outputs: Vec<Producer<f32>>,
    block: Vec<f32>,
    /// Delay of the input resampler (48 kHz samples), reported together with the processor's.
    input_delay: usize,
    shared: Arc<Shared>,
}

impl<P: Processor> BlockRunner<P> {
    fn run(&mut self, samples: &[f32]) {
        for piece in samples.chunks(MAX_BLOCK) {
            while let Ok(cmd) = self.commands.pop() {
                self.processor.command(cmd);
            }
            let block = &mut self.block[..piece.len()];
            block.copy_from_slice(piece);
            self.shared.in_peak.raise_to_peak_of(block);
            self.processor.process(block);
            self.shared.engine_latency_samples.store(
                (self.input_delay + self.processor.latency_samples()) as u32,
                Relaxed,
            );
            for out in &mut self.outputs {
                // Ring full: the new samples are dropped (the consumer is not keeping up).
                let free = out.slots().min(block.len());
                if free > 0 {
                    let _ = out.push_entire_slice(&block[..free]);
                }
                if free < block.len() {
                    self.shared
                        .dropped
                        .fetch_add((block.len() - free) as u64, Relaxed);
                }
            }
        }
    }
}

pub struct CaptureChain<P: Processor> {
    channels: usize,
    resampler: Option<MonoResampler>,
    mono: Vec<f32>,
    runner: BlockRunner<P>,
}

impl<P: Processor> CaptureChain<P> {
    /// `outputs`: one ring producer per destination (main, then monitor if enabled).
    pub fn new(
        channels: u16,
        input_rate: u32,
        processor: P,
        commands: Consumer<P::Command>,
        outputs: Vec<Producer<f32>>,
        shared: Arc<Shared>,
    ) -> Result<Self, EngineError> {
        let resampler = if input_rate == ENGINE_RATE {
            None
        } else {
            Some(MonoResampler::new(input_rate, ENGINE_RATE)?)
        };
        let delay = resampler.as_ref().map_or(0, MonoResampler::delay_frames);
        shared
            .engine_latency_samples
            .store((delay + processor.latency_samples()) as u32, Relaxed);
        Ok(Self {
            channels: usize::from(channels).max(1),
            resampler,
            mono: vec![0.0; MONO_STEP],
            runner: BlockRunner {
                processor,
                commands,
                outputs,
                block: vec![0.0; MAX_BLOCK],
                input_delay: delay,
                shared,
            },
        })
    }

    /// Handles one device callback worth of interleaved samples.
    pub fn push<T: Sample32>(&mut self, data: &[T]) {
        self.runner
            .shared
            .in_callback_frames
            .store((data.len() / self.channels) as u32, Relaxed);
        for piece in data.chunks(self.channels * MONO_STEP) {
            let n = downmix_to_mono(piece, self.channels, &mut self.mono);
            let mono = &self.mono[..n];
            match &mut self.resampler {
                Some(r) => {
                    let runner = &mut self.runner;
                    r.feed(mono, |chunk| runner.run(chunk));
                }
                None => self.runner.run(mono),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    struct Gain(f32);
    impl Processor for Gain {
        type Command = f32;
        fn process(&mut self, buf: &mut [f32]) {
            assert!(buf.len() <= MAX_BLOCK);
            for s in buf {
                *s *= self.0;
            }
        }
        fn command(&mut self, cmd: f32) {
            self.0 = cmd;
        }
        fn set_source_rate(&mut self, _hz: u32) {}
        fn latency_samples(&self) -> usize {
            7
        }
    }

    fn chain(
        channels: u16,
        rate: u32,
    ) -> (
        CaptureChain<Gain>,
        Producer<f32>,
        Consumer<f32>,
        Arc<Shared>,
    ) {
        let (cmd_p, cmd_c) = RingBuffer::new(16);
        let (out_p, out_c) = RingBuffer::new(1 << 18);
        let shared = Arc::new(Shared::default());
        let c = CaptureChain::new(
            channels,
            rate,
            Gain(1.0),
            cmd_c,
            vec![out_p],
            Arc::clone(&shared),
        )
        .unwrap();
        (c, cmd_p, out_c, shared)
    }

    fn drain(c: &mut Consumer<f32>) -> Vec<f32> {
        let mut v = Vec::new();
        while let Ok(x) = c.pop() {
            v.push(x);
        }
        v
    }

    #[test]
    fn passthrough_at_48k_mono_in_big_callbacks() {
        let (mut c, _cmd, mut out, shared) = chain(1, 48_000);
        let data: Vec<f32> = (0..3000).map(|i| (i as f32 * 0.001).sin() * 0.5).collect();
        c.push(&data);
        let got = drain(&mut out);
        assert_eq!(got, data);
        assert!((shared.in_peak.take() - 0.5).abs() < 0.01);
        assert_eq!(shared.engine_latency_samples.load(Relaxed), 7);
    }

    #[test]
    fn commands_are_applied_before_the_next_block() {
        let (mut c, mut cmd, mut out, _s) = chain(1, 48_000);
        assert!(cmd.push(0.5).is_ok());
        c.push(&[1.0f32; 100]);
        assert!(drain(&mut out).iter().all(|&v| v == 0.5));
    }

    #[test]
    fn stereo_i16_16k_becomes_mono_48k() {
        let (mut c, _cmd, mut out, shared) = chain(2, 16_000);
        // 1 kHz in both channels, 1 s, in callbacks of 160 frames.
        let frames: Vec<i16> = (0..16_000)
            .flat_map(|i| {
                let v = ((2.0 * std::f64::consts::PI * 1000.0 * f64::from(i) / 16_000.0).sin()
                    * 16_000.0) as i16;
                [v, v]
            })
            .collect();
        for cb in frames.chunks(320) {
            c.push(cb);
        }
        let got = drain(&mut out);
        assert!((got.len() as i64 - 48_000).abs() < 300, "len {}", got.len());
        let peak = got[5000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 16_000.0 / 32_768.0).abs() < 0.03, "peak {peak}");
        assert!(shared.engine_latency_samples.load(Relaxed) > 7);
    }

    #[test]
    fn full_ring_drops_new_samples_and_counts_them() {
        let (cmd_p, cmd_c) = RingBuffer::<f32>::new(4);
        let _ = cmd_p;
        let (out_p, mut out_c) = RingBuffer::new(100);
        let shared = Arc::new(Shared::default());
        let mut c = CaptureChain::new(
            1,
            48_000,
            Gain(1.0),
            cmd_c,
            vec![out_p],
            Arc::clone(&shared),
        )
        .unwrap();
        let data: Vec<f32> = (0..250).map(|i| i as f32).collect();
        c.push(&data);
        assert_eq!(shared.dropped.load(Relaxed), 150);
        let got = drain(&mut out_c);
        assert_eq!(got.len(), 100);
        assert_eq!(got[99], 99.0);
    }
}
