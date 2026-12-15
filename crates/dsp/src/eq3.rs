//! EQ 3 dải: low shelf 150 Hz, mid peak, high shelf 6 kHz.

use crate::biquad::{Biquad, Coef};
use crate::util::BlockSmooth;

pub struct Eq3 {
    low: BlockSmooth,
    mid: BlockSmooth,
    mid_hz: BlockSmooth,
    high: BlockSmooth,
    f_low: Biquad,
    f_mid: Biquad,
    f_high: Biquad,
    last: [f32; 4],
}

impl Eq3 {
    pub fn new() -> Self {
        let s = |v| BlockSmooth::new(v, 0.02);
        Self {
            low: s(0.0),
            mid: s(0.0),
            mid_hz: s(1500.0),
            high: s(0.0),
            f_low: Biquad::identity(),
            f_mid: Biquad::identity(),
            f_high: Biquad::identity(),
            last: [0.0, 0.0, 1500.0, 0.0],
        }
    }

    /// Đặt đích và cập nhật hệ số cho khối `n` mẫu.
    pub fn update(&mut self, low_db: f32, mid_db: f32, mid_hz: f32, high_db: f32, n: usize) {
        self.low.target = low_db;
        self.mid.target = mid_db;
        self.mid_hz.target = mid_hz;
        self.high.target = high_db;
        let (l, m, h, hz) = (
            self.low.step(n),
            self.mid.step(n),
            self.high.step(n),
            self.mid_hz.step(n),
        );
        if (l - self.last[0]).abs() > 0.002 {
            self.f_low.set(Coef::low_shelf(150.0, l));
            self.last[0] = l;
        }
        if (m - self.last[1]).abs() > 0.002 || (hz - self.last[2]).abs() > 0.002 * hz {
            self.f_mid.set(Coef::peaking(hz, 0.9, m));
            self.last[1] = m;
            self.last[2] = hz;
        }
        if (h - self.last[3]).abs() > 0.002 {
            self.f_high.set(Coef::high_shelf(6000.0, h));
            self.last[3] = h;
        }
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        for x in buf {
            let y = self.f_low.process(*x);
            let y = self.f_mid.process(y);
            *x = self.f_high.process(y);
        }
    }
}
