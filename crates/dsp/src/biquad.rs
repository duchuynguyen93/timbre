//! Biquad RBJ (Audio EQ Cookbook), dạng transposed direct form II.

use crate::util::SR;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub struct Coef {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Coef {
    pub const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    fn norm(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        let inv = 1.0 / a0;
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
        }
    }

    fn w0(fc: f32) -> (f32, f32) {
        let fc = fc.clamp(10.0, SR * 0.49);
        let w0 = TAU * fc / SR;
        (w0.sin(), w0.cos())
    }

    pub fn lowpass(fc: f32, q: f32) -> Self {
        let (s, c) = Self::w0(fc);
        let alpha = s / (2.0 * q);
        Self::norm(
            (1.0 - c) * 0.5,
            1.0 - c,
            (1.0 - c) * 0.5,
            1.0 + alpha,
            -2.0 * c,
            1.0 - alpha,
        )
    }

    pub fn highpass(fc: f32, q: f32) -> Self {
        let (s, c) = Self::w0(fc);
        let alpha = s / (2.0 * q);
        Self::norm(
            (1.0 + c) * 0.5,
            -(1.0 + c),
            (1.0 + c) * 0.5,
            1.0 + alpha,
            -2.0 * c,
            1.0 - alpha,
        )
    }

    /// Band-pass, đỉnh 0 dB.
    pub fn bandpass(fc: f32, q: f32) -> Self {
        let (s, c) = Self::w0(fc);
        let alpha = s / (2.0 * q);
        Self::norm(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    pub fn peaking(fc: f32, q: f32, gain_db: f32) -> Self {
        let (s, c) = Self::w0(fc);
        let a = 10f32.powf(gain_db / 40.0);
        let alpha = s / (2.0 * q);
        Self::norm(
            1.0 + alpha * a,
            -2.0 * c,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * c,
            1.0 - alpha / a,
        )
    }

    pub fn low_shelf(fc: f32, gain_db: f32) -> Self {
        let (s, c) = Self::w0(fc);
        let a = 10f32.powf(gain_db / 40.0);
        let alpha = s * 0.5 * 2f32.sqrt(); // slope S = 1
        let t = 2.0 * a.sqrt() * alpha;
        Self::norm(
            a * ((a + 1.0) - (a - 1.0) * c + t),
            2.0 * a * ((a - 1.0) - (a + 1.0) * c),
            a * ((a + 1.0) - (a - 1.0) * c - t),
            (a + 1.0) + (a - 1.0) * c + t,
            -2.0 * ((a - 1.0) + (a + 1.0) * c),
            (a + 1.0) + (a - 1.0) * c - t,
        )
    }

    pub fn high_shelf(fc: f32, gain_db: f32) -> Self {
        let (s, c) = Self::w0(fc);
        let a = 10f32.powf(gain_db / 40.0);
        let alpha = s * 0.5 * 2f32.sqrt();
        let t = 2.0 * a.sqrt() * alpha;
        Self::norm(
            a * ((a + 1.0) + (a - 1.0) * c + t),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
            a * ((a + 1.0) + (a - 1.0) * c - t),
            (a + 1.0) - (a - 1.0) * c + t,
            2.0 * ((a - 1.0) - (a + 1.0) * c),
            (a + 1.0) - (a - 1.0) * c - t,
        )
    }

    /// Biên độ đáp ứng tần số tại `f` Hz (dùng cho test).
    pub fn magnitude(&self, f: f32) -> f32 {
        let w = PI * 2.0 * f / SR;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = -(self.b1 * s1 + self.b2 * s2);
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = -(self.a1 * s1 + self.a2 * s2);
        ((nr * nr + ni * ni) / (dr * dr + di * di)).sqrt()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    c: Coef,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn new(c: Coef) -> Self {
        Self {
            c,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn identity() -> Self {
        Self::new(Coef::IDENTITY)
    }

    #[inline]
    pub fn set(&mut self, c: Coef) {
        self.c = c;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.c.b0 * x + self.z1;
        self.z1 = self.c.b1 * x - self.c.a1 * y + self.z2;
        self.z2 = self.c.b2 * x - self.c.a2 * y;
        y
    }

    pub fn process_block(&mut self, buf: &mut [f32]) {
        for x in buf {
            *x = self.process(*x);
        }
    }
}

/// Q của hai tầng Butterworth bậc 4.
const BW4_Q: [f32; 2] = [0.541_196_1, 1.306_563];

/// Butterworth bậc 4 (2 biquad), thấp qua hoặc cao qua.
#[derive(Clone, Copy, Debug)]
pub struct Butter4 {
    s: [Biquad; 2],
    high: bool,
}

impl Butter4 {
    pub fn lowpass(fc: f32) -> Self {
        let mut f = Self {
            s: [Biquad::identity(); 2],
            high: false,
        };
        f.set_cutoff(fc);
        f
    }

    pub fn highpass(fc: f32) -> Self {
        let mut f = Self {
            s: [Biquad::identity(); 2],
            high: true,
        };
        f.set_cutoff(fc);
        f
    }

    pub fn set_cutoff(&mut self, fc: f32) {
        for (b, q) in self.s.iter_mut().zip(BW4_Q) {
            b.set(if self.high {
                Coef::highpass(fc, q)
            } else {
                Coef::lowpass(fc, q)
            });
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.s[0].process(x);
        self.s[1].process(y)
    }
}

/// Band-pass bậc 4 (HP 2 + LP 2) giữa `lo` và `hi`.
#[derive(Clone, Copy, Debug)]
pub struct BandPass4 {
    hp: Biquad,
    lp: Biquad,
}

impl BandPass4 {
    pub fn new(lo: f32, hi: f32) -> Self {
        let mut b = Self {
            hp: Biquad::identity(),
            lp: Biquad::identity(),
        };
        b.set_band(lo, hi);
        b
    }

    pub fn set_band(&mut self, lo: f32, hi: f32) {
        self.hp
            .set(Coef::highpass(lo, std::f32::consts::FRAC_1_SQRT_2));
        self.lp
            .set(Coef::lowpass(hi, std::f32::consts::FRAC_1_SQRT_2));
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.hp.process(x);
        self.lp.process(y)
    }
}
