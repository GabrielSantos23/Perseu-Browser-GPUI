# zgx port: what's left from the egui shell

The `--zgx` shell (`src/zgx_host.rs` + `ui/*.luau`) against the egui one (`src/*.rs`). The assistant is out:
Perseus won't have one, so its menu items, Ctrl+J and the Assistant…Memory settings pages go, not get ported.

Done in order, one commit each. `[x]` done, `[ ]` to do.

## Pages and menus
- [x] Take the assistant out: menu items, Ctrl+J, its Settings group (Assistant, Providers, Models, Permissions,
      Skills, MCP servers, Memory), the new tab's Ask button.
- [x] History page (pages.rs `history`, Ctrl+Y): visits by day, search, open, remove one, clear.
- [x] Extensions page (pages.rs `extensions`): "Manage extensions" opens ours, not `chrome://extensions`.
- [x] Theme "System" follows Windows' app mode.
- [x] Feedback (feedback.rs): a GitHub issue opened in a tab, words, kind and device details filled in.
- [x] Updates (updates.rs): Settings › About › Check now, and the version shown.
- [x] Ctrl+Tab switcher with cards (switcher.rs): held Ctrl shows the space's tabs from the last used.

## Pages' sign-ins
- [x] Passwords on pages: offer to save after a sign-in, fill a saved one (web.rs fill_script, passwords.rs).
- [x] Sign-in codes from email (mailcodes.rs).
- [x] Extension windows (extwin.rs): an extension's popup over the page, not a tab.

## Media
- [x] The sidebar's player (web.rs `media`): what plays, play/pause, next, mute.
- [x] Name the song playing (song_id).

## First run and language
- [x] Onboarding (onboarding.rs, sky.rs): language, theme, layout, import, features.
- [x] Import history and bookmarks from another browser (import.rs) from Settings too.
- [x] Portuguese (l10n.rs, l10n_pt.json).

## Smaller gaps
- [x] Share (the site menu): Windows' share sheet for the page's link.
- [x] Boost: a site's own CSS and JavaScript.
- [x] Profiles: New profile…
- [x] Chats: "Show more" past the 12 newest.
- [x] Theme wave: swipe.glsl's particles and edge rim.
- [x] Layout change: relayout.rs's row-by-row stagger.
- [x] Download flight from the clicked link, not the page's lower middle.

## Page tools
- [x] View page source (Ctrl+U) in a new tab, as egui's.
- [x] Print (Ctrl+P, a page's `window.print()`): CEF 158 opens nothing for these tabs, so print.rs shows Windows' dialog,
      has the page made a PDF of the paper picked and draws its pages to the printer. A frame's own `print()` does nothing.
- [x] Find in page (Ctrl+F): egui's find bar (web.rs `find`), next, previous, matches.
- [x] The main menu's placeholders: Developer tools, Downloads (opens the folder) and Check for updates do what
      egui's do.
- [x] Split view (main.rs `Act::Split`): two web pages side by side, a divider between them, Unsplit.
