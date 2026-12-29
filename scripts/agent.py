"""Perseus for an agent to try a change in: a copy of the debug build in a throwaway profile, past its first run.

    python scripts/agent.py open [url]        # opens one (a page with a sample download, unless told), prints its pid
    python scripts/agent.py log NAME [-n 60]  # what it did last: clicks, focus, panels, drags, actions, errors
    python scripts/agent.py drag NAME TARGET page|folder|X,Y [--click '"Downloads"']   # with the real mouse, once the person is away
    python scripts/agent.py close NAME        # ends it, and deletes its profile, log and downloads
    python scripts/agent.py list

`open` builds nothing: `cargo build` in shell/ first. A change to ui/*.luau needs neither, the open window follows it.
The pid is what the perseus-ui tools take as `app`; so does `zgx inspect --app PID`.
"""
import argparse
import ctypes
import json
import os
import pathlib
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEBUG = pathlib.Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "shell" / "target") / "debug"
RUNS = pathlib.Path(tempfile.gettempdir()) / "perseus-agent"
NAME = re.compile(r"agent-[0-9a-f]{4}")
# Frames, dozens a second: what is left of the log is what happened.
NOISE = re.compile(r"^PRESENT [\d.]+ (?!pointer|action|window|popup (show|hide)|native drag|overlay)")
SETTINGS = {"onboarded": 1, "telemetry_asked": 1, "telemetry_usage": 0, "telemetry_crashes": 0, "account_news": 1}


def events(text):
    """The log without its frames and without lint findings."""
    return [line for line in text.splitlines()
            if line.strip() and not NOISE.match(line) and not line.startswith(("warning: ", "zgx lint"))]


def exe(name):
    return DEBUG / f"perseus-{name}.exe"


def profile(name):
    return pathlib.Path(os.environ["LOCALAPPDATA"]) / "Perseus Shell Profiles" / name


def pids(name):
    out = subprocess.run(["tasklist", "/FO", "CSV", "/NH", "/FI", f"IMAGENAME eq {exe(name).name}"],
                         capture_output=True, text=True, errors="replace").stdout
    return {int(row.split('","')[1]) for row in out.splitlines() if row.startswith('"perseus-')}


def inspect(*args):
    return subprocess.run(["zgx", "inspect", *map(str, args)], capture_output=True, text=True, encoding="utf-8", errors="replace")


def serving(name):
    """The pid of its that serves devtools, once one does."""
    listed = {int(n) for n in re.findall(r"^\s*(\d+)", inspect("list").stdout, re.M)}
    return next(iter(listed & pids(name)), None)


def running(name):
    pid = serving(name)
    if not pid:
        sys.exit(f"{name} is not running")
    return pid


def open_one(url):
    built = DEBUG / "perseus-shell.exe"
    if not built.is_file():
        sys.exit(f"no {built}: run `cargo build` in shell/")
    name = f"agent-{secrets.token_hex(2)}"
    run = RUNS / name
    (run / "downloads").mkdir(parents=True)
    (run / f"{name}-folder").mkdir()
    profile(name).mkdir(parents=True)
    settings = {**SETTINGS, "download_dir": run / "downloads"}
    (profile(name) / "settings.txt").write_text("".join(f"{k}={v}\n" for k, v in settings.items()), encoding="utf-8")
    # Its own file, so the next build can replace perseus-shell.exe while this runs, and `close` ends only this one.
    shutil.copy2(built, exe(name))
    # Opened without taking the keyboard from the person.
    env = {**os.environ, "ZGX_INSPECT_SOCKET": "1", "ZGX_PRESENT_LOG": "1", "ZGX_NO_ACTIVATE": "1"}
    with open(run / "log.txt", "wb") as log:
        subprocess.Popen([exe(name), f"--profile={name}", "--open", url or (ROOT / "scripts/testdata/agent.html").as_uri()],
                         env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                         creationflags=subprocess.DETACHED_PROCESS | subprocess.CREATE_NEW_PROCESS_GROUP)
    until = time.time() + 45
    while time.time() < until:
        pid = serving(name)
        if pid and inspect("--app", pid, "find", '"Reload"').returncode == 0:
            print(f"{name}  pid {pid}\nlog {run / 'log.txt'}\ndownloads {run / 'downloads'}")
            return
        time.sleep(0.3)
    print("\n".join(events((run / "log.txt").read_text("utf-8", "replace"))[-20:]))
    close(name)
    sys.exit("it did not open in 45 s")


