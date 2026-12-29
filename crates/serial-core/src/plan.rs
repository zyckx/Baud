use crate::Command;
use std::time::Duration;

/// A validated sequence. No bytes are written until every command has been encoded.
pub struct SendPlan {
    frames: Vec<(Command, Vec<u8>)>,
    pub total: Option<u64>,
    pub period: Duration,
}

impl SendPlan {
    pub fn new(
        commands: Vec<Command>,
        period: &str,
        cycles: Option<&str>,
    ) -> Result<Self, &'static str> {
        if commands.is_empty() {
            return Err("请选择指令");
        }
        let count = cycles
            .unwrap_or("1")
            .trim()
            .parse::<u32>()
            .map_err(|_| "次数需为非负整数，0 表示连续")?;
        let total = (count != 0).then_some(u64::from(count) * commands.len() as u64);
        let period = if total == Some(1) {
            Duration::ZERO
        } else {
            let ms = period
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|v| *v > 0)
                .ok_or("发送间隔需为正整数，单位为毫秒")?;
            Duration::from_millis(u64::from(ms))
        };
        let frames = commands
            .into_iter()
            .map(|cmd| cmd.bytes().map(|bytes| (cmd, bytes)))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            frames,
            total,
            period,
        })
    }

    pub fn frame(&self, index: u64) -> (&Command, &[u8]) {
        let item = &self.frames[(index % self.frames.len() as u64) as usize];
        (&item.0, &item.1)
    }

    pub fn one_round(&self) -> u64 {
        self.frames.len() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;

    fn cmd(s: &str) -> Command {
        Command {
            text: s.into(),
            ..Command::default()
        }
    }

    #[test]
    fn validates_every_frame_before_start() {
        let bad = Command {
            format: Format::Hex,
            ..cmd("F")
        };
        assert!(SendPlan::new(vec![cmd("AT"), bad], "100", None).is_err());
        assert!(SendPlan::new(vec![], "10", Some("1")).is_err());
        assert!(SendPlan::new(vec![cmd("AT")], "0", Some("2")).is_err());
        assert!(SendPlan::new(vec![cmd("AT")], "50", Some("-1")).is_err());
    }

    #[test]
    fn one_shot_finite_and_continuous() {
        let p = SendPlan::new(vec![cmd("A")], "", None).unwrap();
        assert_eq!(p.total, Some(1));
        let p = SendPlan::new(vec![cmd("A"), cmd("B")], "100", Some("2")).unwrap();
        assert_eq!(p.total, Some(4));
        assert_eq!(p.frame(2).1, b"A");
        assert_eq!(p.frame(3).1, b"B");
        let p = SendPlan::new(vec![cmd("A")], "5", Some("0")).unwrap();
        assert_eq!(p.total, None);
        assert_eq!(p.period, Duration::from_millis(5));
    }
}
