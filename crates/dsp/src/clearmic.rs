//! Clear Mic: EQ sửa, bandwidth extension trên tần số cắt, shelf "air".

use crate::biquad::{BandPass4, Biquad, Butter4, Coef};
use crate::params::ClearMicParams;
use crate::util::{BlockSmooth, Follower, Rng, pole_coef};

/// Tâm các băng EQ octave.
pub const BAND_HZ: [f32; 7] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

/// Ngưỡng tần số cắt từ đó trở lên không cần bandwidth extension.
pub const NO_BWE_HZ: f32 = 15_000.0;

/// Năng lượng dải sinh ra so với dải nguồn (−6 dB).
const GEN_ENERGY: f32 = 0.25;
const SMOOTH_S: f32 = 0.02;

struct Peak {
    sm: BlockSmooth,
    f: Biquad,
    last_db: f32,
}

impl Peak {
    fn new() -> Self {
        Self {
            sm: BlockSmooth::new(0.0, SMOOTH_S),
            f: Biquad::identity(),
            last_db: 0.0,
        }
    }

    fn update(&mut self, n: usize, target_db: f32, make: impl Fn(f32) -> Coef) {
        self.sm.target = target_db;
        let v = self.sm.step(n);
        if (v - self.last_db).abs() > 0.002 || (v == 0.0 && self.last_db != 0.0) {
            self.f.set(make(v));
            self.last_db = v;
        }
    }
}

pub struct ClearMic {
    nasal: Peak,
    mud: Peak,
    pres: Peak,
    pres_hz: f32,
    eq: [Peak; 7],
    air: Peak,
    amount: BlockSmooth,
    // bandwidth extension
    fc: f32,
    built_fc: f32,
    fc_smooth: BlockSmooth,
    bp_src: BandPass4,
    lp_low: Biquad,
    dc_hp: Biquad,
    h_hp: Butter4,
    h_lp: Butter4,
    n_hp: Butter4,
    n_lp: Butter4,
    env: Follower,
    e_src: f32,
    e_low: f32,
    e_h: f32,
    e_n: f32,
    gain_h: f32,
    gain_n: f32,
    ca: f32,
    cg: f32,
    rng: Rng,
}

impl ClearMic {
    pub fn new() -> Self {
        let fc = 3800.0;
        Self {
            nasal: Peak::new(),
            mud: Peak::new(),
            pres: Peak::new(),
            pres_hz: 3000.0,
            eq: std::array::from_fn(|_| Peak::new()),
            air: Peak::new(),
            amount: BlockSmooth::new(0.0, SMOOTH_S),
            fc,
            built_fc: fc,
            fc_smooth: BlockSmooth::new(fc, 0.1),
            bp_src: BandPass4::new(fc * 0.5, fc),
            lp_low: Biquad::new(Coef::lowpass(1000.0, std::f32::consts::FRAC_1_SQRT_2)),
            dc_hp: Biquad::new(Coef::highpass(150.0, std::f32::consts::FRAC_1_SQRT_2)),
            h_hp: Butter4::highpass(fc),
            h_lp: Butter4::lowpass(fc * 2.2),
            n_hp: Butter4::highpass(fc),
            n_lp: Butter4::lowpass(fc * 2.2),
            env: Follower::new(0.002, 0.03),
            e_src: 0.0,
            e_low: 0.0,
            e_h: 0.0,
            e_n: 0.0,
            gain_h: 0.0,
            gain_n: 0.0,
            ca: pole_coef(0.01, 1.0),
            cg: pole_coef(0.005, 1.0),
            rng: Rng::new(0x9E37_79B9_7F4A_7C15),
        }
    }

