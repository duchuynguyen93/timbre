//! Vẽ cửa sổ: thanh tiêu đề, thanh trên cùng, tab, dialog. Chỉ đọc state, không gọi hệ thống.

mod devices;
mod mic;
mod settings;
mod soundboard;
mod voice;

use gpui_kit::component::TitleBar;
use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Banner, BannerKind, Button, ButtonKind, Chip, ChipKind, Dialog, DialogButtons, Meter,
    Segmented, TextField, icon,
};

use crate::app::{DialogState, NoticeKind, Tab, TimbreApp};
use crate::link::Phase;
use crate::texts;
use crate::update_install::{UpdateFail, UpdateUi};

/// Câu hướng dẫn theo lý do tải/cài bản mới thất bại.
fn update_fail_text(why: UpdateFail) -> &'static str {
    match why {
        UpdateFail::Network => texts::t().update_fail_network,
        UpdateFail::Mismatch => texts::t().update_fail_hash,
        UpdateFail::Other => texts::t().update_fail_other,
    }
}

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
                Phase::Off => texts::t().voice_off,
                Phase::Starting => texts::t().voice_starting,
                Phase::Running | Phase::Waiting => texts::t().voice_on,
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
        let ab = Button::new("ab", texts::t().ab_label)
            .kind(if self.bypass {
                ButtonKind::Clear
            } else {
                ButtonKind::Secondary
            })
            .height(theme::H32)
            .icon("ear")
            .on_click({
                let e = e;
                move |_, _, app| {
                    e.update(app, |this, cx| {
                        let on = !this.bypass;
                        this.set_bypass(on, cx);
                    });
                }
            });
        let latency = match &self.stats {
            Some(s) => Chip::new(ChipKind::Neutral, texts::latency_chip(s.est_latency_ms)).mono(),
            None => Chip::new(ChipKind::Neutral, texts::t().latency_off).mono(),
        };
        let waiting =
            (phase == Phase::Waiting).then(|| Chip::new(ChipKind::Warn, texts::t().chip_waiting));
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
                        texts::t().meter_in,
                        self.meter_in.level_db,
                        self.meter_in.hold_db,
                        px(METER_TRACK_W),
                    ))
                    .child(Meter::new(
                        texts::t().meter_out,
                        self.meter_out.level_db,
                        self.meter_out.hold_db,
                        px(METER_TRACK_W),
                    )),
            )
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let labels = vec![
            texts::t().tab_voice.into(),
            texts::t().tab_mic.into(),
            texts::t().tab_soundboard.into(),
            texts::t().tab_devices.into(),
            texts::t().tab_settings.into(),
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

    fn notice_banners(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.notices.is_empty() {
            return None;
        }
        let banners = self.notices.iter().enumerate().map(|(i, n)| {
            let e = cx.entity();
            let kind = match n.kind {
                NoticeKind::Error => BannerKind::Danger,
                NoticeKind::Info => BannerKind::Info,
            };
            div()
                .id(("notice", i))
                .child(Banner::new(kind, n.text.clone()).dismiss(move |_, _, app| {
                    e.update(app, |this, cx| this.dismiss_notice(i, cx));
                }))
        });
        Some(
            div()
                .px(theme::S24)
                .pt(theme::S12)
                .flex()
                .flex_col()
                .gap(theme::S8)
                .children(banners),
        )
    }

    fn update_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let release = self.update.as_ref()?;
        let t = texts::t();
        let ver = release.version.as_str();
        let e = cx.entity();
        let banner = match self.update_ui {
            UpdateUi::Downloading { done, total } => Banner::new(
                BannerKind::Clear,
                texts::update_downloading(ver, done, total),
            )
            .action(t.dlg_cancel, move |_, _, app| {
                e.update(app, |this, cx| this.cancel_update(cx));
            }),
            UpdateUi::Installing => Banner::new(BannerKind::Clear, t.update_installing),
            UpdateUi::Failed(why) => {
                let (retry, open, close) = (e.clone(), e.clone(), e);
                Banner::new(BannerKind::Danger, update_fail_text(why))
                    .action(t.btn_update_retry, move |_, _, app| {
                        retry.update(app, |this, cx| this.start_update(cx));
                    })
                    .action2(t.btn_update_open_page, move |_, _, app| {
                        open.update(app, |this, cx| this.open_update_page(cx));
                    })
                    .dismiss(move |_, _, app| {
                        close.update(app, |this, cx| this.dismiss_update(cx));
                    })
            }
            UpdateUi::Idle => {
                let (go, skip, close) = (e.clone(), e.clone(), e);
                let banner = Banner::new(BannerKind::Clear, texts::update_banner(ver));
                // Cập nhật một nút khi tải được bộ cài; không thì mở trang tải như trước.
                let banner = if self.update_install_supported() {
                    banner.action(t.btn_update_now, move |_, _, app| {
                        go.update(app, |this, cx| this.start_update(cx));
                    })
                } else {
                    banner.action(t.btn_view_update, move |_, _, app| {
                        go.update(app, |this, cx| this.open_update_page(cx));
                    })
                };
                banner
                    .action2(t.btn_skip_update, move |_, _, app| {
                        skip.update(app, |this, cx| this.skip_update(cx));
                    })
                    .dismiss(move |_, _, app| {
                        close.update(app, |this, cx| this.dismiss_update(cx));
                    })
            }
        };
        Some(div().px(theme::S24).pt(theme::S12).child(banner))
    }

    fn cable_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.show_cable_banner() {
            return None;
        }
        let (go, close) = (cx.entity(), cx.entity());
        Some(
            div().px(theme::S24).pt(theme::S12).child(
                Banner::new(BannerKind::Warn, texts::t().banner_no_cable)
                    .action(texts::t().banner_no_cable_action, move |_, _, app| {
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
                    let e = e;
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_save_preset(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::t().dlg_save_title,
                        DialogButtons::new(
                            texts::t().dlg_cancel,
                            texts::t().dlg_save_action,
                            cancel,
                            action,
                        ),
                    )
                    .child(
                        div()
                            .text_role(Role::Caption)
                            .child(texts::t().dlg_save_body),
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
            DialogState::Rename { input, error, .. } => {
                let action = {
                    let e = e;
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_rename_preset(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::t().dlg_rename_title,
                        DialogButtons::new(
                            texts::t().dlg_cancel,
                            texts::t().dlg_rename_action,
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
            DialogState::RenameClip { input, error, .. } => {
                let action = {
                    let e = e;
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_rename_clip(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::t().sb_rename_title,
                        DialogButtons::new(
                            texts::t().dlg_cancel,
                            texts::t().dlg_rename_action,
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
                    let e = e;
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_tray_hint(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::t().dlg_tray_title,
                        DialogButtons::new(
                            texts::t().dlg_tray_stay,
                            texts::t().dlg_tray_action,
                            cancel,
                            action,
                        ),
                    )
                    .focus(&self.dialog_focus)
                    .child(div().text_role(Role::Body).child(texts::t().dlg_tray_body)),
                )
            }
            DialogState::ConfirmDelete { name, .. } => {
                let action = {
                    let e = e;
                    move |_: &mut Window, app: &mut App| {
                        e.update(app, |this, cx| this.confirm_delete_preset(cx));
                    }
                };
                Some(
                    Dialog::new(
                        texts::t().dlg_delete_title,
                        DialogButtons::new(
                            texts::t().dlg_cancel,
                            texts::t().dlg_delete_action,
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
            Tab::Soundboard => self.soundboard_page(cx).into_any_element(),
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
            .children(self.notice_banners(cx))
            .children(self.update_banner(cx))
            .children(self.cable_banner(cx))
            .child(self.tab_bar(cx))
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
            .children(self.dialog(cx))
    }
}
