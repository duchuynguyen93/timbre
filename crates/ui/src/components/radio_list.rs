//! Danh sách chọn một (kiểu radio) cho thiết bị và chế độ.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::theme::{self, Role, StyledExt};

pub struct RadioOption {
    pub label: SharedString,
    pub hint: Option<SharedString>,
}

impl RadioOption {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

type SelectHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct RadioList {
    id: &'static str,
    options: Vec<RadioOption>,
    selected: Option<usize>,
    tint: Hsla,
    on_select: Option<SelectHandler>,
}

impl RadioList {
    pub fn new(id: &'static str, options: Vec<RadioOption>, selected: Option<usize>) -> Self {
        Self {
            id,
            options,
            selected,
            tint: theme::signal(),
            on_select: None,
        }
    }

    pub fn tint(mut self, c: Hsla) -> Self {
        self.tint = c;
        self
    }

    pub fn on_select(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for RadioList {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .id(self.id)
            .w_full()
            .flex()
            .flex_col()
            .gap(theme::S2)
            .children(self.options.into_iter().enumerate().map(|(i, opt)| {
                let sel = self.selected == Some(i);
                let handler = self.on_select.clone();
                div()
                    .id((self.id, i))
                    .w_full()
                    .min_h(theme::H32)
                    .px(theme::S12)
                    .py(theme::S4)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(theme::S12)
                    .rounded(theme::R8)
                    .cursor_pointer()
                    .when(sel, |d| d.bg(theme::wash_strong()))
                    .when(!sel, |d| d.hover(|s| s.bg(theme::wash())))
                    .when_some(handler, |d, h| d.on_click(move |_, w, cx| h(i, w, cx)))
                    .child(
                        div()
                            .size(theme::RADIO)
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(theme::R_FULL)
                            .border_1()
                            .border_color(if sel { self.tint } else { theme::line_strong() })
                            .when(sel, |d| {
                                d.child(div().size(theme::DOT).rounded(theme::R_FULL).bg(self.tint))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_role(Role::Body).child(opt.label))
                            .when_some(opt.hint, |d, h| {
                                d.child(div().text_role(Role::Caption).child(h))
                            }),
                    )
            }))
    }
}
