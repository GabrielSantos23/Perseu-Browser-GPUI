# Perseus

A Chromium browser for Windows: Rust and CEF in `shell/`, its interface in Luau (`shell/ui`) drawn by zgx.
README.md has the map of the folders and how to install what the build needs.

## The fast way round

| To | Run |
|---|---|
| test the interface, in a second and without compiling | `zgx test shell/ui` (zgx 0.4.1, as in `shell/Cargo.lock`) |
| test everything | `cargo test --locked` in `shell/`, `python -m unittest discover -s scripts -p "test_*.py"` |
| see a change | `cargo build` in `shell/`, then `python scripts/agent.py open` |
| know what a click did | `python scripts/agent.py log NAME`: presses, focus, panels, drags, host actions, errors |
| drag out of the window for real | `python scripts/agent.py drag NAME '"sample.txt"' folder --click '"Downloads"'` |
| end it and delete its profile | `python scripts/agent.py close NAME` |

- A `.luau` file needs no build: the open window follows it as it is saved.
- `agent.py open` prints a pid: the `perseus-ui` tools take it as `app`. For what is in a page, start with
  `PERSEUS_DEBUG_PORT` set and use its DevTools.
- `zgx test` alone prints `no host action named …` and passes: there is no host there. `cargo test` is stricter, any
  script error fails it.
- The devtools' own click and drag skip Windows: they show what the interface does, not what a hand does. A popup is
  a window of its own, and its input takes another path (`Event::Popup` in `zgx-desktop/src/application.rs`).

## Mind

- `shell/zgx-desktop` and `shell/zgx-gpu` are copies of zgx's crates. A change there also goes in the `.patch` file
  beside them, which is what gets applied again when zgx is updated.
- A new `ui.invoke("name")` needs its action registered in `shell/src/zgx_host.rs` or a file of `zgx_host/`.
- Text on the screen is English in the code and Portuguese in `shell/src/l10n_pt.json`.
- Other sessions edit this checkout at the same time: undo your own lines, never `git checkout` a file, and commit
  only the files you changed. Leave Perseus processes and profiles that aren't `agent-*` alone.
- A push to `main` publishes the website, and a `v*` tag publishes a release.
- `docs/` is mostly about the app that came before `shell/`.
