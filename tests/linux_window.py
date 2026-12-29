"""Run inside the CI Xvfb display. Drive the release binary and the master side of a PTY."""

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
    window = xdo("search", "--sync", "--onlyvisible", "--pid", app.pid, "--name", "^Serial GPUI$").splitlines()[0]
    xdo("windowfocus", "--sync", window)
    time.sleep(1)
    geometry = dict(line.split("=") for line in xdo("getwindowgeometry", "--shell", window).splitlines())
    width = int(geometry["WIDTH"])

    def click(x, y):
        xdo("mousemove", "--window", window, x, y, "click", 1)
        time.sleep(0.25)

    click(111, 166)
    xdo("key", "ctrl+a")
    xdo("type", "--delay", 60, path)
    click(145, 418)
    time.sleep(0.5)
    click(260, 608)
    read_exact(master, b"AT+GMR\r\n")
    os.write(master, "温度 23.5\r\nOK\r\n".encode())
    time.sleep(0.4)
    click(260, 654)
    read_exact(master, bytes.fromhex("aa 55 01 00 fe"))
    click(width - 110, 98)
    log = subprocess.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=5).decode()
    assert "\tTX\tAT+GMR\n" in log, log
    assert "\tRX\t温度 23.5\n" in log and "\tRX\tOK\n" in log, log
    print("Verified native UTF-8 input and log export")
    click(152, 418)
    assert app.poll() is None


with tempfile.TemporaryDirectory() as home:
    master, slave = pty.openpty()
    app = subprocess.Popen(["target/release/serial-gpui"], env={**os.environ, "HOME": home})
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
