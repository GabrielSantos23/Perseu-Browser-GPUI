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
- [ ] Share (the site menu): Windows' share sheet for the page's link.
- [ ] Boost: a site's own CSS and JavaScript.
- [ ] Profiles: New profile…
- [ ] Chats: "Show more" past the 12 newest.
- [ ] Theme wave: swipe.glsl's particles and edge rim.
- [ ] Layout change: relayout.rs's row-by-row stagger.
- [ ] Download flight from the clicked link, not the page's lower middle.
