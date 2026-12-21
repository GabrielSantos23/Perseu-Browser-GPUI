// The page's own words, for the question asked about it (zgx_host.rs `page_ask`): what's shown, without what form fields hold.
(() => {
  const MOST = 30000;
  const main = document.querySelector('article, main, [role="main"]')?.innerText ?? '';
  const whole = (main.trim().length > 400 ? main : document.body?.innerText ?? '').replace(/[ \t]+/g, ' ').replace(/\s*\n\s*/g, '\n').trim();
  console.log('\u0001perseus-note:ask-text=' + whole.slice(0, MOST) + (whole.length > MOST ? '\n[…]' : ''));
})();
