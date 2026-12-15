//! Clock-drift compensation between the capture and the playback device.
//!
//! The capture device and the playback device each run on their own crystal, so the ring between
//! them slowly fills or drains. [`DriftController`] watches the (smoothed) ring fill and asks for
//! a read ratio of `1 ± 0.005`; [`FracReader`] reads the ring at that fractional ratio with
//! Catmull-Rom interpolation. Both are pure: no cpal, no allocation.

use crate::ENGINE_RATE;

/// The ratio never leaves `1 ± MAX_DEVIATION`.
pub const MAX_DEVIATION: f64 = 0.005;

/// Time constant (s) of the low-pass on the measured fill. It must be long compared with a
/// callback so the sawtooth caused by chunked producers/consumers does not modulate the ratio.
const FILL_FILTER_TAU: f64 = 1.0;
/// Natural frequency (rad/s) of the control loop; damping ratio is 1.
const LOOP_OMEGA: f64 = 0.15;

/// Where the playback side pulls 48 kHz mono samples from. Implemented for `rtrb::Consumer`.
pub trait Source {
    /// Samples ready to pop.
    fn available(&self) -> usize;
    fn pop(&mut self) -> Option<f32>;
    /// Drops up to `n` samples, returns how many were dropped.
    fn discard(&mut self, n: usize) -> usize;
}

impl Source for rtrb::Consumer<f32> {
    #[inline]
    fn available(&self) -> usize {
        self.slots()
    }
    #[inline]
    fn pop(&mut self) -> Option<f32> {
        rtrb::Consumer::pop(self).ok()
    }
    fn discard(&mut self, n: usize) -> usize {
        let n = n.min(self.slots());
        if let Ok(chunk) = self.read_chunk(n) {
            chunk.commit_all();
            n
        } else {
            0
        }
    }
}

/// PI controller steering the read ratio from the ring fill.
///
/// The plant is an integrator (`d fill / dt = -48000 * (ratio - 1) + drift`), so a PI controller
/// with the gains below gives a critically damped loop and removes the steady-state error.
#[derive(Debug, Clone)]
pub struct DriftController {
    target: f64,
    kp: f64,
    ki: f64,
    smooth: f64,
    integ: f64,
    ratio: f64,
}

impl DriftController {
    /// `target_frames`: desired ring fill in 48 kHz frames.
    pub fn new(target_frames: usize) -> Self {
        let target = target_frames.max(1) as f64;
        // x = (fill - target) / target;  x'' = -A (kp x' + ki x),  A = rate / target.
        let a = f64::from(ENGINE_RATE) / target;
        Self {
            target,
            kp: 2.0 * LOOP_OMEGA / a,
            ki: LOOP_OMEGA * LOOP_OMEGA / a,
            smooth: target,
            integ: 0.0,
            ratio: 1.0,
        }
    }

    /// Forgets all history and restarts from `fill` frames.
    pub fn reset(&mut self, fill: usize) {
        self.smooth = fill as f64;
        self.integ = 0.0;
        self.ratio = 1.0;
    }

    /// Re-anchors the fill filter after samples were discarded; keeps the learned drift offset.
    pub fn resync(&mut self, fill: usize) {
        self.smooth = fill as f64;
    }

    /// Feeds the current fill (48 kHz frames) measured `dt` seconds after the previous call and
    /// returns the new read ratio: source frames consumed per output frame.
    pub fn update(&mut self, fill: usize, dt: f64) -> f64 {
        let alpha = 1.0 - (-dt / FILL_FILTER_TAU).exp();
        self.smooth += alpha * (fill as f64 - self.smooth);
        let x = (self.smooth - self.target) / self.target;
        let raw = self.kp * x + self.integ;
        let u = raw.clamp(-MAX_DEVIATION, MAX_DEVIATION);
        // Anti-windup: only integrate while the output is not saturated.
        if (raw - u).abs() < f64::EPSILON {
            self.integ = (self.integ + self.ki * x * dt).clamp(-MAX_DEVIATION, MAX_DEVIATION);
        }
        self.ratio = 1.0 + u;
        self.ratio
    }

    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    /// Fill (48 kHz frames) after the low-pass.
    pub fn smoothed_fill(&self) -> f64 {
        self.smooth
    }
}

/// Reads a [`Source`] at a fractional ratio with Catmull-Rom (cubic) interpolation.
///
/// With ratio exactly 1.0 the output is the input delayed by a fixed amount (`out[i] == in[i + 1]`;
/// three further samples sit in the history). Underruns do not corrupt the state: [`next`](Self::next)
/// returns `None` and resumes where it stopped once the source has data again.
#[derive(Debug, Clone)]
pub struct FracReader {
    /// `h[1]..h[2]` is the interval being interpolated.
    h: [f32; 4],
    /// Position inside that interval, `[0, 1)`.
    t: f64,
    /// Source samples to pop before the next output can be produced.
    owed: u32,
}

impl Default for FracReader {
    fn default() -> Self {
        Self::new()
    }
}

