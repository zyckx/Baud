use serial_core::{
    AnsiColor::{Indexed, Rgb},
    AnsiSpan, AnsiStyle,
    Direction::{Rx, Tx},
    Format::{Gbk, Hex, Utf8},
    MAX_ROWS, Monitor, Trace, hex_bytes,
};

#[test]
fn every_packet_split_preserves_text_offsets_and_wire_bytes() {
    let wire = "普通\t\x1b[1;4;91;44m彩色🙂\x1b[22;24;39;49m!\r\n".as_bytes();
    let start = "普通    ".len();
    let span = AnsiSpan {
        range: start..start + "彩色🙂".len(),
        style: AnsiStyle {
            foreground: Some(Indexed(9)),
            background: Some(Indexed(4)),
            bold: true,
            underline: true,
        },
    };
    for split in 1..wire.len() {
        let mut trace = Trace::default();
        trace.push(Rx, &wire[..split], "a");
        trace.push(Rx, &wire[split..], "b");
        assert_eq!(trace.rows.len(), 1);
        let row = &trace.rows[0];
        assert_eq!(
            row.styled(Utf8),
            ("普通    彩色🙂!".into(), vec![span.clone()])
        );
        assert_eq!(row.display(Utf8), "普通    彩色🙂!");
        assert_eq!(row.styled(Hex), (hex_bytes(wire), vec![]));
        assert_eq!(row.data, wire);
    }
}

#[test]
fn gbk_extended_colors_and_individual_resets() {
    let mut t = Trace::default();
    for &b in b"\x1b[38;5;201;48;2;1;2;3m\xd6\xd0\x1b[39m\xce\xc4\x1b[38:2::255:0:60;49m!\x1b[m.\n"
    {
        t.push(Rx, &[b], "t");
    }
    let (text, styles) = t.rows[0].styled(Gbk);
    assert_eq!(text, "中文!.");
    assert_eq!(styles.len(), 3);
    assert_eq!(&text[styles[0].range.clone()], "中");
    assert_eq!(styles[0].style.foreground, Some(Indexed(201)));
    assert_eq!(styles[0].style.background, Some(Rgb(1, 2, 3)));
    assert_eq!(styles[1].range, 3..6);
    assert_eq!(styles[1].style.foreground, None);
    assert_eq!(styles[1].style.background, Some(Rgb(1, 2, 3)));
    assert_eq!(styles[2].range, 6..7);
    assert_eq!(styles[2].style.foreground, Some(Rgb(255, 0, 60)));
    assert_eq!(styles[2].style.background, None);
}

#[test]
fn filters_copy_and_frozen_views_use_the_same_projection() {
    let mut m = Monitor::default();
    let input = b"\x1b[31merror\r\nT:\x1b[1m24.5\x1b[0m\r\n";
    m.push(Rx, input, "t");
    m.filter(Utf8, Some(Rx), "T:24.5");
    assert_eq!(m.len(), 1);
    assert_eq!(
        m.row(0).styled(Utf8).1[0].style.foreground,
        Some(Indexed(1))
    );
    assert_eq!(m.row(0).numeric_fields(Utf8), vec![("T".into(), 24.5)]);
    assert_eq!(m.text(false), "RX\tT:24.5\n");
    m.select(0, false);
    assert_eq!(m.selected_text(true), "t\tRX\tT:24.5\n");
    m.toggle_pause();
    m.push(Rx, b"T:24.5\n", "n");
    assert_eq!(m.raw_rx(), input);
    assert_eq!(m.len(), 1);
    m.toggle_pause();
    assert_eq!(m.len(), 2);
    assert!(m.row(1).styled(Utf8).1.is_empty());
}

#[test]
fn wrap_interleaving_retention_and_reconnect() {
    let mut t = Trace::default();
    let lead = "x".repeat(510);
    t.push(Rx, format!("{lead}\x1b[31mred\n").as_bytes(), "a");
    assert_eq!(t.rows[0].display(Utf8), lead);
    assert_eq!(
        t.rows[1].styled(Utf8).1[0].style.foreground,
        Some(Indexed(1))
    );
    t.push(Rx, b"\x1b[38;", "a");
    t.push(Tx, b"\x1b[104mblue background", "b");
    let tx = &t.rows[3].styled(Utf8).1[0].style;
    assert_eq!(tx.foreground, None);
    assert_eq!(tx.background, Some(Indexed(12)));
    t.push(Rx, b"5;214morange\n", "c");
    let (text, spans) = t.rows[4].styled(Utf8);
    assert_eq!(text, "orange");
    assert_eq!(spans[0].style.foreground, Some(Indexed(214)));
    t.push(Rx, &b"line\n".repeat(MAX_ROWS), "d");
    assert_eq!(
        t.rows[0].styled(Utf8).1[0].style.foreground,
        Some(Indexed(214))
    );
    t.start_session();
    t.push(Rx, b"plain\n", "e");
    t.push(Tx, b"plain\n", "e");
    assert!(
        t.rows
            .iter()
            .rev()
            .take(2)
            .all(|r| r.styled(Utf8).1.is_empty())
    );
}

#[test]
fn malformed_escapes_never_change_colors_or_execute_controls() {
    let mut t = Trace::default();
    t.push(Rx, b"\x1b[1;38;2;255;300;0mX\x1b[2K\n\x1b[31\nok\n", "t");
    assert_eq!(
        t.rows[0].styled(Utf8),
        ("\\x1B[1;38;2;255;300;0mX\\x1B[2K".into(), vec![])
    );
    assert_eq!(t.rows[1].display(Utf8), "\\x1B[31");
    assert_eq!(t.rows[2].styled(Utf8), ("ok".into(), vec![]));
    let binary = b"\0\x1b[31m\n\xff";
    t.push(Rx, binary, "t");
    assert_eq!(t.rows[3].data, binary);
    assert_eq!(
        t.rows[3].styled(Utf8),
        ("\\x00\\x1B[31m\\x0A\\xFF".into(), vec![])
    );
}
