// The download buttons give the installer itself, not the page it is listed
// on. The installer's address carries its version, so there is no fixed one
// to write in the page: the newest release is asked of GitHub, and the
// Windows setup among its files is what a button then leads to. Until it is
// known (or if GitHub cannot be asked), a button leads to the releases page,
// as it always did.
import { DOWNLOAD_URL } from '../data/site';

const buttons = document.querySelectorAll<HTMLAnchorElement>('a[data-download]');
if (buttons.length && DOWNLOAD_URL) {
  const releases = DOWNLOAD_URL.replace(/\/releases\/?$/, '');
  const setup = /windows-x64-setup\.exe$/i;

  let finding: Promise<string | null> | undefined;
  const newest = () =>
    (finding ??= fetch(`https://api.github.com/repos/${new URL(releases).pathname.slice(1)}/releases/latest`, {
      headers: { Accept: 'application/vnd.github+json' },
    })
      .then((answer) => (answer.ok ? answer.json() : null))
      .then(
        (release) =>
          release?.assets?.find((file: { name: string }) => setup.test(file.name))?.browser_download_url ?? null,
        () => null,
      ));

  const settle = async (button: HTMLAnchorElement) => {
    const url = await newest();
    if (url) button.href = url;
    return url;
  };

  // Asked for as soon as the page has leisure, so that by the time the
  // button is pressed its address is already the installer's.
  const warm = () => buttons.forEach(settle);
  if ('requestIdleCallback' in window) requestIdleCallback(warm, { timeout: 4000 });
  else setTimeout(warm, 1500);

  // Pressed before that is done: the installer is waited for then, and only
  // if there is none is the releases page gone to.
  document.addEventListener('click', async (event) => {
    const button = (event.target as Element | null)?.closest?.<HTMLAnchorElement>('a[data-download]');
    if (!button || button.href !== DOWNLOAD_URL) return;
    event.preventDefault();
    location.assign((await settle(button)) ?? DOWNLOAD_URL);
  });
}
