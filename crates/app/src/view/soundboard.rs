//! Tab Soundboard: thêm clip, phát/dừng, âm lượng, phím tắt. Chỉ vẽ từ state.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_engine::ENGINE_RATE;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{Button, ButtonKind, Card, Chip, ChipKind, ParamSlider, Switch, SwitchRow};

use crate::app::{HotkeySlot, TimbreApp};
use crate::settings::ClipEntry;
use crate::soundboard::ClipState;
use crate::texts;

impl TimbreApp {
    fn clip_chip(&self, id: u32) -> Chip {
        match self.clip_states.get(&id) {
            Some(ClipState::Ready(s)) => Chip::new(
                ChipKind::Neutral,
                texts::sb_seconds(s.len() as f32 / ENGINE_RATE as f32),
            )
            .mono(),
            Some(ClipState::Failed(e)) => Chip::new(ChipKind::Warn, texts::sb_error(*e)),
            _ => Chip::new(ChipKind::Neutral, texts::t().sb_loading),
        }
    }

    fn clip_card(
        &self,
        index: usize,
        clip: &ClipEntry,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = clip.id;
        let ready = matches!(self.clip_states.get(&id), Some(ClipState::Ready(_)));
        let running = self.running();
        let playing = self.clip_playing(id);
        let (play_e, rename_e, remove_e) = (cx.entity(), cx.entity(), cx.entity());

        let mut play = Button::new(
            ("clip-play", index),
            if playing {
                texts::t().sb_stop
            } else {
                texts::t().sb_play
            },
        )
        .kind(if playing {
            ButtonKind::Secondary
        } else {
            ButtonKind::Primary
        })
        .icon(if playing { "x" } else { "audio-lines" })
        .disabled(!running || !ready)
        .on_click(move |_, _, app| play_e.update(app, |this, cx| this.toggle_clip(id, cx)));
        if !running {
            play = play.tooltip(texts::t().sb_play_tip);
        }
        let name = if clip.name.is_empty() {
            clip.path.clone()
        } else {
            clip.name.clone()
        };
        let slider = self.clip_slider(id).map(|s| {
            ParamSlider::new(
                texts::t().sb_volume,
                format!("{:.0}%", clip.volume * 100.0),
                s,
            )
        });
        Card::untitled()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(theme::S8)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_role(Role::Body)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(self.clip_chip(id)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S8)
                    .child(play)
                    .child(
                        Button::new(("clip-rename", index), texts::t().sb_rename)
                            .icon("pencil")
                            .on_click(move |_, window, app| {
                                rename_e
                                    .update(app, |this, cx| this.open_rename_clip(id, window, cx));
                            }),
                    )
                    .child(
                        Button::new(("clip-remove", index), texts::t().sb_remove)
                            .kind(ButtonKind::Danger)
                            .icon("trash-2")
                            .on_click(move |_, _, app| {
                                remove_e.update(app, |this, cx| this.remove_clip(id, cx));
                            }),
                    ),
            )
            .children(slider)
            .children(self.hotkeys_supported().then(|| {
                self.hotkey_row(
                    HotkeySlot::Clip(id),
                    ("clip-hk", index),
                    texts::t().sb_hotkey,
                    cx,
                )
            }))
    }

    fn soundboard_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (add_e, stop_e, head_e) = (cx.entity(), cx.entity(), cx.entity());
        Card::new(texts::t().tab_soundboard)
            .child(div().text_role(Role::Caption).child(texts::t().sb_intro))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S8)
                    .child(
                        Button::new("sb-add", texts::t().sb_add)
                            .kind(ButtonKind::Clear)
                            .icon("download")
                            .on_click(move |_, _, app| {
                                add_e.update(app, |this, cx| this.add_clips(cx))
                            }),
                    )
                    .child(
                        Button::new("sb-stop-all", texts::t().sb_stop_all)
                            .icon("x")
                            .on_click(move |_, _, app| {
                                stop_e.update(app, |this, cx| this.stop_all_clips(cx));
                            }),
                    ),
            )
            .children(self.hotkeys_supported().then(|| {
                self.hotkey_row(
                    HotkeySlot::StopAll,
                    "sb-stop-hk",
                    texts::t().sb_stop_all_hotkey,
                    cx,
                )
            }))
            .child(
                SwitchRow::new(
                    texts::t().sb_to_headphones,
                    Switch::new("sb-headphones", self.settings.soundboard.to_headphones).on_change(
                        move |on, _, app| {
                            head_e.update(app, |this, cx| this.set_to_headphones(on, cx));
                        },
                    ),
                )
                .hint(texts::t().sb_to_headphones_hint),
            )
    }

    pub(super) fn soundboard_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let clips = &self.settings.soundboard.clips;
        let mut cols: [Vec<AnyElement>; 2] = [Vec::new(), Vec::new()];
        for (i, c) in clips.iter().enumerate() {
            cols[i % 2].push(self.clip_card(i, c, cx).into_any_element());
        }
        let [left, right] = cols;
        let column = |items: Vec<AnyElement>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(theme::S16)
                .children(items)
        };
        div()
            .id("soundboard-scroll")
            .size_full()
            .track_scroll(&self.scroll_soundboard)
            .overflow_y_scroll()
            .p(theme::S24)
            .flex()
            .flex_col()
            .gap(theme::S16)
            .child(self.soundboard_controls(cx))
            .children(clips.is_empty().then(|| {
                div()
                    .text_role(Role::Body)
                    .text_color(theme::text_muted())
                    .child(texts::t().sb_empty)
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(theme::S16)
                    .child(column(left))
                    .child(column(right)),
            )
    }
}
