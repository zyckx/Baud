use super::MonitorView;
use crate::ui::{controls::*, icons::*, theme::*};
use gpui::{Anchor, Context, Div, FollowMode, FontWeight, div, prelude::*, px, rgb};
use gpui_kit::{
    base::Popover,
    component::{h_flex, v_flex},
};
use serial_core::Direction;
impl MonitorView {
    pub(super) fn directions(&self, cx: &Context<Self>) -> Div {
        h_flex().gap(px(2.)).flex_shrink_0().children(
            [None, Some(Direction::Rx), Some(Direction::Tx)]
                .into_iter()
                .enumerate()
                .map(|(i, dir)| {
                    let active = dir == self.monitor.direction;
                    let (label, color) = match dir {
                        None => ("全部", INK),
                        Some(Direction::Rx) => ("RX", RX),
                        Some(Direction::Tx) => ("TX", TX),
                    };
                    button(("filter", i), label)
                        .h(px(27.))
                        .w(px(if i == 0 { 44. } else { 32. }))
                        .text_size(px(12.))
                        .aria_selected(active)
                        .rounded(px(6.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if active { color } else { DIM }))
                        .when(active, |s| s.bg(rgb(0x283b4e)))
                        .when(!active, |s| s.hover(|s| s.bg(rgb(0x1f3042))))
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.monitor.direction = dir;
                            this.refilter(cx);
                        }))
                }),
        )
    }

    fn download_menu(&self, cx: &Context<Self>) -> Popover {
        let p = palette(cx);
        let view = cx.weak_entity();
        Popover::new("download-menu")
            .anchor(Anchor::TopRight)
            .offset(px(5.))
            .trigger_with(|_, _, _| tool("export", DOWNLOAD, "导出", DIM).into_any_element())
            .content(move |_, _, cx| {
                let popup = cx.weak_entity();
                v_flex()
                    .p(px(4.))
                    .rounded(px(9.))
                    .w(px(184.))
                    .bg(rgb(p.surface))
                    .border_1()
                    .border_color(rgb(p.line))
                    .shadow_lg()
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
                    )
            })
    }

    pub(super) fn log_tools(&self, cx: &Context<Self>) -> Div {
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
                    if self.show_time { RX } else { DIM },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_time = !this.show_time;
                    this.list.reset(this.monitor.len());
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
                    if following { RX } else { DIM },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.list.set_follow_mode(if this.list.is_following_tail() {
                        FollowMode::Normal
                    } else {
                        FollowMode::Tail
                    });
                    cx.notify();
                })),
            )
            .child(
                tool("copy-log", COPY, "复制当前日志", DIM)
                    .on_click(cx.listener(|this, _, _, cx| this.copy_log(cx))),
            )
            .child(self.download_menu(cx))
            .child(
                tool("clear", TRASH, "清空日志和计数", DIM).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.monitor.clear();
                        this.zero = [0; 2];
                        this.rates = [0; 2];
                        this.list.reset(0);
                        cx.notify();
                    },
                )),
            )
    }
}
