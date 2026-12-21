"""Starts and dates the website's changelog entries.

    python scripts/changelog.py new [VERSION]
    python scripts/changelog.py date [VERSION] [--on YYYY-MM-DD]

`new` writes website/src/content/changelog/VERSION.md: the sections to fill
in, and in a comment, which the site leaves out, every commit since the
version before it, to write the notes from. VERSION is shell/Cargo.toml's unless
given. The site shows the entry as "Not released yet" until `date` gives it
its release date, today's unless --on says another.

An entry reads best as a line or two on what the version is about, then
short lists under New, Fixed and the like, each item a bolded phrase and a
sentence for someone who uses Perseus, not for whoever wrote the code.
"""

import argparse
import datetime
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
ENTRIES = ROOT / "website" / "src" / "content" / "changelog"


def parts(version):
    return tuple(int(part) if part.isdigit() else 0 for part in version.split("."))


def cargo_version():
    found = re.search(r'^version = "([^"]+)"', (ROOT / "shell/Cargo.toml").read_text(), re.M)
    return found.group(1)


def previous_tag(tags, version):
    """The newest `vX.Y.Z` tag older than `version`, or None."""
    older = [tag for tag in tags if re.fullmatch(r"v\d+(\.\d+)*", tag) and parts(tag[1:]) < parts(version)]
    return max(older, key=lambda tag: parts(tag[1:]), default=None)


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def draft(version, since, commits):
    # "--" would end the comment early.
    listed = "\n".join(f"- {subject.replace('--', '- -')}" for subject in commits) or "- (none)"
    return f"""---
version: "{version}"
title: What this version is about, in a line
---

A sentence or two on what changed, for someone who uses Perseus.

### New

- **A short name for it.** What it does, in a sentence.

### Fixed

- **What went wrong.** That it no longer does.

<!--
Commits since {since or "the first commit"}, to write the notes from. `date` takes this out.
{listed}
-->
"""


def set_date(text, day):
    """`text` with its front matter's date set to `day`, and the commit list
    `new` left in it taken out: the page's source would show it."""
    head, sep, body = text.partition("\n---\n")
    if not sep or not head.startswith("---\n"):
        raise ValueError("no front matter")
    body = re.sub(r"\n*<!--\nCommits since .*?-->\n", "\n", body, flags=re.S)
    lines = [line for line in head.split("\n") if not line.startswith("date:")]
    return "\n".join([*lines, f"date: {day.isoformat()}"]) + sep + body


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=["new", "date"])
    parser.add_argument("version", nargs="?", help="the version, as in Cargo.toml; Cargo.toml's by default")
    parser.add_argument("--on", type=datetime.date.fromisoformat, help="the release date, for date; today by default")
    args = parser.parse_args()
    version = args.version or cargo_version()
    path = ENTRIES / f"{version}.md"
    shown = path.relative_to(ROOT)

    if args.command == "new":
        if path.exists():
            sys.exit(f"{shown} is there already.")
        since = previous_tag(git("tag", "--list", "v*").split(), version)
        log = git("log", "--no-merges", "--format=%s", f"{since}..HEAD" if since else "HEAD")
        path.write_text(draft(version, since, log.splitlines()), encoding="utf-8", newline="\n")
        print(f"Wrote {shown}: give it a title and its notes. It shows as not released yet until `date`.")
    else:
        if not path.exists():
            sys.exit(f"No {shown}: start it with `new`.")
        day = args.on or datetime.date.today()
        path.write_text(set_date(path.read_text(encoding="utf-8"), day), encoding="utf-8", newline="\n")
        print(f"{shown} released on {day.isoformat()}.")


if __name__ == "__main__":
    main()
