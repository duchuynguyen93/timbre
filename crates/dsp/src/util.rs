//! Tiện ích nhỏ: đổi dB, nhiễu xorshift, bộ làm mượt, bộ theo đường bao.

use crate::SAMPLE_RATE;

pub const SR: f32 = SAMPLE_RATE as f32;

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}

/// Hệ số một cực cho hằng số thời gian `seconds`, bước `samples` mẫu.
#[inline]
pub fn pole_coef(seconds: f32, samples: f32) -> f32 {
    1.0 - (-samples / (seconds.max(1e-6) * SR)).exp()
}

/// Xorshift64*: nhiễu giả ngẫu nhiên, không cấp phát.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    /// Đều trong [-1, 1).
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) * (2.0 / 4_294_967_296.0) - 1.0
    }
}

/// Làm mượt một cực theo từng mẫu.
#[derive(Clone, Copy, Debug)]
pub struct Smooth {
    cur: f32,
    target: f32,
    coef: f32,
}

impl Smooth {
    pub fn new(v: f32, seconds: f32) -> Self {
        Self {
            cur: v,
            target: v,
            coef: pole_coef(seconds, 1.0),
        }
    }

    #[inline]
    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let d = self.target - self.cur;
        if d.abs() < 1e-7 {
            self.cur = self.target;
        } else {
            self.cur += self.coef * d;
        }
        self.cur
    }
}

/// Làm mượt theo khối (mỗi lần gọi `step(n)` là n mẫu trôi qua).
#[derive(Clone, Copy, Debug)]
pub struct BlockSmooth {
    cur: f32,
    pub target: f32,
    tau: f32,
}

impl BlockSmooth {
    pub fn new(v: f32, seconds: f32) -> Self {
        Self {
            cur: v,
            target: v,
            tau: seconds,
        }
    }

    #[inline]
    pub fn step(&mut self, n: usize) -> f32 {
        let d = self.target - self.cur;
        if d.abs() < 1e-5 {
            self.cur = self.target;
        } else {
            self.cur += pole_coef(self.tau, n as f32) * d;
        }
        self.cur
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.cur
    }
}

/// Theo đường bao biên độ (attack/release khác nhau).
#[derive(Clone, Copy, Debug)]
pub struct Follower {
    env: f32,
    att: f32,
    rel: f32,
}

impl Follower {
    pub fn new(attack_s: f32, release_s: f32) -> Self {
        Self {
            env: 0.0,
            att: pole_coef(attack_s, 1.0),
            rel: pole_coef(release_s, 1.0),
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let c = if x > self.env { self.att } else { self.rel };
        self.env += c * (x - self.env);
        self.env
    }
}

/// Dây trễ vòng, cấp phát một lần.
#[derive(Clone, Debug)]
pub struct Delay {
    buf: Vec<f32>,
    pos: usize,
}

impl Delay {
    /// Trễ đúng `n` mẫu (n = 0 là đi thẳng).
    pub fn new(n: usize) -> Self {
        Self {
            buf: vec![0.0; n],
            pos: 0,
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.buf.is_empty() {
            return x;
        }
        let y = self.buf[self.pos];
        self.buf[self.pos] = x;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
        y
    }
}
