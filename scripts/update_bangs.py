"""Refreshes shell/src/bangs.json from DuckDuckGo's bang list.

Keeps only web searches with a query slot, written as %s, and drops any entry
with a quote or backslash so the app can read its strings without copying.
Run: python scripts/update_bangs.py
"""
import json
import pathlib
import urllib.request

SOURCE = "https://duckduckgo.com/bang.js"
TARGET = pathlib.Path(__file__).resolve().parent.parent / "shell" / "src" / "bangs.json"


def trim(bangs):
    bad = '"' + chr(92)
    rows, seen = [], set()
    for bang in bangs:
        trigger, name, domain, url = bang["t"], bang["s"], bang["d"], bang["u"]
        if not url.startswith(("http://", "https://")) or "{{{s}}}" not in url or "%s" in url:
            continue
        fields = (trigger, name, domain, url)
        if any(c in bad or ord(c) < 32 for field in fields for c in field):
            continue
        if not trigger or " " in trigger or trigger.lower() in seen:
            continue
        seen.add(trigger.lower())
        rows.append([trigger, name, domain, url.replace("{{{s}}}", "%s").replace(" ", "%20")])
    return rows


def main():
    request = urllib.request.Request(SOURCE, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request) as response:
        rows = trim(json.load(response))
    lines = (json.dumps(row, ensure_ascii=False, separators=(",", ":")) for row in rows)
    TARGET.write_text("[\n" + ",\n".join(lines) + "\n]\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} bangs written to {TARGET}")


if __name__ == "__main__":
    main()
