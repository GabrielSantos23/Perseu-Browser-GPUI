#!/usr/bin/env python3
"""Measures GPU use on Windows, Perseus against Chrome or Edge, for one
fixed script of everyday browsing:

    python scripts/gpu_bench.py perseus --exe target/release-bundle/Perseus/perseus.exe
    python scripts/gpu_bench.py chrome
    python scripts/gpu_bench.py edge

Each run starts the browser on a profile folder made for it and deleted after,
maximized, with ten tabs open, then goes through these phases:

    idle     a static page left alone, the pointer resting on it
    hover    the pointer moving over an article's text and links
    scroll   the mouse wheel down and up a long article
    tabs     Ctrl+PageDown through the ten tabs, one a second
    video    a YouTube video playing (1080p asked for; the result says what it got)

The input is real (SendInput): it takes over the mouse and keyboard for about
six minutes, so leave the machine alone while it runs. Pages are loaded and
the video started over the DevTools protocol, the same way in every browser.

What is sampled, once a second, for every process of the browser and for
dwm.exe (which composes the screen, and is where a browser's composition cost
lands): the GPU's 3D and video-decode engine utilization and dedicated GPU
memory, from Windows' own `GPU Engine` and `GPU Process Memory` counters,
the ones Task Manager reads. Processes are grouped as browser, gpu (Chromium's
GPU process), renderer and other. Perseus is also started with
RUST_LOG=perf=debug, and its once-a-second counters (`gpui_cef::perf`) are
averaged per phase too.

Standard library only. Results go to --out as results.json and a summary.
"""

from __future__ import annotations

import argparse
import base64
import ctypes
import ctypes.wintypes as wt
import json
import os
import re
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

STATIC = "https://en.wikipedia.org/wiki/Special:Version"
ARTICLE = "https://en.wikipedia.org/wiki/Moon"
VIDEO = "https://www.youtube.com/watch?v=LXb3EKWsInQ"
VK_T = 0x54
TABS = [
    "https://en.wikipedia.org/wiki/Orbit",
    "https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html",
    "https://docs.astro.build/en/getting-started/",
    "https://practicaltypography.com/",
    "https://xkcd.com/",
    "https://lobste.rs/",
    "https://vite.dev/",
    "https://css-tricks.com/snippets/css/complete-guide-grid/",
    "https://news.ycombinator.com/",
    "https://developer.mozilla.org/en-US/docs/Web/CSS/grid",
]

PHASES = {"idle": 60, "hover": 30, "scroll": 40, "tabs": 25, "video": 60}

CHROME = r"C:\Program Files\Google\Chrome\Application\chrome.exe"
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"

# ---------------------------------------------------------------- input

user32 = ctypes.WinDLL("user32", use_last_error=True)
try:
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except OSError:
    pass

MOUSEEVENTF_WHEEL = 0x0800
KEYEVENTF_KEYUP = 0x0002
VK_CONTROL, VK_NEXT, VK_MENU = 0x11, 0x22, 0x12
SW_MAXIMIZE = 3


def key(vk, up=False):
    user32.keybd_event(vk, 0, KEYEVENTF_KEYUP if up else 0, 0)


def chord(*vks):
    for vk in vks:
        key(vk)
    time.sleep(0.03)
    for vk in reversed(vks):
        key(vk, up=True)


def wheel(notches):
    user32.mouse_event(MOUSEEVENTF_WHEEL, 0, 0, ctypes.c_int(-120 * notches).value & 0xFFFFFFFF, 0)


class CURSORINFO(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("flags", wt.DWORD), ("hCursor", wt.HANDLE), ("pt", wt.POINT)]


user32.LoadCursorW.restype = wt.HANDLE
HAND = user32.LoadCursorW(None, ctypes.c_void_p(32649))  # IDC_HAND


def cursor():
    info = CURSORINFO(cbSize=ctypes.sizeof(CURSORINFO))
    user32.GetCursorInfo(ctypes.byref(info))
    return info.hCursor


def move(x, y):
    user32.SetCursorPos(int(x), int(y))


def windows_of(pids):
    """Visible top-level windows of these processes, biggest first."""
    found = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(hwnd, _):
        pid = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        if pid.value in pids and user32.IsWindowVisible(hwnd):
            rect = wt.RECT()
            user32.GetWindowRect(hwnd, ctypes.byref(rect))
            area = (rect.right - rect.left) * (rect.bottom - rect.top)
            if rect.right - rect.left >= 400 and rect.bottom - rect.top >= 300:
                found.append((area, hwnd))
        return True

    user32.EnumWindows(each, 0)
    return [hwnd for _, hwnd in sorted(found, reverse=True)]


