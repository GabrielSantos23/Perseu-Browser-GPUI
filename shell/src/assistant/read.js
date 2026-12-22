// The page's own words, for the assistant (tools.rs `read_page`): what shows, without what its fields hold.
(() => {
  const main = document.querySelector('article, main, [role="main"]')?.innerText ?? '';
  const whole = main.trim().length > 400 ? main : document.body?.innerText ?? '';
  return { url: location.href, title: document.title, text: whole.replace(/[ \t]+/g, ' ').replace(/\s*\n\s*/g, '\n').trim() };
})()
