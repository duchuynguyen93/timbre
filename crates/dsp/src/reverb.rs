//! Freeverb mono rút gọn: 8 comb + 4 allpass, độ trễ quy về 48 kHz.

use crate::util::{BlockSmooth, Smooth};

const COMB_44K: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_44K: [usize; 4] = [556, 441, 341, 225];
const INPUT_GAIN: f32 = 0.015;
const WET_SCALE: f32 = 3.0;
const DAMP: f32 = 0.4;

fn scale(n: usize) -> usize {
    (n as f32 * 48_000.0 / 44_100.0).round() as usize
}

struct Comb {
    buf: Vec<f32>,
    pos: usize,
    store: f32,
}

impl Comb {
    fn new(n: usize) -> Self {
        Self {
            buf: vec![0.0; n],
            pos: 0,
            store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32, feedback: f32) -> f32 {
        let y = self.buf[self.pos];
        self.store = y * (1.0 - DAMP) + self.store * DAMP;
        self.buf[self.pos] = x + self.store * feedback;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
        y
    }
}

struct Allpass {
    buf: Vec<f32>,
    pos: usize,
}

impl Allpass {
    fn new(n: usize) -> Self {
        Self {
            buf: vec![0.0; n],
            pos: 0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let b = self.buf[self.pos];
        self.buf[self.pos] = x + b * 0.5;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
        b - x
    }
}

pub struct Reverb {
    combs: Vec<Comb>,
    allpass: Vec<Allpass>,
    mix: Smooth,
    size: BlockSmooth,
    feedback: f32,
}

impl Reverb {
    pub fn new() -> Self {
        Self {
            combs: COMB_44K.iter().map(|&n| Comb::new(scale(n))).collect(),
            allpass: ALLPASS_44K
                .iter()
                .map(|&n| Allpass::new(scale(n)))
                .collect(),
            mix: Smooth::new(0.0, 0.02),
            size: BlockSmooth::new(0.5, 0.05),
            feedback: 0.84,
        }
    }

    pub fn set(&mut self, mix: f32, size: f32, n: usize) {
        self.mix.set(mix);
        self.size.target = size;
        self.feedback = 0.7 + 0.28 * self.size.step(n);
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        for x in buf {
            let input = *x * INPUT_GAIN;
            let mut acc = 0.0;
            for c in &mut self.combs {
                acc += c.process(input, self.feedback);
            }
            for a in &mut self.allpass {
                acc = a.process(acc);
            }
            let m = self.mix.next();
            *x = *x * (1.0 - 0.4 * m) + acc * WET_SCALE * m;
        }
    }
}
