//! Tab Làm rõ mic: trạng thái mic, Clear Mic, lọc ồn, hiệu chỉnh tự động, giải thích.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_dsp::{BandSource, DenoiseEngine};
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Banner, BannerKind, Button, ButtonKind, Card, Chip, ChipKind, GainBars, Progress, Segmented,
    Switch, SwitchRow,
};

use crate::app::{CalibUi, TimbreApp};
use crate::knobs::Knob;
use crate::mic_info;
use crate::texts;

/// Hiệu chỉnh kẹp mỗi băng trong ±6 dB.
const GAIN_RANGE_DB: f32 = 6.0;

fn sources() -> [(BandSource, &'static str); 4] {
    let t = texts::t();
    [
        (BandSource::Auto, t.source_auto),
        (BandSource::Narrow4k, t.source_narrow),
        (BandSource::Wide8k, t.source_wide),
        (BandSource::Full, t.source_full),
    ]
}

fn fact(label: &str, value: String) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::S4)
        .child(div().text_role(Role::Caption).child(label.to_owned()))
        .child(div().text_role(Role::Body).child(value))
}

impl TimbreApp {
    /// Tần số lấy mẫu gốc của mic đang dùng (0 = chưa biết).
    fn native_rate(&self) -> u32 {
        match (&self.stats, self.selected_input()) {
            (Some(s), _) if s.input_rate > 0 => s.input_rate,
            (_, Some(d)) => d.default_rate,
            _ => 0,
        }
    }

    /// Băng thông thực (kHz) nếu mic bị nén băng hẹp (quyết định thuần ở `mic_info`).
    fn narrowband_khz(&self) -> Option<f32> {
        mic_info::narrowband_khz(self.native_rate(), self.cutoffs.0, self.running())
    }

    /// Tên thiết bị thật sự nói là Bluetooth Hands-Free (mới được ghi "(Bluetooth)").
    fn name_says_handsfree(&self) -> bool {
        self.selected_input()
            .is_some_and(|d| mic_info::name_says_handsfree(&d.name))
    }

