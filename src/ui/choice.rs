use super::{
    controls::{button, field, tool},
    icons::{CHECK, CHEVRON, icon},
    theme::{PANEL_RADIUS, Palette, palette},
};
use gpui::{
    Anchor, App, Context, Div, Entity, FontWeight, SharedString, Window, div, prelude::*, px, rgb,
};
use gpui_kit::base::Popover;
use gpui_kit::component::{
    Disableable, IndexPath,
    input::InputState,
    searchable_list::SearchableListItem,
    select::{Select, SelectEvent, SelectState},
    v_flex,
};

#[derive(Clone)]
pub struct Item<T>(T, &'static str);

impl<T: Copy + PartialEq> SearchableListItem for Item<T> {
    type Value = T;
    fn title(&self) -> SharedString {
        self.1.into()
    }
    fn value(&self) -> &T {
        &self.0
    }
}

/// A required choice whose label and serial value travel together, even if the rows move.
pub struct Choice<T: Copy + PartialEq + 'static> {
    label: &'static str,
    state: Entity<SelectState<Vec<Item<T>>>>,
}

impl<T: Copy + PartialEq + 'static> Choice<T> {
    pub fn new<const N: usize>(
        label: &'static str,
        options: [(T, &'static str); N],
        initial: T,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let index = options
            .iter()
            .position(|(value, _)| *value == initial)
            .unwrap_or_default();
        let items = options.map(|(value, text)| Item(value, text)).to_vec();
        let state = cx.new(|cx| SelectState::new(items, Some(IndexPath::new(index)), window, cx));
        Self { label, state }
    }

    pub fn value(&self, cx: &App) -> T {
        *self
            .state
            .read(cx)
            .selected_value()
            .expect("required selection")
    }

    pub fn set(&self, value: T, window: &mut Window, cx: &mut App) {
        self.state
            .update(cx, |s, cx| s.set_selected_value(&value, window, cx));
    }

    pub fn on_change<V: 'static>(&self, cx: &mut Context<V>, change: fn(&mut V, &mut Context<V>)) {
        cx.subscribe(
            &self.state,
            move |this, _, _: &SelectEvent<Vec<Item<T>>>, cx| change(this, cx),
        )
        .detach();
    }

    pub fn select(&self) -> Select<Vec<Item<T>>> {
        Select::new(&self.state)
            .accessibility_label(self.label)
            .w_full()
            .h(px(34.))
    }

    pub fn field(&self, enabled: bool, p: Palette) -> Div {
        field(self.label, self.select().disabled(!enabled), p)
    }
}

pub fn suggestions(
    id: &'static str,
    input: &Entity<InputState>,
    items: impl ExactSizeIterator<Item = (String, String)> + 'static,
    width: f32,
    cx: &App,
) -> impl IntoElement {
    let p = palette(cx);
    let input = input.clone();
    let trigger = tool(id, CHEVRON, "选择常用值", p.sub)
        .w(px(23.))
        .h(px(23.))
        .disabled(items.len() == 0);
    Popover::new(id)
        .anchor(Anchor::TopRight)
        .offset(px(5.))
        .trigger_with(move |_, _, _| trigger.into_any_element())
        .content(move |_, _, cx| {
            let current = input.read(cx).value();
            let popup = cx.weak_entity();
            let menu = v_flex()
                .id("values")
                .w(px(width))
                .max_h(px(280.))
                .overflow_y_scroll()
                .rounded(px(PANEL_RADIUS))
                .border_1()
                .border_color(rgb(p.line))
                .bg(rgb(p.surface))
                .shadow_sm()
                .p(px(4.))
                .children(items.enumerate().map(|(i, (value, label))| {
                    let popup = popup.clone();
                    let input = input.clone();
                    let active = current.as_str() == value;
                    button((id, i), label.clone())
                        .h(px(32.))
                        .w_full()
                        .justify_between()
                        .px(px(9.))
                        .text_size(px(13.))
                        .text_color(rgb(p.fg))
                        .font_weight(FontWeight::NORMAL)
                        .when(active, |s| s.bg(rgb(p.wash)).text_color(rgb(p.active)))
                        .hover(|s| s.bg(rgb(p.soft)))
                        .child(div().truncate().child(label))
                        .when(active, |s| s.child(icon(CHECK, 15., p.active)))
                        .on_click(move |_, window, cx| {
                            let _ = popup.update(cx, |popup, cx| popup.dismiss(window, cx));
                            input.update(cx, |s, cx| s.set_value(value.clone(), window, cx));
                        })
                }));
            #[cfg(not(target_family = "wasm"))]
            let menu = crate::ui::motion::menu(menu);
            menu
        })
}
