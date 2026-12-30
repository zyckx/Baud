"""Run inside the CI Xvfb display. Drive the release binary and the master side of a PTY."""

import json
import os
from pathlib import Path
import pty
import select
import subprocess
import tempfile
import time


def xdo(*args):
    return subprocess.check_output(["xdotool", *map(str, args)], timeout=15, text=True).strip()


def read_exact(fd, expected):
    data = bytearray()
    while len(data) < len(expected):
        assert select.select([fd], [], [], 5)[0], f"serial timeout: {data!r}"
        data.extend(os.read(fd, 4096))
    assert data == expected, data
    print("Verified terminal output", data.hex(" "))


def exercise(app, master, path):
    window = xdo("search", "--sync", "--onlyvisible", "--pid", app.pid, "--name", "^Baud$").splitlines()[0]
    xdo("windowfocus", "--sync", window)
    time.sleep(1)
    geometry = dict(line.split("=") for line in xdo("getwindowgeometry", "--shell", window).splitlines())
    width = int(geometry["WIDTH"])
    height = int(geometry["HEIGHT"])

    def click(x, y):
        xdo("mousemove", "--window", window, x, y, "click", 1)
        time.sleep(0.25)

    def key(stroke):
        xdo("key", stroke)
        time.sleep(0.2)

    def clipboard():
        return subprocess.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=5).decode()

    key("ctrl+o")
    key("ctrl+a")
    xdo("type", "--delay", 60, path)
    key("Return")
    time.sleep(0.5)

    # Right-side presets follow the 48px title bar, scope, tab bar and list inset.
    scope = round((height - 48 - 31) * 0.345)
    row = round(height * 0.056)
    first = 48 + scope + 1 + 52 + 6 + row // 2
    play = width - 27
    click(play, first)
    read_exact(master, b"AT+GMR\r\n")
    os.write(master, "温度 \x1b[31m23.5\x1b[0m\r\nOK\r\n".encode())
    time.sleep(0.4)
    click(play, first + row)
    read_exact(master, bytes.fromhex("aa 55 01 00 fe"))
    key("ctrl+shift+c")
    log = clipboard()
    assert "\tTX\tAT+GMR\n" in log, log
    assert "\tRX\t温度 23.5\n" in log and "\tRX\tOK\n" in log, log
    assert "AT+SENSOR?" not in log, log
    print("Verified native UTF-8 input and log export")
    click(138, 74)
    key("ctrl+shift+c")
    received = clipboard().splitlines()
    assert len(received) == 2 and all("\tRX\t" in line for line in received), received
    # The log text starts after the timestamp and direction columns. Drag in both directions.
    for start, end in [((215, 125), (405, 155)), ((405, 155), (215, 125))]:
        xdo("mousemove", "--window", window, *start, "mousedown", 1)
        time.sleep(0.1)
        xdo("mousemove", "--window", window, *end)
        time.sleep(0.1)
        xdo("mouseup", 1)
        key("ctrl+c")
        copied = clipboard()
        assert copied == "温度 23.5\nOK", copied
    key("Escape")
    print("Verified forward and reverse text dragging across ANSI-styled RX rows")
    click(56, 74)
    key("ctrl+f")
    xdo("type", "--delay", 50, "OK")
    key("Return")
    key("ctrl+shift+c")
    filtered = clipboard().splitlines()
    assert len(filtered) == 1 and filtered[0].endswith("\tRX\tOK"), filtered
    key("Escape")
    # Recall the text preset so this send checks both the draft and its CRLF setting.
    click(width - 150, first)
    click(260, height - 147)
    key("ctrl+a")
    xdo("type", "--delay", 50, "ATI")
    key("ctrl+shift+m")
    key("ctrl+shift+m")
    key("ctrl+Return")
    read_exact(master, b"ATI\r\n")
    # The HEX preset has no ending: the same payload must now be exactly three bytes.
    click(width - 150, first + row)
    click(260, height - 147)
    key("ctrl+a")
    xdo("type", "--delay", 50, "41 54 49")
    key("ctrl+Return")
    read_exact(master, b"ATI")
    print("Verified RX filter, search, filtered copy, fold, restore and text/HEX keyboard send")
    key("ctrl+shift+d")
    key("ctrl+Return")
    assert not select.select([master], [], [], 0.5)[0], "wrote to the PTY after disconnect"
    assert app.poll() is None


with tempfile.TemporaryDirectory() as home:
    profile = Path(home) / ".serial-gpui"
    profile.mkdir()
    commands = [
        {"name": "Version", "text": "AT+GMR", "format": "Utf8", "ending": "CrLf"},
        {"name": "Binary", "text": "AA 55 01 00 FE", "format": "Hex", "ending": "None"},
    ]
    (profile / "commands.json").write_text(json.dumps(commands), encoding="utf-8")
    master, slave = pty.openpty()
    app = subprocess.Popen(["target/release/baud"], env={**os.environ, "HOME": home})
    try:
        exercise(app, master, os.ttyname(slave))
    except Exception:
        Path("output").mkdir(exist_ok=True)
        subprocess.run(["import", "-window", "root", "output/linux-failure.png"], timeout=10)
        raise
    finally:
        app.terminate()
        app.wait(timeout=10)
        os.close(master)
        os.close(slave)
