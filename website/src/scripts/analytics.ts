// Counts visits to the site, with PostHog and without cookies: nothing is
// stored in the browser, and a visitor is told from another only for a day,
// by a hash PostHog's servers make and cannot turn back into an address.
// What it sends is said on the privacy page (pages/privacy.astro): change the
// two together.
//
// PostHog's library is fetched only once the page is idle, as a file of the
// site's own, so it holds nothing up and nothing is loaded from elsewhere.
import { DOWNLOAD_URL, POSTHOG } from '../data/site';

// Only the real site counts: not a preview, and not a build looked at locally.
const counted = POSTHOG !== null && /^(www\.)?browsewithorbit\.com$/.test(location.hostname);

const library = () =>
  import('posthog-js/dist/module.slim.no-external').then(({ default: posthog }) => {
    posthog.init(POSTHOG!.key, {
      api_host: POSTHOG!.host,
      defaults: '2026-05-30',
      cookieless_mode: 'always',
      respect_dnt: true,
      person_profiles: 'identified_only',
      // Pages, and leaving them. Nothing of what is clicked or typed.
      capture_pageview: true,
      capture_pageleave: true,
      autocapture: false,
      capture_heatmaps: false,
      capture_dead_clicks: false,
      capture_performance: false,
      capture_exceptions: false,
      disable_session_recording: true,
      disable_surveys: true,
      advanced_disable_flags: true,
    });
    return posthog;
  });

if (counted) {
  let loading: ReturnType<typeof library> | undefined;
  const loaded = () => (loading ??= library());

  if ('requestIdleCallback' in window) requestIdleCallback(loaded, { timeout: 4000 });
  else setTimeout(loaded, 1500);

  // The one thing counted besides pages: a press on a download button, and
  // where on the page it was.
  document.addEventListener('click', (event) => {
    const link = (event.target as Element | null)?.closest?.('a');
    // By its mark, wherever its address leads: the releases page or the
    // installer itself.
    if (!link || !DOWNLOAD_URL || !(link.hasAttribute('data-download') || link.href === DOWNLOAD_URL)) return;
    const place = link.closest('header') ? 'header' : link.closest('.closing') ? 'closing' : 'page';
    loaded().then((posthog) => posthog.capture('download_clicked', { place }, { transport: 'sendBeacon' }));
  });
}
