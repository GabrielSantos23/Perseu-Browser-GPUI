#!/usr/bin/env bash
# uBO Lite, the ad blocker that comes with the shell (shell/src/ext.rs `bundled_dir`), as Helium brings uBlock Origin:
# the release pinned in shell/ubol.json from github.com/uBlockOrigin/uBOL-home, checked against its sha256 and unpacked
# to the folder given (extensions/ubol beside the exe). Bump both values in shell/ubol.json to move to a newer one.
set -euo pipefail
dest=${1:?usage: scripts/fetch-ubol.sh <folder>}
pin="$(cd "$(dirname "$0")/.." && pwd)/shell/ubol.json"
version=$(python -c "import json,sys;print(json.load(open(sys.argv[1]))['version'])" "$pin")
sha=$(python -c "import json,sys;print(json.load(open(sys.argv[1]))['sha256'])" "$pin")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 -o "$tmp/ubol.zip" "https://github.com/uBlockOrigin/uBOL-home/releases/download/$version/uBOLite_$version.chromium.zip"
echo "$sha  $tmp/ubol.zip" | sha256sum -c --quiet -
rm -rf "$dest"
mkdir -p "$dest"
python -m zipfile -e "$tmp/ubol.zip" "$dest"
echo "uBO Lite $version in $dest"
