//! Tab Thiết bị: mic, đầu ra mic ảo, nghe lại, chế độ độ trễ, hướng dẫn VB-Cable.

use gpui_kit::prelude::*;
use gpui_kit::*;
use timbre_dsp::LatencyMode;
use timbre_engine::DeviceInfo;
use timbre_ui::theme::{self, Role, StyledExt};
use timbre_ui::{
    Banner, BannerKind, Button, ButtonKind, Card, Progress, RadioList, RadioOption, Switch,
    SwitchRow,
};

use crate::app::TimbreApp;
use crate::cable_install::{CableFail, CableUi};
use crate::texts;

/// Nút mở trang tải tương ứng hệ điều hành: BlackHole trên macOS, VB-Cable còn lại.
fn cable_page_label() -> &'static str {
    if cfg!(target_os = "macos") {
        texts::t().blackhole_btn
    } else {
        texts::t().cable_open_btn
    }
}

fn cable_page_url() -> &'static str {
    if cfg!(target_os = "macos") {
        texts::BLACKHOLE_URL
    } else {
        texts::CABLE_URL
    }
}

fn modes() -> [(LatencyMode, &'static str, &'static str); 3] {
    let t = texts::t();
    [
        (LatencyMode::Low, t.latency_low, t.latency_low_hint),
        (
            LatencyMode::Balanced,
            t.latency_balanced,
            t.latency_balanced_hint,
        ),
        (
            LatencyMode::Quality,
            t.latency_quality,
            t.latency_quality_hint,
        ),
    ]
}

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
                options.push(RadioOption::new(name.clone()).hint(texts::t().device_missing));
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

    /// Phần "chưa có mic ảo" trên Windows: nút cài một chạm + trạng thái từng bước.
    fn cable_install_section(&self, card: Card, cx: &mut Context<Self>) -> Card {
        let e = cx.entity();
        let install = {
            let e = e.clone();
            move |label: &'static str| {
                let e = e.clone();
                Button::new("install-cable", label)
                    .kind(ButtonKind::Primary)
                    .icon("download")
                    .on_click(move |_, _, app| e.update(app, |this, cx| this.install_cable(cx)))
            }
        };
        let open_page = Button::new("open-cable", texts::t().cable_open_btn)
            .kind(ButtonKind::Secondary)
            .icon("external-link")
            .on_click({
                let e = e.clone();
                move |_, _, app| e.update(app, |this, cx| this.open_url(cx, texts::CABLE_URL))
            });
        let body = |t: &'static str| div().text_role(Role::Body).child(t);
        let buttons = |row: Vec<AnyElement>| {
            div()
                .pt(theme::S4)
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(theme::S8)
                .children(row)
        };
        let card = match self.cable_ui {
            CableUi::Idle => card
                .child(body(texts::t().cable_missing_short))
                .child(
                    div()
                        .text_role(Role::Caption)
                        .child(texts::t().cable_install_hint),
                )
                .child(buttons(vec![
                    install(texts::t().cable_install_btn).into_any_element(),
                ])),
            CableUi::Downloading { done, total } => card
                .child(body(texts::t().cable_missing_short))
                .child(Progress::new(
                    done as f32 / total.max(1) as f32,
                    theme::signal(),
                ))
                .child(
                    div()
                        .text_role(Role::Body)
                        .child(texts::cable_downloading(done, total)),
                )
                .child(buttons(vec![
                    Button::new("cancel-cable", texts::t().cable_cancel_btn)
                        .kind(ButtonKind::Secondary)
                        .on_click({
                            let e = e.clone();
                            move |_, _, app| {
                                e.update(app, |this, cx| this.cancel_cable_install(cx));
                            }
                        })
                        .into_any_element(),
                ])),
            CableUi::Launching => card
                .child(body(texts::t().cable_missing_short))
                .child(body(texts::t().cable_launching)),
            CableUi::Launched => card
                .child(body(texts::t().cable_launched))
                .child(buttons(vec![
                    Button::new("refresh-cable", texts::t().btn_refresh)
                        .kind(ButtonKind::Primary)
                        .icon("refresh-cw")
                        .on_click({
                            let e = e.clone();
                            move |_, _, app| e.update(app, |this, cx| this.refresh_devices(cx))
                        })
                        .into_any_element(),
                ])),
            CableUi::Failed(why) => {
                let text = match why {
                    CableFail::Network => texts::t().cable_fail_network,
                    CableFail::Mismatch => texts::t().cable_fail_hash,
                    CableFail::Declined => texts::t().cable_fail_uac,
                    CableFail::Other => texts::t().cable_fail_other,
                };
                card.child(body(texts::t().cable_missing_short))
                    .child(Banner::new(BannerKind::Danger, text))
                    .child(buttons(vec![
                        install(texts::t().cable_retry_btn).into_any_element(),
                        open_page.into_any_element(),
                    ]))
            }
        };
        card.child(
            div()
                .pt(theme::S4)
                .text_role(Role::Caption)
                .text_color(theme::text_subtle())
                .child(texts::t().cable_credit),
        )
    }

    fn cable_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let mut card = Card::new(texts::t().card_cable);
        match self.cable() {
            Some(d) => {
                card = card
                    .child(
                        div()
                            .text_role(Role::Body)
                            .text_color(theme::ok())
                            .child(format!("{}{}.", texts::t().cable_found_prefix, d.name)),
                    )
                    .child(
                        div()
                            .text_role(Role::Body)
                            .child(texts::t().cable_found_howto),
                    );
            }
            None if self.cable_install_supported() => {
                card = self.cable_install_section(card, cx);
            }
            None => {
                card = card
                    .child(div().text_role(Role::Body).child(texts::t().cable_missing))
                    .children((!cfg!(target_os = "macos")).then(|| {
                        div().flex().flex_col().gap(theme::S4).children(
                            texts::t().cable_steps().into_iter().map(|s| {
                                div()
                                    .text_role(Role::Body)
                                    .text_color(theme::text_muted())
                                    .child(s)
                            }),
                        )
                    }))
                    .child(
                        div().pt(theme::S4).child(
                            Button::new("open-cable", cable_page_label())
                                .kind(ButtonKind::Primary)
                                .icon("external-link")
                                .on_click(move |_, _, app| {
                                    e.update(app, |this, cx| this.open_url(cx, cable_page_url()));
                                }),
                        ),
                    );
            }
        }
        if cfg!(target_os = "macos") && !self.cable_install_supported() {
            card = card.child(
                div()
                    .text_role(Role::Caption)
                    .child(texts::t().cable_mac_note),
            );
        }
        card
    }

    pub(super) fn devices_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let e = cx.entity();
        let input = self.device_card(
            texts::t().card_input,
            "dev-input",
            choices(
                &self.inputs,
                &self.settings.input,
                texts::t().device_default,
            ),
            |this, v, cx| this.set_input(v, cx),
            cx,
        );
        let output = self.device_card(
            texts::t().card_output_dev,
            "dev-output",
            choices(
                &self.outputs,
                &self.settings.output,
                texts::t().device_auto_output,
            ),
            |this, v, cx| this.set_output(v, cx),
            cx,
        );

        let monitor_on = self.settings.monitor_enabled;
        let monitor = Card::new(texts::t().card_monitor)
            .child(
                SwitchRow::new(
                    texts::t().monitor_switch,
                    Switch::new("monitor-switch", monitor_on).on_change({
                        let e = e.clone();
                        move |on, _, app| e.update(app, |this, cx| this.set_monitor_enabled(on, cx))
                    }),
                )
                .hint(texts::t().monitor_hint),
            )
            .child(Banner::new(BannerKind::Warn, texts::t().monitor_warn))
            .when(monitor_on, |c| {
                let ch = choices(
                    &self.outputs,
                    &self.settings.monitor,
                    texts::t().device_default,
                );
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

        let mode_idx = modes()
            .iter()
            .position(|(m, _, _)| *m == self.settings.latency_mode);
        let latency = Card::new(texts::t().card_latency).child(
            RadioList::new(
                "latency",
                modes()
                    .iter()
                    .map(|(_, l, h)| RadioOption::new(*l).hint(*h))
                    .collect(),
                mode_idx,
            )
            .on_select({
                let e = e.clone();
                move |i, _, app| {
                    e.update(app, |this, cx| this.set_latency_mode(modes()[i].0, cx));
                }
            }),
        );

        let refresh = Button::new("refresh", texts::t().btn_refresh)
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
