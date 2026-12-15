//! Tab Thiết bị: mic, đầu ra mic ảo, nghe lại, chế độ độ trễ, hướng dẫn VB-Cable.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_dsp::LatencyMode;
use timbre_engine::DeviceInfo;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Banner, BannerKind, Button, ButtonKind, Card, RadioList, RadioOption, Switch, SwitchRow,
};

use crate::app::TimbreApp;
use crate::texts;

const MODES: [(LatencyMode, &str, &str); 3] = [
    (
        LatencyMode::Low,
        texts::LATENCY_LOW,
        texts::LATENCY_LOW_HINT,
    ),
    (
        LatencyMode::Balanced,
        texts::LATENCY_BALANCED,
        texts::LATENCY_BALANCED_HINT,
    ),
    (
        LatencyMode::Quality,
        texts::LATENCY_QUALITY,
        texts::LATENCY_QUALITY_HINT,
    ),
];

/// Tuỳ chọn cho một danh sách thiết bị: mục đầu là "tự động/mặc định" (= `None`), sau đó mỗi thiết bị;
/// nếu thiết bị đã lưu không còn trong danh sách thì thêm một mục báo mất.
struct Choices {
    options: Vec<RadioOption>,
    values: Vec<Option<String>>,
    selected: Option<usize>,
}

fn choices(devices: &[DeviceInfo], current: &Option<String>, first_label: &str) -> Choices {
    let mut options = vec![RadioOption::new(first_label.to_owned())];
    let mut values = vec![None];
    for d in devices {
        let mut hint = texts::rate_text(d.default_rate);
        if d.is_default {
            hint = texts::default_device_hint(&hint);
        }
        options.push(RadioOption::new(d.name.clone()).hint(hint));
        values.push(Some(d.name.clone()));
    }
    let selected = match current {
        None => Some(0),
        Some(name) => match devices.iter().position(|d| &d.name == name) {
            Some(i) => Some(i + 1),
            None => {
                options.push(RadioOption::new(name.clone()).hint(texts::DEVICE_MISSING));
                values.push(Some(name.clone()));
                Some(options.len() - 1)
            }
        },
    };
    Choices {
        options,
        values,
        selected,
    }
}

impl TimbreApp {
    fn device_card(
        &self,
        title: &'static str,
        list_id: &'static str,
        c: Choices,
        on_pick: impl Fn(&mut TimbreApp, Option<String>, &mut Context<TimbreApp>) + 'static,
        cx: &mut Context<Self>,
    ) -> Card {
        let e = cx.entity();
        let values = c.values;
        Card::new(title).child(RadioList::new(list_id, c.options, c.selected).on_select(
            move |i, _, app| {
                let v = values[i].clone();
                e.update(app, |this, cx| on_pick(this, v, cx));
            },
        ))
    }

    fn cable_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let mut card = Card::new(texts::CARD_CABLE);
        match self.cable() {
            Some(d) => {
                card = card
                    .child(
                        div()
                            .text_role(Role::Body)
                            .text_color(theme::ok())
                            .child(format!("{}{}.", texts::CABLE_FOUND_PREFIX, d.name)),
                    )
                    .child(div().text_role(Role::Body).child(texts::CABLE_FOUND_HOWTO));
            }
            None => {
                card = card
                    .child(div().text_role(Role::Body).child(texts::CABLE_MISSING))
                    .children(texts::CABLE_STEPS.iter().map(|s| {
                        div()
                            .text_role(Role::Body)
                            .text_color(theme::text_muted())
                            .child(*s)
                    }))
                    .child(
                        div().pt(theme::S4).child(
                            Button::new("open-cable", texts::CABLE_OPEN_BTN)
                                .kind(ButtonKind::Primary)
                                .icon("external-link")
                                .on_click(move |_, _, app| {
                                    e.update(app, |this, cx| this.open_url(cx, texts::CABLE_URL));
                                }),
                        ),
                    );
            }
        }
        if cfg!(target_os = "macos") {
            card = card.child(div().text_role(Role::Caption).child(texts::CABLE_MAC_NOTE));
        }
        card
    }

    pub(super) fn devices_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let input = self.device_card(
            texts::CARD_INPUT,
            "dev-input",
            choices(&self.inputs, &self.settings.input, texts::DEVICE_DEFAULT),
            |this, v, cx| this.set_input(v, cx),
            cx,
        );
        let output = self.device_card(
            texts::CARD_OUTPUT_DEV,
            "dev-output",
            choices(
                &self.outputs,
                &self.settings.output,
                texts::DEVICE_AUTO_OUTPUT,
            ),
            |this, v, cx| this.set_output(v, cx),
            cx,
        );

        let monitor_on = self.settings.monitor_enabled;
        let monitor = Card::new(texts::CARD_MONITOR)
            .child(
                SwitchRow::new(
                    texts::MONITOR_SWITCH,
                    Switch::new("monitor-switch", monitor_on).on_change({
                        let e = e.clone();
                        move |on, _, app| e.update(app, |this, cx| this.set_monitor_enabled(on, cx))
                    }),
                )
                .hint(texts::MONITOR_HINT),
            )
            .child(Banner::new(BannerKind::Warn, texts::MONITOR_WARN))
            .when(monitor_on, |c| {
                let ch = choices(&self.outputs, &self.settings.monitor, texts::DEVICE_DEFAULT);
                let values = ch.values;
                let e = e.clone();
                c.child(
                    RadioList::new("dev-monitor", ch.options, ch.selected).on_select(
                        move |i, _, app| {
                            let v = values[i].clone();
                            e.update(app, |this, cx| this.set_monitor_device(v, cx));
                        },
                    ),
                )
            });

        let mode_idx = MODES
            .iter()
            .position(|(m, _, _)| *m == self.settings.latency_mode);
        let latency = Card::new(texts::CARD_LATENCY).child(
            RadioList::new(
                "latency",
                MODES
                    .iter()
                    .map(|(_, l, h)| RadioOption::new(*l).hint(*h))
                    .collect(),
                mode_idx,
            )
            .on_select({
                let e = e.clone();
                move |i, _, app| {
                    e.update(app, |this, cx| this.set_latency_mode(MODES[i].0, cx));
                }
            }),
        );

        let refresh = Button::new("refresh", texts::BTN_REFRESH)
            .icon("refresh-cw")
            .on_click({
                let e = e.clone();
                move |_, _, app| e.update(app, |this, cx| this.refresh_devices(cx))
            });

        div()
            .id("devices-scroll")
            .size_full()
            .track_scroll(&self.scroll_devices)
            .overflow_y_scroll()
            .p(theme::S24)
            .flex()
            .flex_col()
            .gap(theme::S16)
            .child(div().flex().flex_row().justify_end().child(refresh))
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
                            .child(input)
                            .child(output),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(theme::S16)
                            .child(self.cable_card(cx))
                            .child(monitor)
                            .child(latency),
                    ),
            )
    }
}
