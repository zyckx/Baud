use super::{icons::*, theme::*};
use gpui::{
    App, Context, Div, ElementId, Entity, FontWeight, Role, Stateful, Window, div, prelude::*, px,
    rgb,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::{InputState, TextareaState},
    v_flex,
};
use serial_core::Format;

pub fn button(id: impl Into<ElementId>, label: impl Into<gpui::SharedString>) -> Stateful<Div> {
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .justify_center()
        .flex_shrink_0()
        .gap(px(7.))
        .rounded(px(CONTROL_RADIUS))
        .cursor_pointer()
        .whitespace_nowrap()
        .focus_visible(|s| s.border_1().border_color(rgb(BRAND)))
}

pub fn tool(id: &'static str, path: IconName, label: &'static str, color: u32) -> Button {
    Button::new(id)
        .ghost()
        .w(px(30.))
        .h(px(30.))
        .rounded(px(CONTROL_RADIUS))
        .icon(icon(path, 17., color))
        .accessibility_label(label)
        .tooltip(label)
}

pub fn spacer() -> Div {
    div().flex_1()
}

pub fn focus_input(
    handle: gpui::FocusHandle,
) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) {
    move |_, window, cx| {
        if !window.default_prevented() {
            handle.focus(window, cx);
            window.prevent_default();
        }
    }
}

pub fn heading(path: IconName, title: &'static str, p: Palette) -> Div {
    h_flex()
        .gap(px(9.))
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(icon(path, 18., p.active))
        .child(title)
}

#[cfg(target_family = "wasm")]
pub fn panel(p: Palette) -> Div {
    v_flex()
        .bg(rgb(p.surface))
        .border_1()
        .border_color(rgb(p.line))
        .rounded(px(PANEL_RADIUS))
}

pub fn field(label: &'static str, control: impl IntoElement, p: Palette) -> Div {
    v_flex()
        .gap(px(4.))
        .flex_1()
        .min_w_0()
        .child(div().text_size(px(13.)).text_color(rgb(p.sub)).child(label))
        .child(control)
}

#[cfg(target_family = "wasm")]
pub fn input_box(p: Palette) -> Div {
    h_flex()
        .h(px(34.))
        .rounded(px(CONTROL_RADIUS))
        .border_1()
        .border_color(rgb(p.input))
        .bg(rgb(p.surface))
        .px(px(10.))
        .text_size(px(14.))
        .gap(px(6.))
}

pub fn field_input<T: 'static>(
    label: &str,
    value: &str,
    window: &mut Window,
    cx: &mut Context<T>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(value.to_string())
            .placeholder(label.to_string())
    })
}

pub fn text_input<T: 'static>(
    label: &str,
    value: &str,
    window: &mut Window,
    cx: &mut Context<T>,
) -> Entity<TextareaState> {
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .rows(3)
            .default_value(value.to_string())
            .placeholder(label.to_string())
    })
}

pub fn format_switch<T: 'static>(
    current: Format,
    monitor: bool,
    cx: &Context<T>,
    change: fn(&mut T, Format, &mut Window, &mut Context<T>),
) -> Div {
    let id = if monitor {
        "monitor-format"
    } else {
        "input-format"
    };
    let p = palette(cx);
    h_flex()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(CONTROL_RADIUS))
        .bg(rgb(p.soft))
        .flex_shrink_0()
        .children(Format::ALL.into_iter().enumerate().map(|(i, mode)| {
            let active = mode == current;
            button(
                (id, i),
                format!("{} {}", if monitor { "显示" } else { "发送" }, mode.label()),
            )
            .aria_selected(active)
            .w(px(if i == 0 { 53. } else { 41. }))
            .h(px(24.))
            .rounded(px(3.))
            .font_family("IBM Plex Sans")
            .text_size(px(12.))
            .text_color(rgb(if active { p.active } else { p.sub }))
            .bg(rgb(if active { p.surface } else { p.soft }))
            .font_weight(FontWeight::SEMIBOLD)
            .when(!active, |s| s.hover(|s| s.bg(rgb(p.wash))))
            .child(mode.label())
            .when(!active, |s| {
                s.on_click(cx.listener(move |this, _, window, cx| change(this, mode, window, cx)))
            })
        }))
}
