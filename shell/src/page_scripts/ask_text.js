// The page's own words, for a question about it (zgx_host.rs `page_ask`) or for finding it again (history_text.rs):
// what's shown, without what form fields hold.
setTimeout(() => {
  const main = document.querySelector('article, main, [role="main"]')?.innerText ?? '';
  const whole = (main.trim().length > 400 ? main : document.body?.innerText ?? '').replace(/[ \t]+/g, ' ').replace(/\s*\n\s*/g, '\n').trim();
  console.log('\u0001perseus-note:__NOTE__=' + whole.slice(0, __MOST__) + (whole.length > __MOST__ ? '\n[…]' : ''));
}, __WAIT__);
