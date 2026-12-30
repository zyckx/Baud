use super::MonitorView;
#[cfg(target_family = "wasm")]
use crate::ui::layout::Layout;
use crate::ui::{controls::*, icons::*, theme::*};
use gpui::{Anchor, Context, div, prelude::*, px, rgb};
#[cfg(target_family = "wasm")]
use gpui::{Div, FollowMode, FontWeight};
#[cfg(target_family = "wasm")]
use gpui_kit::component::h_flex;
use gpui_kit::{base::Popover, component::v_flex};
#[cfg(target_family = "wasm")]
use serial_core::Direction;
impl MonitorView {
    #[cfg(target_family = "wasm")]
    pub(super) fn toolbar(
        &self,
        layout: &Layout,
        narrow: bool,
        inset: f32,
        cx: &Context<Self>,
    ) -> Div {
        let p = palette(cx);
        let width = layout.main_width;
        let small = layout.small;
        let paused = self.monitor.paused();
        h_flex()
            .h(px(if narrow || small { 44. } else { 52. }))
            .px(px(inset))
            .gap(px(if width < 630. { 4. } else { 6. }))
            .flex_shrink_0()
            .when(width >= 755., |s| {
                s.child(icon(TERMINAL, 19., p.active)).child(
                    div()
                        .ml(px(2.))
                        .mr(px(8.))
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(p.fg))
                        .child("串口监视器"),
                )
            })
            .when(!narrow, |s| s.child(self.directions(cx)))
            .when(layout.slim && width >= 344., |s| {
                s.child(
                    div()
                        .text_color(rgb(if self.state.connected() {
                            p.green
                        } else {
                            p.sub
                        }))
                        .text_size(px(12.))
                        .child(self.state.label()),
                )
            })
            .child(spacer())
            .child(self.plot_button(width, cx))
            .child(format_switch(
                self.monitor.format(),
                true,
                cx,
                Self::set_format,
            ))
            .when(!narrow, |s| {
                s.child(div().w(px(1.)).h(px(17.)).mx(px(3.)).bg(rgb(p.line)))
            })
            .child(
                tool(
                    "search",
                    SEARCH,
                    "筛选日志  Ctrl + F",
                    if self.searching() { p.active } else { p.sub },
                )
                .on_click(
                    cx.listener(|this, _, window, cx| this.search(!this.searching(), window, cx)),
                ),
            )
            .child(
                tool(
                    "pause",
                    if paused { PLAY } else { PAUSE },
                    if paused {
                        "继续显示"
                    } else {
                        "暂停显示，继续接收"
                    },
                    if paused { p.warning } else { p.sub },
                )
                .when(paused, |s| s.bg(rgb(p.warning_bg)))
                .on_click(cx.listener(|this, _, _, cx| this.pause(cx))),
            )
            .when(!narrow, |s| s.child(self.log_tools(cx)))
    }

    #[cfg(target_family = "wasm")]
    pub(super) fn directions(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        h_flex().gap(px(2.)).flex_shrink_0().children(
            [None, Some(Direction::Rx), Some(Direction::Tx)]
                .into_iter()
                .enumerate()
                .map(|(i, dir)| {
                    let active = dir == self.monitor.direction();
                    let label = dir.map_or("全部", Direction::label);
                    let (color, wash) = dir.map_or((p.active, p.wash), |dir| p.direction(dir));
                    button(("filter", i), label)
                        .h(px(27.))
                        .w(px(if i == 0 { 44. } else { 32. }))
                        .text_size(px(12.))
                        .aria_selected(active)
                        .rounded(px(3.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if active { color } else { p.sub }))
                        .when(active, |s| s.bg(rgb(wash)))
                        .when(!active, |s| s.hover(|s| s.bg(rgb(p.soft))))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !active {
                                this.refilter(this.monitor.format(), dir, cx);
                            }
                        }))
                }),
        )
    }

    pub(crate) fn download_menu(&self, cx: &Context<Self>) -> Popover {
        let p = palette(cx);
        let view = cx.weak_entity();
        Popover::new("download-menu")
            .anchor(Anchor::TopRight)
            .offset(px(5.))
            .trigger_with(move |_, _, _| tool("export", DOWNLOAD, "导出", p.sub).into_any_element())
            .content(move |_, _, cx| {
                let popup = cx.weak_entity();
                let menu = v_flex()
                    .p(px(4.))
                    .rounded(px(PANEL_RADIUS))
                    .w(px(184.))
                    .bg(rgb(p.surface))
                    .border_1()
                    .border_color(rgb(p.line))
                    .shadow_sm()
                    .children(
                        [("当前日志", ".txt"), ("全部接收字节", ".bin")]
                            .into_iter()
                            .enumerate()
                            .map(|(i, (label, ext))| {
                                let view = view.clone();
                                let popup = popup.clone();
                                button(("download", i), label)
                                    .w_full()
                                    .h(px(34.))
                                    .px(px(10.))
                                    .justify_between()
                                    .text_color(rgb(p.fg))
                                    .text_size(px(13.))
                                    .hover(|s| s.bg(rgb(p.soft)))
                                    .child(label)
                                    .child(
                                        div().font_family(MONO).text_color(rgb(p.sub)).child(ext),
                                    )
                                    .on_click(move |_, window, cx| {
                                        let _ =
                                            popup.update(cx, |popup, cx| popup.dismiss(window, cx));
                                        let _ = view.update(cx, |this, cx| this.export(i == 1, cx));
                                    })
                            }),
                    );
                #[cfg(not(target_family = "wasm"))]
                let menu = crate::ui::motion::menu(menu);
                menu
            })
    }

    #[cfg(target_family = "wasm")]
    pub(super) fn log_tools(&self, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let following = self.list.is_following_tail();
        h_flex()
            .gap(px(1.))
            .flex_shrink_0()
            .child(
                tool(
                    "time",
                    CLOCK,
                    if self.show_time {
                        "隐藏时间戳"
                    } else {
                        "显示时间戳"
                    },
                    if self.show_time { p.active } else { p.sub },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_time = !this.show_time;
                    this.list.remeasure();
                    this.save_preferences(cx);
                    cx.notify();
                })),
            )
            .child(
                tool(
                    "follow",
                    FOLLOW,
                    if following {
                        "关闭自动滚动"
                    } else {
                        "跟随最新数据"
                    },
                    if following { p.active } else { p.sub },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.list.set_follow_mode(if this.list.is_following_tail() {
                        FollowMode::Normal
                    } else {
                        FollowMode::Tail
                    });
                    if let Some(origin) = this.search_origin.as_mut() {
                        origin.following = this.list.is_following_tail();
                    }
                    cx.notify();
                })),
            )
            .child(
                tool("copy-log", COPY, "复制当前日志", p.sub)
                    .on_click(cx.listener(|this, _, _, cx| this.copy_log(cx))),
            )
            .child(self.download_menu(cx))
            .child(
                tool("clear", TRASH, "清空日志和计数", p.sub).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.monitor.clear();
                        if let Some(origin) = this.search_origin.as_mut() {
                            origin.top = None;
                        }
                        this.restart_meter(cx);
                        this.reset_rows();
                        cx.notify();
                    },
                )),
            )
    }
}
