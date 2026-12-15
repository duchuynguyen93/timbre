//! Tab Cài đặt: chạy nền (khay, khởi động cùng máy) và phím tắt toàn cục.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{Card, HotkeyField, HotkeyFieldState, Switch, SwitchRow};

use crate::app::{HotkeySlot, TimbreApp};
use crate::texts;

impl TimbreApp {
    fn hotkey_row(
        &self,
        slot: HotkeySlot,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> HotkeyField {
        let (open, clear) = (cx.entity(), cx.entity());
        let capturing = self.capturing == Some(slot);
        HotkeyField::new(id, label, self.hotkey_text(slot))
            .texts(texts::HOTKEY_UNSET, texts::HOTKEY_CAPTURING)
            .state(if capturing {
                HotkeyFieldState::Capturing
            } else {
                HotkeyFieldState::Idle
            })
            .warning(self.hotkey_warn[slot.index()])
            .on_click(move |window, app| {
                open.update(app, |this, cx| this.start_capture(slot, window, cx));
            })
            .on_clear(move |_, app| clear.update(app, |this, cx| this.clear_hotkey(slot, cx)))
    }

    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (autostart, auto_voice, close) = (cx.entity(), cx.entity(), cx.entity());
        let background = Card::new(texts::CARD_BACKGROUND)
            .children(self.autostart_supported().then(|| {
                SwitchRow::new(
                    texts::AUTOSTART,
                    Switch::new("autostart", self.autostart_on).on_change(move |on, _, app| {
                        autostart.update(app, |this, cx| this.set_autostart(on, cx));
                    }),
                )
                .hint(texts::AUTOSTART_HINT)
            }))
            .child(
                SwitchRow::new(
                    texts::AUTO_VOICE,
                    Switch::new("auto-voice", self.settings.auto_voice_on_start).on_change(
                        move |on, _, app| {
                            auto_voice.update(app, |this, cx| this.set_auto_voice(on, cx));
                        },
                    ),
                )
                .hint(texts::AUTO_VOICE_HINT),
            )
            .child(
                SwitchRow::new(
                    texts::CLOSE_TO_EXIT,
                    Switch::new("close-to-exit", self.settings.close_to_exit).on_change(
                        move |on, _, app| {
                            close.update(app, |this, cx| this.set_close_to_exit(on, cx));
                        },
                    ),
                )
                .hint(texts::CLOSE_TO_EXIT_HINT),
            );

        let hotkeys = if self.hotkeys_supported() {
            Card::new(texts::CARD_HOTKEYS)
                .child(self.hotkey_row(
                    HotkeySlot::ToggleVoice,
                    "hk-voice",
                    texts::HOTKEY_TOGGLE_VOICE,
                    cx,
                ))
                .child(self.hotkey_row(
                    HotkeySlot::ToggleBypass,
                    "hk-bypass",
                    texts::HOTKEY_TOGGLE_BYPASS,
                    cx,
                ))
                .child(self.hotkey_row(
                    HotkeySlot::Favorites,
                    "hk-fav",
                    texts::HOTKEY_FAVORITES,
                    cx,
                ))
                .child(div().text_role(Role::Caption).child(texts::HOTKEY_HINT))
        } else {
            Card::new(texts::CARD_HOTKEYS).child(
                div()
                    .text_role(Role::Caption)
                    .child(texts::HOTKEY_UNSUPPORTED),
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
            .child(background)
            .child(hotkeys)
    }
}
