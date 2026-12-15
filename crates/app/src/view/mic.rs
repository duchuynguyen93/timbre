//! Tab Mic không dây: trạng thái mic, Clear Mic, lọc ồn, hiệu chỉnh tự động, giải thích.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_dsp::BandSource;
use timbre_engine::looks_like_bluetooth_handsfree;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Banner, BannerKind, Button, ButtonKind, Card, Chip, ChipKind, GainBars, Progress, Segmented,
    Switch, SwitchRow,
};

use crate::app::{CalibUi, TimbreApp};
use crate::knobs::Knob;
use crate::texts;

/// Hiệu chỉnh kẹp mỗi băng trong ±6 dB.
const GAIN_RANGE_DB: f32 = 6.0;

const SOURCES: [(BandSource, &str); 4] = [
    (BandSource::Auto, texts::SOURCE_AUTO),
    (BandSource::Narrow4k, texts::SOURCE_NARROW),
    (BandSource::Wide8k, texts::SOURCE_WIDE),
    (BandSource::Full, texts::SOURCE_FULL),
];

fn fact(label: &str, value: String) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::S4)
        .child(div().text_role(Role::Caption).child(label.to_owned()))
        .child(div().text_role(Role::Body).child(value))
}

impl TimbreApp {
    fn is_handsfree(&self) -> bool {
        self.selected_input()
            .is_some_and(looks_like_bluetooth_handsfree)
    }

