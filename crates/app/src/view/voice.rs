//! Tab Giọng: danh sách preset bên trái, các nhóm slider bên phải.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_dsp::PresetGroup;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Button, ButtonKind, Card, Chip, ChipKind, ParamSlider, RadioList, RadioOption, StarToggle,
    Switch, SwitchRow,
};

use crate::app::TimbreApp;
use crate::knobs::Knob;
use crate::texts;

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
