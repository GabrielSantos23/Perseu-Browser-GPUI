// The public roadmap.

export type Stage = {
  id: 'now' | 'next' | 'later' | 'never';
  title: string;
  items: { title: string; detail?: string }[];
};

// The line about the roadmap on the front page. It names what is under Now,
// so the two change together.
export const TEASER = 'Passkeys and a newer Chromium are next';

export const STAGES: Stage[] = [
  {
    id: 'now',
    title: 'Now',
    items: [
      { title: 'Passkeys', detail: 'Signing in with iCloud Keychain and Touch ID, with your phone, and with a security key.' },
      { title: 'A newer Chromium', detail: "Perseus follows Chromium's stable releases for their security fixes. The next engine is in testing." },
    ],
  },
  {
    id: 'next',
    title: 'Next',
    items: [
      { title: 'Address and card autofill' },
      { title: 'Page translation' },
      { title: 'The last extension gaps', detail: 'Permissions an extension asks for after it is installed, and toolbar icons that change.' },
      { title: 'VoiceOver and keyboard-only use', detail: 'Checked end to end.' },
    ],
  },
  {
    id: 'later',
    title: 'Later, maybe',
    items: [
      { title: 'Moving in from Arc or Chrome', detail: 'Spaces, pins and passwords brought across.' },
      { title: 'Sync between Macs', detail: 'Today your spaces travel as a file.' },
    ],
  },
  {
    id: 'never',
    title: 'Not planned',
    items: [
      { title: 'macOS and Linux', detail: 'Perseus is a Windows app, and leans on Windows.' },
      { title: 'Manifest V2 extensions', detail: 'Chromium no longer loads them.' },
      { title: 'Accounts, ads or analytics' },
    ],
  },
];
