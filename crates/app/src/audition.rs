//! "Nghe đã đổi": dựng bản đã đổi từ bản GỐC của lần thu thử bằng preset đang chọn BÂY GIỜ (không phải
//! preset lúc thu). Thuần, không GPUI, không thiết bị; chạy ở luồng nền (chậm hơn thời gian thực khi
//! lọc ồn Tốt chạy offline).

use std::sync::Arc;

use timbre_dsp::{ChainCommand, ChainParams, DenoiseEngine, LatencyMode, VoiceChain};

/// Cỡ khối khi đẩy qua chuỗi (khớp khối thật của engine).
const BLOCK: usize = 480;
/// Im lặng chạy trước bản thu để các tham số (làm mượt ~20 ms từ giá trị mặc định) vào đúng chỗ.
const SETTLE: usize = 4_800;

/// Khoá bộ nhớ đệm: cùng khoá thì cùng kết quả cho cùng một lần thu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderKey {
    pub params: ChainParams,
    pub mode: LatencyMode,
    pub denoise: DenoiseEngine,
}

/// Đẩy `orig` (48 kHz mono, mic gốc có tần số `source_rate`) qua chuỗi với `params`. Kết quả cùng độ
/// dài và cùng nội dung với `orig` (đã bỏ độ trễ của chuỗi). Bypass KHÔNG áp: nút này luôn là giọng đã đổi.
pub fn render_take(orig: &[f32], source_rate: u32, key: RenderKey) -> Arc<[f32]> {
    let mut chain = VoiceChain::with_denoise_offline(key.mode, key.denoise);
    chain.set_source_rate(source_rate);
    chain.command(ChainCommand::SetParams(key.params));
    chain.command(ChainCommand::SetBypass(false));
    let latency = chain.latency_samples();

    let mut settle = vec![0.0f32; SETTLE];
    for block in settle.chunks_mut(BLOCK) {
        chain.process(block);
    }

    // Bản thu + đuôi im lặng dài bằng độ trễ, rồi bỏ `latency` mẫu đầu của đầu ra.
    let mut out = Vec::with_capacity(orig.len() + latency);
    let mut buf = [0.0f32; BLOCK];
    let mut fed = 0usize;
    let total = orig.len() + latency;
    while fed < total {
        let n = BLOCK.min(total - fed);
        for (i, s) in buf[..n].iter_mut().enumerate() {
            *s = orig.get(fed + i).copied().unwrap_or(0.0);
        }
        chain.process(&mut buf[..n]);
        out.extend_from_slice(&buf[..n]);
        fed += n;
    }
    out.drain(..latency);
    out.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// Giọng tổng hợp 200 Hz (chu kỳ 240 mẫu): tổng hài giảm dần, 2 giây.
    fn voice() -> Vec<f32> {
        (0..96_000)
            .map(|t| {
                let ph = t as f32 * std::f32::consts::TAU * 200.0 / RATE;
                (1..=12)
                    .map(|h| (h as f32 * ph).sin() / h as f32)
                    .sum::<f32>()
                    * 0.15
            })
            .collect()
    }

    fn key(params: ChainParams, mode: LatencyMode, denoise: DenoiseEngine) -> RenderKey {
        RenderKey {
            params,
            mode,
            denoise,
        }
    }

    fn preset(id: &str) -> ChainParams {
        timbre_dsp::builtin_presets()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
            .params
    }

    /// Chu kỳ cơ bản (mẫu) bằng tự tương quan.
    fn period(x: &[f32]) -> usize {
        let n = x.len() - 800;
        let r = |lag: usize| -> f32 { (0..n).map(|i| x[i] * x[i + lag]).sum() };
        let rs: Vec<f32> = (100..800).map(r).collect();
        let peak = rs.iter().copied().fold(f32::MIN, f32::max);
        let at = (1..rs.len() - 1)
            .find(|&i| rs[i] >= 0.85 * peak && rs[i] >= rs[i - 1] && rs[i] >= rs[i + 1])
            .unwrap();
        100 + at
    }

    /// Độ lệch (mẫu) làm `b` giống `a` nhất, trong ±120.
    fn best_lag(a: &[f32], b: &[f32]) -> i32 {
        let mid = 30_000..40_000;
        (-120i32..=120)
            .max_by(|&x, &y| {
                let c = |l: i32| -> f32 {
                    mid.clone().map(|i| a[i] * b[(i as i32 + l) as usize]).sum()
                };
                c(x).total_cmp(&c(y))
            })
            .unwrap()
    }

    fn check(mode: LatencyMode, denoise: DenoiseEngine) {
        let orig = voice();
        let natural = render_take(&orig, 48_000, key(ChainParams::default(), mode, denoise));
        let deep = render_take(&orig, 48_000, key(preset("male_deep"), mode, denoise));
        let female = render_take(&orig, 48_000, key(preset("female"), mode, denoise));
        for t in [&natural, &deep, &female] {
            assert_eq!(t.len(), orig.len(), "{mode:?}/{denoise:?}");
        }
        let mid = 60_000..74_000;
        let base = period(&natural[mid.clone()]) as f32;
        let ratio = |t: &[f32]| period(&t[mid.clone()]) as f32 / base;
        let (deep_r, fem_r) = (ratio(&deep), ratio(&female));
        let want_deep = 2f32.powf(4.0 / 12.0);
        let want_fem = 2f32.powf(-6.0 / 12.0);
        assert!(
            (deep_r / want_deep - 1.0).abs() < 0.05,
            "{mode:?}/{denoise:?}: trầm {deep_r:.3}, mong {want_deep:.3}"
        );
        assert!(
            (fem_r / want_fem - 1.0).abs() < 0.05,
            "{mode:?}/{denoise:?}: nữ {fem_r:.3}, mong {want_fem:.3}"
        );
        // Căn chỉnh: bản "Giọng gốc" trùng pha với bản thu (không còn lệch cỡ độ trễ chuỗi).
        let lag = best_lag(&orig, &natural);
        assert!(lag.abs() <= 24, "{mode:?}/{denoise:?}: lệch {lag} mẫu");
    }

    #[test]
    fn current_preset_decides_the_sound_in_every_latency_mode() {
        for mode in [
            LatencyMode::Low,
            LatencyMode::Balanced,
            LatencyMode::Quality,
        ] {
            check(mode, DenoiseEngine::Light);
        }
    }

    #[test]
    fn strong_denoise_keeps_length_and_pitch() {
        check(LatencyMode::Balanced, DenoiseEngine::Strong);
    }

    #[test]
    fn bypass_is_never_applied_and_short_takes_work() {
        let orig = voice();
        let a = render_take(
            &orig[..100],
            16_000,
            key(preset("male_deep"), LatencyMode::Low, DenoiseEngine::Light),
        );
        assert_eq!(a.len(), 100);
        let empty = render_take(
            &[],
            48_000,
            key(
                ChainParams::default(),
                LatencyMode::Low,
                DenoiseEngine::Light,
            ),
        );
        assert!(empty.is_empty());
    }
}
