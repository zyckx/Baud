use serial_core::Command;
use std::{collections::BTreeSet, rc::Rc};

/// Row callbacks share a snapshot so a new history entry cannot change a pending click.
pub(super) type Rows = Rc<Vec<Command>>;

#[derive(Default)]
pub(super) enum Tab {
    #[default]
    Saved,
    History,
    Sequence(BTreeSet<usize>),
}

#[derive(Default)]
pub(super) struct Catalog {
    pub saved: Rows,
    pub history: Rows,
    pub tab: Tab,
}

impl Catalog {
    pub fn items(&self) -> &Rows {
        if matches!(self.tab, Tab::History) {
            &self.history
        } else {
            &self.saved
        }
    }

    pub fn matching(&self, query: &str) -> Vec<usize> {
        let key = query.trim().to_ascii_lowercase();
        self.items()
            .iter()
            .enumerate()
            .filter_map(|(i, cmd)| {
                (key.is_empty()
                    || cmd.name.to_ascii_lowercase().contains(&key)
                    || cmd.text.to_ascii_lowercase().contains(&key))
                .then_some(i)
            })
            .collect()
    }

    pub fn remember(&mut self, cmd: &Command) {
        let mut command = cmd.clone();
        command.name.clear();
        let history = Rc::make_mut(&mut self.history);
        history.retain(|old| old != &command);
        history.insert(0, command);
        history.truncate(50);
    }

    pub fn selection(&self) -> Option<Rc<[Command]>> {
        match &self.tab {
            Tab::Sequence(indices) => {
                Some(indices.iter().map(|&i| self.saved[i].clone()).collect())
            }
            _ => None,
        }
    }

    pub fn all_selected(&self, rows: &[usize]) -> bool {
        matches!(&self.tab,Tab::Sequence(indices) if !rows.is_empty() && rows.iter().all(|i|indices.contains(i)))
    }

    pub fn toggle_all(&mut self, rows: &[usize]) {
        let all = self.all_selected(rows);
        if let Tab::Sequence(indices) = &mut self.tab {
            if all {
                for i in rows {
                    indices.remove(i);
                }
            } else {
                indices.extend(rows);
            }
        }
    }

    pub fn edited(
        &self,
        old: Option<usize>,
        position: usize,
        updated: Option<Command>,
    ) -> Result<Vec<Command>, &'static str> {
        let mut commands = self.saved.as_ref().clone();
        if let Some(i) = old {
            commands.remove(i);
        }
        if let Some(command) = updated {
            command.bytes()?;
            if commands.contains(&command) {
                return Err("指令已在列表中");
            }
            commands.insert(position, command);
        }
        Ok(commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cmd(name: &str, text: &str) -> Command {
        Command {
            name: name.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn filtering_and_bulk_selection_keep_source_order_and_hidden_picks() {
        let mut book = Catalog {
            saved: Rc::new(vec![
                cmd("读取", "AT+TEMP"),
                cmd("重启", "AT+RST"),
                cmd("湿度", "AT+RH"),
            ]),
            tab: Tab::Sequence(BTreeSet::new()),
            ..Default::default()
        };
        book.toggle_all(&book.matching("湿度"));
        book.toggle_all(&book.matching(" temp "));
        let batch = book.selection().unwrap();
        assert_eq!(
            batch.iter().map(|c| &*c.name).collect::<Vec<_>>(),
            ["读取", "湿度"]
        );
        book.toggle_all(&book.matching("TEMP"));
        assert_eq!(book.selection().unwrap().len(), 1);
        assert_eq!(batch.len(), 2);
        assert!(!book.all_selected(&[]));
        book.toggle_all(&book.matching("AT+"));
        assert_eq!(book.selection().unwrap().len(), 3);
    }

    #[test]
    fn editing_is_staged_and_history_deduplicates_without_changing_old_rows() {
        let mut book = Catalog::default();
        let a = cmd("查询", "AT");
        let b = cmd("版本", "AT+GMR");
        book.saved = Rc::new(vec![a.clone(), b.clone()]);
        assert!(book.edited(Some(0), 0, Some(b.clone())).is_err());
        let moved = book.edited(Some(0), 1, Some(a.clone())).unwrap();
        assert_eq!(moved[0], b);
        assert_eq!(book.saved[0], a);
        book.remember(&a);
        let previous = book.history.clone();
        book.remember(&b);
        book.remember(&cmd("第二个名字", "AT"));
        assert_eq!(book.history.len(), 2);
        assert_eq!(previous[0], cmd("", "AT"));
        assert_eq!(book.history[0], previous[0]);
    }
}
