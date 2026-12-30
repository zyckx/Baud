use super::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Phase {
    Ready,
    Erasing,
    Writing(usize),
    Verifying,
    Done,
    Stopped(Option<usize>),
}

struct Plan {
    erase: f64,
    duration: f64,
    verify: f64,
    steps: Vec<(usize, f64, f64)>,
}

impl Plan {
    fn new(
        bytes: u64,
        images: impl ExactSizeIterator<Item = (usize, u64)>,
        erase: f64,
        verify: bool,
    ) -> Self {
        let count = images.len() as f64;
        let (mut time, mut volume) = (0., 0.);
        let steps = images
            .map(|(i, len)| {
                let share = len as f64 / bytes as f64;
                time += 0.24 / count + 0.76 * share;
                volume += share;
                (i, time, volume)
            })
            .collect();
        Self {
            steps,
            erase,
            duration: 4.8 + (bytes as f64 / 650_000.).min(3.),
            verify: if verify { 0.85 } else { 0. },
        }
    }

    fn sample(&self, seconds: f64) -> (Phase, f32) {
        let elapsed = seconds - self.erase;
        if elapsed < 0. {
            return (Phase::Erasing, 0.);
        }
        if elapsed >= self.duration + self.verify {
            return (Phase::Done, 1.);
        }
        if elapsed >= self.duration {
            return (
                Phase::Verifying,
                (0.95 + 0.04 * (elapsed - self.duration) / self.verify) as f32,
            );
        }
        let part = elapsed / self.duration;
        let (mut from, mut written) = (0., 0.);
        let limit = if self.verify > 0. { 0.95 } else { 1. };
        for &(row, end, total) in &self.steps {
            if part < end {
                let amount = written + (total - written) * (part - from) / (end - from);
                return (Phase::Writing(row), (amount * limit).min(0.99) as f32);
            }
            from = end;
            written = total;
        }
        (Phase::Writing(self.steps.last().unwrap().0), limit as f32)
    }
}

impl FlashView {
    pub(super) fn stop(&mut self) {
        if self.runner.take().is_some() {
            self.phase = Phase::Stopped(match self.phase {
                Phase::Writing(i) => Some(i),
                _ => None,
            });
            self.write("WARN", "模拟烧录已停止");
        }
    }

    pub(super) fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.runner.is_some() {
            self.stop();
            cx.notify();
            return;
        }
        if !self.connected() {
            cx.emit(ReturnToTerminal);
            return;
        }
        if self.layout.error().is_some() || self.layout.picks.is_empty() || self.importing {
            return;
        }
        let erase = if !self.stm() {
            0.
        } else if self.erase.value(cx) {
            1.2
        } else {
            0.65
        };
        let plan = Plan::new(
            self.layout.bytes,
            self.layout
                .picks
                .iter()
                .map(|&i| (i, self.current().files[i].file.bytes)),
            erase,
            self.stm() && self.current().verify,
        );
        self.write("INFO", format!("模拟烧录 · {}", self.link(cx)));
        if self.stm() {
            self.write(
                "INFO",
                format!(
                    "{} · {}",
                    self.erase_label(cx),
                    DEMOS[self.current().model].1
                ),
            );
        }
        self.phase = Phase::Ready;
        self.step(plan.sample(0.));
        self.runner = Some(cx.spawn(async move |this, cx| {
            let clock = cx.background_executor().clone();
            let start = Instant::now();
            let mut interval = 16;
            loop {
                clock.timer(Duration::from_millis(interval)).await;
                let (phase, progress) = plan.sample(start.elapsed().as_secs_f64());
                let result = this.update(cx, |this, cx| {
                    interval = if cx.reduce_motion() { 85 } else { 16 };
                    this.step((phase, progress));
                    cx.notify();
                });
                if result.is_err() || phase == Phase::Done {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn step(&mut self, (next, progress): (Phase, f32)) {
        self.progress = progress;
        if self.phase == next {
            return;
        }
        if let Phase::Writing(i) = self.phase {
            self.write(
                "OK",
                format!("{} 写入完成", self.current().files[i].file.name),
            );
        }
        self.phase = next;
        match next {
            Phase::Writing(i) => {
                let f = &self.current().files[i].file;
                let detail = if f.segments.is_empty() {
                    String::new()
                } else {
                    format!("  ·  {} 段", f.segments.len())
                };
                self.write(
                    "INFO",
                    format!(
                        "写入 {}  →  {}  ·  {}{detail}",
                        f.name,
                        f.address,
                        size(f.bytes)
                    ),
                );
                self.file_scroll.scroll_to_item(i);
            }
            Phase::Done => {
                self.runner = None;
                if self.current().verify {
                    self.write("OK", "全部固件校验通过")
                }
                if self.current().reset {
                    self.write("INFO", "已模拟复位")
                }
                self.write("OK", format!("模拟烧录完成 · {}", size(self.layout.bytes)));
            }
            _ => {}
        }
    }

    pub(super) fn erase_label(&self, cx: &App) -> &'static str {
        if self.erase.value(cx) {
            "整片擦除"
        } else {
            "按需擦除"
        }
    }

    pub(super) fn status(&self, cx: &App) -> String {
        let selected = &self.layout.picks;
        let total = size(self.layout.bytes);
        match self.phase {
            Phase::Ready => {
                if let Some(issue) = self.layout.error() {
                    issue.into()
                } else if selected.is_empty() {
                    "未选择固件".into()
                } else {
                    format!("已选 {} 个固件 · {total}", selected.len())
                }
            }
            Phase::Erasing => format!("正在模拟{}", self.erase_label(cx)),
            Phase::Writing(i) => format!(
                "正在模拟写入 {}  ({}/{})",
                self.current().files[i].file.name,
                selected.partition_point(|&idx| idx <= i),
                selected.len()
            ),
            Phase::Verifying => "正在模拟校验".into(),
            Phase::Done => format!("模拟烧录完成 · {total}"),
            Phase::Stopped(_) => format!("已停止 · {:.0}%", self.progress * 100.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progress_is_monotonic_and_skips_unselected_rows() {
        let plan = Plan::new(1024, [(0, 256), (2, 768)].into_iter(), 0.65, true);
        let mut prev = 0.;
        let mut stages = Vec::new();
        for i in 0..700 {
            let (phase, p) = plan.sample(i as f64 / 100.);
            assert!(p >= prev && p <= 1.);
            prev = p;
            if stages.last() != Some(&phase) {
                stages.push(phase);
            }
        }
        assert_eq!(
            stages,
            [
                Phase::Erasing,
                Phase::Writing(0),
                Phase::Writing(2),
                Phase::Verifying,
                Phase::Done
            ]
        );
        let plain = Plan::new(32, [(1, 32)].into_iter(), 0., false);
        assert_eq!(plain.sample(0.), (Phase::Writing(1), 0.));
        assert_eq!(plain.sample(5.), (Phase::Done, 1.));
    }
}
