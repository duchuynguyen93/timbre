//! Nối khối bằng SOLA: tìm độ lệch làm đuôi khối trước khớp pha với đầu khối mới rồi crossfade.
//! Cùng ý với `sola_buffer` của RVC realtime GUI.

pub struct Sola {
    block: usize,
    xfade: usize,
    search: usize,
    tail: Vec<f32>,
    fade_in: Vec<f32>,
    fade_out: Vec<f32>,
}

impl Sola {
    /// `block`: số mẫu phát ra mỗi lần; `xfade`: độ dài crossfade; `search`: biên độ dịch tối đa. Cả ba theo mẫu.
    pub fn new(block: usize, xfade: usize, search: usize) -> Self {
        assert!(xfade > 0 && xfade <= block, "crossfade phải ≤ block");
        let fade_in: Vec<f32> = (0..xfade)
            .map(|i| {
                (std::f32::consts::FRAC_PI_2 * i as f32 / xfade as f32)
                    .sin()
                    .powi(2)
            })
            .collect();
        let fade_out = fade_in.iter().map(|v| 1.0 - v).collect();
        Self {
            block,
            xfade,
            search,
            tail: vec![0.0; xfade],
            fade_in,
            fade_out,
        }
    }

    /// Độ dài đoạn `process` cần: block + crossfade + search.
    pub fn segment_len(&self) -> usize {
        self.block + self.xfade + self.search
    }

    pub fn reset(&mut self) {
        self.tail.fill(0.0);
    }

    /// `seg` dài đúng `segment_len()`. Trả `block` mẫu đã ghép.
    pub fn process(&mut self, seg: &[f32]) -> Vec<f32> {
        assert_eq!(seg.len(), self.segment_len());
        let x = self.xfade;
        let mut best = (f32::MIN, 0usize);
        // nom/den chuẩn hoá theo năng lượng đoạn ứng viên; cộng dồn năng lượng bằng cửa sổ trượt.
        let mut energy: f32 = seg[..x].iter().map(|v| v * v).sum();
        for o in 0..=self.search {
            let nom: f32 = seg[o..o + x]
                .iter()
                .zip(&self.tail)
                .map(|(a, b)| a * b)
                .sum();
            let score = nom / (energy + 1e-8).sqrt();
            if score > best.0 {
                best = (score, o);
            }
            if o < self.search {
                energy += seg[o + x] * seg[o + x] - seg[o] * seg[o];
                energy = energy.max(0.0);
            }
        }
        let o = best.1;
        let mut out = seg[o..o + self.block].to_vec();
        for (i, o) in out.iter_mut().take(x).enumerate() {
            *o = *o * self.fade_in[i] + self.tail[i] * self.fade_out[i];
        }
        self.tail
            .copy_from_slice(&seg[o + self.block..o + self.block + x]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;
    const F: f32 = 440.0;

    fn tone(t: isize, shift: f32) -> f32 {
        (2.0 * std::f32::consts::PI * F * (t as f32 + shift) / SR).sin() * 0.5
    }

    /// Mô phỏng generator: mỗi khối ra một đoạn sóng cùng tần số nhưng LỆCH PHA tuỳ ý so với khối trước.
    fn run(use_sola: bool) -> Vec<f32> {
        let (block, x, s) = (4800usize, 960usize, 480usize);
        let mut sola = Sola::new(block, x, s);
        let shifts = [0.0f32, 37.0, -61.0, 90.0, 12.0, -80.0, 45.0, 3.0];
        let mut out = Vec::new();
        for (k, sh) in shifts.iter().enumerate() {
            let t0 = (k * block) as isize - (x + s) as isize;
            let seg: Vec<f32> = (0..sola.segment_len())
                .map(|i| tone(t0 + i as isize, *sh))
                .collect();
            if use_sola {
                out.extend(sola.process(&seg));
            } else {
                out.extend_from_slice(&seg[s + x..s + x + block]);
            }
        }
        out
    }

    fn max_step(y: &[f32]) -> f32 {
        y.windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn splice_has_no_big_jump() {
        let ideal = 0.5 * 2.0 * std::f32::consts::PI * F / SR; // dốc tối đa của sin biên độ 0.5
        let y = run(true);
        // bỏ khối đầu (đang fade-in từ im lặng)
        let step = max_step(&y[4800..]);
        assert!(step < ideal * 1.25, "bước nhảy {step} > {}", ideal * 1.25);
        // đối chứng: ghép thô thì phải nhảy rõ.
        assert!(max_step(&run(false)[4800..]) > ideal * 2.0);
    }

    #[test]
    fn no_energy_dip_in_crossfade() {
        let y = run(true);
        let rms = |a: &[f32]| (a.iter().map(|v| v * v).sum::<f32>() / a.len() as f32).sqrt();
        let mid = rms(&y[9600..9600 + 960]); // vùng crossfade của khối 3
        let ref_rms = rms(&y[12000..13000]);
        assert!(mid > ref_rms * 0.9, "mid {mid} vs {ref_rms}");
    }
}