def bring_up(hwnd):
    user32.ShowWindow(hwnd, SW_MAXIMIZE)
    # Windows only lets a process that just had input take the foreground.
    chord(VK_MENU)
    user32.SetForegroundWindow(hwnd)
    time.sleep(0.5)
    rect = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(rect))
    return rect


# ---------------------------------------------------------------- DevTools


class Cdp:
    """Just enough of a WebSocket client to send DevTools commands."""

    def __init__(self, ws_url):
        host, path = re.match(r"ws://([^/]+)(/.*)", ws_url).groups()
        name, port = host.split(":")
        self.sock = socket.create_connection((name, int(port)), timeout=15)
        key_ = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall(
            (
                f"GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\n"
                f"Connection: Upgrade\r\nSec-WebSocket-Key: {key_}\r\n"
                "Sec-WebSocket-Version: 13\r\n\r\n"
            ).encode()
        )
        reply = b""
        while b"\r\n\r\n" not in reply:
            reply += self.sock.recv(4096)
        if b" 101 " not in reply.split(b"\r\n")[0]:
            raise RuntimeError(reply[:200])
        self.buffer = reply.split(b"\r\n\r\n", 1)[1]
        self.next_id = 0

    def _read(self, n):
        while len(self.buffer) < n:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise ConnectionError("DevTools closed")
            self.buffer += chunk
        data, self.buffer = self.buffer[:n], self.buffer[n:]
        return data

    def _frame(self):
        head = self._read(2)
        length = head[1] & 0x7F
        if length == 126:
            length = int.from_bytes(self._read(2), "big")
        elif length == 127:
            length = int.from_bytes(self._read(8), "big")
        return head[0] & 0x0F, self._read(length)

    def call(self, method, params=None, timeout=15):
        self.next_id += 1
        payload = json.dumps({"id": self.next_id, "method": method, "params": params or {}}).encode()
        mask = os.urandom(4)
        header = bytes([0x81])
        if len(payload) < 126:
            header += bytes([0x80 | len(payload)])
        elif len(payload) < 65536:
            header += bytes([0x80 | 126]) + len(payload).to_bytes(2, "big")
        else:
            header += bytes([0x80 | 127]) + len(payload).to_bytes(8, "big")
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.sock.sendall(header + mask + masked)
        deadline = time.time() + timeout
        while time.time() < deadline:
            opcode, data = self._frame()
            if opcode != 1:
                continue
            message = json.loads(data)
            if message.get("id") == self.next_id:
                if "error" in message:
                    raise RuntimeError(message["error"])
                return message.get("result", {})
        raise TimeoutError(method)

    def eval(self, expression, gesture=False, timeout=15):
        self.sock.settimeout(timeout + 5)
        result = self.call(
            "Runtime.evaluate",
            {"expression": expression, "returnByValue": True, "awaitPromise": True, "userGesture": gesture},
            timeout=timeout,
        )
        return result.get("result", {}).get("value")

    def close(self):
        self.sock.close()


def targets(port):
    with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=5) as reply:
        return json.load(reply)


def front_page(port):
    """The page target showing in the window's front tab."""
    for target in targets(port):
        if target.get("type") != "page" or not target.get("url", "").startswith("http"):
            continue
        try:
            cdp = Cdp(target["webSocketDebuggerUrl"])
            if cdp.eval("document.visibilityState") == "visible":
                return cdp
            cdp.close()
        except Exception:
            pass
    return None


def navigate(port, url, settle):
    cdp = front_page(port)
    if not cdp:
        raise RuntimeError("no page is showing")
    cdp.call("Page.navigate", {"url": url})
    deadline = time.time() + 20
    while time.time() < deadline:
        time.sleep(0.5)
        try:
            if cdp.eval("document.readyState") == "complete" and url.split("?")[0] in cdp.eval("location.href"):
                break
        except Exception:
            pass
    time.sleep(settle)
    return cdp


# ---------------------------------------------------------------- sampling

