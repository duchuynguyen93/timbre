//! TD-PSOLA streaming cho chế độ độ trễ Thấp: đổi cao độ + formant với trễ cố định
//! `LATENCY` (25 ms). Thay Signalsmith ở Low vì block 30 ms không phân giải nổi hài
//! của giọng nam ~100 Hz (lệch cao độ ~18% khi hạ giọng).
//!
//! Dòng chảy: YIN (trên tín hiệu giảm 4 lần) cho biết hữu thanh/vô thanh + chu kỳ gần
//! đúng; đánh dấu epoch bằng đỉnh trong từng chu kỳ; tổng hợp đặt grain (Hann 2 chu kỳ)
//! tại các mốc cách nhau `T / ratio`. Vô thanh: mốc cách đều `UNV` và không đổi cao độ.
//! Formant: mỗi grain hữu thanh được resample theo hệ số `2^(formant/12)` trước OLA.
//!
//! Căn thời gian (n = số mẫu đã nhận, τ = trục thời gian vào): grain tại τ_j lấy mốc phân
//! tích gần nhất ở phía trước (≤ τ_j), chạy khi n ≥ τ_j + `HOLD` (lúc đó mốc đã dò xong và
//! nửa phải của grain đã có), nửa trái/phải của grain ra tối đa `LATENCY - HOLD` quanh τ_j,
//! nên mẫu ra tại τ = n - `LATENCY` đã hoàn chỉnh. Không cấp phát trong `process`.

use crate::biquad::Butter4;
use crate::util::{Delay, Smooth};
use std::f64::consts::PI;

/// Độ trễ cố định (mẫu) = 25 ms.
pub const LATENCY: usize = 1200;
/// Chờ sau mốc tổng hợp: nửa phải tối đa của grain nguồn + dư nội suy.
const HOLD: usize = SRC_MAX + 16;
/// Nửa grain tối đa ở đầu ra.
const OUT_MAX: usize = LATENCY - HOLD;
/// Nửa grain nguồn tối đa (chu kỳ ≥ ~100 Hz dùng đủ 2 chu kỳ, thấp hơn thì rút gọn).
const SRC_MAX: usize = 480;
/// Khoảng cách mốc ở đoạn vô thanh (4 ms).
const UNV: usize = 192;

const DEC: usize = 4;
/// Bước cập nhật cao độ (2.5 ms).
const HOP: usize = 120;
/// Cửa sổ YIN 25 ms ở 12 kHz.
const W: usize = 300;
const TAU_MIN: usize = 20; // 600 Hz
const TAU_MAX: usize = 200; // 60 Hz
const YIN_THRESHOLD: f32 = 0.2;
/// Ngưỡng RMS dưới đó coi là im lặng.
const GATE_MS: f32 = 4e-6;

const X_LEN: usize = 8192;
const DEC_LEN: usize = 1024;
const OLA_LEN: usize = 4096;
const MARKS: usize = 128;

#[derive(Clone, Copy, Default)]
struct Mark {
    pos: i64,
    period: f32,
    voiced: bool,
}

pub struct Psola {
    x: Vec<f32>,
    n: i64,

    lp: Butter4,
    dec: Vec<f32>,
    n_dec: usize,
    since_hop: usize,
    d: Vec<f32>,
    cum: Vec<f32>,
    est_hist: [(bool, f32); 3],
    est_voiced: bool,
    est_t: f32,

    marks: [Mark; MARKS],
    mark_head: usize,
    mark_count: usize,
    last: i64,
    prev_voiced: bool,
    t_cur: f32,
    pol: f32,

    ola: Vec<f32>,
    next_tau: f64,
    emit: i64,

    ratio: f32,
    form: f32,
    act: Smooth,
    delay: Delay,
}

#[inline]
fn cubic(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    p1 + 0.5
        * t
        * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
}

impl Default for Psola {
    fn default() -> Self {
        Self::new()
    }
}

impl Psola {
    pub fn new() -> Self {
        Self {
            x: vec![0.0; X_LEN],
            n: 0,
            lp: Butter4::lowpass(2400.0),
            dec: vec![0.0; DEC_LEN],
            n_dec: 0,
            since_hop: 0,
            d: vec![0.0; TAU_MAX + 1],
            cum: vec![1.0; TAU_MAX + 1],
            est_hist: [(false, 0.0); 3],
            est_voiced: false,
            est_t: 0.0,
            marks: [Mark::default(); MARKS],
            mark_head: 0,
            mark_count: 0,
            last: 0,
            prev_voiced: false,
            t_cur: 0.0,
            pol: 1.0,
            ola: vec![0.0; OLA_LEN],
            next_tau: 0.0,
            emit: -(LATENCY as i64),
            ratio: 1.0,
            form: 1.0,
            act: Smooth::new(0.0, 0.02),
            delay: Delay::new(LATENCY),
        }
    }

