//! Vẽ cửa sổ: thanh tiêu đề, thanh trên cùng, tab, dialog. Chỉ đọc state, không gọi hệ thống.

mod devices;
mod mic;
mod settings;
mod voice;

use gpui_kit::component::TitleBar;
use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Banner, BannerKind, Button, ButtonKind, Chip, ChipKind, Dialog, DialogButtons, Meter,
    Segmented, TextField, icon,
};

use crate::app::{DialogState, Tab, TimbreApp};
use crate::link::Phase;
use crate::texts;

/// Rộng của rãnh đồng hồ mức trên thanh trên cùng.
const METER_TRACK_W: f32 = 180.0;

impl TimbreApp {
    fn title_bar(&self) -> impl IntoElement {
        TitleBar::new()
            .h(theme::TITLE_BAR_H)
            .bg(theme::frame())
            .border_color(theme::line())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S8)
                    .child(div().ml(theme::S12).child(icon(
                        "audio-lines",
                        theme::ICON_M,
                        theme::signal(),
                    )))
                    .child(
                        div()
                            .text_role(Role::Body)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(texts::APP_NAME),
                    ),
            )
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let phase = self.phase();
        let e = cx.entity();
        let power = Button::new(
            "power",
            match phase {
                Phase::Off => texts::VOICE_OFF,
                Phase::Starting => texts::VOICE_STARTING,
                Phase::Running | Phase::Waiting => texts::VOICE_ON,
            },
        )
        .kind(if phase == Phase::Off {
            ButtonKind::Secondary
        } else {
            ButtonKind::Primary
        })
        .height(theme::H_HERO)
        .icon("power")
        .on_click({
            let e = e.clone();
            move |_, _, app| e.update(app, |this, cx| this.toggle_engine(cx))
        });
        let ab = Button::new("ab", texts::AB_LABEL)
            .kind(if self.bypass {
                ButtonKind::Clear
            } else {
                ButtonKind::Secondary
            })
            .height(theme::H32)
            .icon("ear")
            .on_click({
                let e = e.clone();
                move |_, _, app| {
                    e.update(app, |this, cx| {
                        let on = !this.bypass;
                        this.set_bypass(on, cx);
                    });
                }
            });
        let latency = match &self.stats {
            Some(s) => Chip::new(ChipKind::Neutral, texts::latency_chip(s.est_latency_ms)).mono(),
            None => Chip::new(ChipKind::Neutral, texts::LATENCY_OFF).mono(),
        };
        let waiting =
            (phase == Phase::Waiting).then(|| Chip::new(ChipKind::Warn, texts::CHIP_WAITING));
        let xruns = self
            .stats
            .as_ref()
            .filter(|s| s.xruns > 0)
            .map(|s| Chip::new(ChipKind::Warn, texts::xrun_chip(s.xruns)).mono());
        div()
            .w_full()
            .px(theme::S24)
            .py(theme::S12)
            .flex()
            .flex_row()
            .items_center()
            .gap(theme::S16)
            .bg(theme::card())
            .border_b_1()
            .border_color(theme::line())
            .child(power)
            .child(ab)
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S8)
                    .children(waiting)
                    .child(latency)
                    .children(xruns),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::S4)
                    .child(Meter::new(
                        texts::METER_IN,
                        self.meter_in.level_db,
                        self.meter_in.hold_db,
                        px(METER_TRACK_W),
                    ))
                    .child(Meter::new(
                        texts::METER_OUT,
                        self.meter_out.level_db,
                        self.meter_out.hold_db,
                        px(METER_TRACK_W),
                    )),
            )
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let labels = vec![
            texts::TAB_VOICE.into(),
            texts::TAB_MIC.into(),
            texts::TAB_DEVICES.into(),
            texts::TAB_SETTINGS.into(),
        ];
        let selected = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
        div().px(theme::S24).py(theme::S16).flex().flex_row().child(
            Segmented::new("tabs", labels, selected)
                .tint(self.tab_tint())
                .on_select(move |i, _, app| {
                    e.update(app, |this, cx| this.set_tab(Tab::ALL[i], cx));
                }),
        )
    }

    fn notice_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let n = self.notice.as_ref()?;
        let e = cx.entity();
        Some(div().px(theme::S24).pt(theme::S12).child(
            Banner::new(BannerKind::Danger, n.text.clone()).dismiss(move |_, _, app| {
                e.update(app, |this, cx| this.dismiss_notice(cx));
            }),
        ))
    }

    fn cable_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.show_cable_banner() {
            return None;
        }
        let (go, close) = (cx.entity(), cx.entity());
        Some(
            div().px(theme::S24).pt(theme::S12).child(
                Banner::new(BannerKind::Warn, texts::BANNER_NO_CABLE)
                    .action(texts::BANNER_NO_CABLE_ACTION, move |_, _, app| {
                        go.update(app, |this, cx| this.set_tab(Tab::Devices, cx));
                    })
                    .dismiss(move |_, _, app| {
                        close.update(app, |this, cx| this.dismiss_cable_banner(cx));
                    }),
            ),
        )
    }

    fn dialog(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let e = cx.entity();
        let cancel = {
            let e = e.clone();
            move |_: &mut Window, app: &mut App| e.update(app, |this, cx| this.close_dialog(cx))
        };
        match &self.dialog {
            DialogState::None => None,
            DialogState::SavePreset { input, error } => {
                let action = {
                    let e = e.clone();
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_save_preset(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::DLG_SAVE_TITLE,
                        DialogButtons::new(
                            texts::DLG_CANCEL,
                            texts::DLG_SAVE_ACTION,
                            cancel,
                            action,
                        ),
                    )
                    .child(div().text_role(Role::Caption).child(texts::DLG_SAVE_BODY))
                    .child(TextField::new(input))
                    .children(error.then(|| {
                        div()
                            .text_role(Role::Caption)
                            .text_color(theme::danger())
                            .child(texts::untitled_preset_error())
                    })),
                )
            }
            DialogState::Rename { input, error, .. } => {
                let action = {
                    let e = e.clone();
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_rename_preset(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::DLG_RENAME_TITLE,
                        DialogButtons::new(
                            texts::DLG_CANCEL,
                            texts::DLG_RENAME_ACTION,
                            cancel,
                            action,
                        ),
                    )
                    .child(TextField::new(input))
                    .children(error.then(|| {
                        div()
                            .text_role(Role::Caption)
                            .text_color(theme::danger())
                            .child(texts::untitled_preset_error())
                    })),
                )
            }
            DialogState::TrayHint => {
                let action = {
                    let e = e.clone();
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_tray_hint(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::DLG_TRAY_TITLE,
                        DialogButtons::new(
                            texts::DLG_TRAY_STAY,
                            texts::DLG_TRAY_ACTION,
                            cancel,
                            action,
                        ),
                    )
                    .focus(&self.dialog_focus)
                    .child(div().text_role(Role::Body).child(texts::DLG_TRAY_BODY)),
                )
            }
            DialogState::ConfirmDelete { name, .. } => {
                let action = {
                    let e = e.clone();
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_delete_preset(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::DLG_DELETE_TITLE,
                        DialogButtons::new(
                            texts::DLG_CANCEL,
                            texts::DLG_DELETE_ACTION,
                            cancel,
                            action,
                        )
                        .danger(),
                    )
                    .focus(&self.dialog_focus)
                    .child(
                        div()
                            .text_role(Role::Body)
                            .child(texts::dlg_delete_body(name)),
                    ),
                )
            }
        }
    }
}

impl Render for TimbreApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.tab {
            Tab::Voice => self.voice_page(cx).into_any_element(),
            Tab::Mic => self.mic_page(cx).into_any_element(),
            Tab::Devices => self.devices_page(cx).into_any_element(),
            Tab::Settings => self.settings_page(cx).into_any_element(),
        };
        let e = cx.entity();
        div()
            .id("root")
            .track_focus(&self.capture_focus)
            // Đang ghi tổ hợp phím tắt: gom mọi phím về app.
            .on_key_down(move |ev, _, app| {
                e.update(app, |this, cx| this.on_capture_key(ev, cx));
            })
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(theme::FONT)
            .bg(theme::paper())
            .text_color(theme::text())
            .child(self.title_bar())
            .child(self.top_bar(cx))
            .children(self.notice_banner(cx))
            .children(self.cable_banner(cx))
            .child(self.tab_bar(cx))
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
            .children(self.dialog(cx))
    }
}