SAMPLER = r"""
$names = "Name='dwm.exe' or Name='{exe}' or Name='{helper}'"
while ($true) {
  $t = [DateTimeOffset]::Now.ToUnixTimeMilliseconds()
  foreach ($p in Get-CimInstance Win32_Process -Filter $names) {
    "P`t$t`t$($p.ProcessId)`t$($p.ParentProcessId)`t$($p.Name)`t$($p.CommandLine)"
  }
  $s = (Get-Counter -Counter '\GPU Engine(*)\Utilization Percentage','\GPU Process Memory(*)\Dedicated Usage' -ErrorAction SilentlyContinue).CounterSamples
  $t = [DateTimeOffset]::Now.ToUnixTimeMilliseconds()
  foreach ($x in $s) { if ($x.CookedValue -gt 0) { "C`t$t`t$($x.InstanceName)`t$($x.Path)`t$($x.CookedValue)" } }
  [Console]::Out.Flush()
}
"""


class Sampler:
    def __init__(self, exe, helper):
        script = SAMPLER.replace("{exe}", exe).replace("{helper}", helper)
        self.process = subprocess.Popen(
            ["powershell", "-NoProfile", "-Command", script],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        self.processes = {}  # pid -> (parent, name, command line)
        self.samples = []  # (t, pid, kind, value)
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.process.stdout:
            parts = line.rstrip("\n").split("\t")
            if parts[0] == "P" and len(parts) >= 6:
                self.processes[int(parts[2])] = (int(parts[3]), parts[4], parts[5])
            elif parts[0] == "C" and len(parts) >= 5:
                t, instance, path, value = int(parts[1]) / 1000, parts[2], parts[3], float(parts[4])
                pid = re.match(r"pid_(\d+)_", instance)
                if not pid:
                    continue
                if "utilization" in path.lower():
                    engine = re.search(r"engtype_(.+)$", instance)
                    kind = engine.group(1).strip() if engine else "?"
                else:
                    kind = "mem"
                self.samples.append((t, int(pid.group(1)), kind, value))

    def stop(self):
        self.process.kill()


def browser_root(launched, exe_name):
    """The browser process: the one started, or the copy of itself it
    started in its place (Perseus relaunches itself and the first one exits)."""
    listing = subprocess.run(
        ["powershell", "-NoProfile", "-Command",
         f"Get-CimInstance Win32_Process -Filter \"Name='{exe_name}'\" | "
         "% { \"$($_.ProcessId)`t$($_.ParentProcessId)`t$($_.CommandLine)\" }"],
        capture_output=True, text=True, errors="replace",
    ).stdout
    children = {}
    for line in listing.splitlines():
        parts = line.split("	")
        if len(parts) == 3 and "--type=" not in parts[2]:
            children.setdefault(int(parts[1]), []).append(int(parts[0]))
    root = launched
    while children.get(root):
        root = children[root][0]
    return root


def group_of(pid, root, processes):
    """Which part of the browser a process is, or None if it is not one."""
    if pid not in processes:
        return None
    parent, name, command = processes[pid]
    if name.lower() == "dwm.exe":
        return "dwm"
    seen, at = set(), pid
    while at != root:
        if at in seen or at not in processes:
            return None
        seen.add(at)
        at = processes[at][0]
    kind = re.search(r"--type=([\w-]+)", command or "")
    if not kind:
        return "browser"
    return {"gpu-process": "gpu", "renderer": "renderer"}.get(kind.group(1), "other")


def summarize(sampler, root, phases):
    out = {}
    for name, (start, end) in phases.items():
        per_second = {}  # second -> group -> kind -> value
        for t, pid, kind, value in sampler.samples:
            if not start <= t <= end:
                continue
            group = group_of(pid, root, sampler.processes)
            if not group:
                continue
            second = per_second.setdefault(round(t), {})
            cell = second.setdefault(group, {})
            # Instance names come lowercased; AMD calls its decoder "video codec".
            label = "3d" if kind == "3d" else "mem" if kind == "mem" else "decode" if "video" in kind else None
            if label:
                cell[label] = cell.get(label, 0) + value
        groups = {}
        for second in per_second.values():
            for group, cell in second.items():
                for label, value in cell.items():
                    groups.setdefault(group, {}).setdefault(label, []).append(value)
        seconds = max(len(per_second), 1)
        summary = {}
        for group, labels in groups.items():
            row = {}
            for label, values in labels.items():
                values = values + [0] * (seconds - len(values)) if label != "mem" else values
                if label == "mem":
                    row["mem_mb"] = round(statistics.mean(values) / 2**20)
                else:
                    ordered = sorted(values)
                    row[f"{label}_mean"] = round(statistics.mean(values), 1)
                    row[f"{label}_p95"] = round(ordered[int(0.95 * (len(ordered) - 1))], 1)
            summary[group] = row
        # Everything this browser does, not counting dwm.
        own = [g for g in summary if g != "dwm"]
        summary["total"] = {
            "3d_mean": round(sum(summary[g].get("3d_mean", 0) for g in own), 1),
            "decode_mean": round(sum(summary[g].get("decode_mean", 0) for g in own), 1),
            "mem_mb": sum(summary[g].get("mem_mb", 0) for g in own),
        }
        out[name] = summary
    return out


# ---------------------------------------------------------------- perf log


class PerfLog:
    """Perseus's once-a-second counters, read from its stderr."""

    def __init__(self, stream, raw_path):
        self.lines = []  # (t, {counter: value})
        self.raw = open(raw_path, "w", encoding="utf-8")
        threading.Thread(target=self._read, args=(stream,), daemon=True).start()

    def _read(self, stream):
        for line in stream:
            self.raw.write(line)
            if "per second:" in line:
                counts = {}
                for name, value in re.findall(r"([\w :]+?)=([\d.]+)", line.split("per second:", 1)[1]):
                    counts[name.strip()] = float(value)
                self.lines.append((time.time(), counts))

    def summarize(self, phases):
        out = {}
        for name, (start, end) in phases.items():
            rows = [counts for t, counts in self.lines if start <= t <= end]
            keys = sorted({k for row in rows for k in row})
            out[name] = {k: round(sum(row.get(k, 0) for row in rows) / max(len(rows), 1), 1) for k in keys}
        return out


# ---------------------------------------------------------------- run


class _Skip(Exception):
    """No video phase asked for: straight to the results."""


def run(args):
    scratch = Path(tempfile.mkdtemp(prefix="gpu-bench-"))
    port = 9333
    env = dict(os.environ)
    if args.browser == "perseus":
        exe = str(Path(args.exe).resolve())
        local = scratch / "local"
        profile = local / "Perseus" / "User Data"
        profile.mkdir(parents=True)
        # No welcome page and no question about usage counts.
        (profile / "settings.json").write_text(json.dumps({"version": 1, "onboarded": True, "usage_counts": False}))
        env.update(
            LOCALAPPDATA=str(local),
            ORBIT_DEBUG_PORT=str(port),
            RUST_LOG="warn,orbit_browser=info,gpui_cef=info,perf=debug",
        )
        if args.osr:
            env["ORBIT_OSR"] = "1"
        command = [exe, *args.arg, *TABS]
        helper = "perseus_helper.exe"
    else:
        exe = args.exe or (CHROME if args.browser == "chrome" else EDGE)
        command = [
            exe,
            f"--user-data-dir={scratch}",
            f"--remote-debugging-port={port}",
            "--no-first-run",
            "--no-default-browser-check",
            "--new-window",
            *args.arg,
            *TABS,
        ]
        helper = Path(exe).name
    exe_name = Path(exe).name

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    print(f"{args.browser}: starting, profile in {scratch}")
    browser = subprocess.Popen(command, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, errors="replace")
    perf = PerfLog(browser.stderr, out / f"{args.browser}-stderr.log")
    sampler = Sampler(exe_name, helper)
    phases = {}
    notes = {}
    root = browser.pid
    try:
        hwnd = None
        root = browser.pid
        deadline = time.time() + 60
        while time.time() < deadline and not hwnd:
            time.sleep(1)
            root = browser_root(browser.pid, exe_name)
            found = windows_of({root})
            hwnd = found[0] if found else None
        if not hwnd:
            raise RuntimeError("no window came up")
        rect = bring_up(hwnd)
        print("  waiting for the tabs to load")
        time.sleep(args.load_wait)
        rect = bring_up(hwnd)
        center = ((rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2 + 60)

        def phase(name, body):
            print(f"  {name} ({PHASES[name]}s)")
            start = time.time()
            body(start + PHASES[name])
            phases[name] = (start, time.time())

        def rest(until):
            while time.time() < until:
                time.sleep(0.2)

        want = set(args.phases.split(","))
        if "idle" in want:
            navigate(port, STATIC, settle=10).close()
            move(*center)
            phase("idle", rest)

        if want & {"hover", "scroll"}:
            navigate(port, ARTICLE, settle=5).close()

        def hover(until):
            # Over the article's text and links, a sweep every couple of seconds.
            x0, x1 = rect.left + (rect.right - rect.left) // 4, rect.right - (rect.right - rect.left) // 4
            y0, y1 = rect.top + 250, rect.bottom - 100
            step = hands = 0
            while time.time() < until:
                step += 1
                move(x0 + (step * 37) % (x1 - x0), y0 + (step * 23) % (y1 - y0))
                time.sleep(1 / 60)
                hands += cursor() == HAND
            # Over links the page's cursor must still show: none at all means it broke.
            print(f"    hand cursor in {hands} of {step} samples")

        if "hover" in want:
            move(*center)
            phase("hover", hover)

        def scroll(until):
            move(*center)
            direction = 1
            turn = time.time() + 8
            while time.time() < until:
                wheel(direction)
                time.sleep(0.05)
                if time.time() > turn:
                    direction, turn = -direction, time.time() + 8

        if "scroll" in want:
            phase("scroll", scroll)

        def tabs(until):
            move(*center)
            while time.time() < until:
                chord(VK_CONTROL, VK_NEXT)
                time.sleep(1)

        if "tabs" in want:
            phase("tabs", tabs)

        if "video" not in want:
            raise _Skip()
        cdp = navigate(port, VIDEO, settle=4)
        # Any ad first: skipped where it can be, waited out where not.
        cdp.eval(
            """(async () => {
                const video = () => document.querySelector('video');
                for (let i = 0; i < 6 && video() && video().paused; i++) {
                    video().play().catch(() => {});
                    await new Promise(r => setTimeout(r, 500));
                }
                for (let i = 0; i < 90 && document.querySelector('.ad-showing'); i++) {
                    document.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button-modern')?.click();
                    await new Promise(r => setTimeout(r, 1000));
                }
            })()""",
            gesture=True,
            timeout=100,
        )
        # Theater mode: a player as wide as the window, as someone watching would have.
        move(*center)
        chord(VK_T)
        notes["video"] = cdp.eval(
            """(async () => {
                const player = document.getElementById('movie_player');
                try { player.setPlaybackQualityRange('hd1080', 'hd1080'); } catch (e) {}
                const video = document.querySelector('video');
                if (video.paused) video.play().catch(() => {});
                await new Promise(r => setTimeout(r, 6000));
                return `${player.getPlaybackQuality?.()} ${video.videoWidth}x${video.videoHeight}`;
            })()""",
            gesture=True,
        )
        frames = "document.querySelector('video').getVideoPlaybackQuality()"
        before = cdp.eval(f"(() => {{ const q = {frames}; return [q.totalVideoFrames, q.droppedVideoFrames]; }})()")
        move(rect.right - 40, rect.bottom - 40)
        phase("video", rest)
        after = cdp.eval(f"(() => {{ const q = {frames}; return [q.totalVideoFrames, q.droppedVideoFrames]; }})()")
        seconds = phases["video"][1] - phases["video"][0]
        notes["video"] += (
            f"; {(after[0] - before[0]) / seconds:.1f} fps shown, {after[1] - before[1]} dropped"
            f", ad still showing: {cdp.eval("!!document.querySelector('.ad-showing')")}"
        )
        cdp.close()
    except _Skip:
        pass
    finally:
        sampler.stop()
        for pid in {browser.pid, root}:
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(pid)], capture_output=True)
        time.sleep(2)
        shutil.rmtree(scratch, ignore_errors=True)

    result = {
        "browser": args.browser,
        "exe": exe,
        "osr": bool(args.osr),
        "gpu": summarize(sampler, root, phases),
        "perf": perf.summarize(phases) if args.browser == "perseus" else {},
        "notes": notes,
    }
    label = args.label or (args.browser + ("-osr" if args.osr else ""))
    (out / f"{label}.json").write_text(json.dumps(result, indent=2))
    print(json.dumps(result, indent=2))


def main():
    if sys.platform != "win32":
        sys.exit("Windows only")
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("browser", choices=["perseus", "chrome", "edge"])
    parser.add_argument("--exe", help="the browser's executable")
    parser.add_argument("--arg", action="append", default=[], help="a switch for the browser, such as --disable-features=X; repeatable")
    parser.add_argument("--osr", action="store_true", help="Perseus with ORBIT_OSR=1")
    parser.add_argument("--out", default=str(ROOT / "target" / "gpu-bench"))
    parser.add_argument("--label", help="name of the result file")
    parser.add_argument("--phases", default=",".join(PHASES), help="which phases to run, comma-separated")
    parser.add_argument("--load-wait", type=int, default=25, help="seconds for the tabs to load")
    args = parser.parse_args()
    if args.browser == "perseus" and not args.exe:
        args.exe = str(ROOT / "target" / "release-bundle" / "Perseus" / "perseus.exe")
    run(args)


if __name__ == "__main__":
    main()
