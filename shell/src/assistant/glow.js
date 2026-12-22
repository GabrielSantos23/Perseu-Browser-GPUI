// The light round the edge of a page the assistant is using (tools.rs `use_page`): takes no press, gone when it's done.
(() => {
  if (globalThis.__glow?.isConnected) return;
  const g = globalThis.__glow = document.createElement('div');
  g.style.cssText = 'all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none';
  g.setAttribute('aria-hidden', 'true');
  const light = document.createElement('div');
  light.style.cssText = 'position:absolute;inset:0;box-shadow:inset 0 0 0 2px #a99fe0,inset 0 0 48px 6px #a99fe08c';
  g.attachShadow({ mode: 'closed' }).append(light);
  document.documentElement.append(g);
  if (!matchMedia('(prefers-reduced-motion: reduce)').matches) light.animate([{ opacity: 0.6 }, { opacity: 1 }, { opacity: 0.6 }], { duration: 2400, iterations: Infinity, easing: 'ease-in-out' });
})()
