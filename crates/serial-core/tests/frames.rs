use serial_core::{Checksum, Command, Direction::*, Ending, Format, MAX_ROWS, Trace, hex_bytes};
const LINE_BYTES: usize = 512;

fn encode(input: &str, hex: bool, ending: Ending) -> Result<Vec<u8>, &'static str> {
    Command {
        text: input.into(),
        format: if hex { Format::Hex } else { Format::Utf8 },
        ending,
        ..Command::default()
    }
    .bytes()
}

#[test]
fn binary_newlines_stay_inside_each_io_block() {
    let mut trace = Trace::default();
    let request = [1, 3, 0, 0, 0, 10, 0xc5, 0xcd];
    trace.push(Tx, &request, "send");
    trace.push(Rx, &request, "receive");
    trace.push(Rx, b"ok\r\nnext\n", "text");
    assert_eq!(trace.rows.len(), 4);
    assert_eq!(
        trace.rows[0].display(Format::Hex),
        "01 03 00 00 00 0A C5 CD"
    );
    assert_eq!(trace.rows[1].data, request);
    assert_eq!(trace.rows[2].display(Format::Utf8), "ok");
    assert_eq!(trace.rows[3].display(Format::Utf8), "next");
}

#[test]
fn checksums_cover_payload_before_ending() {
    let mut cmd = Command {
        text: "01 03 00 00 00 0A".into(),
        format: Format::Hex,
        checksum: Checksum::Modbus,
        ..Command::default()
    };
    assert_eq!(hex_bytes(&cmd.bytes().unwrap()), "01 03 00 00 00 0A C5 CD");
    cmd.text = "123456789".into();
    cmd.format = Format::Utf8;
    cmd.ending = Ending::CrLf;
    assert_eq!(cmd.bytes().unwrap(), b"123456789\x37\x4b\r\n");
    cmd.format = Format::Hex;
    cmd.text = "FF 02 80".into();
    cmd.checksum = Checksum::Sum8;
    assert_eq!(cmd.bytes().unwrap(), [255, 2, 128, 129, 13, 10]);
    cmd.checksum = Checksum::Xor8;
    assert_eq!(cmd.bytes().unwrap(), [255, 2, 128, 125, 13, 10]);
}

#[test]
fn legacy_presets_round_trip_and_gbk_is_lossless() {
    let presets: Vec<Command> = serde_json::from_str(
        r#"[{"text":"AT","hex":false,"ending":"CrLf"},{"text":"FF","hex":true,"ending":"None"}]"#,
    )
    .unwrap();
    assert_eq!(presets[0].bytes().unwrap(), b"AT\r\n");
    assert_eq!(presets[1].bytes().unwrap(), [255]);
    let mut cmd = Command {
        text: "中文".into(),
        format: Format::Gbk,
        name: "测试".into(),
        ..Command::default()
    };
    let bytes = cmd.bytes().unwrap();
    assert_eq!(bytes, [0xd6, 0xd0, 0xce, 0xc4]);
    let mut trace = Trace::default();
    for chunk in bytes.chunks(1) {
        trace.push(Rx, chunk, "t");
    }
    assert_eq!(trace.rows[0].display(Format::Gbk), "中文");
    assert_eq!(
        cmd,
        serde_json::from_str(&serde_json::to_string(&cmd).unwrap()).unwrap()
    );
    cmd.text = "😀".into();
    assert!(cmd.bytes().is_err());
}

#[test]
fn exact_bytes_and_endings() {
    assert_eq!(
        encode("温度", false, Ending::CrLf).unwrap(),
        "温度\r\n".as_bytes()
    );
    assert_eq!(
        encode("0x00, ff 4142\n0XcD", true, Ending::None).unwrap(),
        [0, 255, 65, 66, 205]
    );
    assert_eq!(encode("", false, Ending::Lf).unwrap(), b"\n");
    assert_eq!(encode("0A", true, Ending::Cr).unwrap(), b"\n\r");
    for bad in ["0x", "123", "gg", " A A ", "雪", "   ", ","] {
        assert!(encode(bad, true, Ending::None).is_err(), "{bad}");
    }
    let bytes = (0..=255).collect::<Vec<_>>();
    assert_eq!(
        encode(&hex_bytes(&bytes), true, Ending::None).unwrap(),
        bytes
    );
}

#[test]
fn split_frames_and_binary_round_trip() {
    let mut trace = Trace::default();
    for part in [b"\xe4".as_slice(), b"\xb8\xad\r", b"\n\x00\xff"] {
        trace.push(Rx, part, "12:33:11.012");
    }
    trace.push(Tx, b"AT", "12:33:12.044");
    trace.push(Tx, b"AT", "12:33:12.045");
    assert_eq!(trace.rows.len(), 4);
    assert_eq!(trace.rows[0].display(Format::Utf8), "中");
    assert_eq!(trace.rows[1].display(Format::Hex), "00 FF");
    assert_eq!(trace.rows[1].display(Format::Utf8), "\\x00\\xFF");
    assert_eq!(trace.received, 7);
    assert_eq!(trace.sent, 4);
}

#[test]
fn reconnect_does_not_extend_an_unfinished_packet() {
    let mut trace = Trace::default();
    trace.push(Rx, &[0xaa, 0x55], "first");
    trace.start_session();
    trace.push(Rx, b"boot\r\n", "second");
    assert_eq!(trace.rows.len(), 2);
    assert_eq!(trace.rows[1].time, "second");
    assert_eq!(trace.rows[1].display(Format::Utf8), "boot");
}

#[test]
fn fragmented_unicode_crosses_the_display_boundary() {
    let text = format!("{}温度🌡", "a".repeat(LINE_BYTES - 1));
    let mut trace = Trace::default();
    for byte in text.as_bytes() {
        trace.push(Rx, &[*byte], "now");
    }
    assert_eq!(
        trace
            .rows
            .iter()
            .map(|r| r.display(Format::Utf8))
            .collect::<String>(),
        text
    );
}

#[test]
fn gbk_keeps_character_boundaries_during_wrapping() {
    let source = format!("A{}Z", "中文".repeat(670));
    let bytes = Command {
        format: Format::Gbk,
        text: source.clone(),
        ..Default::default()
    }
    .bytes()
    .unwrap();
    for size in [1, 7, 512, 4096] {
        let mut trace = Trace::default();
        for chunk in bytes.chunks(size) {
            trace.push(Rx, chunk, "now");
        }
        let display = trace
            .rows
            .iter()
            .map(|row| row.display(Format::Gbk))
            .collect::<String>();
        assert!(display == source, "GBK was split at read size {size}");
        assert_eq!(
            trace
                .rows
                .iter()
                .flat_map(|row| row.data.iter().copied())
                .collect::<Vec<_>>(),
            bytes
        );
    }
}

#[test]
fn long_lines_and_retention() {
    let mut trace = Trace::default();
    let text = "串口".repeat(1000);
    trace.push(Rx, text.as_bytes(), "now");
    assert_eq!(
        trace
            .rows
            .iter()
            .map(|r| r.display(Format::Utf8))
            .collect::<String>(),
        text
    );
    trace.push(Tx, &vec![b'\n'; MAX_ROWS + 2], "then");
    assert_eq!(trace.rows.len(), MAX_ROWS);
    assert!(trace.discarded > 2);
    assert_eq!(trace.sent, (MAX_ROWS + 2) as u64);
}
