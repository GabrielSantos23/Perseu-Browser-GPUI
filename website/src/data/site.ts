// What the pages say about Perseus in more than one place.

export const EMAIL = 'hello@browsewithorbit.com';

// How many months PostHog keeps the usage counts and crash summaries: the
// project's setting in PostHog, said on the privacy page. Change the two
// together.
export const RETENTION_MONTHS = '84';

// The repository. With null here, every link to it and every word about the
// source is left out of the pages.
export const GITHUB: string | null = 'https://github.com/GabrielSantos23/Perseu-Browser-GPUI';

// Where the download buttons lead: the newest Windows build on GitHub.
export const DOWNLOAD_URL: string | null = 'https://github.com/GabrielSantos23/Perseu-Browser-GPUI/releases';

// Where visits to the site are counted (scripts/analytics.ts). The key is not
// a secret: it can only send events. Null counts nothing.
export const POSTHOG: { key: string; host: string } | null = {
  key: 'phc_DdoMpR36rEuVBgRejoRtzBLNKgE9rT4A4AEkgo6hyagh',
  host: 'https://eu.i.posthog.com',
};

export const REQUIRES = 'Windows 10 or later';

// The roadmap and the changelog are put away until the full release: their
// pages are `_roadmap.astro` and `_changelog.astro`, which Astro leaves
// unbuilt for the underscore. To bring them back, rename the files, and add
// { href: '/roadmap', label: 'Roadmap' } and its like here and in the footer.
export const NAV: { href: string; label: string }[] = [];