    pub fn latency(&self) -> usize {
        LATENCY
    }

    /// Đặt cao độ/formant (bán cung) cho khối kế tiếp.
    pub fn set(&mut self, pitch_st: f32, formant_st: f32) {
        self.ratio = (pitch_st / 12.0).exp2();
        self.form = (formant_st / 12.0).exp2();
        let on = pitch_st.abs() > 0.01 || formant_st.abs() > 0.01;
        self.act.set(if on { 1.0 } else { 0.0 });
    }

    #[inline]
    fn xat(&self, i: i64) -> f32 {
        self.x[(i as usize) & (X_LEN - 1)]
    }

    /// Xử lý tại chỗ; mọi độ dài khối.
    pub fn process(&mut self, buf: &mut [f32]) {
        // 1: nạp mẫu, giảm tần số lấy mẫu, cập nhật cao độ mỗi HOP.
        for &v in buf.iter() {
            self.x[(self.n as usize) & (X_LEN - 1)] = v;
            self.n += 1;
            let y = self.lp.process(v);
            if (self.n as usize).is_multiple_of(DEC) {
                self.dec[self.n_dec & (DEC_LEN - 1)] = y;
                self.n_dec += 1;
            }
            self.since_hop += 1;
            if self.since_hop == HOP {
                self.since_hop = 0;
                self.update_pitch();
            }
        }
        // 2-3: dò mốc, đặt grain.
        self.detect_marks();
        self.synth();
        // 4: lấy mẫu ra, trộn với bản gốc trễ khi không đổi gì (xuyên suốt, đúng thời gian).
        for s in buf.iter_mut() {
            let dry = self.delay.process(*s);
            let slot = (self.emit as usize) & (OLA_LEN - 1);
            let wet = self.ola[slot];
            self.ola[slot] = 0.0;
            self.emit += 1;
            let w = self.act.next();
            *s = if w <= 0.0 {
                dry
            } else if w >= 1.0 {
                wet
            } else {
                dry + w * (wet - dry)
            };
        }
    }

    /// YIN trên cửa sổ mới nhất; cập nhật `est_*` (median 3 lần gần nhất).
    fn update_pitch(&mut self) {
        let mut entry = (false, 0.0f32);
        if self.n_dec >= W + TAU_MAX + 8 {
            entry = self.yin();
        }
        self.est_hist.rotate_left(1);
        self.est_hist[2] = entry;
        let mut ts = [0.0f32; 3];
        let mut k = 0;
        for &(v, t) in &self.est_hist {
            if v {
                ts[k] = t;
                k += 1;
            }
        }
        if k >= 2 {
            ts[..k].sort_by(|a, b| a.total_cmp(b));
            self.est_voiced = true;
            self.est_t = ts[k / 2];
        } else {
            self.est_voiced = false;
        }
    }

    fn yin(&mut self) -> (bool, f32) {
        let end = self.n_dec; // mẫu mới nhất là end-1
        let at = |dec: &[f32], i: usize| dec[i & (DEC_LEN - 1)];
        let mut ms = 0.0f32;
        for j in 0..W {
            let v = at(&self.dec, end - W + j);
            ms += v * v;
        }
        if ms / (W as f32) < GATE_MS {
            return (false, 0.0);
        }
        for tau in 1..=TAU_MAX {
            let mut s = 0.0f32;
            for j in 0..W {
                let a = at(&self.dec, end - W + j);
                let b = at(&self.dec, end - W + j - tau);
                s += (a - b) * (a - b);
            }
            self.d[tau] = s;
        }
        let mut run = 0.0f32;
        self.cum[0] = 1.0;
        for tau in 1..=TAU_MAX {
            run += self.d[tau];
            self.cum[tau] = if run > 0.0 {
                self.d[tau] * tau as f32 / run
            } else {
                1.0
            };
        }
        let mut tau = TAU_MIN;
        while tau < TAU_MAX {
            if self.cum[tau] < YIN_THRESHOLD {
                while tau + 1 < TAU_MAX && self.cum[tau + 1] < self.cum[tau] {
                    tau += 1;
                }
                let (a, b, c) = (self.cum[tau - 1], self.cum[tau], self.cum[tau + 1]);
                let den = a - 2.0 * b + c;
                let off = if den.abs() > 1e-9 {
                    (0.5 * (a - c) / den).clamp(-1.0, 1.0)
                } else {
                    0.0
                };
                return (true, (tau as f32 + off) * DEC as f32);
            }
            tau += 1;
        }
        (false, 0.0)
    }

