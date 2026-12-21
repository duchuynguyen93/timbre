//! Thẻ "Giọng của bạn đang đi": chọn đúng một dòng trạng thái (thuần, không GPUI, không thiết bị).

use crate::texts::SameReason;

/// Dòng trạng thái duy nhất của thẻ, theo thứ tự ưu tiên từ trên xuống.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteStatus {
    /// Mic được chọn đích danh là thiết bị ảo (CABLE Output...): nó chỉ chứa giọng của chính Timbre.
    MicIsVirtual,
    /// Mic im hoàn toàn liên tục vài giây.
    NoSignal,
    /// Đầu ra không phải mic ảo: giọng đã đổi chỉ ra loa/tai nghe.
    OutputNotVirtual,
    /// Đang nghe giọng gốc (A/B) hoặc preset "Giọng gốc": câu nhắc sẵn có.
    Same(SameReason),
    /// Mọi thứ đúng: nhắc chọn CABLE Output trong Discord/Zalo/game.
    Normal,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RouteFacts {
    pub mic_chosen_virtual: bool,
    pub silent: bool,
    pub output_virtual: bool,
    pub same: Option<SameReason>,
}

pub fn select_status(f: RouteFacts) -> RouteStatus {
    if f.mic_chosen_virtual {
        RouteStatus::MicIsVirtual
    } else if f.silent {
        RouteStatus::NoSignal
    } else if !f.output_virtual {
        RouteStatus::OutputNotVirtual
    } else if let Some(r) = f.same {
        RouteStatus::Same(r)
    } else {
        RouteStatus::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> RouteFacts {
        RouteFacts {
            output_virtual: true,
            ..RouteFacts::default()
        }
    }

    #[test]
    fn healthy_route_is_normal() {
        assert_eq!(select_status(ok()), RouteStatus::Normal);
    }

    #[test]
    fn priority_runs_top_to_bottom() {
        let all = RouteFacts {
            mic_chosen_virtual: true,
            silent: true,
            output_virtual: false,
            same: Some(SameReason::Bypass),
        };
        assert_eq!(select_status(all), RouteStatus::MicIsVirtual);
        let f = RouteFacts {
            mic_chosen_virtual: false,
            ..all
        };
        assert_eq!(select_status(f), RouteStatus::NoSignal);
        let f = RouteFacts { silent: false, ..f };
        assert_eq!(select_status(f), RouteStatus::OutputNotVirtual);
        let f = RouteFacts {
            output_virtual: true,
            ..f
        };
        assert_eq!(select_status(f), RouteStatus::Same(SameReason::Bypass));
    }

    #[test]
    fn natural_preset_reminder_shows_only_on_a_healthy_route() {
        let f = RouteFacts {
            same: Some(SameReason::NaturalPreset),
            ..ok()
        };
        assert_eq!(
            select_status(f),
            RouteStatus::Same(SameReason::NaturalPreset)
        );
    }
}
