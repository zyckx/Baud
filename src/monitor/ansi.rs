use crate::ui::theme::{DARK, LIGHT, MATCH_BG, Palette};
use gpui::{FontWeight, HighlightStyle, UnderlineStyle, px, rgb};
use serial_core::{AnsiColor, AnsiSpan, AnsiStyle};
use std::ops::Range;

type Run = (Range<usize>, HighlightStyle);

fn color(value: AnsiColor, dark: bool) -> u32 {
    const DAY: [u32; 16] = [
        0x172035, 0xb42335, 0x137145, 0x966000, 0x204cbe, 0x91359b, 0x006c80, 0x49586a, 0x697b91,
        0xdc282e, 0x008759, 0xb16a00, 0x2256e5, 0xb426b3, 0x007e98, 0x586981,
    ];
    const NIGHT: [u32; 16] = [
        0x91a0b8, 0xff797e, 0x58ce89, 0xeabb53, 0x80a9ff, 0xd990e8, 0x42c9d6, 0xc7d3e5, 0x99a9c0,
        0xffa2aa, 0x82ecab, 0xffda7f, 0xa8c9ff, 0xf2b4ff, 0x86f3fa, 0xffffff,
    ];
    match value {
        AnsiColor::Rgb(r, g, b) => u32::from_be_bytes([0, r, g, b]),
        AnsiColor::Indexed(i @ 0..=15) => (if dark { NIGHT } else { DAY })[i as usize],
        AnsiColor::Indexed(i @ 16..=231) => {
            let level = |n: u8| [0, 95, 135, 175, 215, 255][n as usize % 6];
            let n = i - 16;
            u32::from_be_bytes([0, level(n / 36), level(n / 6), level(n)])
        }
        AnsiColor::Indexed(i) => (8 + u32::from(i - 232) * 10) * 0x010101,
    }
}

fn style(s: AnsiStyle, p: Palette) -> HighlightStyle {
    let dark = p.terminal == DARK.terminal;
    let background = s.background.map(|c| match c {
        AnsiColor::Indexed(0) => 0x000000,
        AnsiColor::Indexed(7) => 0xc0c0c0,
        AnsiColor::Indexed(15) => 0xffffff,
        _ => color(c, dark),
    });
    // A device may set only a background, including black on a light terminal.
    let foreground = if let Some(bg) = background {
        let [_, r, g, b] = bg.to_be_bytes().map(u32::from);
        let dark_bg = 299 * r + 587 * g + 114 * b < 128_000;
        Some(match s.foreground {
            Some(AnsiColor::Indexed(0)) => 0x000000,
            Some(AnsiColor::Indexed(7 | 15)) => 0xffffff,
            Some(c) => color(c, dark_bg),
            None if dark_bg => 0xffffff,
            None => LIGHT.fg,
        })
    } else {
        s.foreground.map(|c| color(c, dark))
    };
    HighlightStyle {
        color: foreground.map(|c| rgb(c).into()),
        background_color: background.map(|c| rgb(c).into()),
        font_weight: s.bold.then_some(FontWeight::BOLD),
        underline: s.underline.then_some(UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn highlights(
    spans: Vec<AnsiSpan>,
    matches: Vec<Range<usize>>,
    selection: Option<Range<usize>>,
    p: Palette,
) -> Vec<Run> {
    let runs = spans
        .into_iter()
        .map(|s| (s.range, style(s.style, p)))
        .collect();
    overlay(runs, matches, selection, p)
}

pub(super) fn overlay(
    base: Vec<Run>,
    matches: Vec<Range<usize>>,
    selection: Option<Range<usize>>,
    p: Palette,
) -> Vec<Run> {
    if matches.is_empty() && selection.is_none() {
        return base;
    }
    // StyledText requires disjoint byte ranges. Split at the boundaries so a
    // selection can override a match without changing glyph weight or metrics.
    let mut edges: Vec<_> = base
        .iter()
        .map(|(r, _)| r)
        .chain(&matches)
        .chain(&selection)
        .flat_map(|r| [r.start, r.end])
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let mut runs = base.as_slice();
    let mut hits = matches.as_slice();
    let mut out = Vec::new();
    for pair in edges.windows(2) {
        let start = pair[0];
        while runs.first().is_some_and(|(r, _)| r.end <= start) {
            runs = &runs[1..];
        }
        while hits.first().is_some_and(|r| r.end <= start) {
            hits = &hits[1..];
        }
        let mut mark = runs
            .first()
            .filter(|(r, _)| r.contains(&start))
            .map(|(_, s)| *s);
        let colors = if selection.as_ref().is_some_and(|r| r.contains(&start)) {
            Some((p.surface, p.active))
        } else if hits.first().is_some_and(|r| r.contains(&start)) {
            Some((LIGHT.fg, MATCH_BG))
        } else {
            None
        };
        if let Some((fg, bg)) = colors {
            let s = mark.get_or_insert_default();
            s.color = Some(rgb(fg).into());
            s.background_color = Some(rgb(bg).into());
        }
        if let Some(mark) = mark {
            out.push((start..pair[1], mark));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_core::{Direction, Format, Trace};

    #[test]
    fn palette_cube_grays_and_truecolor() {
        use AnsiColor::*;
        assert_ne!(color(Indexed(1), false), color(Indexed(1), true));
        for (i, rgb) in [
            (16, 0),
            (46, 0x00ff00),
            (196, 0xff0000),
            (231, 0xffffff),
            (232, 0x080808),
            (255, 0xeeeeee),
        ] {
            assert_eq!(color(Indexed(i), true), rgb);
        }
        assert_eq!(color(Rgb(19, 87, 254), false), 0x1357fe);
        for (palette, background, ink) in [(LIGHT, 0, 0xffffff), (DARK, 15, LIGHT.fg)] {
            let s = AnsiStyle {
                background: Some(Indexed(background)),
                ..Default::default()
            };
            assert_eq!(style(s, palette).color, Some(rgb(ink).into()));
        }
    }

    #[test]
    fn utf8_selection_wins_over_search_and_sgr_without_losing_metrics() {
        let mut trace = Trace::default();
        trace.push(
            Direction::Rx,
            "a\x1b[1;4;38;5;196;48;2;10;20;30m中英文\x1b[0mb".as_bytes(),
            "t",
        );
        let (text, spans) = trace.rows[0].styled(Format::Utf8);
        assert_eq!(text, "a中英文b");
        let out = highlights(spans, std::iter::once(4..11).collect(), Some(7..10), LIGHT);
        assert_eq!(
            out.iter()
                .map(|(r, _)| &text[r.clone()])
                .collect::<Vec<_>>(),
            ["中", "英", "文", "b"]
        );
        assert_eq!(out[0].1.color, Some(rgb(0xff0000).into()));
        assert_eq!(out[0].1.background_color, Some(rgb(0x0a141e).into()));
        assert_eq!(out[1].1.background_color, Some(rgb(MATCH_BG).into()));
        assert_eq!(out[2].1.background_color, Some(rgb(LIGHT.active).into()));
        assert_eq!(out[2].1.font_weight, Some(FontWeight::BOLD));
        assert!(out[2].1.underline.is_some());
        assert_eq!(out[3].1.background_color, Some(rgb(MATCH_BG).into()));
        assert!(out[3].1.underline.is_none());
    }
}
