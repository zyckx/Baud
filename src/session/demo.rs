use super::*;
use Direction::{Rx, Tx};

pub const DEMOS: [(&str, &str); 6] = [
    ("COM3", "ESP32-S3"),
    ("COM5", "ESP32-C6"),
    ("COM7", "ESP32-P4"),
    ("COM8", "STM32F103C8T6"),
    ("COM9", "STM32F411CEU6"),
    ("COM10", "STM32F407VGT6"),
];

fn line(dir: Direction, text: &str) -> (Direction, Vec<u8>) {
    (dir, format!("{text}\r\n").into_bytes())
}

fn sensors() -> String {
    let [t, h, v] = crate::monitor::demo_values(jiff::Timestamp::now().as_millisecond());
    format!("+TEMP: {t:.2} °C\r\n+HUM: {h:.2} %\r\n+VOLT: {v:.3} V")
}

fn answer(chip: &str, bytes: &[u8]) -> Vec<(Direction, Vec<u8>)> {
    let text = match String::from_utf8_lossy(bytes)
        .trim()
        .to_ascii_uppercase()
        .as_str()
    {
        "AT" => "OK".to_owned(),
        "AT+GMR" => format!("+GMR: {chip}, AT v4.1.0, SDK v5.3.2\r\nOK"),
        "AT+ANSI?" => concat!(
            "\x1b[32m[INFO]\x1b[0m UART connected\r\n",
            "\x1b[38;5;172m[WARN]\x1b[0m Buffer at 80%\r\n",
            "\x1b[1;38;2;214;47;68m[ERROR]\x1b[0m CRC mismatch\r\n",
            "\x1b[37;44m RX \x1b[0m \x1b[4m115200 baud\x1b[0m"
        )
        .to_owned(),
        "AT+CIPSTAMAC?" => "+CIPSTAMAC: \"84:F7:03:28:6B:10\"\r\nOK".to_owned(),
        "AT+CWJAP?" => "+CWJAP: \"Lab_WiFi\", \"64:9A:BE:28:1C:D4\", 6, -47\r\nOK".to_owned(),
        "AT+SYSRAM?" => "+SYSRAM: 286720 bytes free, 524288 bytes total\r\nOK".to_owned(),
        "AT+SENSOR?" => format!("{}\r\nOK", sensors()),
        "AT+RST" => format!("OK\r\n{chip} rebooting…\r\nready"),
        _ => return vec![(Rx, bytes.to_vec())],
    };
    text.lines().map(|s| line(Rx, s)).collect()
}

impl Session {
    pub fn select_demo(&mut self, index: usize, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Idle | State::Demo) {
            return;
        }
        self.demo = Some(index);
        let (port, chip) = DEMOS[index];
        self.name = port.to_owned();
        if self.state == State::Demo {
            cx.emit(Feed::Data(vec![line(
                Rx,
                &format!("{chip} ready · {port}"),
            )]));
        }
        cx.notify();
    }

    pub fn connect_demo(&mut self, cx: &mut Context<Self>) {
        self.name = DEMOS[self.demo.unwrap()].0.into();
        let (link, worker) = serial_io::simulator();
        cx.spawn(async move |_, _| worker.await).detach();
        self.attach(link, State::Demo, cx);
    }

    pub(super) fn seed(&mut self, cx: &mut Context<Self>) {
        self.inputs = Some([true, false, true, false]);
        self.outputs[0].confirmed = true;
        let chip = DEMOS[self.demo.unwrap()].1;
        if self.seeded {
            cx.emit(Feed::Data(vec![line(
                Rx,
                &format!("{chip} ready · {}", self.name),
            )]));
        } else {
            self.seeded = true;
            let mut rows = Vec::new();
            for text in [
                "AT",
                "AT+CIPSTAMAC?",
                "AT+GMR",
                "AT+CWJAP?",
                "AT+SYSRAM?",
                "AT+SENSOR?",
            ] {
                rows.push(line(Tx, text));
                rows.extend(answer(chip, text.as_bytes()));
            }
            cx.emit(Feed::Examples(rows));
        }
        self.poll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(22))
                    .await;
                if this
                    .update(cx, |_, cx| {
                        if cx.global::<Preferences>().auto_report {
                            cx.emit(Feed::Data(sensors().lines().map(|s| line(Rx, s)).collect()));
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    pub(super) fn respond(&self, requests: &[(Direction, Vec<u8>)], cx: &mut Context<Self>) {
        let Some(demo) = self.demo else { return };
        let replies = requests
            .iter()
            .flat_map(|(_, bytes)| answer(DEMOS[demo].1, bytes))
            .collect();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(90))
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.state == State::Demo && s.demo == Some(demo) {
                    cx.emit(Feed::Data(replies));
                }
            });
        })
        .detach();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initial_commands_and_raw_bytes() {
        assert_eq!(answer("ESP32-S3", b"AT+SENSOR?\r\n").len(), 4);
        assert_eq!(answer("STM32", b"\0\xff\n")[0].1, b"\0\xff\n");
    }
}
