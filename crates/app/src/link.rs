//! Máy trạng thái "người dùng muốn đổi giọng" ↔ "engine thật sự chạy" (thuần, không cpal, không GPUI).
//!
//! ```text
//! Off ──bật──► Starting ──ok──► Running ──thiết bị rớt──► Waiting ──thiết bị về──► Starting …
//!  ▲              │ lỗi (do bấm tay)                          │
//!  └──────────────┘            tắt (từ bất kỳ trạng thái nào) ─┘
//! ```
//!
//! Khởi động chạy nền nên kết quả về trễ: mỗi lần khởi động có một `generation`; kết quả mang
//! generation cũ (người dùng đã tắt/đổi thiết bị trong lúc chờ) bị bỏ.

use std::time::{Duration, Instant};

use timbre_engine::{DeviceInfo, find_virtual_cable, is_virtual_device};

/// Dò thiết bị khi đang chờ: mỗi chừng này.
pub const PROBE_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Off,
    Starting,
    Running,
    /// Người dùng vẫn đang BẬT nhưng thiết bị đã rớt: dò lại định kỳ.
    Waiting,
}

/// Một lần khởi động cần chạy (do `Link` ra lệnh, app thực hiện ở luồng nền).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartTicket {
    pub generation: u64,
}

/// Kết quả khởi động đã được áp vào máy trạng thái.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Quá hạn (đã tắt hoặc có lần khởi động mới hơn): bỏ session vừa dựng.
    Stale,
    Running,
    /// Lỗi do người dùng vừa bấm: hiện banner, về Off.
    FailedManual,
    /// Lỗi khi tự khởi động/tự nối lại: im lặng, ở lại Waiting.
    FailedAuto,
}

#[derive(Debug)]
pub struct Link {
    phase: Phase,
    generation: u64,
    /// Lần khởi động hiện tại là tự động (không phải người dùng vừa bấm).
    auto: bool,
    probing: bool,
    last_probe: Option<Instant>,
}

impl Default for Link {
    fn default() -> Self {
        Self::new()
    }
}

impl Link {
    pub fn new() -> Self {
        Self {
            phase: Phase::Off,
            generation: 0,
            auto: false,
            probing: false,
            last_probe: None,
        }
    }

    /// Chỉ cho chế độ minh hoạ: đặt thẳng một trạng thái.
    pub fn forced(phase: Phase) -> Self {
        Self {
            phase,
            ..Self::new()
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Người dùng đang muốn BẬT (kể cả khi đang khởi động hoặc đang chờ thiết bị).
    pub fn wanted(&self) -> bool {
        self.phase != Phase::Off
    }

    fn begin(&mut self, auto: bool) -> StartTicket {
        self.generation += 1;
        self.phase = Phase::Starting;
        self.auto = auto;
        StartTicket {
            generation: self.generation,
        }
    }

    /// Người dùng bấm BẬT. `None` nếu đã bật rồi.
    pub fn press_on(&mut self) -> Option<StartTicket> {
        (self.phase == Phase::Off).then(|| self.begin(false))
    }

    /// Tự bật lúc mở app: lỗi thì chờ thiết bị thay vì báo lỗi.
    pub fn auto_on(&mut self) -> Option<StartTicket> {
        (self.phase == Phase::Off).then(|| self.begin(true))
    }

    /// Người dùng bấm TẮT. Trả về `true` nếu có gì đó cần dừng (kể cả kết quả khởi động đang bay).
    pub fn press_off(&mut self) -> bool {
        let changed = self.phase != Phase::Off;
        if changed {
            self.generation += 1;
            self.phase = Phase::Off;
        }
        changed
    }

    /// Cài đặt thiết bị/chế độ đổi khi đang bật: dựng lại engine với cài đặt mới. Đang chờ thiết bị
    /// thì thôi (lần dò sau dùng cài đặt mới); đang tắt thì không làm gì.
    pub fn restart(&mut self) -> Option<StartTicket> {
        matches!(self.phase, Phase::Starting | Phase::Running).then(|| {
            let auto = self.phase == Phase::Starting && self.auto;
            self.begin(auto)
        })
    }

    /// Áp kết quả của lần khởi động có `generation`.
    pub fn started(&mut self, generation: u64, ok: bool, now: Instant) -> Outcome {
        if self.phase != Phase::Starting || generation != self.generation {
            return Outcome::Stale;
        }
        if ok {
            self.phase = Phase::Running;
            return Outcome::Running;
        }
        if self.auto {
            self.phase = Phase::Waiting;
            self.last_probe = Some(now);
            Outcome::FailedAuto
        } else {
            self.phase = Phase::Off;
            Outcome::FailedManual
        }
    }

    /// Engine báo lỗi/dừng khi đang chạy.
    pub fn engine_lost(&mut self, now: Instant) {
        if self.phase == Phase::Running {
            self.phase = Phase::Waiting;
            self.probing = false;
            self.last_probe = Some(now);
        }
    }

    /// Đến lúc dò thiết bị chưa? `true` = app phải chạy một lần dò rồi gọi [`Link::probed`].
    /// Không bao giờ chồng hai lần dò.
    pub fn due_probe(&mut self, now: Instant) -> bool {
        if self.phase != Phase::Waiting || self.probing {
            return false;
        }
        let due = self
            .last_probe
            .is_none_or(|t| now.saturating_duration_since(t) >= PROBE_EVERY);
        if due {
            self.probing = true;
            self.last_probe = Some(now);
        }
        due
    }

    /// Kết quả một lần dò: thiết bị đủ thì dựng lại engine.
    pub fn probed(&mut self, present: bool) -> Option<StartTicket> {
        self.probing = false;
        (self.phase == Phase::Waiting && present).then(|| self.begin(true))
    }
}

/// Thiết bị mà cài đặt đang cần.
#[derive(Clone, Copy, Debug)]
pub struct Needed<'a> {
    /// Tên mic đã chọn; `None` = mặc định hệ thống.
    pub input: Option<&'a str>,
    /// Tên đầu ra đã chọn; `None` = tự chọn cáp ảo, không thì mặc định.
    pub output: Option<&'a str>,
    /// Tên thiết bị nghe lại khi bật nghe lại; `None` ở đây = mặc định.
    pub monitor: Option<&'a str>,
    pub monitor_enabled: bool,
}

fn has(list: &[DeviceInfo], name: &str) -> bool {
    list.iter().any(|d| d.name == name)
}

fn has_real(list: &[DeviceInfo]) -> bool {
    list.iter().any(|d| !is_virtual_device(&d.name))
}

/// Mọi thiết bị cần dùng đang có mặt. "Mặc định" của mic và của nghe lại cần ít nhất một thiết bị THẬT
/// (engine không bao giờ lặng lẽ thu từ mic ảo hay nghe lại qua cáp ảo); đầu ra chính chỉ cần có gì đó.
pub fn devices_present(need: &Needed<'_>, inputs: &[DeviceInfo], outputs: &[DeviceInfo]) -> bool {
    let input_ok = match need.input {
        Some(name) => has(inputs, name),
        None => has_real(inputs),
    };
    let output_ok = match need.output {
        Some(name) => has(outputs, name),
        None => find_virtual_cable(outputs).is_some() || !outputs.is_empty(),
    };
    let monitor_ok = !need.monitor_enabled
        || match need.monitor {
            Some(name) => has(outputs, name),
            None => has_real(outputs),
        };
    input_ok && output_ok && monitor_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, default: bool) -> DeviceInfo {
        DeviceInfo {
            name: name.to_owned(),
            default_rate: 48_000,
            channels: 1,
            is_default: default,
        }
    }

