//! Quyết định thuần về chất lượng mic (không GPUI, không thiết bị): mic băng hẹp, lọc ồn Tốt quá tải.

use std::time::{Duration, Instant};

/// Cắt dò được dưới mức này (Hz) coi là băng hẹp dù receiver báo 48 kHz.
pub const NARROW_CUTOFF_HZ: f32 = 9_000.0;
/// Tần số lấy mẫu gốc từ mức này trở xuống là băng hẹp (Bluetooth HFP, nhiều tai nghe 2.4 GHz).
pub const NARROW_RATE_HZ: u32 = 16_000;

/// Băng thông thực (kHz) nếu mic bị nén băng hẹp, ngược lại `None`.
///
/// Băng hẹp khi tần số gốc ≤ 16 kHz, HOẶC khi đang chạy và cắt dò được trong (0, 9 kHz): trường
/// hợp sau bắt được tai nghe 2.4 GHz báo 48 kHz nhưng bên trong đã cắt dải. Cắt dò được (đo thật)
/// ưu tiên hơn suy từ tần số gốc. Tên thiết bị KHÔNG tham gia quyết định, chỉ quyết định đuôi
/// "(Bluetooth)" trên nhãn.
pub fn narrowband_khz(native_rate: u32, detected_cutoff_hz: f32, running: bool) -> Option<f32> {
    if running && detected_cutoff_hz > 0.0 && detected_cutoff_hz < NARROW_CUTOFF_HZ {
        return Some(detected_cutoff_hz / 1000.0);
    }
    (native_rate > 0 && native_rate <= NARROW_RATE_HZ).then(|| native_rate as f32 / 2000.0)
}

/// Tên thiết bị nói rõ là Hands-Free của Bluetooth.
pub fn name_says_handsfree(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("hands-free") || n.contains("handsfree")
}

/// Theo dõi bộ đếm `denoise_underruns` (tích luỹ): báo khi nó tăng liên tục nhiều nhịp đo.
#[derive(Debug, Default)]
pub struct UnderrunWatch {
    last: Option<(Instant, u32)>,
    streak: u32,
}

impl UnderrunWatch {
    /// Khoảng giữa hai lần đo.
    pub const PERIOD: Duration = Duration::from_secs(1);
    /// Số nhịp liên tiếp phải tăng thì mới coi là máy yếu (một cú giật lẻ tẻ thì không).
    pub const STREAK: u32 = 3;

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Ghi nhận giá trị bộ đếm tại `now`. Trả `true` khi đang quá tải.
    pub fn observe(&mut self, now: Instant, count: u32) -> bool {
        match self.last {
            None => self.last = Some((now, count)),
            Some((t, prev)) if now.saturating_duration_since(t) >= Self::PERIOD => {
                if count > prev {
                    self.streak += 1;
                } else {
                    self.streak = 0;
                }
                self.last = Some((now, count));
            }
            Some(_) => {}
        }
        self.overloaded()
    }

    pub fn overloaded(&self) -> bool {
        self.streak >= Self::STREAK
    }
}

/// Đỉnh mic dưới mức này (~-70 dB) coi là im hoàn toàn.
pub const SILENT_PEAK: f32 = 0.000_316;
/// Im liên tục chừng này thì báo "mic không có tín hiệu" (cũng là thời gian chờ đầu phiên).
pub const SILENT_FOR: Duration = Duration::from_secs(3);

/// Theo dõi đỉnh mic mỗi nhịp: báo khi mic im hoàn toàn liên tục [`SILENT_FOR`]. Không báo trong
/// vài giây đầu vì cần đủ chừng đó im lặng kể từ lúc bắt đầu quan sát.
#[derive(Debug, Default)]
pub struct SilenceWatch {
    quiet_since: Option<Instant>,
}