    fn mic_status_card(&self) -> impl IntoElement {
        let dev = self.selected_input();
        let name = dev.map_or_else(
            || {
                if self.inputs.is_empty() {
                    texts::MIC_NOT_FOUND.to_owned()
                } else {
                    texts::MIC_DEFAULT_NAME.to_owned()
                }
            },
            |d| d.name.clone(),
        );
        let rate = match (&self.stats, dev) {
            (Some(s), _) if s.input_rate > 0 => s.input_rate,
            (_, Some(d)) => d.default_rate,
            _ => 0,
        };
        let hfp = self.is_handsfree();
        let running = self.running();
        let (detected, used) = self.cutoffs;
        let detected_text = if running && detected > 0.0 {
            texts::cutoff_text(detected)
        } else if running {
            texts::DETECT_NEEDS_ENGINE.to_owned()
        } else {
            texts::NO_DATA.to_owned()
        };
        let used_text = if running && used > 0.0 {
            texts::cutoff_text(used)
        } else if running && self.settings.mic.clear.enabled {
            texts::CUTOFF_OFF.to_owned()
        } else {
            texts::NO_DATA.to_owned()
        };
        let mut card = Card::new(texts::MIC_CARD_STATUS)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S12)
                    .child(
                        div()
                            .text_role(Role::Body)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(theme::S32)
                    .child(fact(texts::LABEL_NATIVE_RATE, texts::rate_text(rate)))
                    .child(fact(texts::LABEL_DETECTED_CUTOFF, detected_text))
                    .child(fact(texts::LABEL_USED_CUTOFF, used_text)),
            );
        if hfp {
            card = card.trailing(Chip::new(
                ChipKind::Clear,
                texts::bluetooth_card_line(rate as f32 / 2000.0),
            ));
        }
        card
    }

    fn clear_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let clear = self.settings.mic.clear;
        let source_idx = SOURCES
            .iter()
            .position(|(s, _)| *s == clear.source)
            .unwrap_or(0);
        let e2 = e.clone();
        Card::new(texts::CARD_CLEAR)
            .tint(theme::clear_wash())
            .child(
                SwitchRow::new(
                    texts::CLEAR_SWITCH,
                    Switch::new("clear-switch", clear.enabled)
                        .color(theme::clear())
                        .on_change(move |on, _, app| {
                            e.update(app, |this, cx| this.set_clear_enabled(on, cx));
                        }),
                )
                .hint(texts::CLEAR_SWITCH_HINT),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::S8)
                    .py(theme::S4)
                    .child(div().text_role(Role::Body).child(texts::SOURCE_LABEL))
                    .child(
                        Segmented::new(
                            "band-source",
                            SOURCES.iter().map(|(_, l)| (*l).into()).collect(),
                            source_idx,
                        )
                        .height(theme::H30)
                        .fill()
                        .tint(theme::clear())
                        .on_select(move |i, _, app| {
                            e2.update(app, |this, cx| this.set_band_source(SOURCES[i].0, cx));
                        }),
                    ),
            )
            .child(self.param(Knob::ClearAmount))
            .child(self.param(Knob::NasalCut))
            .child(self.param(Knob::MudCut))
            .child(self.param(Knob::Presence))
            .child(self.param(Knob::Air))
    }

    fn denoise_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        Card::new(texts::CARD_DENOISE)
            .child(
                SwitchRow::new(
                    texts::DENOISE_SWITCH,
                    Switch::new("denoise-switch", self.settings.mic.denoise)
                        .color(theme::clear())
                        .on_change(move |on, _, app| {
                            e.update(app, |this, cx| this.set_denoise(on, cx));
                        }),
                )
                .hint(texts::DENOISE_HINT),
            )
            .child(self.param(Knob::DenoiseMix))
            .child(self.param(Knob::InputGain))
    }

    fn calibration_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let running = self.running();
        let busy = matches!(self.calib, CalibUi::Waiting(_) | CalibUi::Running(_));
        let gains = self.settings.mic.clear.eq_gains_db;
        let has_gains = gains.iter().any(|g| g.abs() > 0.05);

        let main_button = if busy {
            Button::new("calib", texts::CALIBRATE_CANCEL).on_click({
                let e = e.clone();
                move |_, _, app| e.update(app, |this, cx| this.cancel_calibration(cx))
            })
        } else {
            Button::new("calib", texts::CALIBRATE_BTN)
                .kind(ButtonKind::Clear)
                .icon("mic")
                .disabled(!running)
                .on_click({
                    let e = e.clone();
                    move |_, _, app| e.update(app, |this, cx| this.start_calibration(cx))
                })
        };
        let status: Option<AnyElement> = match &self.calib {
            CalibUi::Waiting(_) => Some(
                div()
                    .text_role(Role::Caption)
                    .child(texts::CALIBRATE_WAITING)
                    .into_any_element(),
            ),
            CalibUi::Running(p) => Some(Progress::new(*p, theme::clear()).into_any_element()),
            CalibUi::Failed => Some(
                div()
                    .text_role(Role::Body)
                    .text_color(theme::warn())
                    .child(texts::CALIBRATE_FAILED)
                    .into_any_element(),
            ),
            _ => None,
        };
        let bars = GainBars::new(
            texts::GAIN_BAND_LABELS
                .iter()
                .map(|s| (*s).into())
                .collect(),
            gains.to_vec(),
            GAIN_RANGE_DB,
            theme::clear(),
        );
        Card::new(texts::CARD_CALIBRATE)
            .child(div().text_role(Role::Caption).child(texts::CALIBRATE_HINT))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S8)
                    .child(main_button)
                    .child(
                        Button::new("calib-reset", texts::CALIBRATE_RESET)
                            .icon("rotate-ccw")
                            .disabled(!has_gains || busy)
                            .on_click({
                                let e = e.clone();
                                move |_, _, app| {
                                    e.update(app, |this, cx| this.reset_calibration(cx))
                                }
                            }),
                    ),
            )
            .children((!running).then(|| {
                div()
                    .text_role(Role::Caption)
                    .text_color(theme::warn())
                    .child(texts::CALIBRATE_NEEDS_ENGINE)
            }))
            .children(status)
            .child(
                div()
                    .text_role(Role::Caption)
                    .mt(theme::S8)
                    .child(if has_gains {
                        texts::CALIBRATE_DONE
                    } else {
                        texts::CALIBRATE_RESET_DONE
                    }),
            )
            .child(bars)
    }

    fn why_card(&self) -> impl IntoElement {
        Card::new(texts::WHY_TITLE).children(texts::WHY_BULLETS.iter().map(|t| {
            div()
                .flex()
                .flex_row()
                .gap(theme::S8)
                .child(
                    div()
                        .mt(theme::S4)
                        .size(theme::DOT)
                        .flex_none()
                        .rounded(theme::R_FULL)
                        .bg(theme::clear()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_role(Role::Body)
                        .text_color(theme::text_muted())
                        .child(*t),
                )
        }))
    }

    pub(super) fn mic_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let suggest = self.is_handsfree() && !self.settings.mic.clear.enabled;
        div()
            .id("mic-scroll")
            .size_full()
            .track_scroll(&self.scroll_mic)
            .overflow_y_scroll()
            .p(theme::S24)
            .flex()
            .flex_col()
            .gap(theme::S16)
            .child(self.mic_status_card())
            .children(suggest.then(|| {
                Banner::new(BannerKind::Clear, texts::BANNER_SUGGEST_CLEAR)
                    .action(texts::BANNER_SUGGEST_ACTION, move |_, _, app| {
                        e.update(app, |this, cx| this.set_clear_enabled(true, cx))
                    })
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(theme::S16)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(theme::S16)
                            .child(self.clear_card(cx))
                            .child(self.denoise_card(cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(theme::S16)
                            .child(self.calibration_card(cx))
                            .child(self.why_card()),
                    ),
            )
    }
}