    fn mic_status_card(&self) -> impl IntoElement {
        let dev = self.selected_input();
        let name = dev.map_or_else(
            || {
                if self.inputs.is_empty() {
                    texts::t().mic_not_found.to_owned()
                } else {
                    texts::t().mic_default_name.to_owned()
                }
            },
            |d| d.name.clone(),
        );
        let rate = self.native_rate();
        let narrow = self.narrowband_khz();
        let running = self.running();
        let (detected, used) = self.cutoffs;
        let detected_text = if running && detected > 0.0 {
            texts::cutoff_text(detected)
        } else if running {
            texts::t().detect_needs_engine.to_owned()
        } else {
            texts::NO_DATA.to_owned()
        };
        let used_text = if running && used > 0.0 {
            texts::cutoff_text(used)
        } else if running && self.settings.mic.clear.enabled {
            texts::t().cutoff_off.to_owned()
        } else {
            texts::NO_DATA.to_owned()
        };
        let mut card = Card::new(texts::t().mic_card_status)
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
                    .child(fact(texts::t().label_native_rate, texts::rate_text(rate)))
                    .child(fact(texts::t().label_detected_cutoff, detected_text))
                    .child(fact(texts::t().label_used_cutoff, used_text)),
            );
        if let Some(khz) = narrow {
            card = card.trailing(Chip::new(
                ChipKind::Clear,
                texts::narrowband_card_line(khz, self.name_says_handsfree()),
            ));
        }
        card
    }

    fn clear_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let clear = self.settings.mic.clear;
        let source_idx = sources()
            .iter()
            .position(|(s, _)| *s == clear.source)
            .unwrap_or(0);
        let e2 = e.clone();
        Card::new(texts::t().card_clear)
            .tint(theme::clear_wash())
            .child(
                SwitchRow::new(
                    texts::t().clear_switch,
                    Switch::new("clear-switch", clear.enabled)
                        .color(theme::clear())
                        .on_change(move |on, _, app| {
                            e.update(app, |this, cx| this.set_clear_enabled(on, cx));
                        }),
                )
                .hint(texts::t().clear_switch_hint),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::S8)
                    .py(theme::S4)
                    .child(div().text_role(Role::Body).child(texts::t().source_label))
                    .child(
                        Segmented::new(
                            "band-source",
                            sources().iter().map(|(_, l)| (*l).into()).collect(),
                            source_idx,
                        )
                        .height(theme::H30)
                        .fill()
                        .tint(theme::clear())
                        .on_select(move |i, _, app| {
                            e2.update(app, |this, cx| this.set_band_source(sources()[i].0, cx));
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
        let engine_e = cx.entity();
        let engines = [DenoiseEngine::Light, DenoiseEngine::Strong];
        let engine_idx = engines
            .iter()
            .position(|d| *d == self.settings.denoise_engine)
            .unwrap_or(0);
        let t = texts::t();
        Card::new(texts::t().card_denoise)
            .child(
                SwitchRow::new(
                    texts::t().denoise_switch,
                    Switch::new("denoise-switch", self.settings.mic.denoise)
                        .color(theme::clear())
                        .on_change(move |on, _, app| {
                            e.update(app, |this, cx| this.set_denoise(on, cx));
                        }),
                )
                .hint(texts::t().denoise_hint),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::S8)
                    .py(theme::S4)
                    .child(div().text_role(Role::Body).child(t.denoise_engine_label))
                    .child(
                        Segmented::new(
                            "denoise-engine",
                            vec![t.denoise_light.into(), t.denoise_strong.into()],
                            engine_idx,
                        )
                        .height(theme::H30)
                        .fill()
                        .tint(theme::clear())
                        .on_select(move |i, _, app| {
                            engine_e
                                .update(app, |this, cx| this.set_denoise_engine(engines[i], cx));
                        }),
                    )
                    .child(div().text_role(Role::Caption).child(t.denoise_engine_hint))
                    .children(self.denoise_overloaded.then(|| {
                        div()
                            .flex()
                            .child(Chip::new(ChipKind::Warn, t.denoise_overload))
                    })),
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
            Button::new("calib", texts::t().calibrate_cancel).on_click({
                let e = e.clone();
                move |_, _, app| e.update(app, |this, cx| this.cancel_calibration(cx))
            })
        } else {
            Button::new("calib", texts::t().calibrate_btn)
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
                    .child(texts::t().calibrate_waiting)
                    .into_any_element(),
            ),
            CalibUi::Running(p) => Some(Progress::new(*p, theme::clear()).into_any_element()),
            CalibUi::Failed => Some(
                div()
                    .text_role(Role::Body)
                    .text_color(theme::warn())
                    .child(texts::t().calibrate_failed)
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
        Card::new(texts::t().card_calibrate)
            .child(
                div()
                    .text_role(Role::Caption)
                    .child(texts::t().calibrate_hint),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S8)
                    .child(main_button)
                    .child(
                        Button::new("calib-reset", texts::t().calibrate_reset)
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
                    .child(texts::t().calibrate_needs_engine)
            }))
            .children(status)
            .child(
                div()
                    .text_role(Role::Caption)
                    .mt(theme::S8)
                    .child(if has_gains {
                        texts::t().calibrate_done
                    } else {
                        texts::t().calibrate_reset_done
                    }),
            )
            .child(bars)
    }

    fn why_card(&self) -> impl IntoElement {
        Card::new(texts::t().why_title).children(texts::t().why_bullets().into_iter().map(|t| {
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
                        .child(t),
                )
        }))
    }

    pub(super) fn mic_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let suggest = self
            .narrowband_khz()
            .filter(|_| !self.settings.mic.clear.enabled);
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
            .children(suggest.map(|khz| {
                Banner::new(BannerKind::Clear, texts::banner_narrowband(khz))
                    .action(texts::t().banner_suggest_action, move |_, _, app| {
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
