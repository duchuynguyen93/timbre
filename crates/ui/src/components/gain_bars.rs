//! 7 cột gain EQ (±range dB) từ đường 0, dùng cho kết quả hiệu chỉnh mic.

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::theme::{self, Role, StyledExt};

#[derive(IntoElement)]
pub struct GainBars {
    labels: Vec<SharedString>,
    gains_db: Vec<f32>,
    range_db: f32,
    tint: Hsla,
}

impl GainBars {
    pub fn new(labels: Vec<SharedString>, gains_db: Vec<f32>, range_db: f32, tint: Hsla) -> Self {
        Self {
            labels,
            gains_db,
            range_db: range_db.max(0.1),
            tint,
        }
    }
}

impl RenderOnce for GainBars {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let half = theme::GAIN_BAR_AREA_H / 2.0;
        div().flex().flex_row().justify_between().children(
            self.labels
                .into_iter()
                .zip(self.gains_db)
                .map(|(label, g)| {
                    let frac = (g / self.range_db).clamp(-1.0, 1.0);
                    let h = (half * frac.abs()).max(theme::HOLD_W);
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(theme::S4)
                        .w(theme::S32)
                        .child(
                            div()
                                .relative()
                                .w(theme::GAIN_BAR_W)
                                .h(theme::GAIN_BAR_AREA_H)
                                .rounded(theme::R4)
                                .bg(theme::surface())
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .w_full()
                                        .top(if frac >= 0.0 { half - h } else { half })
                                        .h(h)
                                        .bg(self.tint),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .w_full()
                                        .top(half)
                                        .h(theme::LINE_W)
                                        .bg(theme::line_strong()),
                                ),
                        )
                        .child(div().text_role(Role::Mono).child(format!("{g:+.1}")))
                        .child(div().text_role(Role::Caption).child(label))
                }),
        )
    }
}
