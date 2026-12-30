use super::*;

impl FlashView {
    fn caption(&self, i: usize, p: Palette) -> (&'static str, u32) {
        if self.layout.issues[i].is_some() {
            return ("地址异常", p.error);
        }
        if !self.current().files[i].file.selected {
            return ("已跳过", p.sub);
        }
        if !self.uses_files() {
            return ("待烧录", p.sub);
        }
        if matches!(self.request, Some(readback::Request::Verify))
            && matches!(self.phase, Phase::Done | Phase::Resetting)
        {
            return ("已校验", p.green);
        }
        match self.phase {
            Phase::Writing(row) if row == i => ("写入中", p.active),
            Phase::WritingAll => ("写入中", p.active),
            Phase::Resetting => ("已写入", p.green),
            Phase::Stopping => ("停止中", p.warning),
            Phase::Verifying => ("校验中", p.active),
            Phase::Done => ("已完成", p.green),
            Phase::Failed => ("未完成", p.error),
            Phase::Stopped => ("已停止", p.warning),
            _ => ("待烧录", p.sub),
        }
    }
    fn entry(
        &self,
        i: usize,
        row: &Entry,
        m: Metrics,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = palette(cx);
        let file = &row.file;
        let disabled = self.busy();
        let (label, color) = self.caption(i, p);
        let name = file.name.clone();
        let selected = file.selected;
        let read_only = !file.segments.is_empty();
        let err = self.layout.issues[i].is_some();
        let address_tip = self.layout.issues[i].clone().unwrap_or_else(|| {
            if read_only {
                format!("HEX 文件内置地址 · {} 段", file.segments.len())
            } else {
                "十六进制地址".into()
            }
        });
        m.row(p)
            .id(("flash-file", i))
            .h(px(if m.short { 47. } else { 55. }))
            .when(
                self.phase == Phase::Writing(i)
                    || (self.uses_files()
                        && selected
                        && matches!(self.phase, Phase::Verifying | Phase::WritingAll)),
                |s| s.bg(rgb(p.wash)),
            )
            .when(!disabled, |s| s.hover(|s| s.bg(rgb(p.soft))))
            .child(
                m.cell(0).child(
                    Checkbox::new(("flash-pick", i))
                        .small()
                        .accessibility_label(format!("选择 {name}"))
                        .checked(selected)
                        .disabled(disabled)
                        .on_change(cx.listener(move |this, value: &bool, _, cx| {
                            this.current_mut().files[i].file.selected = *value;
                            this.refresh(cx);
                        })),
                ),
            )
            .child(
                m.cell(1).child(
                    h_flex()
                        .min_w_0()
                        .gap(px(9.))
                        .when(!m.narrow, |s| s.child(icon(IconName::FileCode, 16., p.sub)))
                        .child(
                            div()
                                .id(("flash-name", i))
                                .min_w_0()
                                .truncate()
                                .font_family(MONO)
                                .child(name.clone())
                                .tooltip(move |w, cx| Tooltip::new(name.clone()).build(w, cx)),
                        ),
                ),
            )
            .child(
                m.cell(2).child(
                    div()
                        .id(("flash-address", i))
                        .tooltip(move |w, cx| Tooltip::new(address_tip.clone()).build(w, cx))
                        .w(px(if m.narrow { 104. } else { 114. }))
                        .font_family(MONO)
                        .child(
                            Input::new(&row.address)
                                .aria_label(format!("{} 烧录地址", file.name))
                                .readonly(read_only)
                                .disabled(disabled)
                                .text_size(px(if m.narrow { 12. } else { 13. }))
                                .px(px(if m.narrow { 6. } else { 9. }))
                                .when(err, |s| {
                                    s.border_color(rgb(p.error)).text_color(rgb(p.error))
                                })
                                .when(read_only, |s| s.bg(rgb(p.soft))),
                        ),
                ),
            )
            .child(m.cell(3).font_family(MONO).child(size(file.bytes)))
            .child(
                m.cell(4)
                    .text_size(px(12.))
                    .text_color(rgb(color))
                    .child(label),
            )
            .child(
                m.cell(5).child(
                    button(("flash-remove", i), format!("移除 {}", file.name))
                        .size(px(if m.narrow { 25. } else { 30. }))
                        .child(icon(TRASH, 16., p.sub))
                        .when(disabled, |s| {
                            s.opacity(0.48).tab_stop(false).cursor_default()
                        })
                        .when(!disabled, |s| {
                            s.hover(|s| s.bg(rgb(p.line))).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.current_mut().files.remove(i);
                                    this.refresh(cx);
                                },
                            ))
                        }),
                ),
            )
    }

    fn address_map(&self, m: Metrics, p: Palette) -> Div {
        let detected = self.capacity();
        let flash = memory(self.current().model, detected);
        let capacity = flash.end - flash.start;
        let bar = div()
            .relative()
            .w_full()
            .h(px(7.))
            .rounded(px(2.))
            .bg(rgb(p.line))
            .overflow_hidden()
            .children(
                self.layout
                    .parts
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, r))| detected.is_some() && flash.contains(&r.start))
                    .map(|(k, (i, r))| {
                        let bad = self.layout.issues[*i].is_some();
                        let done = self.uses_files() && self.phase == Phase::Done;
                        let color = if bad {
                            p.error
                        } else if done {
                            p.green
                        } else {
                            p.active
                        };
                        let left = (r.start - flash.start) as f32 / capacity as f32;
                        let width = (r.end.min(flash.end) - r.start) as f32 / capacity as f32;
                        let tip = format!(
                            "{} · {} · {}",
                            self.current().files[*i].file.name,
                            hex(r.start, self.stm()),
                            size(r.end - r.start)
                        );
                        div()
                            .id(("flash-part", k))
                            .absolute()
                            .h_full()
                            .left(relative(left))
                            .w(relative(width))
                            .min_w(px(2.))
                            .bg(rgb(color))
                            .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                    }),
            );
        v_flex()
            .flex_shrink_0()
            .w_full()
            .px(px(m.pad))
            .py(px(if m.short { 13. } else { 17. }))
            .gap(px(10.))
            .border_b_1()
            .border_color(rgb(p.line))
            .text_color(rgb(p.sub))
            .text_size(px(12.))
            .child(h_flex().justify_between().child("Flash 地址分布").child(
                div().font_family(MONO).child(format!(
                    "{} / {}",
                    size(self.layout.bytes),
                    detected.map(size).unwrap_or_else(|| "待识别".into())
                )),
            ))
            .child(bar)
            .when(self.stm(), |s| {
                s.child(
                    h_flex()
                        .justify_between()
                        .font_family(MONO)
                        .text_size(px(11.))
                        .child(hex(flash.start, true))
                        .child(hex(flash.end - 1, true)),
                )
            })
    }

    pub(super) fn list(&self, m: Metrics, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = palette(cx);
        let disabled = self.busy();
        let n = self.layout.picks.len();
        let files = &self.current().files;
        let header = m
            .row(p)
            .h(px(36.))
            .bg(rgb(p.soft))
            .border_t_1()
            .text_color(rgb(p.sub))
            .child(
                m.cell(0).child(
                    Checkbox::new("flash-all")
                        .small()
                        .accessibility_label("全选固件")
                        .disabled(disabled || files.is_empty())
                        .checked(n > 0 && n == files.len())
                        .indeterminate(n > 0 && n < files.len())
                        .on_change(cx.listener(|this, value: &bool, _, cx| {
                            for row in &mut this.current_mut().files {
                                row.file.selected = *value;
                            }
                            this.refresh(cx);
                        })),
                ),
            )
            .child(m.cell(1).child("固件名称"))
            .child(m.cell(2).child("烧录地址"))
            .child(m.cell(3).child("大小"))
            .child(m.cell(4).child("状态"))
            .child(m.cell(5));
        let max_height = if m.stacked {
            150.
        } else if m.height < 620. {
            141.
        } else {
            (m.height * 0.28).clamp(165., 308.)
        };
        v_flex()
            .id("flash-entries")
            .flex_shrink_0()
            .w_full()
            .child(header)
            .when(!disabled, |s| {
                s.drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(rgb(p.wash)))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                        this.import(Some(paths.paths().to_vec()), window, cx)
                    }))
            })
            .child(
                v_flex()
                    .id("flash-rows")
                    .w_full()
                    .max_h(px(max_height))
                    .overflow_y_scroll()
                    .track_scroll(&self.file_scroll)
                    .children(
                        files
                            .iter()
                            .enumerate()
                            .map(|(i, row)| self.entry(i, row, m, cx)),
                    )
                    .when(files.is_empty(), |s| {
                        s.child(
                            h_flex()
                                .justify_center()
                                .h(px(70.))
                                .text_color(rgb(p.sub))
                                .child(self.import_hint()),
                        )
                    }),
            )
            .child(self.address_map(m, p))
    }

    pub(super) fn logs(&self, m: Metrics, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let prefs = cx.global::<Preferences>();
        let log = &self.current().log;
        let head = m
            .head()
            .h(px(if m.short { 42. } else { 50. }))
            .child(title(IconName::Terminal, "烧录日志", p))
            .child(spacer())
            .children(
                [
                    ("fvDownload", DOWNLOAD, "导出烧录日志"),
                    ("fvClear", TRASH, "清空烧录日志"),
                ]
                .into_iter()
                .filter(|(id, _, _)| !prefs.pinned("flash", id))
                .map(|(id, path, label)| {
                    tool(id, path, label, p.sub).on_click(
                        cx.listener(move |this, _, window, cx| this.action(id, window, cx)),
                    )
                }),
            );
        let lines = v_flex()
            .id("flash-log")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.log_scroll)
            .font_family(MONO)
            .px(px(m.pad))
            .pb(px(10.))
            .line_height(px(28.))
            .when(log.is_empty(), |s| {
                s.child(div().text_color(rgb(p.sub)).child("暂无烧录记录"))
            })
            .children(log.iter().map(|line| {
                let color = match line.level {
                    "WARN" => p.warning,
                    "ERR" => p.error,
                    "OK" => p.green,
                    _ => p.active,
                };
                h_flex()
                    .items_start()
                    .flex_shrink_0()
                    .gap(px(12.))
                    .child(
                        div()
                            .w(px(72.))
                            .flex_shrink_0()
                            .text_color(rgb(p.sub))
                            .child(line.time.clone()),
                    )
                    .child(
                        div()
                            .w(px(36.))
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .text_color(rgb(color))
                            .child(line.level),
                    )
                    .child(div().flex_1().min_w_0().child(line.text.clone()))
            }));
        v_flex().flex_1().min_h_0().child(head).child(lines)
    }

    pub(super) fn footer(&self, m: Metrics, cx: &Context<Self>) -> Div {
        let p = palette(cx);
        let running = self.runner.is_some();
        let unavailable = self.busy() || self.target_error(cx).is_some();
        let no_files = self.layout.error().is_some() || self.layout.picks.is_empty();
        let disabled = self.phase == Phase::Stopping || (!running && (unavailable || no_files));
        let color = match self.phase {
            Phase::Done => p.green,
            Phase::Stopped => p.warning,
            Phase::Failed => p.error,
            _ => p.active,
        };
        let ink = if self.uses_files() && self.layout.error().is_some() {
            p.error
        } else if matches!(self.phase, Phase::Done | Phase::Stopped | Phase::Failed) {
            color
        } else {
            p.fg
        };
        let label = if running {
            format!("停止{}", self.operation())
        } else {
            "开始烧录".into()
        };
        let fg = if running { p.error } else { 0xffffff };
        let action = |id: &'static str, label: &'static str, glyph: IconName, off: bool| {
            button(id, label)
                .h(px(34.))
                .px(px(if m.narrow { 8. } else { 12. }))
                .gap(px(5.))
                .border_1()
                .border_color(rgb(p.line))
                .text_color(rgb(p.fg))
                .when(!m.narrow, |b| b.child(icon(glyph, 15., p.sub)))
                .child(label)
                .when(off, |s| s.opacity(0.45).tab_stop(false).cursor_default())
                .when(!off, |s| {
                    s.hover(|s| s.bg(rgb(p.soft)))
                        .on_click(cx.listener(move |this, _, w, cx| match id {
                            "read-range" => this.read_dialog(w, cx),
                            "full-backup" => this.save_read(None, cx),
                            _ => {
                                this.start(this.job(true, cx), Some(readback::Request::Verify), cx)
                            }
                        }))
                })
        };
        v_flex()
            .w_full()
            .px(px(m.pad))
            .py(px(if m.short { 9. } else { 14. }))
            .gap(px(if m.short { 9. } else { 13. }))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(p.line))
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap(px(8.))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .text_color(rgb(ink))
                                    .child(self.status(cx)),
                            )
                            .child(
                                div()
                                    .font_family(MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(color))
                                    .child(format!("{:.0}%", self.progress * 100.)),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(5.))
                            .rounded(px(2.))
                            .overflow_hidden()
                            .bg(rgb(p.line))
                            .child(div().w(relative(self.progress)).h_full().bg(rgb(color))),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(px(8.))
                    .child(action(
                        "read-range",
                        "读取固件",
                        IconName::FileDown,
                        unavailable,
                    ))
                    .child(action(
                        "full-backup",
                        "完整备份",
                        IconName::HardDrive,
                        unavailable,
                    ))
                    .child(spacer())
                    .child(action(
                        "verify-device",
                        "校验固件",
                        IconName::CircleCheck,
                        unavailable || no_files,
                    ))
                    .child(
                        button("flash-start", label.clone())
                            .h(px(34.))
                            .px(px(if m.narrow { 12. } else { 17. }))
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .bg(rgb(if running { p.soft } else { BRAND }))
                            .text_color(rgb(fg))
                            .child(icon(if running { STOP } else { BOLT }, 16., fg))
                            .child(label)
                            .when(disabled, |s| {
                                s.cursor_default().opacity(0.48).tab_stop(false)
                            })
                            .when(!disabled, |s| {
                                s.hover(|s| s.bg(rgb(if running { p.line } else { 0x1746c9 })))
                                    .on_click(cx.listener(|this, _, w, cx| this.toggle(w, cx)))
                            }),
                    ),
            )
    }
}