def close(name):
    subprocess.run(["taskkill", "/F", "/T", "/IM", exe(name).name], capture_output=True)
    # Chromium's helpers let go of the files a moment after they end.
    until = time.time() + 15
    left = [exe(name), profile(name), RUNS / name]
    while left and time.time() < until:
        for path in left:
            if path.is_dir():
                shutil.rmtree(path, ignore_errors=True)
            else:
                try:
                    path.unlink(missing_ok=True)
                except OSError:
                    pass
        left = [path for path in left if path.exists()]
        time.sleep(0.3 if left else 0)
    if left:
        sys.exit("still there: " + ", ".join(map(str, left)))


def away(seconds=20, wait=50):
    """Waits for the person to leave the mouse and keyboard alone: a real drag would fight them for the pointer."""
    class Last(ctypes.Structure):
        _fields_ = [("size", ctypes.c_uint), ("tick", ctypes.c_uint)]
    until = time.time() + wait
    while True:
        last = Last(8, 0)
        ctypes.windll.user32.GetLastInputInfo(ctypes.byref(last))
        if (ctypes.windll.kernel32.GetTickCount() - last.tick) % 2**32 >= seconds * 1000:
            return
        if time.time() > until:
            sys.exit("the person is using the computer: try again later")
        time.sleep(0.5)