    fn running_link() -> (Link, Instant) {
        let now = Instant::now();
        let mut l = Link::new();
        let t = l.press_on().unwrap();
        assert_eq!(l.started(t.generation, true, now), Outcome::Running);
        (l, now)
    }

    #[test]
    fn manual_start_ok_and_off() {
        let (mut l, _) = running_link();
        assert_eq!(l.phase(), Phase::Running);
        assert!(l.wanted());
        assert!(l.press_off());
        assert_eq!(l.phase(), Phase::Off);
        assert!(!l.press_off(), "tắt lần hai không có gì để dừng");
    }

    #[test]
    fn press_on_twice_is_noop() {
        let mut l = Link::new();
        assert!(l.press_on().is_some());
        assert!(l.press_on().is_none());
    }

    #[test]
    fn manual_failure_goes_off_with_error() {
        let mut l = Link::new();
        let t = l.press_on().unwrap();
        assert_eq!(
            l.started(t.generation, false, Instant::now()),
            Outcome::FailedManual
        );
        assert_eq!(l.phase(), Phase::Off);
    }

    #[test]
    fn auto_failure_waits_silently() {
        let mut l = Link::new();
        let t = l.auto_on().unwrap();
        assert_eq!(
            l.started(t.generation, false, Instant::now()),
            Outcome::FailedAuto
        );
        assert_eq!(l.phase(), Phase::Waiting);
        assert!(l.wanted());
    }

    #[test]
    fn result_after_turning_off_is_stale() {
        let mut l = Link::new();
        let t = l.press_on().unwrap();
        l.press_off();
        assert_eq!(
            l.started(t.generation, true, Instant::now()),
            Outcome::Stale
        );
        assert_eq!(l.phase(), Phase::Off);
    }

    #[test]
    fn result_after_restart_is_stale() {
        let mut l = Link::new();
        let first = l.press_on().unwrap();
        let second = l.restart().unwrap();
        assert_ne!(first.generation, second.generation);
        assert_eq!(
            l.started(first.generation, true, Instant::now()),
            Outcome::Stale
        );
        assert_eq!(
            l.started(second.generation, true, Instant::now()),
            Outcome::Running
        );
    }

