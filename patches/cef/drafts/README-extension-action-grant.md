# Draft: activeTab and tabCapture for Alloy pages

Two patches, both needed:

- `chromium-extension-action-grant.patch` (Chromium tree): compiled and run in
  perseus-cef's Windows build of CEF 158.0.6. `Extensions.triggerAction` now
  grants on an Orbit tab, and Shazam's capture gets its stream id.
- `cef-tab-capture-media.patch` (CEF tree): applies to CEF 23f1736 after
  `cef-windowed-was-hidden.patch`, not yet compiled. Without it the stream id
  is worth nothing (below).

Move them up to `patches/cef/` to put them in the Mac build.

## The gap

An extension gets activeTab, and tabCapture for one tab, when the user clicks
it in Chromium's toolbar: `ActiveTabPermissionGranter::GrantIfRequested`.
Orbit's pages have no toolbar. The DevTools stand-in for the click,
`Extensions.triggerAction`, refuses them with "Tab target is not attached to a
browser window." So `chrome.tabCapture` always answers "Extension has not been
invoked for the current page", and extensions like Shazam never hear the tab.

With the grant in, `getMediaStreamId({targetTabId})` works on an Orbit tab
(`shim.js` captures by tab id), but the `getUserMedia` that turns the id into
a stream is denied: CEF's permission handler names only devices and the
desktop, so a tab request asks for nothing, and Alloy answers it with
`default_disallow` (`AlloyBrowserHostImpl::RequestMediaAccessPermission`,
`media_access_query.cc`). Every answer is a denial, `cont(0)` included. Seen
on CEF 158.0.6 with the first patch: Shazam's popup listens to silence and
gives up on a song playing in the tab, and the tab then answers "Cannot
capture a tab with an active stream" even after a reload, as the registry's
request was never used.

## The patch

In `Extensions.triggerAction` (`chrome/browser/devtools/protocol/extensions_handler.cc`):

- A page target is taken as well as a tab target, so Orbit can pass
  `Webview::target_id()` as it is.
- With no browser window, the extension is granted what the click would give,
  through the tab's `ActiveTabPermissionGranter` (created if CEF did not attach
  one). Nothing runs and no popup opens: Orbit shows its own. The granter takes
  the grant back when the tab navigates, as it does in Chrome.

A browser window still takes the upstream path.

`cef-tab-capture-media.patch` sends tab requests from Alloy pages to
Chrome's `TabCaptureAccessHandler`, which checks the grant in the
`TabCaptureRegistry` as it does for a Chrome window.

## Orbit's side

Done: `press()` (`app/src/browser/extensions.rs`) calls
`gpui_cef::extensions::grant_action` for an extension with activeTab or
tabCapture, and opens its popup once that answers, as Shazam captures the tab
as its popup loads. On a stock CEF the call fails with the old error, which is
logged, and the popup opens anyway.

## Windows

Released Windows builds take CEF from GabrielSantos23/perseus-cef
(`.github/workflows/release.yml`), not the stock download, and that repo
carries both patches in its build. A local build on the stock CEF download keeps the old error, which
`press()` logs before opening the popup; `scripts/build-cef-codecs.sh` builds
for Apple Silicon only. The stock-CEF
alternatives do not hold up: `--allowlisted-extension-id` opens every
allowlisted private API to the extension (`SimpleFeature::IsAvailableToContext`),
and CEF's `CefAudioHandler` starts only when a page turns audible
(`AlloyBrowserHostImpl::OnAudioStateChanged`), so music already playing when
the user presses the extension is never heard.

To check: Shazam's popup on a tab playing music finds the song, and
`chrome.tabCapture.capture` from its popup console no longer gives the activeTab
error.
