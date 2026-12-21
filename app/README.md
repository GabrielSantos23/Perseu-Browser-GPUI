# The gpui build

Perseus as it was up to the shell in `shell/`, which is what releases ship and where work happens. Nothing here is
released any more; the release still builds it to lay out the folder CEF needs (`xtask`). Paths are from the root.

A Windows browser with a Rust + [gpui](https://github.com/zed-industries/zed/tree/main/crates/gpui)
shell over Chromium, embedded through CEF 158. Each page is Chromium's own child
window inside a gpui window, so scrolling, resizing, input and rendering are
Chromium's, and the sidebar and everything around the page are gpui's.

This is the Windows fork of the macOS browser: the macOS-only parts (AppKit,
WebKit pages, Sparkle, signing and notarizing, the Keychain) are gone.

Started from [bokuweb/gpui-cef](https://github.com/bokuweb/gpui-cef) (MIT OR Apache-2.0).
Icons are [Tabler Icons](https://tabler.io/icons) v3.49.0 (MIT, see `app/assets/icons/LICENSE`).

## Run it

Needs Visual Studio's C++ build tools, CMake, Ninja and Python, and Git Bash
for `just` and the vendoring script.

```sh
winget install Kitware.CMake Ninja-build.Ninja Casey.Just
bash scripts/vendor-gpui.sh   # once: the patched gpui in vendor/
just run                      # builds, assembles target/bundle/Perseus, starts it
```

| | Why | How |
|---|---|---|
| cmake, ninja | building `libcef_dll_wrapper` | `winget install Kitware.CMake Ninja-build.Ninja` |
| gpui | a patched copy of Zed in `vendor/`, not in git | `scripts/vendor-gpui.sh` |
| Rust | the version in `rust-toolchain.toml`; the vendored gpui needs a recent one | `rustup` picks it up |
| CEF binaries (~300MB) | downloaded into `$CEF_PATH` (default `~/.local/share/cef`) by `cef-dll-sys` on the first build | automatic |

**Run it from its folder.** CEF wants `libcef.dll`, its `.pak` files,
`icudtl.dat` and `locales\` beside the executable, and runs its child
processes as `perseus.exe` again, with `--type=`. `cargo run -p xtask`
lays that folder out; `cargo run -p orbit-browser` alone cannot start.

The first launch starts the browser a second time and waits for it: that is
how Chromium's private DevTools pipe, which extensions go through, gets into
`libcef.dll`'s own C runtime (`crates/gpui-cef/src/platform/cef/devtools_pipe.rs`).

## What it does

A sidebar with Spaces, pinned and open tabs that can be renamed, a command bar,
Chrome extensions (Manifest V3), calls that pop out of the page, and videos
that float when their tab is left, on sites where the Picture in Picture
command has floated one before. Links from other apps can be sent to a space
by site, in Settings. A shift-clicked link opens in a little window over the
page, as Arc's Peek. Pinned tabs show the unread count a web app puts in its
title, the command bar answers sums, and copied links leave their tracking
parameters behind. Other work is landing quickly,
so `git log` and the checks in `scripts/smoke_test.py` are the current record.

## How the page fits in

`crates/gpui-cef` is the engine layer. `Webview` is a gpui entity, so it goes in a
layout like anything else, while CEF keeps a child `HWND` on the laid-out rect,
inside a clip window of ours whose window region rounds its corners
(`platform/cef/native.rs`).

The cost of a child window is that **gpui cannot draw over the page**. Anything
shown above it has to be a strip that pushes the page down, a hole cut out of
the page's region, a panel window like the command bar's, or the sidebar.
`patches/gpui-windows.patch` puts gpui's DirectComposition visual behind child
windows, which it would otherwise cover.

`ORBIT_OSR=1` still renders off-screen and draws the page as a gpui element from
CPU-copied frames. It is kept as an option, and `platform/cef/ime.rs` serves
only it.

### Settings for development

| Variable | Effect |
|---|---|
| `ORBIT_DEBUG_PORT=9229` | Opens Chrome DevTools on that port. Off by default, as any local process could then drive the browser. |
| `ORBIT_DEV_BACKGROUND=1` | Opens the window behind whatever is in front. |
| `ORBIT_DOWNLOAD_DIR` | Where downloads go, instead of `~/Downloads`. |
| `GPUI_CEF_LOG` | A file for CEF's log. Chromium's CHECK failures land here. |
| `HOME` | Pointing it at a scratch folder gives a throwaway profile. |
| `RUST_LOG` | The app's own logging, on stderr. |

These, `ORBIT_DEV_*`, `ORBIT_OSR`, `ORBIT_CPU_FRAMES` and the `GPUI_CEF_*`
switches (`GPUI_CEF_NO_SANDBOX`, `GPUI_CEF_FAKE_MEDIA`, `GPUI_CEF_INPUT_TRACE`)
work in dev and ad-hoc builds only. A signed release (`xtask release --signed`)
ignores all of them except `RUST_LOG` and `HOME`, `GPUI_CEF_LOG` included (it
would let whoever launches the app choose where CEF writes), and ignores
Chromium switches on its own command line too, such as `--remote-debugging-port`
or `--load-extension`: anyone able to start the app could otherwise read every
session in the profile. `app/src/dev.rs` decides.

The profile lives in `%LOCALAPPDATA%\Perseus\User Data`, and the logs in
`%LOCALAPPDATA%\Perseus\Logs`.

Not on Windows yet: system notifications for web pages, the screen share
picker's list of windows, agents (`orbit mcp`, which needs a named pipe in
place of the Unix socket), password managers' desktop apps, and updates.

## Extensions

Chrome extensions (Manifest V3) run in Orbit's ordinary tabs. CEF's docs suggest
this cannot work: windowed pages are forced to Alloy style, and the old
CEF extension API is gone. But CEF always boots Chrome's layer now, so
Chromium's extension system is there, and most of its APIs work on Alloy pages.
What it cannot do is anything that goes through a tab strip or toolbar, which
Alloy pages have none of: `chrome.tabs.query` returns nothing, there is no
current window, and `action.onClicked` never fires.

- `app/src/extensions.rs` installs. Chromium loads extensions only from folders
  and forgets them at exit, so each lives in `Extensions/` in the profile,
  and all are passed as `--load-extension` at launch. The folder is a copy of
  the original with the bridge added.
- `app/src/extensions/shim.js` is the bridge: it runs first in the extension's
  pages and service worker and fills in `tabs`, `windows`, `action` and so on
  from the browser's state. `host.js` is a hidden page per extension, the
  browser's way in. Events travel as runtime messages because those wake a
  sleeping worker.
- `app/src/browser/extensions.rs` is the running side: the puzzle button and its
  list, popups, install prompts, and tab events (found by comparing tabs after
  each change).
- `app/src/extensions/manage.*` is the Manage Extensions page. `chrome://extensions`
  is blocked in Alloy, so this is a page of Orbit's own `orbit-core` extension in
  an ordinary tab, shown as `orbit://extensions`. It talks to the hub through
  `core.js`.
- Each space on a profile of its own has its own extensions, with their own
  data, as in Arc. `Extensions/spaces.json` says which profiles have
  which extension and whether it is on in each. Chromium loads every
  extension into every profile, so there is a hub per profile, with Orbit's
  own extension's page in that profile turning off what it does not have,
  and the bridge, popups and tab ids in that profile too.
- Turning an extension off goes through `chrome.management.setEnabled`, which
  keeps its data. Chromium forgets that at exit, so one off everywhere is left
  out of `--load-extension`, and loaded over the pipe if turned back on.
- The pipe only reaches the main profile. An extension added to a space on
  another profile starts there with the next launch, and Orbit offers to
  restart. The Web Store's own install button is greyed out in every profile
  (`page_scripts/web_store.js`), so installs come through Orbit: the same
  script puts a button of Orbit's over it, in the colors of the tab's space,
  which fetches the extension the page's address names and asks, as Chrome
  does, in a prompt of Orbit's over the page that the page cannot reach
  (`browser/extensions/store_page.rs`, `install_prompt.rs`). It is
  the only way in from the store: if the store's markup changes so the button
  cannot be found, the store's own stays greyed until the script is fixed.
- Chromium tells an extension loaded at launch that it was just installed, every
  launch. The shim keeps the version it last saw in the extension's cache
  storage and passes that on as an update, or not at all.
- `platform/cef/devtools_pipe.rs` installs and removes without a relaunch, over
  `--remote-debugging-pipe` held inside the process: no port is open. The pipe
  alone sets `navigator.webdriver`, which breaks Google sign-in, so
  `--disable-blink-features=AutomationControlled` must stay with it.
- `CefBrowser::GetIdentifier` is **not** the `tabId` for Alloy pages, despite its
  docs. The real one comes from `chrome.debugger.getTargets()`, called by a
  built-in extension (`orbit-core`, the only one with that and `management`),
  matched through each page's DevTools target id.

`app/src/extensions/SECURITY.md` says what the bridge trusts and what it does not. Calls
are checked in the browser against what each extension's manifest declared, and
Web Store packages are checked against their RSA signature.

`activeTab` is the browser's own doing where it can be: pressing an extension
shows it that tab's address and lets it capture it. Chromium only grants the
rest from a toolbar Alloy pages lack (`Extensions.triggerAction` needs a Chrome
window as well), so an extension with `activeTab` and `scripting` gets every
site, and the install prompt says so.

Not there yet: Manifest V2 (Chromium refuses it, and adding one from a folder
offers uBlock Origin Lite and Cookie-Editor in place of uBlock Origin and
EditThisCookie), `permissions.request` for anything not granted at install, a
new icon from `action.setIcon`, and moving a window with `windows.update`.

To try one without a mouse: `ORBIT_DEV_EXTENSION=<folder>`,
`ORBIT_DEV_STORE_EXTENSION=<id>`, `ORBIT_DEV_EXTENSION_OFFER=<folder>`,
`ORBIT_DEV_EXTENSION_PRESS=<name>`, `ORBIT_DEV_EXTENSION_REMOVE=<name>`,
`ORBIT_DEV_EXTENSIONS_MENU=1`, `ORBIT_DEV_EXTENSIONS_CLUSTER=1` (or `replay`), `ORBIT_DEV_MANAGE_EXTENSIONS=1`.

## Calls (camera, microphone, screen)

Alloy-style CEF browsers have no permission UI and deny `getUserMedia` by
default, so Perseus answers device requests itself
(`platform/cef/media.rs`, `app/src/browser/meeting.rs`):

- A request shows as a strip above the page. "Allow" is remembered per site in
  `site-permissions.json` next to the profile (camera and microphone only;
  screen sharing asks every time, with Orbit's own source picker, since CEF has
  none). "Block" applies once.
- A tab capturing the camera or microphone shows a red mark in its row.
- Leaving a call's tab, for another tab or space, pops the call out into a
  small floating window above every app (`CallWindow`): the page itself, with
  mic, camera, back-to-tab and hang-up buttons. The windowed page moves
  between gpui windows (`Webview::move_to_window`). The mic and camera buttons
  press the call page's own buttons, found by their labels (Meet's
  `data-is-muted`, Zoom's and Teams' aria-labels).

To try it without real devices or the OS permission dialog:

```sh
GPUI_CEF_FAKE_MEDIA=1 ORBIT_DEV_CALL=https://webrtc.github.io/samples/src/content/getusermedia/gum/ \
  "target/bundle/Perseus/perseus.exe"
```

`ORBIT_DEV_CALL` opens the page, allows what it asks for, then opens a second tab
so the call pops out. `ORBIT_DEV_BACKGROUND=1` keeps the window from
taking focus. Pointing `LOCALAPPDATA` at a scratch folder gives a throwaway profile.

## Testing

```sh
just test          # cargo test --workspace, and the Python tests
```

The unit tests cover the pure logic: input translation, URL handling, profile
and settings parsing, and how xtask lays a bundle out.

`scripts/smoke_test.py`, which drives a running bundle over CDP, still launches
a macOS `.app` and has not been brought over yet. Until it is, a run with
`ORBIT_DEBUG_PORT=9229` and a scratch `LOCALAPPDATA` is the way to look at the
real thing.

## Releasing

```sh
just release            # target/release-bundle/Perseus, thin LTO
```

It is not signed, and there is no installer or updater yet.

## Current limits

- **No H.264, AAC or HEVC** with stock CEF, see [docs/codecs.md](../docs/codecs.md).
  Widevine is not there either: it takes a licence from Google, so DRM video
  (Netflix and the like) does not play.
- **Alloy-style pages.** Windowed pages are CEF's Alloy style, so there is no
  Chrome UI to fall back on, and `chrome://history`, `settings` and friends are
  refused.
- **Not on Windows yet:** web notifications, the screen share picker's list of
  windows, agents, password managers' desktop apps, the faint page under the
  floating sidebar (the hole shows gpui only), signing and updates.
- **No sandbox.** CEF's Windows sandbox wants the browser built as a DLL behind
  its `bootstrap.exe`; this is a plain executable, so it runs with `no_sandbox`.
  Releases ship the shell in `shell/`, which is that DLL and has the sandbox
  (`shell/src/lib.rs`, `scripts/make-exe.ps1`).

## Implementation notes (the mines that were stepped on)

gpui and CEF both assume they own the foundations of the application, so making
them coexist takes some care. Every item below was found by crashing into it.

### gpui drew over every page

gpui renders through DirectComposition with its visual made `topmost`, which
puts it in front of the window's child windows: every page was there, laid
out and loading, and hidden behind gpui.

Fix: `patches/gpui-windows.patch` makes the composition target not topmost.

### Keys never reached the page

gpui's message loop hands every `WM_KEYDOWN` to `translate_accelerator`, which
sends the target window a private `WM_GPUI_KEYDOWN` and takes 0 as "handled".
CEF's window does not know the message, `DefWindowProc` answers 0, and every
key down meant for a page vanished; only the key ups arrived.

Fix: the patch offers the message only to gpui's own windows (`Zed::Window`).

### Messages from inside a gpui update

Windows runs nested message loops: activating a window, focus changes, modal
dialogs. A pump tick dispatched from one of those, while gpui's `App` is
borrowed, panicked with "RefCell already borrowed". So did CEF's `set_focus`
called from a gpui focus callback: it is a `SetFocus`, which *sends* gpui's
window its focus messages right then.

Fix: the patch adds `AsyncApp::is_busy`, and the pump waits for its next turn
while gpui is busy. Win32 calls on a page's windows, focus included, run from
the pump only (`Shared::apply_native`).

### The DevTools pipe and libcef's own C runtime

Chromium reads `--remote-debugging-pipe` from file descriptors 3 and 4, looked
up in `libcef.dll`'s C runtime, which is linked in and is not the process's.
Its table is filled only from what the process was started with.

Fix: the first launch makes the pipes and starts the browser again with them
in `STARTUPINFO.lpReserved2`, the C runtime's way of handing descriptors on,
and waits for it (`devtools_pipe.rs`).

### Closing a tab closed the window

Left to its default, CEF answers a closing windowed browser by closing its
top-level window, which is the whole browser.

Fix: `do_close` says 1, and the pump destroys the page's window, which is what
CEF then waits for.

### Runtime lifetime

Moving `Runtime` into the `Application::run` closure runs `cef_shutdown()` **the
moment the closure returns** — that is, right after startup — killing Chromium
mid-launch.

Fix: make `Runtime` an `Rc`-backed shared handle and pass the closure a clone.

## Layout

```
app/                    the browser
  src/main.rs           startup: CEF around gpui, the Engine global
  src/browser.rs        the window
  src/browser/          the window's features, as further impl blocks
  src/extensions/       the orbit-core extension and the extension bridge
  src/updates.rs        says updates are off
  src/subprocess.rs     CEF's child processes
crates/gpui-cef/        the engine layer
  src/page.rs           public types
  src/platform/cef/     the CEF backend
    handlers.rs         CEF-side callbacks
    page.rs             dialogs, auth, context menu, downloads, find
    media.rs            permission prompts
    native.rs           the page's child window and its clip
    pump.rs             drive CEF from a Win32 timer
    devtools_pipe.rs    the private DevTools pipe, and the relaunch it takes
xtask/                  building and laying out the folder the browser runs from
scripts/                smoke test, codec build, gpui vendoring
docs/                   release and codec routines
```

## License

Perseus is licensed under the [GNU General Public License, version 3](../LICENSE).
You may use it, change it and pass it on, and whatever you pass on that is
built from it has to come with its source, under the same license.

Its engine layer, `crates/gpui-cef`, started from
[bokuweb/gpui-cef](https://github.com/bokuweb/gpui-cef), which is MIT OR
Apache-2.0: those licenses and its copyright line are in `licenses/gpui-cef/`.
The vendored copy of Zed's gpui is Apache-2.0, CEF and Chromium are BSD-style,
and the icons are MIT (`app/assets/icons/LICENSE`). gpui depends on Zed's
`ztracing` profiling crates; `scripts/vendor-gpui.sh` swaps them for
`crates/ztracing-stub`, a no-op with the same API, as Zed's crate is too
unless built for profiling.
