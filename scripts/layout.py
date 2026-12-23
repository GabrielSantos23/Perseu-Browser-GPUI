#!/usr/bin/env python3
"""Lays out what the browser needs beside it: CEF's files, and the notices of what it is built from.

    python scripts/layout.py target/release-bundle/Perseus

CEF comes from CEF_PATH (by default ~/.local/share/cef, where cef-dll-sys downloads it), in the version
shell/Cargo.lock has. .github/workflows/release.yml adds the browser itself.
"""

import json
import os
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-msvc"
RULE, THIN = "=" * 80, "-" * 80
# What isn't a crate: a title, and its license's file.
PARTS = [
    ("gpui-cef (https://github.com/bokuweb/gpui-cef), which Perseus started from", "licenses/gpui-cef/LICENSE-MIT"),
    ("Lucide icons (https://lucide.dev)", "licenses/lucide/LICENSE"),
    ("lucide-animated icons (https://lucide-animated.com)", "licenses/lucide-animated/LICENSE"),
    ("Hugeicons (https://hugeicons.com)", "licenses/hugeicons/LICENSE"),
    ("Tabler Icons (https://tabler.io/icons)", "licenses/tabler/LICENSE"),
    ("Geist (https://github.com/vercel/geist-font)", "shell/assets/Geist-OFL.txt"),
]


def cef_dir(cef_path, lock):
    """The folder with the CEF the lock file pins, under `cef_path`."""
    version = re.search(r'^name = "cef-dll-sys"\nversion = "[^"+]*\+([^"]+)"', lock, re.M).group(1)
    found = cef_path / version / "cef_windows_x86_64"
    if not (found / "libcef.dll").is_file():
        raise SystemExit(f"no CEF {version} in {cef_path}")
    return found


def is_runtime_file(name):
    """Whether a file of CEF's belongs beside the exe: not its import library, build files or bootstraps."""
    return name.lower().endswith((".dll", ".pak", ".dat", ".bin")) or name == "vk_swiftshader_icd.json"


def shipped(metadata, root):
    """The packages `root` is built from, without it: normal dependencies only."""
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    start = next(i for i in metadata["workspace_members"] if packages[i]["name"] == root)
    seen, queue = {start}, [start]
    while queue:
        for dep in nodes[queue.pop()]["deps"]:
            if dep["pkg"] not in seen and any(k["kind"] is None for k in dep["dep_kinds"]):
                seen.add(dep["pkg"])
                queue.append(dep["pkg"])
    return sorted((packages[i] for i in seen - {start}), key=lambda p: (p["name"], p["version"]))


def tidy(text):
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n") + "\n"


def license_texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = {f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE"))}
    if package["license_file"]:
        files.add(folder / package["license_file"])
    return [tidy(f.read_text("utf8", "replace")) for f in sorted(files) if f.is_file()]


def render(version, parts, crates):
    """The whole file. `parts`: (title, text); `crates`: (name and version, license, texts)."""
    out = [f"Third-party notices for Perseus {version}\n\nPerseus is under the GNU General Public License, version 3, and is built on the work\n"
           "below. Chromium, CEF and the projects inside them are credited in CREDITS.html, beside this file.\n"]
    out += [f"\n{RULE}\n{title}\n{RULE}\n\n{tidy(text)}" for title, text in parts]
    out.append(f"\n{RULE}\nRust crates\n{RULE}\n\n" + "".join(f"{label}: {license}\n" for label, license, _ in crates))
    texts = {}  # Each text once, with the crates it is for.
    for label, _, own in crates:
        for text in dict.fromkeys(own):
            texts.setdefault(text, []).append(label)
    out += [f"\n{THIN}\nFor: {', '.join(labels)}\n{THIN}\n\n{text}" for text, labels in texts.items()]
    bare = [f"{label} ({license})" for label, license, own in crates if not own]
    if bare:
        out.append(f"\n{THIN}\nThese come with no license file of their own. Each is under the license named here:\n{THIN}\n\n" + "\n".join(bare) + "\n")
    return "".join(out)


def ffmpeg(cef):
    name = json.loads((cef / "archive.json").read_text())["name"]
    return ("FFmpeg is built into CEF's libcef.dll, under the GNU Lesser General Public License, version 2.1. Its notices\n"
            f"and the license's text are in CREDITS.html. This CEF is {name}.\n"
            "A build with H.264 and AAC comes from https://github.com/GabrielSantos23/perseus-cef, which has what it takes\n"
            "to build libcef.dll again and replace it.")


def main(out):
    lock = (ROOT / "shell/Cargo.lock").read_text("utf8")
    cef = cef_dir(pathlib.Path(os.environ.get("CEF_PATH") or pathlib.Path.home() / ".local/share/cef"), lock)
    out.mkdir(parents=True, exist_ok=True)
    for file in cef.iterdir():
        if file.is_file() and is_runtime_file(file.name):
            shutil.copy2(file, out)
    shutil.copytree(cef / "locales", out / "locales", dirs_exist_ok=True)
    shutil.copy2(cef / "CREDITS.html", out)

    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET],
        cwd=ROOT / "shell", check=True, stdout=subprocess.PIPE).stdout)
    crates = [(f"{p['name']} {p['version']}", p["license"] or "see its license file", license_texts(p))
              for p in shipped(metadata, "perseus-shell")]
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "perseus-shell")
    parts = [(title, (ROOT / file).read_text("utf8")) for title, file in PARTS] + [("FFmpeg (https://ffmpeg.org)", ffmpeg(cef))]
    (out / "THIRD_PARTY_NOTICES.txt").write_text(render(version, parts, crates), "utf8", newline="\n")
    print(f"CEF from {cef}; notices for {len(crates)} crates")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    main(pathlib.Path(sys.argv[1]))
