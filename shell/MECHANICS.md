# How the Ask shell is built — the values this rebuild follows

The browser's whole interface is not in the executable: `ask_browser.exe` / `ask_browser.dll` host Chromium (CEF)
and publish state, while every screen of the shell is a Luau script in the install's `ui/` folder, drawn by the zgx
engine (`ui/README.md`, `ui/app.luau` → `ui/shell.luau`). So the "functions" below are those scripts: each value
cites the file (and the constant or function) it was read from. Nothing here was pasted; the Rust code is written
from this sheet. "Estimated" means the value was looked for and not found.

## Decompiled: the host (ask_browser.dll, Ghidra / built-in lifter)
`ask_browser.exe` is the stock Chromium launcher: none of the shell's names are in it (native_strings_find found
only C++ runtime text); it loads the browser library. The Rust host is `ask_browser.dll` (`src\shell\*.rs`).
- **0x180554e40** (2 059 lines): the shell's start-up. Loads the interface folder (env `ASK_UI_DIR`), publishes
  `ask.l10n`, registers the actions the scripts call (`window_buttons`, `window_maximize_rect`, `window_close`,
  `window_minimize`, `window_toggle_maximize`, `window_controls_height`, `drag_window`, `page_live_resize`…) and reads
  `ask.window_backdrop`. Plumbing only: no sizes or colours (those are all in the Luau scripts).
- **0x1803a00e0** (glass_windows.rs, window set-up): `DwmExtendFrameIntoClientArea` with margins **1,1,1,1**
  (data 0x186ed72a0), `DWMWA_BORDER_COLOR (0x22) = 0xFFFFFFFE` (no border), the window icon dark or light by the
  registry's `SystemUsesLightTheme`, then it subclasses the window with 0x18039fb80. → `win::setup`.
- **0x18039f7e0** (corner rule): `DWMWA_WINDOW_CORNER_PREFERENCE (0x21) = 2 − covers_monitor` — round (2) unless the
  window's rect covers its monitor's (then 1, square). Re-run from 0x18039fb80 on `WM_WINDOWPOSCHANGED` (0x47).
  → `win::corners`, re-applied when maximized/fullscreen changes.
- **0x18039fb80** (the window procedure): on `WM_NCHITTEST` (0x84), when not maximized (`IsZoomed`), an edge of
  **max(4, dpi·6/96)** physical pixels resizes (HTLEFT…HTBOTTOMRIGHT, corners where two edges meet) → `win::resize_border`,
  `shell::resize_edges`. The maximize button answers HTMAXBUTTON (9) for Windows' snap layouts: the rect the script
  reports (`window_maximize_rect`), or by default the slot **46** points wide (f64 at 0x186ed7290) ending 46 points
  before the client's right edge (scaled by dpi/96, 0x186ed71d8 = 96.0), as tall as the controls. A click released
  there (`WM_NCLBUTTONUP` 0xA2, HTMAXBUTTON) toggles `ShowWindow` 3 (maximize) / 9 (restore). This confirms the
  controls' 46-point width (navbar/model.luau `CONTROL_W`). Snap layouts themselves need the real caption hit-test,
  which this egui window doesn't have (estimated: a plain click toggles).
- **0x18055e470 / 0x1808c8a80**: `DWMWA_CLOAK (13)` on the "Ask · Setup" window (onboarding) — not part of the shell.

