//! Chất giọng: tremolo, hơi thở, robot, méo, bộ đàm.

use crate::biquad::{Biquad, Butter4, Coef};
use crate::util::{Follower, Rng, SR, Smooth, db_to_lin};
use std::f32::consts::TAU;

pub struct CharacterParams {
    pub tremolo_rate_hz: f32,
    pub tremolo_depth: f32,
    pub breath: f32,
    pub robot_mix: f32,
    pub robot_freq_hz: f32,
    pub drive: f32,
    pub walkie: bool,
}

pub struct Character {
    trem_depth: Smooth,
    trem_rate: Smooth,
    trem_phase: f32,
    breath: Smooth,
    breath_hp: Biquad,
    breath_lp: Biquad,
    voice_env: Follower,
    robot_mix: Smooth,
    robot_freq: Smooth,
    robot_phase: f32,
    drive: Smooth,
    walkie: Smooth,
    w_hp: Butter4,
    w_lp: Butter4,
    rng: Rng,
}

impl Character {
    pub fn new() -> Self {
        let q = std::f32::consts::FRAC_1_SQRT_2;
        Self {
            trem_depth: Smooth::new(0.0, 0.02),
            trem_rate: Smooth::new(5.0, 0.02),
            trem_phase: 0.0,
            breath: Smooth::new(0.0, 0.02),
            breath_hp: Biquad::new(Coef::highpass(1500.0, q)),
            breath_lp: Biquad::new(Coef::lowpass(7000.0, q)),
            voice_env: Follower::new(0.005, 0.05),
            robot_mix: Smooth::new(0.0, 0.02),
            robot_freq: Smooth::new(80.0, 0.02),
            robot_phase: 0.0,
            drive: Smooth::new(0.0, 0.02),
            walkie: Smooth::new(0.0, 0.02),
            w_hp: Butter4::highpass(400.0),
            w_lp: Butter4::lowpass(3000.0),
            rng: Rng::new(0x1234_5678_9ABC_DEF1),
        }
    }

    pub fn set(&mut self, p: &CharacterParams) {
        self.trem_depth.set(p.tremolo_depth);
        self.trem_rate.set(p.tremolo_rate_hz);
        self.breath.set(p.breath);
        self.robot_mix.set(p.robot_mix);
        self.robot_freq.set(p.robot_freq_hz);
        self.drive.set(p.drive);
        self.walkie.set(if p.walkie { 1.0 } else { 0.0 });
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        let noise_gain = db_to_lin(-45.0) * 3f32.sqrt();
        for s in buf.iter_mut() {
            let mut x = *s;

            // Tremolo.
            let depth = self.trem_depth.next();
            let rate = self.trem_rate.next();
            self.trem_phase += TAU * rate / SR;
            if self.trem_phase > TAU {
                self.trem_phase -= TAU;
            }
            x *= 1.0 - depth * 0.5 * (1.0 + self.trem_phase.sin());

            // Hơi thở: nhiễu băng cao theo đường bao giọng.
            let env = self.voice_env.process(x.abs());
            let breath = self.breath.next();
            let noise = self
                .breath_lp
                .process(self.breath_hp.process(self.rng.next_f32()));
            x += noise * env * breath * 0.3 * 3.0;

            // Robot: ring mod.
            let rm = self.robot_mix.next();
            let rf = self.robot_freq.next();
            self.robot_phase += TAU * rf / SR;
            if self.robot_phase > TAU {
                self.robot_phase -= TAU;
            }
            if rm > 0.0 {
                x = x * (1.0 - rm) + x * self.robot_phase.sin() * rm;
            }

            // Méo: soft clip có bù gain.
            let d = self.drive.next();
            if d > 0.0 {
                let g = 1.0 + 9.0 * d;
                let wet = (g * x).tanh() / g.powf(0.6);
                let m = (d * 4.0).min(1.0);
                x += m * (wet - x);
            }

            // Bộ đàm.
            let w = self.walkie.next();
            let band = self.w_lp.process(self.w_hp.process(x));
            if w > 0.0 {
                let dist = (2.5 * band).tanh() / 2.5;
                let radio = dist + self.rng.next_f32() * noise_gain;
                x += w * (radio - x);
            }
            *s = x;
        }
    }
}
