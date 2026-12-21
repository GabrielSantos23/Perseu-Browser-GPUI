// Says no to a cookie notice (cookies.rs), as each frame starts. It only ever presses a button that refuses: a notice
// without one is left alone, as is one that asks for a subscription instead.
// shortcut: a notice that hides its refusal behind "Manage options" stays, until each such maker has its own steps.
(() => {
  // In a frame, only a consent maker's.
  if (window.top !== window && !/consent|cookie|privacy|trustarc|cmp\b|sp_message|message_iframe/i.test(location.href)) return;
  // The makers' own refuse buttons: OneTrust, Cookiebot, Didomi, Usercentrics, CookieYes, Complianz, Osano, Iubenda,
  // Cookie Consent, TrustArc, Axeptio, tarteaucitron.
  const KNOWN = [
    '#onetrust-reject-all-handler', '.ot-pc-refuse-all-handler', '#CybotCookiebotDialogBodyButtonDecline',
    '#didomi-notice-disagree-button', '.didomi-continue-without-agreeing', '[data-testid="uc-deny-all-button"]',
    '.cky-btn-reject', '.cmplz-deny', '.osano-cm-denyAll', '.iubenda-cs-reject-btn', '.cc-deny',
    '#truste-consent-required', '#axeptio_btn_dismiss', '#tarteaucitronAllDenied2',
  ].join(',');
  const NO = new Set([
    'reject', 'reject all', 'reject all cookies', 'reject cookies', 'reject optional cookies', 'reject non-essential cookies', 'reject additional cookies',
    'decline', 'decline all', 'decline cookies', 'decline all cookies', 'decline optional cookies', 'deny', 'deny all', 'refuse', 'refuse all',
    'continue without accepting', 'only necessary', 'necessary only', 'necessary cookies only', 'use necessary cookies only', 'only necessary cookies',
    'only essential', 'essential only', 'essential cookies only', 'only essential cookies', 'only allow essential cookies',
    'recusar', 'recusar tudo', 'recusar todos', 'recusar todos os cookies', 'recusar cookies', 'rejeitar', 'rejeitar tudo', 'rejeitar todos', 'rejeitar todos os cookies',
    'rejeitar cookies', 'rejeitar cookies opcionais', 'recusar cookies opcionais', 'rejeitar não essenciais', 'continuar sem aceitar', 'somente necessários',
    'apenas necessários', 'só os necessários', 'somente cookies necessários', 'apenas cookies necessários', 'somente essenciais', 'apenas essenciais',
    'rechazar', 'rechazar todo', 'rechazar todas', 'rechazar todas las cookies', 'rechazar cookies', 'continuar sin aceptar', 'solo necesarias', 'solo las necesarias',
    'refuser', 'tout refuser', 'refuser tout', 'tout rejeter', 'continuer sans accepter', 'refuser les cookies',
    'ablehnen', 'alle ablehnen', 'alles ablehnen', 'nur notwendige', 'nur notwendige cookies', 'nur erforderliche', 'nur essenzielle cookies akzeptieren', 'weiter ohne einwilligung',
    'rifiuta', 'rifiuta tutto', 'rifiuta tutti', 'rifiuta tutti i cookie', 'continua senza accettare', 'solo necessari',
    'weigeren', 'alles weigeren', 'alles afwijzen', 'afwijzen', 'alleen noodzakelijk', 'alleen noodzakelijke cookies',
  ]);
  const ABOUT = /cookie|consent|gdpr|lgpd|rgpd|dsgvo/i;
  const PAID = /subscri|suscri|abonn|assin(e|ar|atura)|abbona/i;
  const said = (el) => (el.innerText || el.value || el.getAttribute('aria-label') || '').toLowerCase().replace(/\s+/g, ' ').replace(/[\s.!×✕→>]+$/, '').trim();
  const seen = (el) => el.getClientRects().length > 0 && el.checkVisibility({ visibilityProperty: true, opacityProperty: true }) && !el.disabled;
  const leaves = (el) => { const link = el.closest('a[href]'); return !!link && !/^(#|javascript:)/i.test(link.getAttribute('href')) };
  // The notice a button is in: what floats over the page, or is a dialog, and is about cookies.
  const notice = (el) => {
    for (let at = el.parentElement ?? el.getRootNode().host; at && at !== document.body && at !== document.documentElement; at = at.parentElement ?? at.getRootNode().host) {
      const floats = /^(fixed|sticky)$/.test(getComputedStyle(at).position) || at.matches('dialog,[role="dialog"],[role="alertdialog"]');
      if (floats && ABOUT.test(at.textContent + ' ' + at.id + ' ' + at.className)) return at;
    }
    return window.top !== window ? document.body : null;
  };
  const refusal = () => {
    const roots = [document, ...['#usercentrics-root', '#usercentrics-cmp-ui'].map((s) => document.querySelector(s)?.shadowRoot).filter(Boolean)];
    for (const root of roots) {
      for (const el of root.querySelectorAll(KNOWN)) if (seen(el) && !leaves(el) && !PAID.test(notice(el)?.textContent ?? '')) return el;
      for (const el of root.querySelectorAll('button,[role="button"],input[type="button"],input[type="submit"],a')) {
        if (!NO.has(said(el)) || !seen(el) || leaves(el)) continue;
        const box = notice(el);
        if (box && !PAID.test(box.textContent)) return el;
      }
    }
    return null;
  };
  // For 15 seconds: a button may be drawn before it works, so one still there is pressed again, three times at most.
  let looks = 0, presses = 0, wait = 0;
  const timer = setInterval(() => {
    if (++looks > 30 || presses >= 3) return clearInterval(timer);
    if (!document.body || wait-- > 0) return;
    const el = refusal();
    if (el) { presses++; wait = 2; el.click(); }
  }, 500);
})();
