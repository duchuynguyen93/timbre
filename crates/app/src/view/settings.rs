//! Tab Cài đặt: giao diện (màu, ngôn ngữ), chạy nền (khay, khởi động cùng máy), phím tắt toàn cục, cập nhật.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Button, ButtonKind, Card, FieldRow, HotkeyField, HotkeyFieldState, Progress, Segmented, Switch,
    SwitchRow,
};

use crate::app::{HotkeySlot, TimbreApp, UpdateStatus};
use crate::settings::{LangPref, ThemePref};
use crate::texts;
use crate::update_install::{UpdateFail, UpdateUi};

impl TimbreApp {
    pub(super) fn hotkey_row(
        &self,
        slot: HotkeySlot,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> HotkeyField {
        let (open, clear) = (cx.entity(), cx.entity());
        let capturing = self.capturing == Some(slot);
        HotkeyField::new(id, label, self.hotkey_text(slot))
            .texts(texts::t().hotkey_unset, texts::t().hotkey_capturing)
            .state(if capturing {
                HotkeyFieldState::Capturing
            } else {
                HotkeyFieldState::Idle
            })
            .warning(self.hotkey_warning(slot))
            .on_click(move |window, app| {
                open.update(app, |this, cx| this.start_capture(slot, window, cx));
            })
            .on_clear(move |_, app| clear.update(app, |this, cx| this.clear_hotkey(slot, cx)))
    }

    fn appearance_card(&self, cx: &mut Context<Self>) -> Card {
        let t = texts::t();
        let (theme_e, lang_e) = (cx.entity(), cx.entity());
        let themes = [ThemePref::System, ThemePref::Light, ThemePref::Dark];
        let langs = [LangPref::Auto, LangPref::Vi, LangPref::En];
        let theme_idx = themes
            .iter()
            .position(|p| *p == self.settings.theme)
            .unwrap_or(0);
        let lang_idx = langs
            .iter()
            .position(|p| *p == self.settings.language)
            .unwrap_or(0);
        Card::new(t.card_appearance)
            .child(FieldRow::new(
                t.theme_label,
                Segmented::new(
                    "theme-mode",
                    vec![
                        t.follow_system.into(),
                        t.theme_light.into(),
                        t.theme_dark.into(),
                    ],
                    theme_idx,
                )
                .height(theme::H30)
                .on_select(move |i, window, app| {
                    theme_e.update(app, |this, cx| this.set_theme(themes[i], window, cx));
                }),
            ))
            .child(FieldRow::new(
                t.language_label,
                Segmented::new(
                    "language",
                    vec![t.follow_system.into(), t.lang_vi.into(), t.lang_en.into()],
                    lang_idx,
                )
                .height(theme::H30)
                .on_select(move |i, _, app| {
                    lang_e.update(app, |this, cx| this.set_language(langs[i], cx));
                }),
            ))
    }

    fn updates_card(&self, cx: &mut Context<Self>) -> Card {
        let t = texts::t();
        let (auto, check, go, open) = (cx.entity(), cx.entity(), cx.entity(), cx.entity());
        let current = env!("CARGO_PKG_VERSION");
        let version = self.update.as_ref().map(|r| r.version.as_str());
        let status = match (&self.update_ui, version) {
            (UpdateUi::Downloading { done, total }, Some(v)) => {
                texts::update_downloading(v, *done, *total)
            }
            (UpdateUi::Installing, _) => t.update_installing.to_owned(),
            (UpdateUi::Failed(why), _) => match why {
                UpdateFail::Network => t.update_fail_network,
                UpdateFail::Mismatch => t.update_fail_hash,
                UpdateFail::Other => t.update_fail_other,
            }
            .to_owned(),
            _ => match (&self.update_status, version) {
                (UpdateStatus::Checking, _) => t.update_checking.to_owned(),
                (UpdateStatus::Failed, _) => t.update_failed.to_owned(),
                (_, Some(v)) => texts::update_banner(v),
                (UpdateStatus::UpToDate, None) => texts::update_up_to_date(current),
                (UpdateStatus::Idle, None) => texts::version_line(current),
            },
        };
        let busy = self.update_busy();
        let failed = matches!(self.update_ui, UpdateUi::Failed(_));
        let install_button = if !self.update_install_supported() {
            Button::new("view-update", t.btn_view_update)
                .icon("external-link")
                .on_click(move |_, _, app| open.update(app, |this, cx| this.open_update_page(cx)))
        } else {
            Button::new(
                "start-update",
                if failed {
                    t.btn_update_retry
                } else {
                    t.btn_update_now
                },
            )
            .kind(ButtonKind::Primary)
            .icon("download")
            .disabled(busy)
            .on_click(move |_, _, app| go.update(app, |this, cx| this.start_update(cx)))
        };
        Card::new(t.card_updates)
            .child(
                SwitchRow::new(
                    t.auto_update,
                    Switch::new("auto-update", self.settings.auto_update_check).on_change(
                        move |on, _, app| {
                            auto.update(app, |this, cx| this.set_auto_update(on, cx));
                        },
                    ),
                )
                .hint(t.auto_update_hint),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(theme::S12)
                    .child(
                        Button::new("check-update", t.btn_check_now)
                            .icon("refresh-cw")
                            .disabled(self.update_status == UpdateStatus::Checking || busy)
                            .on_click(move |_, _, app| {
                                check.update(app, |this, cx| this.check_updates_now(cx));
                            }),
                    )
                    .children(version.map(|_| install_button))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_role(Role::Caption)
                            .child(status),
                    ),
            )
            .children(match self.update_ui {
                UpdateUi::Downloading { done, total } => Some(Progress::new(
                    done as f32 / total.max(1) as f32,
                    theme::signal(),
                )),
                _ => None,
            })
    }

    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (autostart, auto_voice, close) = (cx.entity(), cx.entity(), cx.entity());
        let background = Card::new(texts::t().card_background)
            .children(self.autostart_supported().then(|| {
                SwitchRow::new(
                    texts::t().autostart,
                    Switch::new("autostart", self.autostart_on).on_change(move |on, _, app| {
                        autostart.update(app, |this, cx| this.set_autostart(on, cx));
                    }),
                )
                .hint(texts::t().autostart_hint)
            }))
            .child(
                SwitchRow::new(
                    texts::t().auto_voice,
                    Switch::new("auto-voice", self.settings.auto_voice_on_start).on_change(
                        move |on, _, app| {
                            auto_voice.update(app, |this, cx| this.set_auto_voice(on, cx));
                        },
                    ),
                )
                .hint(texts::t().auto_voice_hint),
            )
            .child(
                SwitchRow::new(
                    texts::t().close_to_exit,
                    Switch::new("close-to-exit", self.settings.close_to_exit).on_change(
                        move |on, _, app| {
                            close.update(app, |this, cx| this.set_close_to_exit(on, cx));
                        },
                    ),
                )
                .hint(texts::t().close_to_exit_hint),
            );

        let hotkeys = if self.hotkeys_supported() {
            Card::new(texts::t().card_hotkeys)
                .child(self.hotkey_row(
                    HotkeySlot::ToggleVoice,
                    "hk-voice",
                    texts::t().hotkey_toggle_voice,
                    cx,
                ))
                .child(self.hotkey_row(
                    HotkeySlot::ToggleBypass,
                    "hk-bypass",
                    texts::t().hotkey_toggle_bypass,
                    cx,
                ))
                .child(self.hotkey_row(
                    HotkeySlot::Favorites,
                    "hk-fav",
                    texts::t().hotkey_favorites,
                    cx,
                ))
                .child(div().text_role(Role::Caption).child(texts::t().hotkey_hint))
        } else {
            Card::new(texts::t().card_hotkeys).child(
                div()
                    .text_role(Role::Caption)
                    .child(texts::t().hotkey_unsupported),
            )
        };

        div()
            .id("settings-scroll")
            .size_full()
            .track_scroll(&self.scroll_settings)
            .overflow_y_scroll()
            .p(theme::S24)
            .flex()
            .flex_col()
            .gap(theme::S16)
            .child(self.appearance_card(cx))
            .child(background)
            .child(hotkeys)
            .child(self.updates_card(cx))
    }
}
