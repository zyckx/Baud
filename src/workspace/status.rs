use super::Workspace;
use crate::{
    preferences::Preferences,
    session::{Feed, State},
    ui::{controls::*, icons::*, theme::*},
};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use gpui_kit::component::h_flex;
use serial_core::Direction;
use std::time::Instant;

#[derive(Default)]
pub(super) struct Meter {
    bytes: [u64; 2],
    rates: [u64; 2],
    last: [u64; 2],
    since: Option<Instant>,
}

impl Meter {
    pub fn event(&mut self, event: &Feed) {
        match event {
            Feed::Started => {
                *self = Self {
                    since: Some(Instant::now()),
                    ..Default::default()
                };
            }
            Feed::Stopped => {
                self.since = None;
                self.rates = [0; 2];
            }
            Feed::Data(data) | Feed::Examples(data) => {
                for (dir, bytes) in data {
                    self.bytes[usize::from(*dir == Direction::Tx)] += bytes.len() as u64;
                }
            }
        }
    }
    pub fn tick(&mut self) {
        if self.since.is_some() {
            self.rates = [self.bytes[0] - self.last[0], self.bytes[1] - self.last[1]];
            self.last = self.bytes;
        }
    }
}
fn bytes(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1048575 => format!("{:.1} KB", n as f64 / 1024.),
        _ => format!("{:.2} MB", n as f64 / 1048576.),
    }
}
impl Workspace {
    pub(super) fn status_bar(&self, width: f32, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let m = &self.desktop.meter;
        let s = self.session.read(cx);
        let page = self.desktop.page;
        let flash = self.desktop.flash.read(cx);
        let divide = || div().mx(px(4.)).h(px(12.)).w(px(1.)).bg(rgb(p.line));
        let stm = page == "flash" && flash.stm();
        let row = h_flex()
            .h(px(31.))
            .w_full()
            .flex_shrink_0()
            .px(px(if width < 950. { 12. } else { 21. }))
            .gap(px(7.))
            .border_t_1()
            .border_color(rgb(p.line))
            .bg(rgb(p.bg))
            .text_color(rgb(p.sub))
            .text_size(px(12.))
            .font_family(MONO)
            .whitespace_nowrap();
        let mut row =
            if stm {
                row.child(flash.link(cx)).child(spacer())
            } else {
                let rate = |i: usize, label: &'static str, name: IconName, color: u32| {
                    h_flex()
                        .gap(px(5.))
                        .text_color(rgb(color))
                        .child(icon(name, 14., color))
                        .child(label)
                        .child(div().text_color(rgb(p.fg)).child(bytes(m.bytes[i])))
                        .when(width > 860., |d| {
                            d.child(
                                div()
                                    .text_color(rgb(p.sub))
                                    .child(format!("{}/s", bytes(m.rates[i]))),
                            )
                        })
                };
                let mut row = row
                    .child(rate(0, "RX", DOWN, p.green))
                    .child(divide())
                    .child(rate(1, "TX", UP, p.active))
                    .child(
                        tool("zero", RESET, "计数清零", p.sub)
                            .size(px(24.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let m = &mut this.desktop.meter;
                                *m = Meter {
                                    since: m.since,
                                    ..Default::default()
                                };
                                cx.notify();
                            })),
                    )
                    .child(spacer());
                if width > 950. {
                    row = row
                        .child(div().max_w(px(145.)).truncate().child(s.name.clone()))
                        .child(s.settings.summary());
                    if let Some(since) = m.since {
                        let t = since.elapsed().as_secs();
                        row =
                            row.child(format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60));
                    }
                    row = row.child(divide());
                }
                row.children(["CTS", "DSR", "DCD", "RI"].into_iter().enumerate().map(
                    |(i, label)| {
                        h_flex()
                            .gap(px(4.))
                            .child(div().size(px(6.)).rounded_full().bg(rgb(
                                if s.inputs.is_some_and(|inputs| inputs[i]) {
                                    p.green
                                } else {
                                    p.input
                                },
                            )))
                            .child(label)
                    },
                ))
                .child(divide())
            };
        row = row.child(
            div()
                .font_family(SANS)
                .child(if page == "flash" || s.demo.is_some() {
                    "模拟设备"
                } else if s.state == State::Online {
                    "真实串口"
                } else {
                    s.state.label()
                }),
        );
        row.when(!cx.global::<Preferences>().pinned(page, "helpKeys"), |s| {
            s.child(
                tool("keys", IconName::Keyboard, "快捷键", p.sub)
                    .size(px(24.))
                    .on_click(cx.listener(|_, _, w, cx| Self::keyboard(w, cx))),
            )
        })
    }
}
