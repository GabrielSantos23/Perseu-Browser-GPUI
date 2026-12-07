import type { TranslationKey } from '../i18n';

// What the pages say about Perseus in more than one place.

export const EMAIL = 'hello@browsewithorbit.com';

// Where people ask for help: the repository's issues.
export const SUPPORT_URL = 'https://github.com/GabrielSantos23/Perseu-Browser-GPUI/issues';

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

// The header's links, in both languages: `label` is a key of `i18n/en.ts`.
// The roadmap is put away until the full release: its page is
// `_roadmap.astro`, which Astro leaves unbuilt for the underscore. To bring
// it back, rename the file and add { href: '/roadmap', label: ... } here.
export const NAV: { href: string; label: TranslationKey }[] = [{ href: '/changelog', label: 'common.changelog' }];
