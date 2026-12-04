#!/usr/bin/env bash
# Recreates vendor/zed: Zed's repository at the pinned revision, with the
# patches below applied. Orbit Browser builds gpui from there.
#
# patches/gpui-ztracing-stub.patch points Zed's workspace dependency on
# `ztracing` at crates/ztracing-stub. gpui and sum_tree use ztracing, and it
# and its zlog and ztracing_macro are GPL-3.0-or-later. The stub dates from
# when the browser was under MIT OR Apache-2.0 and could not link them; it is
# kept because it is less to build. Ours is a no-op, as theirs is in any build
# without `--cfg ztracing`.
#
# patches/gpui-windows.patch puts gpui's DirectComposition visual behind the
# window's child windows instead of in front of them: each page is CEF's own
# child window of gpui's, and with gpui's visual topmost it drew over every
# page. It offers key presses only to gpui's own windows, where it offered
# them to every window and swallowed those meant for a page. And it adds
# `AsyncApp::is_busy`, so CEF's pump can tell that a message came from a
# loop nested inside a gpui update and wait. It also drops SC_KEYMENU: Alt
# released in a page sent it, and the menu mode it starts froze the app.
# And on Windows it stops gpui presenting every vsync for a second after
# quick input (each mouse move over the window): there presenting renders the
# whole scene again on the GPU, unchanged, and that alone kept moving the
# pointer over the sidebar at about 30% of the GPU.
set -euo pipefail

ZED_REV=ef075910c99ce2c8fd07da4174e7c3bb71513f35
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/vendor/zed"

if [[ -d "$DEST" ]]; then
  echo "vendor/zed already exists; delete it first to recreate it" >&2
  exit 1
fi

mkdir -p "$ROOT/vendor"
git clone --filter=blob:none --no-checkout https://github.com/zed-industries/zed "$DEST"
git -C "$DEST" checkout --quiet "$ZED_REV"
git -C "$DEST" apply "$ROOT/patches/gpui-ztracing-stub.patch"
git -C "$DEST" apply "$ROOT/patches/gpui-windows.patch"
echo "vendor/zed ready at $ZED_REV with the gpui patches applied"