    fn push_mark(&mut self, m: Mark) {
        self.marks[self.mark_head] = m;
        self.mark_head = (self.mark_head + 1) % MARKS;
        self.mark_count = (self.mark_count + 1).min(MARKS);
        self.last = m.pos;
        self.prev_voiced = m.voiced;
    }

    /// Mốc mới nhất có pos ≤ `tau`.
    fn mark_before(&self, tau: i64) -> Option<Mark> {
        for k in 0..self.mark_count {
            let m = self.marks[(self.mark_head + MARKS - 1 - k) % MARKS];
            if m.pos <= tau {
                return Some(m);
            }
        }
        None
    }

    fn detect_marks(&mut self) {
        loop {
            if self.est_voiced && self.est_t >= 2.0 * DEC as f32 * TAU_MIN as f32 / 2.0 {
                let t_est = self.est_t;
                let (lo, hi) = if self.prev_voiced {
                    (
                        self.last + (0.7 * self.t_cur) as i64,
                        self.last + (1.3 * self.t_cur).ceil() as i64,
                    )
                } else {
                    (self.last + 1, self.last + t_est.ceil() as i64)
                };
                if self.n < hi + 4 {
                    return;
                }
                if !self.prev_voiced {
                    let (mut mx, mut mn) = (f32::MIN, f32::MAX);
                    for i in lo..=hi {
                        let v = self.xat(i);
                        mx = mx.max(v);
                        mn = mn.min(v);
                    }
                    self.pol = if mx >= -mn { 1.0 } else { -1.0 };
                    self.t_cur = t_est;
                }
                let mut best = lo;
                let mut bv = f32::MIN;
                for i in lo..=hi {
                    let v = self.pol * self.xat(i);
                    if v > bv {
                        bv = v;
                        best = i;
                    }
                }
                if self.prev_voiced {
                    let t_new = (best - self.last) as f32;
                    self.t_cur = 0.5 * self.t_cur + 0.5 * t_new;
                    if (t_est / self.t_cur - 1.0).abs() > 0.25 {
                        self.t_cur = t_est;
                    } else {
                        self.t_cur += 0.15 * (t_est - self.t_cur);
                    }
                }
                self.push_mark(Mark {
                    pos: best,
                    period: self.t_cur,
                    voiced: true,
                });
            } else {
                let at = self.last + UNV as i64;
                if self.n < at + 1 {
                    return;
                }
                self.push_mark(Mark {
                    pos: at,
                    period: UNV as f32,
                    voiced: false,
                });
            }
        }
    }

    fn synth(&mut self) {
        while self.next_tau + HOLD as f64 <= self.n as f64 {
            let tau = self.next_tau;
            let Some(m) = self.mark_before(tau.floor() as i64) else {
                self.next_tau += UNV as f64;
                continue;
            };
            let (mut s, tout, f, gain_f) = if m.voiced {
                let f = self.form.clamp(0.5, 2.0);
                let s = m.period.min(SRC_MAX as f32);
                (s, m.period / self.ratio, f, f)
            } else {
                (UNV as f32, UNV as f32, 1.0, 1.0)
            };
            // Nửa grain ra s/f phải ≤ OUT_MAX.
            s = s.min((OUT_MAX as f32 - 2.0) * f).max(8.0);
            let gain = gain_f * tout / s;
            let p = tau.round() as i64;
            let delta = (tau - p as f64) as f32;
            let lh = (s / f).ceil() as i64 + 1;
            for u in -lh..=lh {
                let idx = p + u;
                if idx < self.emit {
                    continue;
                }
                let v = (u as f32 - delta) * f;
                if v.abs() >= s {
                    continue;
                }
                let w = 0.5 + 0.5 * (PI as f32 * v / s).cos();
                let pos = m.pos as f64 + v as f64;
                let i0 = pos.floor() as i64;
                let t = (pos - i0 as f64) as f32;
                let val = cubic(
                    self.xat(i0 - 1),
                    self.xat(i0),
                    self.xat(i0 + 1),
                    self.xat(i0 + 2),
                    t,
                );
                self.ola[(idx as usize) & (OLA_LEN - 1)] += gain * w * val;
            }
            self.next_tau += tout as f64;
        }
    }
}
