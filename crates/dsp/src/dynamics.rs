//! Nén RMS, gain ra, limiter mềm (|out| <= 0.99 tuyệt đối).

use crate::util::{Smooth, db_to_lin, pole_coef};

pub const CEILING: f32 = 0.99;
const KNEE_START: f32 = 0.7;

pub struct Dynamics {
    compress: Smooth,
    out_gain: Smooth,
    power: f32,
    gr_db: f32,
    c_pow: f32,
    c_att: f32,
    c_rel: f32,
}

impl Dynamics {
    pub fn new() -> Self {
        Self {
            compress: Smooth::new(0.0, 0.02),
            out_gain: Smooth::new(1.0, 0.02),
            power: 0.0,
            gr_db: 0.0,
            c_pow: pole_coef(0.01, 1.0),
            c_att: pole_coef(0.005, 1.0),
            c_rel: pole_coef(0.12, 1.0),
        }
    }

    pub fn set(&mut self, compress: f32, out_db: f32) {
        self.compress.set(compress);
        self.out_gain.set(db_to_lin(out_db));
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        for s in buf {
            let c = self.compress.next();
            let g_out = self.out_gain.next();
            let mut x = *s;
            if c > 0.0 || self.gr_db > 0.001 {
                let thr = -24.0 + (1.0 - c) * 18.0;
                let ratio = 1.0 + c * 5.0;
                let slope = 1.0 - 1.0 / ratio;
                // Makeup tự động vừa phải.
                let makeup = 0.3 * (-thr) * slope;
                self.power += self.c_pow * (x * x - self.power);
                let level = 10.0 * (self.power + 1e-12).log10();
                let target = ((level - thr) * slope).max(0.0);
                let k = if target > self.gr_db {
                    self.c_att
                } else {
                    self.c_rel
                };
                self.gr_db += k * (target - self.gr_db);
                x *= db_to_lin(makeup - self.gr_db);
            }
            *s = soft_limit(x * g_out);
        }
    }
}

/// Giới hạn mềm: tuyến tính tới KNEE_START, sau đó tanh tiệm cận CEILING.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let a = x.abs();
    let y = if a <= KNEE_START {
        a
    } else {
        let room = CEILING - KNEE_START;
        KNEE_START + room * ((a - KNEE_START) / room).tanh()
    };
    y.min(CEILING).copysign(x)
}