    #[test]
    fn restart_only_while_starting_or_running() {
        assert!(Link::new().restart().is_none(), "đang tắt");
        let (mut running, _) = running_link();
        assert!(running.restart().is_some());
        assert_eq!(running.phase(), Phase::Starting);
        assert!(running.restart().is_some(), "đang khởi động thì dựng lại");
        let mut waiting = Link::forced(Phase::Waiting);
        assert!(
            waiting.restart().is_none(),
            "đang chờ: lần dò sau dùng cài đặt mới"
        );
    }

    #[test]
    fn lost_device_waits_then_reconnects() {
        let (mut l, now) = running_link();
        l.engine_lost(now);
        assert_eq!(l.phase(), Phase::Waiting);
        assert!(l.wanted(), "người dùng vẫn đang BẬT");

        assert!(!l.due_probe(now), "chưa đủ 2 s");
        let later = now + PROBE_EVERY;
        assert!(l.due_probe(later));
        assert!(!l.due_probe(later + PROBE_EVERY), "đang dò dở, không chồng");

        // Thiết bị chưa về: dò tiếp sau 2 s nữa.
        assert!(l.probed(false).is_none());
        assert_eq!(l.phase(), Phase::Waiting);
        assert!(l.due_probe(later + PROBE_EVERY));

        // Thiết bị về: dựng lại, lần này lỗi cũng im lặng.
        let t = l.probed(true).unwrap();
        assert_eq!(l.phase(), Phase::Starting);
        assert_eq!(
            l.started(t.generation, false, later),
            Outcome::FailedAuto,
            "dựng lại thất bại thì quay về chờ"
        );
        assert_eq!(l.phase(), Phase::Waiting);
        let t = l.probed(true).unwrap();
        assert_eq!(l.started(t.generation, true, later), Outcome::Running);
    }

    #[test]
    fn turning_off_while_waiting_stops_probing() {
        let (mut l, now) = running_link();
        l.engine_lost(now);
        assert!(l.due_probe(now + PROBE_EVERY));
        assert!(l.press_off());
        // Kết quả dò về muộn không được bật lại.
        assert!(l.probed(true).is_none());
        assert_eq!(l.phase(), Phase::Off);
        assert!(!l.due_probe(now + PROBE_EVERY * 3));
    }

    #[test]
    fn engine_lost_ignored_unless_running() {
        let mut l = Link::new();
        l.engine_lost(Instant::now());
        assert_eq!(l.phase(), Phase::Off);
    }

    #[test]
    fn presence_default_devices() {
        let need = Needed {
            input: None,
            output: None,
            monitor: None,
            monitor_enabled: false,
        };
        assert!(!devices_present(&need, &[], &[dev("Spk", true)]));
        assert!(!devices_present(&need, &[dev("Mic", true)], &[]));
        assert!(devices_present(
            &need,
            &[dev("Mic", true)],
            &[dev("Spk", true)]
        ));
    }

    #[test]
    fn default_mic_needs_a_real_input() {
        let need = Needed {
            input: None,
            output: None,
            monitor: None,
            monitor_enabled: false,
        };
        let outs = [dev("Spk", true)];
        let cable_in = dev("CABLE Output (VB-Audio Virtual Cable)", true);
        assert!(
            !devices_present(&need, std::slice::from_ref(&cable_in), &outs),
            "chỉ có mic ảo: chưa đủ"
        );
        assert!(devices_present(
            &need,
            &[cable_in, dev("USB Mic", false)],
            &outs
        ));
        // Mic chọn đích danh là mic ảo vẫn được tôn trọng.
        let named = Needed {
            input: Some("CABLE Output (VB-Audio Virtual Cable)"),
            ..need
        };
        assert!(devices_present(
            &named,
            &[dev("CABLE Output (VB-Audio Virtual Cable)", true)],
            &outs
        ));
    }

    #[test]
    fn default_listening_needs_a_real_output() {
        let need = Needed {
            input: None,
            output: None,
            monitor: None,
            monitor_enabled: true,
        };
        let ins = [dev("Mic", true)];
        let cable = dev("CABLE Input (VB-Audio Virtual Cable)", true);
        assert!(!devices_present(&need, &ins, std::slice::from_ref(&cable)));
        assert!(devices_present(&need, &ins, &[cable, dev("Phones", false)]));
    }

    #[test]
    fn presence_named_devices() {
        let need = Needed {
            input: Some("USB Mic"),
            output: Some("CABLE Input (VB-Audio Virtual Cable)"),
            monitor: Some("Headphones"),
            monitor_enabled: true,
        };
        let ins = [dev("Other", true), dev("USB Mic", false)];
        let outs = [dev("CABLE Input (VB-Audio Virtual Cable)", false)];
        assert!(!devices_present(&need, &ins, &outs), "thiếu tai nghe");
        let outs = [outs[0].clone(), dev("Headphones", true)];
        assert!(devices_present(&need, &ins, &outs));
        assert!(!devices_present(&need, &ins[..1], &outs), "mất mic đã chọn");
        let off = Needed {
            monitor_enabled: false,
            ..need
        };
        assert!(
            devices_present(&off, &ins, &outs[..1]),
            "nghe lại tắt thì bỏ qua tai nghe"
        );
    }
}