impl SilenceWatch {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Ghi nhận đỉnh mic (kể từ lần đọc trước) tại `now`. Trả `true` khi đang im quá lâu.
    pub fn observe(&mut self, now: Instant, in_peak: f32) -> bool {
        // NaN/âm vô lý coi như im; chỉ tiếng thật mới xoá.
        if in_peak >= SILENT_PEAK {
            self.quiet_since = None;
            return false;
        }
        let since = *self.quiet_since.get_or_insert(now);
        now.saturating_duration_since(since) >= SILENT_FOR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_native_rate_is_narrowband_even_when_stopped() {
        assert_eq!(narrowband_khz(8_000, 0.0, false), Some(4.0));
        assert_eq!(narrowband_khz(16_000, 0.0, false), Some(8.0));
        assert_eq!(narrowband_khz(16_000, 0.0, true), Some(8.0));
    }

    #[test]
    fn receiver_reporting_48k_is_caught_by_the_detected_cutoff_while_running() {
        assert_eq!(narrowband_khz(48_000, 7_000.0, true), Some(7.0));
        assert_eq!(narrowband_khz(96_000, 5_500.0, true), Some(5.5));
        // Cắt dò được thắng suy từ tần số gốc.
        assert_eq!(narrowband_khz(16_000, 3_800.0, true), Some(3.8));
    }

    #[test]
    fn wideband_mic_is_not_flagged() {
        assert_eq!(narrowband_khz(48_000, 0.0, true), None);
        assert_eq!(narrowband_khz(48_000, 21_000.0, true), None);
        assert_eq!(narrowband_khz(48_000, 9_000.0, true), None);
        assert_eq!(narrowband_khz(96_000, 22_000.0, true), None);
    }

    #[test]
    fn detected_cutoff_is_ignored_when_the_engine_is_off() {
        // Số cũ còn sót không được tính khi không chạy.
        assert_eq!(narrowband_khz(48_000, 4_000.0, false), None);
    }

    #[test]
    fn unknown_rate_is_not_a_sign() {
        assert_eq!(narrowband_khz(0, 0.0, false), None);
        assert_eq!(narrowband_khz(0, 0.0, true), None);
    }

    /// Tên Hands-Free nhưng báo 48 kHz và chưa đo được gì: KHÔNG phải băng hẹp (không còn ra "~24 kHz").
    #[test]
    fn handsfree_name_alone_does_not_decide() {
        assert_eq!(narrowband_khz(48_000, 0.0, false), None);
        assert!(name_says_handsfree("Headset (WH-1000XM4 Hands-Free)"));
        assert!(name_says_handsfree("Buds HandsFree AG Audio"));
        assert!(!name_says_handsfree("Wireless Headset (USB 2.4 GHz)"));
    }

    fn secs(base: Instant, s: u64) -> Instant {
        base + Duration::from_secs(s)
    }

    #[test]
    fn underruns_must_keep_growing_to_warn() {
        let t0 = Instant::now();
        let mut w = UnderrunWatch::default();
        assert!(!w.observe(t0, 0));
        assert!(!w.observe(secs(t0, 1), 5));
        assert!(!w.observe(secs(t0, 2), 9));
        assert!(w.observe(secs(t0, 3), 14));
        assert!(w.observe(secs(t0, 4), 14 + 1));
        // Ổn định một nhịp thì hết cảnh báo.
        assert!(!w.observe(secs(t0, 5), 15));
    }

    #[test]
    fn a_single_glitch_does_not_warn_and_fast_polling_does_not_count_twice() {
        let t0 = Instant::now();
        let mut w = UnderrunWatch::default();
        w.observe(t0, 0);
        w.observe(secs(t0, 1), 20);
        for s in 2..8 {
            assert!(!w.observe(secs(t0, s), 20));
        }
        // Gọi dày trong một nhịp chỉ tính một lần.
        let mut w = UnderrunWatch::default();
        w.observe(t0, 0);
        for i in 1..=10u32 {
            assert!(!w.observe(t0 + Duration::from_millis(50 * u64::from(i)), i));
        }
    }

    #[test]
    fn reset_clears_the_warning() {
        let t0 = Instant::now();
        let mut w = UnderrunWatch::default();
        for s in 0..=4 {
            w.observe(secs(t0, s), (s * 10) as u32);
        }
        assert!(w.overloaded());
        w.reset();
        assert!(!w.overloaded());
    }

    #[test]
    fn silence_is_reported_only_after_three_continuous_seconds() {
        let t0 = Instant::now();
        let mut w = SilenceWatch::default();
        assert!(!w.observe(t0, 0.0), "mới bắt đầu quan sát");
        assert!(!w.observe(t0 + Duration::from_millis(2_900), 0.0));
        assert!(w.observe(t0 + Duration::from_secs(3), 0.0));
        assert!(w.observe(t0 + Duration::from_secs(9), 0.000_1));
    }

    #[test]
    fn any_sound_clears_the_silence() {
        let t0 = Instant::now();
        let mut w = SilenceWatch::default();
        w.observe(t0, 0.0);
        assert!(w.observe(t0 + Duration::from_secs(4), 0.0));
        assert!(!w.observe(t0 + Duration::from_secs(5), 0.01), "có tiếng");
        assert!(
            !w.observe(t0 + Duration::from_secs(6), 0.0),
            "đếm lại từ đầu"
        );
        assert!(w.observe(t0 + Duration::from_secs(9), 0.0));
    }

    #[test]
    fn silence_watch_reset_forgets_the_past() {
        let t0 = Instant::now();
        let mut w = SilenceWatch::default();
        w.observe(t0, 0.0);
        w.reset();
        assert!(!w.observe(t0 + Duration::from_secs(10), 0.0));
    }
}
