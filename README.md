# Perseus

A web browser for Windows. Pages are Chromium, through CEF 158; everything around them is a Rust program whose
interface is written in Luau and drawn on the GPU by [zgx](https://crates.io/crates/zgx).

[Download](https://perseus-browser.vercel.app) · [Changelog](https://perseus-browser.vercel.app/changelog)

## What it does

- Tabs in a sidebar or along the top, in spaces, with pins, folders, an archive and tabs that sleep.
- Up to four pages side by side, a reading list, a command menu, Picture in Picture, reader mode and translation.
- Chrome extensions (Manifest V3), and an ad and tracker blocker.
- Passwords, addresses and cards, sealed to the Windows account. A card fills only after Windows Hello.
- Sync between computers, encrypted before it leaves with a recovery code only they have.
- Import from other browsers: history and bookmarks from each profile, passwords from a CSV file.

The interface is in English and Portuguese.

## Run it

Needs Visual Studio's C++ build tools, Rust (`rustup` takes the version in `rust-toolchain.toml`), CMake and Ninja:

```sh
winget install Kitware.CMake Ninja-build.Ninja
cd shell
cargo run
```

The first build downloads CEF (about 300 MB) into `CEF_PATH`, by default `~/.local/share/cef`.

The interface is read from `shell/ui` as it runs: save a `.luau` file and the open window follows.

`cargo run` starts without Chromium's sandbox, which only CEF's own launcher can make. Releases have it:
`perseus.exe` is that launcher and `perseus.dll` the browser (`shell/src/lib.rs`, `scripts/make-exe.ps1`).

| To | Set |
|---|---|
| use a throwaway profile | `LOCALAPPDATA` to an empty folder, or start with `--profile=<name>` |
| open Chrome DevTools on a port | `PERSEUS_DEBUG_PORT` |
| have accounts and sync | `PERSEUS_SUPABASE_URL` and `PERSEUS_SUPABASE_KEY`, for a project with both files of `shell/supabase` run in it |

The profile is in `%LOCALAPPDATA%\Perseus Shell`, or in `%LOCALAPPDATA%\Perseus\User Data` for who came from the
gpui build.

## Test it

```sh
cd shell
cargo test --locked
```

It covers the Rust and the interface (`shell/ui/tests`). CI runs it on each push to `main`.

## Where things are

```
shell/                 the browser
  src/zgx_host.rs      the window: what the interface asks for, and the loop that keeps it current
  src/zgx_host/        its parts: tabs, pages, sign-ins, account and sync, pictures
  src/web.rs           the pages: CEF and its callbacks
  src/web/             its parts: scripts, downloads, what sites ask for, filling forms
  src/bridge.rs        tabs and spaces
  src/settings.rs      every setting and its default
  src/l10n_pt.json     the interface in Portuguese
  ui/                  the interface: app.luau starts it, model.luau is its state
  zgx-desktop, zgx-gpu copies of two of zgx's crates, changed as their .patch files say
  supabase/            the database behind accounts and sync
website/               the site and the changelog; a push to main publishes it
installer/             the installer and the Store package
scripts/               release, CEF and codec scripts
patches/cef/           changes to CEF for the codec build
app/, crates/, xtask/  the gpui build, before shell/; releases still use xtask to lay out CEF's files
docs/                  mostly about the gpui build
```

## Limits

- H.264, AAC and HEVC need a CEF of one's own: [docs/codecs.md](docs/codecs.md).
- Protected video (Netflix and the like) opens in Windows' WebView2, in beta: Settings › Protected video.
- Sign-in with a site's "Continue with Google" prompt built into the browser (FedCM) is off: CEF crashes on it.

## Release

Push a `v*` tag that matches the version in `Cargo.toml` and `shell/Cargo.toml`. `.github/workflows/release.yml`
builds, signs if the secrets are there, and publishes the zip and the installer, which open browsers update from.

## License

[GNU General Public License, version 3](LICENSE). What you pass on that is built from Perseus comes with its source,
under the same license. CEF and Chromium are BSD-style; the interface's icons are from
[lucide-animated](licenses/lucide-animated/LICENSE), [Lucide](licenses/lucide/LICENSE) and
[Hugeicons](licenses/hugeicons/LICENSE), its type is Inter ([OFL](shell/assets/Inter-OFL.txt)).
