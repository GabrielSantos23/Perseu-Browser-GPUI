#!/bin/bash
# Draws og/og.html with Chrome and saves it where the site serves it from.
# From website/: sh og/render.sh [out.png]
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-public/og.png}"
port=4398
# Chrome, where the Mac keeps it and then where Windows does.
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
[ -x "$CHROME" ] || CHROME="/c/Program Files/Google/Chrome/Application/chrome.exe"
# Python, as the Mac names it and as Windows does.
python3 -m http.server --version >/dev/null 2>&1 && PY=python3 || PY=python
"$PY" -m http.server "$port" --bind 127.0.0.1 >/dev/null 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null' EXIT
curl -s -o /dev/null --retry 20 --retry-delay 1 --retry-connrefused "http://127.0.0.1:$port/og/og.html"
"$CHROME" --headless=new --disable-gpu \
  --hide-scrollbars --force-device-scale-factor=1 --window-size=1200,630 \
  --virtual-time-budget=4000 --screenshot="$out" "http://127.0.0.1:$port/og/og.html" >/dev/null 2>&1
echo "$out"