impl FracReader {
    pub fn new() -> Self {
        Self {
            h: [0.0; 4],
            t: 0.0,
            owed: 4,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Produces one output sample at read `ratio` (source samples consumed per output sample,
    /// clamped to `1 ± 1%`). `None` when the source ran dry.
    #[inline]
    pub fn next<S: Source>(&mut self, ratio: f64, src: &mut S) -> Option<f32> {
        while self.owed > 0 {
            let v = src.pop()?;
            self.h = [self.h[1], self.h[2], self.h[3], v];
            self.owed -= 1;
        }
        let y = catmull_rom(&self.h, self.t as f32);
        self.t += ratio.clamp(0.99, 1.01);
        let whole = self.t.floor();
        self.t -= whole;
        self.owed = whole as u32;
        Some(y)
    }
}

#[inline]
fn catmull_rom(h: &[f32; 4], t: f32) -> f32 {
    let [p0, p1, p2, p3] = *h;
    p1 + 0.5
        * t
        * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct Queue(VecDeque<f32>);

    impl Source for Queue {
        fn available(&self) -> usize {
            self.0.len()
        }
        fn pop(&mut self) -> Option<f32> {
            self.0.pop_front()
        }
        fn discard(&mut self, n: usize) -> usize {
            let n = n.min(self.0.len());
            self.0.drain(..n);
            n
        }
    }

    fn sine(n: usize, freq: f64, rate: f64) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * freq * i as f64 / rate).sin() as f32)
            .collect()
    }

    /// Frequency from rising zero crossings (sub-sample interpolated).
    fn measure_freq(x: &[f32], rate: f64) -> f64 {
        let mut first = None;
        let mut last = 0.0;
        let mut count = 0usize;
        for i in 1..x.len() {
            if x[i - 1] < 0.0 && x[i] >= 0.0 {
                let pos = (i - 1) as f64 + f64::from(-x[i - 1] / (x[i] - x[i - 1]));
                if first.is_none() {
                    first = Some(pos);
                } else {
                    count += 1;
                }
                last = pos;
            }
        }
        count as f64 * rate / (last - first.unwrap())
    }

    #[test]
    fn ratio_one_is_exact_with_fixed_delay() {
        let input = sine(2000, 1000.0, 48_000.0);
        let mut src = Queue(input.iter().copied().collect());
        let mut r = FracReader::new();
        let mut out = Vec::new();
        while let Some(v) = r.next(1.0, &mut src) {
            out.push(v);
        }
        assert!(out.len() > 1900);
        for (i, v) in out.iter().enumerate() {
            assert!((v - input[i + 1]).abs() < 1e-6, "i={i}");
        }
    }

    #[test]
    fn ratio_1_003_keeps_pitch_within_tolerance() {
        let input = sine(48_000, 1000.0, 48_000.0);
        let mut src = Queue(input.into_iter().collect());
        let mut r = FracReader::new();
        let mut out = Vec::new();
        while let Some(v) = r.next(1.003, &mut src) {
            out.push(v);
        }
        let f = measure_freq(&out, 48_000.0);
        // Reading 0.3 % faster raises the pitch by 0.3 %; it must stay a clean 1 kHz tone.
        assert!((f - 1000.0 * 1.003).abs() < 1.0, "f = {f}");
        assert!((f - 1000.0).abs() / 1000.0 < 0.005, "f = {f}");
        let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 0.01, "peak = {peak}");
    }

    #[test]
    fn dry_source_resumes_without_glitch() {
        let input = sine(400, 500.0, 48_000.0);
        let mut src = Queue(VecDeque::new());
        let mut r = FracReader::new();
        assert_eq!(r.next(1.0, &mut src), None);
        let mut out = Vec::new();
        for chunk in input.chunks(37) {
            src.0.extend(chunk.iter().copied());
            while let Some(v) = r.next(1.0, &mut src) {
                out.push(v);
            }
        }
        for (i, v) in out.iter().enumerate() {
            assert!((v - input[i + 1]).abs() < 1e-6, "i={i}");
        }
    }

    #[test]
    fn controller_is_neutral_at_target() {
        let mut c = DriftController::new(2400);
        for _ in 0..1000 {
            c.update(2400, 0.01);
        }
        assert!((c.ratio() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn controller_direction_and_clamp() {
        let mut c = DriftController::new(2400);
        for _ in 0..2000 {
            c.update(20_000, 0.01);
        }
        assert!(c.ratio() > 1.0 && c.ratio() <= 1.0 + MAX_DEVIATION + 1e-12);
        let mut c = DriftController::new(2400);
        for _ in 0..2000 {
            c.update(0, 0.01);
        }
        assert!(c.ratio() < 1.0 && c.ratio() >= 1.0 - MAX_DEVIATION - 1e-12);
    }

    #[test]
    fn controller_ignores_sawtooth() {
        let mut c = DriftController::new(2880);
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for i in 0..3000 {
            // +-480 frame sawtooth around the target, 10 ms period.
            let fill = if i % 2 == 0 { 2880 + 480 } else { 2880 - 480 };
            let r = c.update(fill, 0.005);
            if i > 1000 {
                lo = lo.min(r);
                hi = hi.max(r);
            }
        }
        assert!(hi - lo < 1e-4, "ratio jitter {}", hi - lo);
    }
}
