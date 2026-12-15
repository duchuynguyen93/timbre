//! Token thiết kế, đặt theo VAI TRÒ chứ không theo giá trị. Đây là nơi duy nhất được viết
//! màu hex, cỡ chữ, bo góc, khoảng cách. Xem docs/design.md.
//!
//! Timbre chỉ có một palette tối ("phòng thu ban đêm"). Trạng thái hover/pressed/disabled là
//! MÀU đặc, không phải opacity.

use gpui_kit::{BoxShadow, Hsla, Pixels, SharedString, Styled, point, px, rgb};
use std::time::Duration;

/// Tên family chữ chính (đóng gói trong app).
pub const FONT: &str = "Inter";
/// Chữ số liệu: font đơn cách có sẵn trên từng hệ điều hành.
pub const FONT_MONO: &str = if cfg!(target_os = "windows") {
    "Cascadia Mono"
} else {
    "Menlo"
};

macro_rules! colors {
    ($($(#[$doc:meta])* $name:ident = $hex:literal),* $(,)?) => {
        $( $(#[$doc])* pub fn $name() -> Hsla { rgb($hex).into() } )*
    };
}

colors! {
    // Bề mặt, từ sâu đến nổi.
    /// Nền cửa sổ + thanh tiêu đề.
    frame = 0x0E0F12,
    /// Nền vùng nội dung.
    paper = 0x121317,
    /// Thẻ / panel.
    card = 0x16181D,
    /// Control nền (ô nhập, rãnh slider, mục chọn).
    surface = 0x1D2026,
    /// Dialog, popover.
    overlay = 0x1F2229,
    /// Màn che sau dialog (đặc, pha sẵn với paper).
    veil = 0x07080A,

    // Viền.
    line = 0x262A31,
    line_strong = 0x363B45,

    // Chữ.
    text = 0xECEDEF,
    text_muted = 0x8B909A,
    text_subtle = 0x666B75,
    text_disabled = 0x4A4E57,

    // Giọng nói: san hô.
    signal = 0xFF6B4A,
    on_signal = 0x1A0B07,
    accent_hover = 0xFF7F63,
    accent_pressed = 0xE85A3B,
    /// Nền dịu của vùng san hô (chip, hàng đang chọn).
    signal_wash = 0x2A1A16,

    // Clear Mic: xanh lam nhạt.
    clear = 0x5CC8F5,
    on_clear = 0x06202B,
    clear_wash = 0x14232C,

    clear_hover = 0x7AD4F7,
    clear_pressed = 0x45B4E0,

    danger = 0xF2605A,
    danger_hover = 0xF77A75,
    danger_pressed = 0xDB4B45,
    danger_wash = 0x2C1818,
    /// Mức tốt (đồng hồ, trạng thái).
    ok = 0x4FD18B,
    /// Mức sắp quá (đồng hồ, cảnh báo).
    warn = 0xF2C14E,
    warn_wash = 0x2A2414,

    // Trạng thái của control (màu, không phải opacity).
    /// Hover.
    wash = 0x1D2026,
    /// Pressed / đang bật.
    wash_strong = 0x272B33,
    fill_disabled = 0x1A1C21,
}

// Khoảng cách: bội của 4.
pub const S4: Pixels = px(4.);
pub const S8: Pixels = px(8.);
pub const S12: Pixels = px(12.);
pub const S16: Pixels = px(16.);
pub const S20: Pixels = px(20.);
pub const S24: Pixels = px(24.);
pub const S32: Pixels = px(32.);
pub const S2: Pixels = px(2.);

// Chiều cao control.
pub const H24: Pixels = px(24.);
pub const H26: Pixels = px(26.);
pub const H30: Pixels = px(30.);
pub const H32: Pixels = px(32.);
/// Nút chủ đạo duy nhất (bật/tắt đổi giọng).
pub const H_HERO: Pixels = px(44.);

// Bán kính: control ≤24 → 4; control 26–32, hàng, thẻ → 8; nổi (dialog, menu) → 12.
pub const R4: Pixels = px(4.);
pub const R8: Pixels = px(8.);
pub const R12: Pixels = px(12.);
pub const R_FULL: Pixels = px(999.);

pub const LINE_W: Pixels = px(1.);

// Hình học nhỏ của component.
pub const DOT: Pixels = px(6.);
pub const ICON_S: Pixels = px(14.);
pub const ICON_M: Pixels = px(16.);
pub const ICON_L: Pixels = px(20.);
pub const BAR_H: Pixels = px(8.);
pub const HOLD_W: Pixels = px(2.);
pub const RADIO: Pixels = px(16.);
pub const GAIN_BAR_AREA_H: Pixels = px(96.);
pub const GAIN_BAR_W: Pixels = px(20.);
pub const DIALOG_W_S: Pixels = px(420.);
pub const DIALOG_W_M: Pixels = px(520.);
/// Rộng tối thiểu ô phím tắt.
pub const HOTKEY_FIELD_W: Pixels = px(168.);
/// Dải dB của đồng hồ mức: từ MIN_DB (đáy) đến 0 dBFS.
pub const METER_MIN_DB: f32 = -60.0;

/// Chiều cao thanh tiêu đề tuỳ biến.
pub const TITLE_BAR_H: Pixels = px(40.);

/// Motion: switch, chuyển trạng thái nhỏ.
pub const FAST: Duration = Duration::from_millis(120);
/// Motion: dialog, flyout, toast.
pub const BASE: Duration = Duration::from_millis(180);

/// Vai trò chữ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// 24 semibold.
    PageTitle,
    /// 15 semibold.
    DialogTitle,
    /// 13 semibold, muted.
    CardHeading,
    /// 14.
    Body,
    /// 12, muted.
    Caption,
    /// 12 đơn cách (số liệu).
    Mono,
}

/// `.text_role(Role::Body)` đặt cỡ + độ đậm + màu + font cho một phần tử.
pub trait StyledExt: Styled + Sized {
    fn text_role(self, role: Role) -> Self {
        use gpui_kit::FontWeight;
        match role {
            Role::PageTitle => self
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text()),
            Role::DialogTitle => self
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text()),
            Role::CardHeading => self
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(text_muted()),
            Role::Body => self.text_size(px(14.)).text_color(text()),
            Role::Caption => self.text_size(px(12.)).text_color(text_muted()),
            Role::Mono => self
                .text_size(px(12.))
                .font_family(SharedString::from(FONT_MONO))
                .text_color(text_muted()),
        }
    }
}

impl<T: Styled + Sized> StyledExt for T {}

/// Bóng của bề mặt nổi (dialog).
pub fn elev_float() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: Hsla {
            h: 0.0,
            s: 0.0,
            l: 0.0,
            a: 0.55,
        },
        offset: point(px(0.), px(16.)),
        blur_radius: px(48.),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// Ánh sáng nhẹ quanh nút chủ đạo khi đang bật.
pub fn glow(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: Hsla { a: 0.35, ..color },
        offset: point(px(0.), px(0.)),
        blur_radius: px(24.),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// Màu đồng hồ mức theo dB: xanh → vàng → đỏ.
pub fn meter_color(db: f32) -> Hsla {
    if db >= -3.0 {
        danger()
    } else if db >= -12.0 {
        warn()
    } else {
        ok()
    }
}

/// Ánh xạ theme của gpui-component (slider, switch, tooltip...) sang token ở trên.
pub fn apply(cx: &mut gpui_kit::App) {
    use gpui_kit::component::theme::{Theme, ThemeMode};

    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |t| {
        t.background = frame();
        t.foreground = text();
        t.muted_foreground = text_subtle();
        t.border = line();
        t.input = line();
        t.popover = overlay();
        t.popover_foreground = text();
        t.secondary = wash_strong();
        t.muted = wash_strong();
        t.primary = signal();
        t.ring = signal();
        t.font_family = FONT.into();
        t.tokens.switch = wash_strong().into();
        t.tokens.switch_thumb = text().into();
        t.tokens.slider_bar = signal().into();
        t.tokens.slider_thumb = text().into();
    });
}

/// Đổi màu phần đã kéo của mọi slider (mỗi tab một màu: san hô cho giọng, xanh cho Clear Mic).
pub fn tint_sliders(cx: &mut gpui_kit::App, color: Hsla) {
    use gpui_kit::component::theme::Theme;
    Theme::update(cx, |t| {
        t.primary = color;
        t.tokens.slider_bar = color.into();
    });
}
