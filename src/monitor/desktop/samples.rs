use jiff::{Timestamp, tz::TimeZone};
use serial_core::{Direction, Monitor};
use std::collections::{BTreeSet, HashMap, VecDeque};

#[derive(Clone)]
struct Frame {
    at: i64,
    fields: Vec<(String, f64)>,
}

pub(super) struct Scope {
    live: VecDeque<Frame>,
    frozen: Option<VecDeque<Frame>>,
    pub cursor: usize,
    pub seconds: usize,
    pub step: bool,
    muted: BTreeSet<String>,
    demo: bool,
}

impl Default for Scope {
    fn default() -> Self {
        Self {
            live: VecDeque::new(),
            frozen: None,
            cursor: 0,
            seconds: 30,
            step: false,
            muted: BTreeSet::new(),
            demo: false,
        }
    }
}

pub(super) struct Curve {
    pub name: String,
    pub unit: &'static str,
    pub active: bool,
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub low: f64,
    pub high: f64,
    pub points: Vec<(usize, f64)>,
}
impl Curve {
    pub fn value(&self, n: f64) -> String {
        match self.unit {
            "°C" | "%" => format!("{n:.1}"),
            "V" => format!("{n:.3}"),
            _ => format!("{n:.4}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string(),
        }
    }
    pub fn last(&self) -> String {
        self.value(self.points.last().unwrap().1)
    }
    pub fn color(&self, i: usize, dark: bool) -> u32 {
        let colors = if dark {
            [0x89abff, 0x53d6b7, 0xf6bf7e, 0xc0acff, 0xff8c9c, 0x57cbd4]
        } else {
            [0x2256e5, 0x059b83, 0xbb741a, 0x7756c4, 0xcb4567, 0x098b99]
        };
        colors[i % colors.len()]
    }
}

pub(super) struct Chart {
    pub times: Vec<i64>,
    pub lines: Vec<Curve>,
    pub seconds: usize,
    pub step: bool,
}
impl Chart {
    pub fn label(&self, ms: i64, precise: bool) -> String {
        Timestamp::from_millisecond(ms)
            .unwrap()
            .to_zoned_datetime(TimeZone::system())
            .strftime(if precise { "%H:%M:%S%.3f" } else { "%H:%M:%S" })
            .to_string()
    }
    pub fn elapsed(&self) -> i64 {
        self.times
            .last()
            .zip(self.times.first())
            .map_or(0, |(a, b)| a - b)
    }
    pub fn x(&self, index: usize) -> f32 {
        let span = self.elapsed();
        if span == 0 {
            return (index + 1) as f32 / self.times.len() as f32;
        }
        1. - (self.times.last().unwrap() - self.times[index]) as f32 / (self.seconds * 1000) as f32
    }
    pub fn nearest(&self, ratio: f32) -> usize {
        if self.elapsed() == 0 {
            return ((ratio * self.times.len() as f32).round() as usize).saturating_sub(1);
        }
        let i = self.times.partition_point(|t| {
            let last = *self.times.last().unwrap();
            last - *t > ((1. - ratio) * (self.seconds * 1000) as f32) as i64
        });
        if i == 0 {
            return 0;
        }
        if i == self.times.len() || self.x(i) - ratio > ratio - self.x(i - 1) {
            i - 1
        } else {
            i
        }
    }
    pub fn csv(&self) -> String {
        let channels = self.lines.iter().filter(|c| c.active).collect::<Vec<_>>();
        let mut out = String::from("\u{feff}时间");
        for c in &channels {
            let name = if c.unit.is_empty() {
                c.name.clone()
            } else {
                format!("{} ({})", c.name, c.unit)
            };
            out.push_str(&format!(",\"{}\"", name.replace('"', "\"\"")));
        }
        let mut indices = vec![0; channels.len()];
        for (i, &t) in self.times.iter().enumerate() {
            out.push_str("\r\n");
            out.push_str(&self.label(t, true));
            for (j, c) in channels.iter().enumerate() {
                out.push(',');
                if let Some(&(index, v)) = c.points.get(indices[j])
                    && index == i
                {
                    out.push_str(&v.to_string());
                    indices[j] += 1;
                }
            }
        }
        out
    }
}

pub(crate) fn demo_values(millis: i64) -> [f64; 3] {
    let x = (millis.div_euclid(200) as f64) * 0.123;
    let a = (x * 0.85 + 0.6).sin()
        + 0.35 * (x * 2. - 0.8).sin()
        + 0.21 * (x * 3.35).cos()
        + 0.09 * (x * 5.8).sin()
        + 0.017 * (x * 13.3).cos();
    let b = (x * 0.64 - 1.6).sin()
        + 0.45 * (x * 1.6).sin()
        + 0.17 * (x * 3.8).cos()
        + 0.12 * (x * 5.75).sin()
        + 0.019 * (x * 14.6).cos();
    let volts = 3.30 + 0.016 * (x * 1.26).cos() + 0.012 * (x * 3.4).cos() + 0.006 * (10. * x).sin();
    [
        ((26.75 + 1.43 * a) * 100.).round() / 100.,
        ((52.25 + 2.9 * b) * 100.).round() / 100.,
        (volts * 1000.).round() / 1000.,
    ]
}

impl Scope {
    pub fn held(&self) -> bool {
        self.frozen.is_some()
    }
    pub fn hold(&mut self) {
        self.frozen = if self.held() {
            None
        } else {
            Some(self.live.clone())
        }
    }
    pub fn reset(&mut self, cursor: usize, demo: bool) {
        self.live.clear();
        self.cursor = cursor;
        self.frozen = None;
        self.demo = demo;
        self.muted.clear();
        if demo {
            self.muted.insert("电压".into());
            let end = Timestamp::now().as_millisecond();
            for i in (0..=300).rev() {
                self.push_demo(end - i * 200);
            }
        }
    }
    pub fn tick(&mut self) {
        let last = self.live.back().unwrap().at;
        let now = Timestamp::now().as_millisecond();
        let end = last + ((now - last + 100) / 200).max(1) * 200;
        let mut at = (last + 200).max(end - 60000);
        while at <= end {
            self.push_demo(at);
            at += 200;
        }
    }
    fn push_demo(&mut self, at: i64) {
        let [temp, humidity, volts] = demo_values(at);
        self.push(Frame {
            at,
            fields: vec![
                ("温度".into(), temp),
                ("湿度".into(), humidity),
                ("电压".into(), volts),
            ],
        });
    }
    fn push(&mut self, frame: Frame) {
        let cutoff = frame.at - 60000;
        self.live.push_back(frame);
        while self.live.len() > serial_core::MAX_ROWS || self.live.front().unwrap().at < cutoff {
            self.live.pop_front();
        }
    }
    pub fn ingest(&mut self, m: &Monitor) {
        let live = m.live();
        let first = self.cursor.saturating_sub(live.discarded);
        let now = Timestamp::now().as_millisecond();
        for (i, row) in live.rows.range(first..).enumerate() {
            if row.direction != Direction::Rx || !row.data.ends_with(b"\n") {
                continue;
            }
            let fields = row.numeric_fields(m.format());
            if !fields.is_empty() {
                self.push(Frame { at: now, fields })
            }
            self.cursor = live.discarded + first + i + 1;
        }
        let end = live.discarded + live.rows.len();
        self.cursor = self.cursor.max(end.saturating_sub(1));
    }
    pub fn toggle(&mut self, key: &str) {
        if self.muted.remove(key) {
            return;
        }
        let data = self.chart();
        if data.lines.iter().filter(|l| l.active).count() > 1 {
            self.muted.insert(key.into());
        }
    }
    pub fn chart(&self) -> Chart {
        let frames = self.frozen.as_ref().unwrap_or(&self.live);
        let start = frames
            .back()
            .map_or(0, |s| s.at - (self.seconds * 1000) as i64);
        let mut index = HashMap::new();
        let mut lines: Vec<Curve> = Vec::new();
        let mut times = Vec::new();
        for frame in frames.iter().skip_while(|f| f.at < start) {
            let i = times.len();
            times.push(frame.at);
            for (name, value) in &frame.fields {
                let j = *index.entry(name.as_str()).or_insert_with(|| {
                    let unit = if self.demo {
                        match name.as_str() {
                            "温度" => "°C",
                            "湿度" => "%",
                            "电压" => "V",
                            _ => "",
                        }
                    } else {
                        ""
                    };
                    lines.push(Curve {
                        name: name.clone(),
                        unit,
                        active: !self.muted.contains(name),
                        min: *value,
                        max: *value,
                        avg: 0.,
                        low: 0.,
                        high: 0.,
                        points: Vec::new(),
                    });
                    lines.len() - 1
                });
                let line = &mut lines[j];
                line.min = line.min.min(*value);
                line.max = line.max.max(*value);
                line.avg += value;
                line.points.push((i, *value));
            }
        }
        if !lines.iter().any(|c| c.active)
            && let Some(first) = lines.first_mut()
        {
            first.active = true
        }
        for c in &mut lines {
            c.avg /= c.points.len() as f64;
            (c.low, c.high) = match c.unit {
                "°C" => (20., 30.),
                "%" => (46., 66.),
                "V" => (3.1, 3.5),
                _ => {
                    let pad = if c.min == c.max {
                        c.min.abs().max(1.) * 0.1
                    } else {
                        (c.max - c.min) * 0.12
                    };
                    (c.min - pad, c.max + pad)
                }
            };
        }
        Chart {
            times,
            lines,
            seconds: self.seconds,
            step: self.step,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_pause_and_visibility() {
        let mut s = Scope::default();
        s.reset(0, true);
        assert_eq!(s.chart().times.len(), 151);
        s.seconds = 15;
        assert_eq!(s.chart().times.len(), 76);
        s.seconds = 60;
        assert_eq!(s.chart().times.len(), 301);
        s.toggle("温度");
        s.toggle("湿度");
        s.hold();
        let data = s.chart();
        assert!(data.csv().starts_with("\u{feff}时间,\"湿度 (%)\"\r\n"));
        s.tick();
        assert_eq!(s.chart().times, data.times);
        s.hold();
        assert_ne!(s.chart().times, data.times);
    }
    #[test]
    fn real_samples_are_independent_of_log_filter_and_pause() {
        let mut s = Scope::default();
        let mut m = Monitor::default();
        m.filter(serial_core::Format::Hex, Some(Direction::Tx), "ignored");
        m.toggle_pause();
        m.push(Direction::Rx, b"T:3.", "first");
        s.ingest(&m);
        assert!(s.chart().times.is_empty());
        m.push(Direction::Rx, b"5, H:22\nT:4\n", "second");
        s.ingest(&m);
        s.ingest(&m);
        let data = s.chart();
        assert_eq!(data.nearest(1.), 1);
        assert_eq!(data.lines[0].points, vec![(0, 3.5), (1, 4.)]);
        assert_eq!(data.lines[1].points, vec![(0, 22.)]);
        assert!(data.csv().ends_with(",4,"));
    }
}
