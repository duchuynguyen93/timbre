//! Tab Giọng: danh sách preset bên trái, các nhóm slider bên phải.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_dsp::PresetGroup;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Button, ButtonKind, Card, Chip, ChipKind, ParamSlider, Progress, RadioList, RadioOption,
    StarToggle, Switch, SwitchRow,
};

use crate::app::{RecUi, Take, TimbreApp};
use crate::bridge::recorder::REC_SECONDS;
use crate::knobs::Knob;
use crate::route::RouteStatus;
use crate::texts;
use crate::texts::SameReason;

/// Rộng cột preset.
const PRESET_COL_W: f32 = 264.0;

fn groups() -> [(PresetGroup, &'static str); 4] {
    let t = texts::t();
    [
        (PresetGroup::Basic, t.group_basic),
        (PresetGroup::Style, t.group_style),
        (PresetGroup::Effect, t.group_effect),
        (PresetGroup::User, t.group_user),
    ]
}

impl TimbreApp {
    /// Slider có nhãn + giá trị; chấm san hô nếu khác preset gốc.
    pub(super) fn param(&self, knob: Knob) -> ParamSlider {
        let v = knob.get(&self.merged());
        let p = ParamSlider::new(texts::knob_label(knob), knob.format(v), self.slider(knob));
        if self.knob_modified(knob) {
            p.modified(theme::signal())
        } else {
            p
        }
    }

    fn preset_column(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let import = e.clone();
        let mut sections = Vec::new();
        for (group, title) in groups() {
            let items: Vec<(&str, String)> = self
                .presets
                .iter()
                .filter(|p| p.group == group)
                .map(|p| (p.id.as_str(), texts::preset_name(p)))
                .collect();
            let heading = div()
                .text_role(Role::CardHeading)
                .px(theme::S12)
                .child(title);
            if items.is_empty() {
                sections.push(
                    div().flex().flex_col().gap(theme::S4).child(heading).child(
                        div()
                            .px(theme::S12)
                            .text_role(Role::Caption)
                            .child(texts::t().no_user_presets),
                    ),
                );
                continue;
            }
            let selected = items
                .iter()
                .position(|(id, _)| *id == self.settings.preset_id);
            let ids: Vec<String> = items.iter().map(|(id, _)| (*id).to_owned()).collect();
            let options = items
                .iter()
                .map(|(id, name)| {
                    let rank = self.favorite_rank(id);
                    let (e, id) = (e.clone(), (*id).to_owned());
                    RadioOption::new(name.clone()).star(StarToggle::new(
                        rank.is_some(),
                        rank,
                        move |_, app| e.update(app, |this, cx| this.toggle_favorite(&id, cx)),
                    ))
                })
                .collect();
            let e = e.clone();
            let list_id = match group {
                PresetGroup::Basic => "presets-basic",
                PresetGroup::Style => "presets-style",
                PresetGroup::Effect => "presets-effect",
                PresetGroup::User => "presets-user",
            };
            sections.push(div().flex().flex_col().gap(theme::S4).child(heading).child(
                RadioList::new(list_id, options, selected).on_select(move |i, window, app| {
                    e.update(app, |this, cx| this.select_preset(&ids[i], window, cx));
                }),
            ));
        }
        sections.push(
            div().px(theme::S12).child(
                Button::new("import-preset", texts::t().btn_import)
                    .icon("download")
                    .on_click(move |_, window, app| {
                        import.update(app, |this, cx| this.import_presets(window, cx));
                    }),
            ),
        );
        div()
            .w(px(PRESET_COL_W))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(theme::line())
            .bg(theme::card())
            .child(
                div()
                    .id("preset-scroll")
                    .size_full()
                    .track_scroll(&self.scroll_presets)
                    .overflow_y_scroll()
                    .p(theme::S12)
                    .flex()
                    .flex_col()
                    .gap(theme::S16)
                    .children(sections),
            )
    }

    fn preset_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let name = self
            .current_preset()
            .map_or_else(String::new, texts::preset_name);
        let modified = self.is_modified();
        let user = self.is_user_preset();
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(theme::S16)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::S4)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(theme::S12)
                            .child(div().text_role(Role::PageTitle).child(name))
                            .children(
                                modified
                                    .then(|| Chip::new(ChipKind::Signal, texts::t().modified_chip)),
                            ),
                    )
                    .child(
                        div()
                            .text_role(Role::Caption)
                            .child(texts::t().preset_hint_tune),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_end()
                    .gap(theme::S8)
                    .child(
                        Button::new("restore", texts::t().btn_restore)
                            .icon("rotate-ccw")
                            .disabled(!modified)
                            .on_click({
                                let e = e.clone();
                                move |_, window, app| {
                                    e.update(app, |this, cx| this.restore_preset(window, cx));
                                }
                            }),
                    )
                    .child(
                        Button::new("save-preset", texts::t().btn_save_preset)
                            .icon("save")
                            .on_click({
                                let e = e.clone();
                                move |_, window, app| {
                                    e.update(app, |this, cx| this.open_save_dialog(window, cx));
                                }
                            }),
                    )
                    .children(user.then(|| {
                        Button::new("export-preset", texts::t().btn_export)
                            .icon("upload")
                            .on_click({
                                let e = e.clone();
                                move |_, _, app| {
                                    e.update(app, |this, cx| this.export_current(cx));
                                }
                            })
                    }))
                    .children(user.then(|| {
                        Button::new("rename-preset", texts::t().btn_rename)
                            .icon("pencil")
                            .on_click({
                                let e = e.clone();
                                move |_, window, app| {
                                    e.update(app, |this, cx| this.open_rename_dialog(window, cx));
                                }
                            })
                    }))
                    .children(user.then(|| {
                        Button::new("delete-preset", texts::t().btn_delete)
                            .kind(ButtonKind::Danger)
                            .icon("trash-2")
                            .on_click({
                                let e = e.clone();
                                move |_, window, app| {
                                    e.update(app, |this, cx| this.open_delete_dialog(window, cx));
                                }
                            })
                    })),
            )
    }

    /// "Giọng của bạn đang đi": mic → preset → đầu ra (thiết bị thật đã mở) và đúng một dòng trạng thái.
    /// Chỉ hiện khi engine đang chạy.
    fn route_card(&self) -> Option<Card> {
        let t = texts::t();
        let route = self.route.as_ref()?;
        let status = self.route_status()?;
        let preset = self
            .current_preset()
            .map_or_else(String::new, texts::preset_name);
        let line = div()
            .text_role(Role::Mono)
            .truncate()
            .child(texts::route_line(&route.input, &preset, &route.output));
        let msg = div()
            .text_role(Role::Caption)
            .when(status != RouteStatus::Normal, |d| {
                d.text_color(theme::warn())
            })
            .child(texts::route_status(status));
        Some(Card::new(t.route_title).child(line).child(msg))
    }

    /// Thu thử 5 giây rồi nghe lại bản gốc / đã đổi.
    fn record_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = texts::t();
        let e = cx.entity();
        let running = self.running();
        // Bản đã đổi dựng theo preset đang chọn nên chỉ còn câu "Giọng gốc" là đúng; bỏ nếu thẻ
        // "Giọng của bạn đang đi" đang nói cùng chuyện.
        let natural_hint = (self.natural_selected()
            && !matches!(
                self.route_status(),
                Some(RouteStatus::Same(SameReason::NaturalPreset))
            ))
        .then(texts::rec_natural_hint);
        let hint_line = |h: &'static str| {
            div()
                .text_role(Role::Caption)
                .text_color(theme::warn())
                .child(h)
        };
        let body = match &self.rec_ui {
            RecUi::Idle => {
                let rec = e;
                let mut btn = Button::new("rec-start", t.rec_btn)
                    .kind(ButtonKind::Clear)
                    .icon("mic")
                    .disabled(!running)
                    .on_click(move |_, _, app| {
                        rec.update(app, |this, cx| this.start_recording(cx))
                    });
                if !running {
                    btn = btn.tooltip(t.rec_needs_engine);
                }
                div().flex().flex_col().gap(theme::S8).child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(theme::S12)
                        .child(btn)
                        .children((!running).then(|| hint_line(t.rec_needs_engine))),
                )
            }
            RecUi::Recording(p) => {
                let cancel = e;
                let left = ((1.0 - p) * REC_SECONDS as f32).ceil().max(0.0) as u32;
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S12)
                    .child(div().text_role(Role::Body).child(t.rec_recording))
                    .child(div().flex_1().child(Progress::new(*p, theme::clear())))
                    .child(
                        div()
                            .text_role(Role::Mono)
                            .child(texts::rec_countdown(left)),
                    )
                    .child(
                        Button::new("rec-cancel", t.dlg_cancel).on_click(move |_, _, app| {
                            cancel.update(app, |this, cx| this.discard_recording(cx))
                        }),
                    )
            }
            RecUi::Ready(..) => {
                let (orig, changed, again) = (e.clone(), e.clone(), e);
                let hear = |on: bool, id: &'static str, label: String| {
                    Button::new(id, if on { t.rec_stop.to_owned() } else { label })
                        .kind(if on {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Secondary
                        })
                        .icon(if on { "x" } else { "headphones" })
                };
                let preset = self
                    .current_preset()
                    .map_or_else(String::new, texts::preset_name);
                let changed_label = if self.rendering {
                    t.rec_processing.to_owned()
                } else {
                    texts::rec_hear_changed_as(&preset)
                };
                let row = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(theme::S8)
                    .child(
                        hear(
                            self.is_listening(Take::Original),
                            "rec-orig",
                            t.rec_hear_original.to_owned(),
                        )
                        .on_click(move |_, _, app| {
                            orig.update(app, |this, cx| this.listen(Take::Original, cx));
                        }),
                    )
                    .child(
                        hear(
                            self.is_listening(Take::Changed) || self.rendering,
                            "rec-changed",
                            changed_label,
                        )
                        .on_click(move |_, _, app| {
                            changed.update(app, |this, cx| this.listen(Take::Changed, cx));
                        }),
                    )
                    .child(
                        Button::new("rec-again", t.rec_again)
                            .icon("rotate-ccw")
                            .disabled(!running)
                            .on_click(move |_, _, app| {
                                again.update(app, |this, cx| this.start_recording(cx));
                            }),
                    )
                    .child(div().text_role(Role::Caption).child(t.rec_done_hint));
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::S8)
                    .child(row)
                    .children(natural_hint.map(hint_line))
            }
        };
        Card::new(t.rec_title).child(body)
    }

    pub(super) fn voice_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let walkie = SwitchRow::new(
            texts::t().walkie,
            Switch::new("walkie", self.voice.walkie).on_change(move |on, _, app| {
                e.update(app, |this, cx| this.set_walkie(on, cx));
            }),
        )
        .hint(texts::t().walkie_hint);

        let left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(theme::S16)
            .child(
                Card::new(texts::t().card_pitch)
                    .child(self.param(Knob::Pitch))
                    .child(self.param(Knob::Formant)),
            )
            .child(
                Card::new(texts::t().card_character)
                    .child(self.param(Knob::Jitter))
                    .child(self.param(Knob::TremoloRate))
                    .child(self.param(Knob::TremoloDepth))
                    .child(self.param(Knob::Breath))
                    .child(self.param(Knob::RobotMix))
                    .child(self.param(Knob::RobotFreq))
                    .child(self.param(Knob::Drive))
                    .child(walkie),
            );
        let right = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(theme::S16)
            .child(
                Card::new(texts::t().card_tone)
                    .child(self.param(Knob::EqLow))
                    .child(self.param(Knob::EqMid))
                    .child(self.param(Knob::EqMidHz))
                    .child(self.param(Knob::EqHigh)),
            )
            .child(
                Card::new(texts::t().card_space)
                    .child(self.param(Knob::ReverbMix))
                    .child(self.param(Knob::ReverbSize)),
            )
            .child(
                Card::new(texts::t().card_output)
                    .child(self.param(Knob::Compress))
                    .child(self.param(Knob::OutputGain)),
            );

        div()
            .size_full()
            .flex()
            .flex_row()
            .child(self.preset_column(cx))
            .child(
                div()
                    .id("voice-scroll")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .track_scroll(&self.scroll_voice)
                    .overflow_y_scroll()
                    .p(theme::S24)
                    .flex()
                    .flex_col()
                    .gap(theme::S20)
                    .child(self.preset_header(cx))
                    .children(self.route_card())
                    .child(self.record_card(cx))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_start()
                            .gap(theme::S16)
                            .child(left)
                            .child(right),
                    ),
            )
    }
}
