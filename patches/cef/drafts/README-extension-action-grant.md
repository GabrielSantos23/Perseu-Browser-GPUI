# Draft: activeTab and tabCapture for Alloy pages

Status: `chromium-extension-action-grant.patch` applies to the 158.0.8127.89
source (`git apply --check`), but has never been compiled or run. Move it up
to `patches/cef/` to put it in the next CEF build.

## The gap

An extension gets activeTab, and tabCapture for one tab, when the user clicks
it in Chromium's toolbar: `ActiveTabPermissionGranter::GrantIfRequested`.
Orbit's pages have no toolbar. The DevTools stand-in for the click,
`Extensions.triggerAction`, refuses them with "Tab target is not attached to a
browser window." So `chrome.tabCapture` always answers "Extension has not been
invoked for the current page", and extensions like Shazam never hear the tab.

Seen on CEF 158.0.6: with the grant check skipped (`--allowlisted-extension-id`),
`getMediaStreamId({targetTabId})` works on an Orbit tab, and Shazam's popup
captures it once `media.rs` answers the empty media request and `shim.js`
captures by tab id. Not yet measured: that the captured stream carries the
tab's sound.

## The patch

In `Extensions.triggerAction` (`chrome/browser/devtools/protocol/extensions_handler.cc`):

- A page target is taken as well as a tab target, so Orbit can pass
  `Webview::target_id()` as it is.
- With no browser window, the extension is granted what the click would give,
  through the tab's `ActiveTabPermissionGranter` (created if CEF did not attach
  one). Nothing runs and no popup opens: Orbit shows its own. The granter takes
  the grant back when the tab navigates, as it does in Chrome.

A browser window still takes the upstream path.

## Orbit's side

Done: `press()` (`app/src/browser/extensions.rs`) calls
`gpui_cef::extensions::grant_action` for an extension with activeTab or
tabCapture, and opens its popup once that answers, as Shazam captures the tab
as its popup loads. On a stock CEF the call fails with the old error, which is
logged, and the popup opens anyway.

## Windows

Released Windows builds take CEF from GabrielSantos23/perseus-cef
(`.github/workflows/release.yml`), not the stock download, and that repo
carries this patch (`patches/chromium-extension-action-grant.patch`) in its
build. A local build on the stock CEF download keeps the old error, which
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