    /// Gọi đầu mỗi khối con. `fc` = tần số cắt dùng cho BWE (0 hoặc ≥ NO_BWE_HZ = tắt).
    pub fn update(&mut self, p: &ClearMicParams, fc: f32, n: usize) {
        let on = p.enabled;
        let z = |v: f32| if on { v } else { 0.0 };
        let bwe_on = on && fc > 0.0 && fc < NO_BWE_HZ;
        if fc > 0.0 && fc < NO_BWE_HZ {
            self.fc_smooth.target = fc;
        }
        self.fc = self.fc_smooth.step(n);

        self.nasal
            .update(n, -z(p.nasal_cut_db), |g| Coef::peaking(1000.0, 1.2, g));
        self.mud
            .update(n, -z(p.mud_cut_db), |g| Coef::peaking(300.0, 1.0, g));
        let pres_hz = if bwe_on && self.fc < 3400.0 {
            0.8 * self.fc
        } else {
            3000.0
        };
        self.pres_hz = pres_hz;
        self.pres
            .update(n, z(p.presence_db), |g| Coef::peaking(pres_hz, 1.0, g));
        for (i, e) in self.eq.iter_mut().enumerate() {
            let hz = BAND_HZ[i];
            e.update(n, z(p.eq_gains_db[i]), |g| Coef::peaking(hz, 1.4, g));
        }
        self.air
            .update(n, z(p.air_db), |g| Coef::high_shelf(8000.0, g));

        self.amount.target = if bwe_on { p.amount } else { 0.0 };
        self.amount.step(n);

        // Dựng lại bộ lọc BWE khi fc đổi đáng kể.
        let fc = self.fc;
        if (fc - self.built_fc).abs() > 0.005 * fc {
            let hi = (2.2 * fc).min(16_000.0);
            self.bp_src.set_band(fc * 0.5, fc);
            self.h_hp.set_cutoff(fc);
            self.h_lp.set_cutoff(hi);
            self.n_hp.set_cutoff(fc);
            self.n_lp.set_cutoff(hi);
            self.built_fc = fc;
        }
    }

    #[inline]
    pub fn process(&mut self, buf: &mut [f32]) {
        let amount = self.amount.value();
        let bwe = amount > 1e-4 || self.gain_h > 1e-4 || self.gain_n > 1e-4;
        for x in buf.iter_mut() {
            let mut y = *x;
            y = self.nasal.f.process(y);
            y = self.mud.f.process(y);
            y = self.pres.f.process(y);
            for e in &mut self.eq {
                y = e.f.process(y);
            }
            if bwe {
                y += self.bwe_sample(y, amount);
            }
            *x = self.air.f.process(y);
        }
    }

    #[inline]
    fn bwe_sample(&mut self, x: f32, amount: f32) -> f32 {
        let src = self.bp_src.process(x);
        let low = self.lp_low.process(x);
        self.e_src += self.ca * (src * src - self.e_src);
        self.e_low += self.ca * (low * low - self.e_low);
        let env = self.env.process(src.abs());

        // Trọng số vô thanh: dải nguồn trội so với dải < 1 kHz.
        let ratio = self.e_src / (self.e_low + 1e-12);
        let u = ((ratio - 0.15) / 0.65).clamp(0.0, 1.0);

        // Nhánh hài: chỉnh lưu toàn sóng + tanh trên tín hiệu đã chuẩn hoá mức.
        let rms = self.e_src.sqrt() + 1e-5;
        let rect = (2.0 * (src / rms).abs()).tanh();
        let h = self
            .h_lp
            .process(self.h_hp.process(self.dc_hp.process(rect)));
        // Nhánh nhiễu theo đường bao của dải nguồn.
        let nz = self.n_lp.process(self.n_hp.process(self.rng.next_f32()));
        let n = nz * env;

        self.e_h += self.ca * (h * h - self.e_h);
        self.e_n += self.ca * (n * n - self.e_n);

        // Mỗi nhánh được đuổi về cùng mức năng lượng đích rồi trộn giữ công suất.
        let active = self.e_src > 1e-9;
        let e_t = GEN_ENERGY * amount * self.e_src;
        let (th, tn) = if active {
            (
                (e_t / (self.e_h + 1e-12)).sqrt().min(30.0),
                (e_t / (self.e_n + 1e-12)).sqrt().min(30.0),
            )
        } else {
            (0.0, 0.0)
        };
        self.gain_h += self.cg * (th - self.gain_h);
        self.gain_n += self.cg * (tn - self.gain_n);
        (1.0 - u).sqrt() * self.gain_h * h + u.sqrt() * self.gain_n * n
    }
}