def drag(name, target, to, after=None):
    from ctypes import wintypes as w
    user = ctypes.windll.user32
    user.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    user.SetWindowPos.argtypes = [w.HWND, w.HWND] + [ctypes.c_int] * 4 + [w.UINT]
    user.WindowFromPoint.argtypes, user.WindowFromPoint.restype = [w.POINT], w.HWND
    user.ClientToScreen.argtypes = [w.HWND, ctypes.POINTER(w.POINT)]
    user.GetWindowThreadProcessId.argtypes = [w.HWND, ctypes.POINTER(w.DWORD)]
    user.GetDpiForWindow.argtypes = [w.HWND]
    pid = running(name)
    folder = RUNS / name / f"{name}-folder"
    if to == "folder":
        subprocess.Popen(["explorer", str(folder)])
        time.sleep(2)
    away()

    def text(get, window):
        out = ctypes.create_unicode_buffer(300)
        get(window, out, 300)
        return out.value

    def owner(window):
        out = w.DWORD()
        user.GetWindowThreadProcessId(window, ctypes.byref(out))
        return out.value

    page = None

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def main_window(window, _):
        nonlocal page
        if user.IsWindowVisible(window) and owner(window) == pid and text(user.GetClassNameW, window) == "Window Class":
            page = page or window
        return True

    user.EnumWindows(main_window, 0)
    if not page:
        sys.exit("its window is not on the screen")
    # At the left meanwhile, wherever the person put it: the folder goes at the right.
    was = w.RECT()
    user.GetWindowRect(page, ctypes.byref(was))
    room = user.GetSystemMetrics(0) - 600
    user.SetWindowPos(page, None, 0, 40, min(was.right - was.left, room), was.bottom - was.top, 0x14)
    time.sleep(0.5)
    # Only now: a panel closes by itself when the pointer or the focus goes elsewhere.
    if after:
        inspect("--app", pid, "click", after)
        time.sleep(0.8)
    found = inspect("--app", pid, "find", target)
    box = re.search(r" (-?\d+),(-?\d+) (\d+)x(\d+)", found.stdout)
    if not box:
        sys.exit(found.stderr or found.stdout)
    x, y, width, height = map(int, box.groups())
    log = RUNS / name / "log.txt"
    before = log.stat().st_size

    def logged():
        with open(log, "rb") as f:
            f.seek(before)
            return [line for line in events(f.read().decode("utf-8", "replace")) if re.search(r" pointer | drag |panick", line)]

    popups, explorer = [], None

    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def each(window, _):
        nonlocal explorer
        if user.IsWindowVisible(window):
            kind = text(user.GetClassNameW, window)
            if owner(window) == pid and kind == "ZgxPopup":
                popups.append(window)
            elif to == "folder" and kind == "CabinetWClass" and text(user.GetWindowTextW, window).startswith(folder.name):
                explorer = window
        return True

    user.EnumWindows(each, 0)
    if to == "folder" and not explorer:
        sys.exit("the folder's window did not open")
    origin, keep = w.POINT(), w.POINT()
    user.ClientToScreen(page, ctypes.byref(origin))
    user.GetCursorPos(ctypes.byref(keep))
    scale = user.GetDpiForWindow(page) / 96
    start = (int(origin.x + (x + min(width / 2, 60)) * scale), int(origin.y + (y + height / 2) * scale))
    view = w.RECT()
    user.GetWindowRect(page, ctypes.byref(view))
    # Above whatever covers them, without taking the keyboard; put back at the end.
    raised = [page, *popups] + ([explorer] if explorer else [])
    for window in raised:
        user.SetWindowPos(window, w.HWND(-1), 0, 0, 0, 0, 0x13)
    try:
        if to == "page":
            end = (view.right - (view.right - view.left) // 4, view.top + (view.bottom - view.top) // 3)
        elif to == "folder":
            screen = user.GetSystemMetrics(0)
            user.SetWindowPos(explorer, w.HWND(-1), screen - 560, 200, 540, 520, 0x10)
            end = (screen - 120, 520)
        else:
            end = tuple(map(int, to.split(",")))
        time.sleep(0.4)
        if owner(user.WindowFromPoint(w.POINT(*start))) != pid:
            sys.exit("something covers what is dragged")
        user.SetCursorPos(*start)
        time.sleep(0.2)
        user.mouse_event(2, 0, 0, 0, 0)
        try:
            for i in range(1, 31):
                user.SetCursorPos(*(a + (b - a) * i // 30 for a, b in zip(start, end)))
                user.mouse_event(1, 0, 0, 0, 0)
                time.sleep(0.02)
            # A busy computer follows late: hold until the drag left the window, moving, as a hand does.
            until = time.time() + 5
            while time.time() < until and not any("native drag begin" in line for line in logged()):
                user.mouse_event(1, 1, 0, 0, 0)
                time.sleep(0.05)
                user.SetCursorPos(*end)
            time.sleep(0.5)
        finally:
            user.mouse_event(4, 0, 0, 0, 0)
        time.sleep(1)
    finally:
        user.SetCursorPos(keep.x, keep.y)
        for window in raised:
            user.SetWindowPos(window, w.HWND(-2), 0, 0, 0, 0, 0x13)
        user.SetWindowPos(page, None, was.left, was.top, was.right - was.left, was.bottom - was.top, 0x14)
        if explorer:
            user.PostMessageW(w.HWND(explorer), 0x10, 0, 0)
    since = logged()
    print("\n".join(since))
    if not any("native drag begin" in line for line in since):
        sys.exit("no drag began: is its panel open? (--click opens a closed one first, and closes an open one)")
    if to == "folder":
        print("folder:", [f.name for f in folder.iterdir()])
    else:
        state = json.loads(inspect("--app", pid, "--json", "state", "page", "--full").stdout)
        print("page title:", re.search(r'\\?"title\\?": ?\\?"(.*?)\\?"', json.dumps(state)).group(1))


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="do", required=True)
    sub.add_parser("open").add_argument("url", nargs="?")
    sub.add_parser("list")
    named = {do: sub.add_parser(do) for do in ("log", "drag", "close")}
    for one in named.values():
        one.add_argument("name")
    named["log"].add_argument("-n", type=int, default=60)
    named["drag"].add_argument("target")
    named["drag"].add_argument("to", help="page, folder, or X,Y on the screen")
    named["drag"].add_argument("--click", help="a target to click just before, such as the button of the panel it is in")
    args = parser.parse_args()
    # `close` deletes by this name.
    if "name" in args and not NAME.fullmatch(args.name):
        parser.error("NAME is one `open` printed, such as agent-1f2e")
    if args.do == "open":
        open_one(args.url)
    elif args.do == "list":
        for run in sorted(RUNS.glob("agent-*")):
            print(run.name, f"pid {serving(run.name)}" if pids(run.name) else "ended (close it to delete its files)")
    elif args.do == "log":
        print("\n".join(events((RUNS / args.name / "log.txt").read_text("utf-8", "replace"))[-args.n:]))
    elif args.do == "drag":
        drag(args.name, args.target, args.to, args.click)
    else:
        close(args.name)


if __name__ == "__main__":
    main()
