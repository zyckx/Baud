use super::Workspace;
use crate::{
    preferences::Preferences,
    session::State,
    ui::{controls::*, feedback, icons::*, theme::*},
};
use gpui::{Context, Div, FontWeight, div, prelude::*, px, rgb};
use gpui_kit::component::{
    Disableable, Theme,
    button::{Button, ButtonVariants},
    h_flex,
};

impl Workspace {
    pub(super) fn header(&self, compact: bool, slim: bool, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let session = self.session.read(cx);
        let dark = Theme::global(cx).is_dark();
        let looped = session.state == State::Loopback;
        let available = session.state == State::Idle || looped;
        let connected = session.state.connected();
        let dot = if connected { p.active } else { p.sub };
        h_flex()
            .w_full()
            .h(px(if slim { 50. } else { 56. }))
            .flex_shrink_0()
            .gap(px(if slim { 6. } else { 10. }))
            .px(px(if slim { 9. } else { 20. }))
            .bg(rgb(p.surface))
            .border_b_1()
            .border_color(rgb(p.line))
            .child(
                h_flex()
                    .size(px(33.))
                    .rounded(px(9.))
                    .justify_center()
                    .bg(rgb(TEAL))
                    .child(icon(SIGNAL, 23., 0xffffff)),
            )
            .child(
                div()
                    .font_family("IBM Plex Sans")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(if slim { 16. } else { 19. }))
                    .whitespace_nowrap()
                    .child("Serial GPUI"),
            )
            .when(!slim, |s| {
                s.child(div().mx(px(5.)).w(px(1.)).h(px(20.)).bg(rgb(p.line)))
                    .child(
                        h_flex()
                            .gap(px(7.))
                            .text_color(rgb(dot))
                            .text_size(px(13.))
                            .child(
                                h_flex()
                                    .px(px(10.))
                                    .h(px(26.))
                                    .gap(px(6.))
                                    .rounded_full()
                                    .bg(rgb(if connected { p.wash } else { p.soft }))
                                    .child(div().size(px(7.)).bg(rgb(dot)).rounded_full())
                                    .child(session.state.label()),
                            )
                            .when(session.state == State::Online && !compact, |s| {
                                s.child(
                                    div()
                                        .font_family(MONO)
                                        .max_w(px(220.))
                                        .truncate()
                                        .child(session.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_color(rgb(p.sub))
                                        .ml(px(6.))
                                        .font_family(MONO)
                                        .text_size(px(12.))
                                        .child(session.settings.summary()),
                                )
                            }),
                    )
            })
            .child(spacer())
            .when(compact, |el| {
                el.child(
                    button("settings", "串口设置")
                        .h(px(32.))
                        .px(px(9.))
                        .bg(rgb(p.wash))
                        .text_color(rgb(p.active))
                        .text_size(px(13.))
                        .child(icon(SLIDERS, 15., p.active))
                        .child(if slim { "串口" } else { "串口设置" })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_settings = !this.show_settings;
                            cx.notify();
                        })),
                )
            })
            .child(
                Button::new("loop")
                    .outline()
                    .h(px(32.))
                    .icon(REPEAT)
                    .disabled(!available)
                    .when(looped, |s| s.primary())
                    .label(match (slim, looped) {
                        (true, true) => "退出",
                        (true, false) => "回环",
                        (false, true) => "退出回环",
                        _ => "回环测试",
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.session.update(cx, |s, cx| s.toggle_loopback(cx))
                    })),
            )
            .when(!slim, |s| {
                s.child(
                    tool(
                        "theme",
                        if dark { SUN } else { MOON },
                        "切换明暗主题",
                        p.sub,
                    )
                    .on_click(cx.listener(|_, _, _, cx| {
                        let dark = !Theme::global(cx).is_dark();
                        apply_theme(dark, cx);
                        if let Err(e) = Preferences::update(cx, |p| p.dark = dark) {
                            feedback(e, true, cx);
                        }
                        cx.notify();
                    })),
                )
            })
            .when(!compact, |s| {
                s.child(
                    tool("repo", CODE, "在 GitHub 查看源码", p.sub)
                        .on_click(|_, _, cx| cx.open_url(env!("CARGO_PKG_REPOSITORY"))),
                )
            })
    }
}