## Palette (ui/kit/theme_engine.luau `DARK`, tokens.luau)
window #0A0A09 · inset #0F0F0E · panel #121211 · page #161615 · group #1D1D1B · elevated #1A1A18 · raised #1F1F1D
(the one hover fill) · selected #262624 · active #343430 (the active row) · chip #1C1C1A · line #262521 ·
line_strong #33322D · line_active #46463F · line_focus #5A5850 · text #EDEBE5 · text_secondary #A3A199 ·
text_tab #B7B5AC · text_tertiary #858379 · text_muted #6E6C65 · text_faint #4A4943 · ink #EDEBE5 / on_ink #121211 ·
glass #1C1C1AEB · toast card #282826 · dialog wash #FFFFFF12 (hover #FFFFFF1F) · settings control #FFFFFF0D
(hover #FFFFFF14) · Windows close #C42B1C.
Light: the `LIGHT` table maps each dark step (e.g. #0A0A09→#F3F2EE, #EDEBE5→#1A1A18); steps missing from it are
estimated a step off their neighbours. Tints (tokens.luau `T.TINTS`, `T.tinted`): stone none, slate 255°, sage 150°,
sand 80°, rose 15°, iris 292°; L kept, chroma 0.012·4·L(1−L) added to neutrals only. A theme change eases every colour
over 240 ms with smoothstep (tokens.luau `ease`).

## Type and sizes (tokens.luau T.type, T.size, T.radius)
Font Geist (OFL, shipped in ui/assets/fonts). body 12.5 · field 13 · label 12 · small 11.5 · note 11 · keys 10.5 ·
page title 22 · display 20. Radii xs 4, sm 6, control 7, md 8, lg 10, xl 12. Icon button 28 (glyph 15), row 28,
menu row 30, header 24, separator 9, pad 4, menu 248 wide (submenu 220), tooltip 26, bar field 28, bar button 26.
Lucide icons (ISC), 24-point grid, stroke 2.

## Window (navbar/model.luau, shell.luau)
Gutter 4 (compact padding is always on). On Windows the strip is 36 high and the window controls are 46×36 each at the
top right (close hovers #C42B1C, rounded 8 at the window's corner unless maximized).

## Layouts — Settings › Appearance (navbar/model.luau `placement`, default "docked")
- **Compact**: tabs along the top; the strip holds the space button, back/forward/reload, the address (320 wide, 28
  high, r 8, chip → raised on hover), pins, tabs, new tab. Hovering the address 120 ms drops the full floating bar
  (40 high, glass, r 12, shadow 0 10 28 #00000073) over the page; leaving both lets it go after 400 ms; it opens
  280 ms / closes 150 ms (model.luau OPEN, INTENT). Tabs 28 high.
- **Docked**: tabs along the top; flat body: page card 4 from the sides, r 10, the docked bar heading it (36 high,
  elevated, hairline foot; round history buttons 26; address pill r 14, panel → page on hover); the active tab is the
  card's own top running up into the strip, 34 high, top corners and feet of 12 (tabstrip `flatH`, `FOOT`).
- **Sidebar** (vertical tabs): sidebar list 240 (resize 200–400), room = list + 12, panel padding 10 (page side
  10 − gutter). Header 40 (`LIGHTS_ROW`): Windows controls first (close, maximize, minimize, 28 boxes, 2 apart,
  2 in), 10 gap, the toggle, then back/forward/reload at its end. Address 32 high, r 16, chip → raised. Pins four to a
  row, 36 high, 6 apart, tile r 9 on panel, active edged line_focus. Section gap 6. New tab row 30 (pl 9, gap 9,
  text_tertiary). Tab rows 28, px 7, gap 8, favicon 14 in an 18 box, close 18 box with 12 glyph pulled in 3; hover
  raised r 6; active fill active r 8 with a line_active edge; title medium when active. Groups: p 4, r 8, header 24,
  folder 13, fold 300 ms. Foot 32: downloads, the spaces row, new space.
  Navigation bar "In page" nests a docked-style bar in the card with the window controls at its end.
  Sidebar side Left/Right.
- **Floating**: shown disabled with "Soon" (appearance.luau `DISABLED`).

## Sidebar motion (sidebar/init.luau `layer`, `room`, PEEK)
Hiding: 240 ms, ease in(2). Showing: spring 460 ms, bounce 0.12. The room eases 260 ms outCubic (kit/resize).
Hidden, the pointer resting 70 ms within 8 of the window's edge peeks it back as a card 8 in (corners: outer
max(4, 8 − 8), inner 14), shadow overlay; it goes 280 ms after the pointer leaves.

## Tab strip (tabstrip/init.luau)
Standard width 148, gap 3, new tab 30 (5 after the tabs, docked 3 after the foot), scrolling minimum by Tab size:
long 180, normal 128, short 96; the strip scrolls with the wheel past that. Active fill raised; hover chip.

## Menus and dropdowns (kit/menu.luau, kit/dropdown.luau)
Panel r 10, elevated, edge line_strong, shadow raised (0 12 28 #00000066, 0 2 6 #00000040), pad 4. Enters over
180 ms (opacity, scale 0.98 → 1, out ease), leaves over 120 ms (exit ease). One highlight (selected, r 6) slides
between rows in 70 ms. Submenus open sideways after a 120 ms hover intent; edges flip inside an 8 gutter; at most 70 %
of the window tall. Checked rows: a 2×14 ink bar at the row's edge and a medium label (no checkmarks). The settings
select: 28 high, pl 10, pr 8, r 7, control wash, chevrons-up-down 12; its menu at least as wide as it.

## Tooltips (kit/tooltip.luau, tokens.luau motion)
Pill 26 high, px 8, r 6, ink fill with on_ink text; 500 ms delay, 120 ms entrance, another within 800 ms shows at
once. A tab's preview card waits 800 ms: 288 wide, r 12, picture 280 × 175 (here a stand-in, 160 high).

## Dialogs (kit/dialog.luau)
Card 360 wide, r 18, toast card colour, toast shadow, pt 16 px 12 pb 12, gap 12; lead 32 (r 8, wash); answers as
r 14 pills (Cancel wash, the primary one ink with ↵), option checkbox at the foot's start (r 5). Enter: rise 10, grow
from 96 % from its foot, critically damped over 300 ms; leave: sink 8, shrink to 96 %, fade over 240 ms (exit ease).
Prompt field 34 high, r 12, #0000004D.

## Settings (features/settings: init.luau, nav.luau, components.luau, tokens.luau)
Nav 220 wide (rows 34, gap 2, group gap 18, px 10, gap 12, r 8; heading tabs 28 high, inset 27 behind a rule at 17);
its pill (raised) follows the pointer and rests on the chosen row, sliding 160 ms. Title "Settings" 22, search 32
(r 8). Content block 1040 with a 40 right bias, content 764 wide, top margin 80, page gap 32. Group r 12 on #1D1D1B,
hairlines #262521; rows px 16 py 10 gap 12; title 13, description 11 tertiary. Segmented 28 (p 2, r 9, thumb r 7,
active / elevated in light; slide estimated 200 ms). Switch 32×18, knob two springs (lead k 900 c 42 over 400 ms,
tail k 300 c 22 over 500 ms; press pulls 4). Layout tiles ~163 wide, r 10, control fill when chosen.

## Other motion
Hover fills 90 ms; state swaps 140 ms; press scale 0.94 (fold press 0.985); reload glyph turns 360° in 520 ms on
the move ease; a new tab grows in over 200 ms (estimated); a space switch swipes the list 28 points over 300 ms
(sidebar/init.luau SWIPE 28; duration estimated); a layout change fades the chrome back in (estimated 320 ms);
Reduce motion halves durations (tokens.luau).
