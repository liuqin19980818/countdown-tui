#!/usr/bin/env python3
"""countdown-tui 端到端冒烟测试：pty 驱动真实 release 二进制走完整流程。

流程：设置 5 秒 → 倒计时 → 结束弹窗（响铃）→ 确认 → 报告 + 剪贴板 → 退出。
运行（Linux/macOS）：
    uv run --with pyte python scripts/e2e_smoke.py
剪贴板：运行前备份、运行后恢复，不破坏系统剪贴板现有内容。
"""
import fcntl
import os
import pty
import re
import select
import shutil
import signal
import struct
import subprocess
import sys
import termios
import time

import pyte

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))
BIN = os.path.join(ROOT, "target", "release", "countdown-tui")
COLS, ROWS = 80, 24
CLIP_BAK = "/tmp/countdown-e2e-clipbak.txt"

results = []


def check(name, ok, detail=""):
    results.append((name, ok, detail))
    print(("PASS  " if ok else "FAIL  ") + name + ("" if ok else f"   <<< {detail}"))


class Tui:
    def __init__(self):
        self.screen = pyte.Screen(COLS, ROWS)
        self.stream = pyte.Stream(self.screen)
        self.raw = b""
        pid, fd = pty.fork()
        if pid == 0:
            os.environ["TERM"] = "xterm-256color"
            # 不设 winsize 的话 ratatui 拿到 0x0 会崩
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
            os.execv(BIN, [BIN])
        self.pid, self.fd = pid, fd
        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
        time.sleep(0.7)
        self.pump()

    def pump(self):
        while True:
            r, _, _ = select.select([self.fd], [], [], 0.25)
            if not r:
                return
            try:
                data = os.read(self.fd, 65536)
            except OSError:
                return
            if not data:
                return
            self.raw += data
            self.stream.feed(data.decode("utf-8", "replace"))

    def send(self, data, wait=0.4):
        os.write(self.fd, data if isinstance(data, bytes) else data.encode())
        time.sleep(wait)
        self.pump()

    def text(self):
        return "\n".join(self.screen.display)

    def wait_text(self, needle, timeout=12.0):
        """轮询直到屏幕出现 needle（倒计时按秒走，需要真等）。"""
        deadline = time.time() + timeout
        while time.time() < deadline:
            if needle in self.text():
                return True
            time.sleep(0.3)
            self.pump()
        return needle in self.text()

    def quit_and_wait(self, key=b"q"):
        self.send(key, wait=0.3)
        for _ in range(30):
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                return os.waitstatus_to_exitcode(status)
            time.sleep(0.1)
        os.kill(self.pid, signal.SIGKILL)
        os.waitpid(self.pid, 0)
        return None

    def close(self):
        try:
            os.close(self.fd)
        except OSError:
            pass
        try:
            os.kill(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
        except (ProcessLookupError, ChildProcessError):
            pass


def clip_read():
    out = subprocess.run(
        ["xclip", "-selection", "clipboard", "-o"],
        capture_output=True,
        timeout=5,
    )
    return out.returncode, out.stdout.decode("utf-8", "replace")


def main():
    if not os.path.isfile(BIN):
        print(f"未找到二进制 {BIN}，先 cargo build --release")
        return 2

    # 备份剪贴板（无主时 xclip -o 非 0，跳过恢复）
    bak_ok = subprocess.run(
        ["xclip", "-selection", "clipboard", "-o"],
        stdout=open(CLIP_BAK, "wb"),
        stderr=subprocess.DEVNULL,
        timeout=5,
    ).returncode == 0

    t = Tui()
    try:
        # 1. 设置页
        check("启动显示设置页", "设置倒计时" in t.text(), t.text()[:200])
        check("帮助含开始键", "Enter 开始" in t.text())

        # 2. 输入 5 秒（Tab×2 到秒字段）并启动
        t.send(b"\t")
        t.send(b"\t")
        t.send(b"5")
        t.send(b"\r")
        time.sleep(0.3)
        t.pump()
        check("进入倒计时界面", "倒计时进行中" in t.text(), t.text()[:300])
        check("显示设定时长 00:00:05", "00:00:05" in t.text())
        check("帮助含取消键", "Esc 取消" in t.text())

        # 3. 等待结束弹窗（5 秒倒计时 + 余量）
        got = t.wait_text("倒计时已结束", timeout=12)
        check("结束弹窗出现", got, t.text()[:300])
        check("弹窗按键提示", "Enter 确认" in t.text())
        check("显示已超时（正计时）", re.search(r"已超时 00:00:\d\d", t.text()) is not None, t.text()[:300])
        check("结束时发出响铃 BEL", b"\x07" in t.raw)

        # 4. 确认 → 报告
        t.send(b"\r")
        time.sleep(0.5)
        t.pump()
        text = t.text()
        check("显示计时报告", "本次计时报告" in text, text[:400])
        check("报告含设定时长", "设定时长: 00:00:05" in text)
        check("报告含超时持续", re.search(r"超时持续: 00:00:\d\d", text) is not None, text[:400])
        check("报告含总用时长", re.search(r"总用时长: 00:00:\d\d", text) is not None, text[:400])
        check("报告含结束时间", re.search(r"结束时间: 20\d\d-\d\d-\d\d \d\d:\d\d:\d\d", text) is not None, text[:400])
        check("剪贴板结果提示", ("复制到剪贴板" in text) or ("复制失败" in text), text[:400])
        check("帮助含重新复制", "c 重新复制" in text)

        # 5. 剪贴板副作用（xclip 首选路径）
        code, content = clip_read()
        check(
            "剪贴板含报告全文",
            code == 0 and "本次计时报告" in content and "总用时长" in content,
            f"code={code} head={content[:80]!r}",
        )

        # 6. 退出 + 终端恢复
        rc = t.quit_and_wait(b"q")
        check("正常退出 code=0", rc == 0, f"rc={rc}")
        check("退出时恢复备用屏幕", b"\x1b[?1049l" in t.raw)
        check("全程无 panic", b"panicked" not in t.raw, t.raw[-200:].decode("utf-8", "replace"))
    finally:
        t.close()
        # 恢复剪贴板
        if bak_ok:
            subprocess.run(
                ["xclip", "-selection", "clipboard", "-i"],
                stdin=open(CLIP_BAK, "rb"),
                timeout=5,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        if os.path.exists(CLIP_BAK):
            os.remove(CLIP_BAK)

    fails = [r for r in results if not r[1]]
    print(f"\n===== {len(results) - len(fails)}/{len(results)} 通过 =====")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
