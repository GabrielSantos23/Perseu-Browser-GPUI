//! Sign-in codes from email (Ask's navbar/code_offer.luau and its email_codes integrations): when a page's code field
//! takes the focus, the webmail this browser is signed in to (Gmail, Outlook, Proton Mail, Yahoo Mail) is opened in a
//! hidden page of the same profile and its list read (sender, subject, preview and time: nothing is opened, so nothing
//! is marked read). The newest code from the last ten minutes is offered under the field; Fill puts it in, and the
//! code's mail is then left, marked read, archived or deleted, as Settings › Passwords says. Codes stay in memory.
use crate::anim::OUT;
use crate::draw::{self, icon, text, W};
use crate::theme::{lerp_color, radius, ty, C};
use crate::App;
use eframe::egui::{self, Align2, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

/// The mailboxes read, each in a hidden page: its page id, where it opens, and its name.
pub const MAILS: [(u32, &str, &str); 4] = [
    (u32::MAX - 1, "https://mail.google.com/mail/u/0/#inbox", "Gmail"),
    (u32::MAX - 2, "https://outlook.live.com/mail/inbox", "Outlook"),
    (u32::MAX - 3, "https://mail.proton.me/", "Proton Mail"),
    (u32::MAX - 4, "https://mail.yahoo.com/d/folders/1", "Yahoo Mail"),
];
/// Where Settings sends someone to sign in to each.
pub const SIGN_IN: [&str; 4] = ["https://mail.google.com/", "https://outlook.live.com/mail/", "https://mail.proton.me/", "https://mail.yahoo.com/"];
/// How long a code field waits for mail, how often the lists are read meanwhile, and how far back a code counts.
pub(crate) const WAIT: f64 = 75.0;
pub(crate) const EVERY: f64 = 4.0;
pub(crate) const SINCE_MIN: f64 = 10.0;
/// How long Settings' check of the mailboxes may take.
const PROBE: f64 = 30.0;

/// Ask's code reading (email_codes.rs `extract`, codes.js), as its integrations run it in the mail's page: candidates
/// (4 to 8 digits, 3+3, letter-and-digit codes), each scored by what's around it, never a year, price, phone, date,
/// time, link or order number, and only from mail that talks about a code. `codeWhen` reads a row's time.
pub(crate) const CODE_LIB: &str = r##"
const CODE_KEYWORD = /\b(codes?|passcode|otp|verification|verify|one-time|one time|2fa|two-factor|pin|authentication|c[oó]digo|verifica[cç][aã]o|acesso|senha)\b/i;
const CODE_STRONG_BEFORE = /\b(code|passcode|otp|pin|c[oó]digo)( is| [eé])?\s*[:#-]?\s*$/;
const CODE_STRONG_AFTER = /^\s*(is|was|[eé])\s+(your|the|o seu|seu)\b/;
const CODE_REFERENCE = /\b(order|invoice|receipt|ref|reference|account|acct|tracking|ticket|case|booking|transaction|amount|total|price|phone|tel|call|fax|id|no|number|pedido|fatura|conta|valor|telefone|n[uú]mero)\b/;
const CODE_PROMO = /\b(promo|promotion|coupon|discount|checkout|voucher|points|gift|save|cupom|desconto)\b/;
const CODE_CURRENCY_AFTER = /^\s?(usd|eur|gbp|brl|dollars|pounds|euros|reais)\b/;
const CODE_PHONE = /\+?\(?[0-9][0-9 ().-]{7,}[0-9]/g;
const CODE_BEFORE = 24, CODE_NEAR = 48, CODE_PROMO_NEAR = 32;
const codeSlice = (chars, from, to) => chars.slice(Math.min(from, chars.length), Math.min(to, chars.length)).join('');
const codeDigit = (c) => c >= '0' && c <= '9';
const codeUpper = (c) => c >= 'A' && c <= 'Z';
const codeAlnum = (c) => codeDigit(c) || codeUpper(c) || (c >= 'a' && c <= 'z');
const codeUpperOrDigit = (run) => run.every((c) => codeUpper(c) || codeDigit(c));
const codeSpace = (c) => /\s/.test(c);
const codeCandidates = (chars) => {
  const runs = [];
  let at = 0;
  while (at < chars.length) {
    if (codeAlnum(chars[at])) { const start = at; while (at < chars.length && codeAlnum(chars[at])) at += 1; runs.push([start, at]); }
    else at += 1;
  }
  const found = [];
  let index = 0;
  while (index < runs.length) {
    const [start, end] = runs[index];
    const run = chars.slice(start, end);
    const digits = run.every(codeDigit);
    if (index + 1 < runs.length) {
      const [nextStart, nextEnd] = runs[index + 1];
      const next = chars.slice(nextStart, nextEnd);
      const joined = nextStart === end + 1 && (chars[end] === ' ' || chars[end] === '-');
      if (joined && digits && run.length === 3 && next.length === 3 && next.every(codeDigit)) {
        found.push({ start, end: nextEnd, code: run.concat(next).join(''), numeric: true }); index += 2; continue;
      }
      const both = run.concat(next);
      if (joined && chars[end] === '-' && run.length >= 3 && run.length <= 5 && next.length >= 3 && next.length <= 5
        && codeUpperOrDigit(run) && codeUpperOrDigit(next) && both.some(codeDigit) && both.some(codeUpper)) {
        found.push({ start, end: nextEnd, code: codeSlice(chars, start, nextEnd), numeric: false }); index += 2; continue;
      }
    }
    if (digits && run.length >= 4 && run.length <= 8) found.push({ start, end, code: run.join(''), numeric: true });
    else if (!digits && run.length >= 6 && run.length <= 10 && codeUpperOrDigit(run) && run.some(codeDigit) && run.some(codeUpper)) found.push({ start, end, code: run.join(''), numeric: false });
    index += 1;
  }
  return found;
};
const codeScore = (chars, candidate, phones, inSubject) => {
  const { start, end } = candidate;
  if (phones.some(([from, to]) => start < to && end > from)) return null;
  const beforeChar = start > 0 ? chars[start - 1] : null;
  const afterChar = end < chars.length ? chars[end] : null;
  const digitAt = (i) => i < chars.length && codeDigit(chars[i]);
  if (beforeChar !== null && ('.,:/$#=&?+%@_'.includes(beforeChar) || (beforeChar === '-' && start >= 2 && digitAt(start - 2)))) return null;
  if (afterChar !== null && (':/%@_'.includes(afterChar) || ('.,-'.includes(afterChar) && digitAt(end + 1)))) return null;
  let wordStart = 0;
  for (let i = start - 1; i >= 0; i -= 1) if (codeSpace(chars[i])) { wordStart = i + 1; break; }
  let wordEnd = chars.length;
  for (let i = end; i < chars.length; i += 1) if (codeSpace(chars[i])) { wordEnd = i; break; }
  const word = codeSlice(chars, wordStart, wordEnd).toLowerCase();
  if (word.includes('://') || word.includes('www.') || word.startsWith('http') || word.includes('@')) return null;
  const before = codeSlice(chars, Math.max(0, start - CODE_BEFORE), start).toLowerCase();
  const after = codeSlice(chars, end, end + CODE_BEFORE).toLowerCase();
  if (CODE_CURRENCY_AFTER.test(after)) return null;
  if (CODE_PROMO.test(codeSlice(chars, Math.max(0, start - CODE_PROMO_NEAR), end + CODE_PROMO_NEAR).toLowerCase())) return null;
  const labelled = CODE_STRONG_BEFORE.test(before);
  const named = CODE_STRONG_AFTER.test(after);
  if (!labelled && (CODE_REFERENCE.test(before) || CODE_REFERENCE.test(after))) return null;
  if (candidate.numeric && candidate.code.length === 4) { const year = Number(candidate.code); if (year >= 1900 && year <= 2100 && !labelled) return null; }
  if (!candidate.numeric && !labelled && !named) return null;
  let points = candidate.numeric && candidate.code.length === 6 ? 3 : 1;
  if (inSubject) points += 2;
  if (labelled || named) points += 5;
  if (CODE_KEYWORD.test(codeSlice(chars, Math.max(0, start - CODE_NEAR), end + CODE_NEAR))) points += 3;
  return points;
};
const findCode = (subject, text) => {
  subject = String(subject || ''); text = String(text || '');
  if (!CODE_KEYWORD.test(subject) && !CODE_KEYWORD.test(text)) return null;
  let best = null;
  for (const [field, inSubject] of [[subject, true], [text, false]]) {
    const chars = Array.from(field);
    const phones = [];
    for (const found of field.matchAll(CODE_PHONE)) {
      if ((found[0].match(/[0-9]/g) || []).length < 9) continue;
      const from = Array.from(field.slice(0, found.index)).length;
      phones.push([from, from + Array.from(found[0]).length]);
    }
    for (const candidate of codeCandidates(chars)) {
      const points = codeScore(chars, candidate, phones, inSubject);
      if (points !== null && points >= 4 && (best === null || points > best.points)) best = { points, code: candidate.code };
    }
  }
  return best ? best.code : null;
};
const CODE_MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];
const CODE_MESES = ['jan', 'fev', 'mar', 'abr', 'mai', 'jun', 'jul', 'ago', 'set', 'out', 'nov', 'dez'];
const codeMonth = (name) => { const n = name.toLowerCase().slice(0, 3); const i = CODE_MONTHS.indexOf(n); return i >= 0 ? i : CODE_MESES.indexOf(n); };
const codeWhen = (stamp, clock) => {
  const at = (year, month, day, hour, minute, meridiem) => {
    let h = Number(hour) % (meridiem ? 12 : 24);
    if (meridiem && meridiem.toLowerCase() === 'pm') h += 12;
    const y = Number(year) < 100 ? 2000 + Number(year) : Number(year);
    if (month < 0 || month > 11 || Number(day) < 1 || Number(day) > 31) return null;
    return new Date(y, month, Number(day), h, Number(minute), 0, 0).getTime();
  };
  const text = String(stamp || '').replace(/[\u202f\u00a0]/g, ' ').trim();
  if (/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(text)) { const iso = Date.parse(text); if (!Number.isNaN(iso)) return iso; }
  if (/^\d{10,13}$/.test(text)) return Number(text) * (text.length === 10 ? 1000 : 1);
  const months = '(' + CODE_MONTHS.concat(CODE_MESES).join('|') + ')[a-zç]*\\.?';
  const time = '(?:,?\\s+(?:at\\s+|às\\s+)?)(\\d{1,2}):(\\d{2})(?::\\d{2})?\\s*([ap]\\.?\\s?m\\.?)?';
  const mer = (m) => (m ? m.replace(/[.\s]/g, '') : m);
  let m = text.match(new RegExp('\\b' + months + '\\s+(\\d{1,2}),?\\s+(\\d{4})' + time, 'i'));
  if (m) return at(m[3], codeMonth(m[1]), m[2], m[4], m[5], mer(m[6]));
  m = text.match(new RegExp('\\b(\\d{1,2})\\s+(?:de\\s+)?' + months + ',?\\s+(?:de\\s+)?(\\d{4})' + time, 'i'));
  if (m) return at(m[3], codeMonth(m[2]), m[1], m[4], m[5], mer(m[6]));
  m = text.match(new RegExp('\\b(\\d{1,2})/(\\d{1,2})/(\\d{2,4})' + time, 'i'));
  if (m) {
    const us = Number(m[1]) <= 12 ? at(m[3], Number(m[1]) - 1, m[2], m[4], m[5], mer(m[6])) : null;
    if (us !== null && us <= Date.now() + 86400000) return us;
    return at(m[3], Number(m[2]) - 1, m[1], m[4], m[5], mer(m[6]));
  }
  const short = String(clock || text).replace(/[\u202f\u00a0]/g, ' ').trim().match(/^(\d{1,2}):(\d{2})\s*([ap]\.?\s?m\.?)?$/i);
  if (!short) return null;
  const today = new Date();
  const stampToday = at(today.getFullYear(), today.getMonth(), today.getDate(), short[1], short[2], mer(short[3]));
  return stampToday > Date.now() + 5 * 60000 ? stampToday - 86400000 : stampToday;
};
"##;

/// Read in a mailbox's page (`SINCE` ms since the epoch, `N` the read's count, `PREFIX` the console prefix): says
/// `out` when it's signed out, `wait` while its list loads, or `ready` with the codes that arrived since then. Each
/// mailbox's list as Ask's *_recent_codes integrations read it.
pub(crate) const SCRAPER: &str = r##"(() => { try {
const log = (window.__perseusLog ||= (() => { const f = document.createElement('iframe'); f.style.display = 'none'; document.documentElement.appendChild(f); return f.contentWindow.console.log.bind(f.contentWindow.console); })()), since = __SINCE__, n = __N__, probe = __PROBE__;
__LIB__
const say = (o) => log('__PREFIX__' + JSON.stringify(o));
const url = location.href, host = location.host;
const codes = [];
const keep = (row, position) => {
  const code = findCode(row.subject, row.text);
  if (!code || !row.id) return;
  if (row.when !== null && row.when < since) return;
  if (row.when === null && position > 2) return;
  codes.push({ code, sender: row.sender, when: row.when, id: row.id });
};
const ready = (rows) => { rows.forEach(keep); say({ state: 'ready', codes }); };
const text = document.body ? document.body.innerText : '';
if (/^https:\/\/(accounts|workspace|www)\.google\.com\//.test(url)) return say({ state: 'out' });
if (/^https:\/\/(login\.live\.com|login\.microsoftonline\.com|www\.microsoft\.com)\//.test(url) || (host.startsWith('outlook.') && /\/owa\/?(\?|$)/.test(url))) return say({ state: 'out' });
if (/^https:\/\/account\.proton\.me\//.test(url) || (host === 'mail.proton.me' && /\/login\b/.test(url))) return say({ state: 'out' });
if (/^https:\/\/(login|guce)\.yahoo\.com\//.test(url)) return say({ state: 'out' });
// Past the sign-in pages on the mailbox itself: signed in, which is all Settings asks (Proton sends you away from
// its app only once it loads, so it is read as before).
if (probe && /^(mail\.google\.com|outlook\.(live|office|office365)\.com|outlook\.cloud\.microsoft|mail\.yahoo\.com)$/.test(host)) return say({ state: 'ready', codes: [] });
if (host === 'mail.google.com') {
  // A search that stops at the window, spam included. Each read takes the last search's results, then asks again a
  // second earlier, so the next read has Gmail's newest (changing it before reading left every read mid-search).
  const want = '#search/' + encodeURIComponent('in:anywhere after:' + (Math.floor(since / 1000) - n));
  const again = () => { location.hash = want; };
  if (!location.hash.startsWith('#search/in%3Aanywhere')) { again(); return say({ state: 'wait' }); }
  const main = [...document.querySelectorAll('[role="main"]')].find((node) => node.offsetParent);
  if (!main) return say({ state: 'wait' });
  const rows = [...main.querySelectorAll('tr[role="row"]')].filter((row) => row.offsetParent);
  if (!rows.length && !/No messages matched your search|didn't match any|Nenhuma mensagem corresponde/i.test(main.innerText)) return say({ state: 'wait' });
  setTimeout(again, 0);
  return ready(rows.slice(0, 50).map((row) => {
    const ids = row.querySelector('[data-thread-id]');
    const thread = ids ? ids.getAttribute('data-thread-id') || '' : '';
    const sender = row.querySelector('[email]');
    const when = row.querySelector('td.xW span[title], td span[title][aria-label]');
    const subject = row.querySelector('span.bog');
    const snippet = row.querySelector('span.y2');
    return {
      // Gmail's rows carry the thread's id now (#thread-f:…), once the message's (msg-f:…).
      id: (thread.match(/(?:msg|thread)-f:\d+/) || [''])[0],
      sender: sender ? sender.getAttribute('name') || sender.getAttribute('email') || '' : '',
      subject: subject ? subject.innerText.trim() : '',
      text: snippet ? snippet.innerText.replace(/^\s*-\s*/, '').trim() : '',
      when: codeWhen(when ? when.getAttribute('title') || '' : '', ''),
    };
  }));
}
if (/^outlook\.(live|office|office365)\.com$/.test(host) || host === 'outlook.cloud.microsoft') {
  const list = document.querySelector('[role="listbox"], [aria-label="Message list"], [data-app-section="MessageList"]');
  const rows = [...document.querySelectorAll('[role="option"][data-convid], div[data-convid]')].filter((row) => row.offsetParent);
  if (!rows.length) return list && /Nothing in (the )?(inbox|focused|folder)|All caught up|This folder is empty|Nada na pasta|Tudo em dia/i.test(text) ? ready([]) : say({ state: 'wait' });
  const seen = new Set(), items = [];
  for (const row of rows) {
    const id = row.getAttribute('data-convid');
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const lines = row.innerText.split('\n').map((line) => line.trim()).filter(Boolean);
    const titles = [...row.querySelectorAll('[title]')].map((node) => node.getAttribute('title') || '');
    const stamp = titles.find((title) => /\d{1,2}:\d{2}/.test(title) && /\d{4}|\d{1,2}\/\d{1,2}/.test(title)) || '';
    const time = lines.find((line) => /^(\d{1,2}:\d{2}\s*(AM|PM)?|(mon|tue|wed|thu|fri|sat|sun|seg|ter|qua|qui|sex|s[aá]b|dom)\w*\.? \d{1,2}:\d{2}\s*(AM|PM)?|\d{1,2}\/\d{1,2}\/\d{2,4}|yesterday|today|ontem|hoje)$/i.test(line)) || '';
    const rest = lines.slice(1).filter((line) => line !== time);
    items.push({ id, sender: lines[0] || '', subject: rest[0] || '', text: rest.slice(1).join(' '), when: codeWhen(stamp, time) });
    if (items.length >= 30) break;
  }
  return ready(items);
}
if (host === 'mail.proton.me') {
  const session = (location.pathname.match(/^\/u\/(\d+)\//) || [])[1];
  if (!session) return say({ state: 'wait' });
  if (!/\/all-mail\b/.test(location.pathname)) { location.href = '/u/' + session + '/all-mail'; return say({ state: 'wait' }); }
  const loading = !!document.querySelector('[data-testid="message-list-loading"], .item-loading');
  const rows = [...document.querySelectorAll('[data-shortcut-target="item-container"]')];
  if (loading || (!rows.length && !/No messages found|No messages|didn't find any|Nenhuma mensagem/i.test(text))) return say({ state: 'wait' });
  return ready(rows.slice(0, 30).map((row) => {
    const sender = row.querySelector('[data-testid$=":sender-address"]');
    const subject = row.querySelector('[data-testid$=":subject"]');
    const time = row.querySelector('time') || row.querySelector('[data-testid*="date"]');
    const subj = subject ? subject.innerText.trim() : '';
    const all = row.innerText.replace(/\s+/g, ' ').trim().slice(0, 400);
    return {
      id: row.getAttribute('data-element-id') || '',
      sender: sender ? sender.innerText.trim() : '',
      subject: subj,
      text: subj && all.includes(subj) ? all.split(subj).join(' ') : all,
      when: codeWhen(time ? time.getAttribute('datetime') || '' : '', time ? time.innerText.trim() : ''),
    };
  }));
}
if (host === 'mail.yahoo.com') {
  const list = document.querySelector('[data-test-id="virtual-list"], [data-test-id="message-list"], [role="list"]');
  const rows = [...document.querySelectorAll('[data-test-id="message-list-item"]')];
  if (!rows.length) return list && /no (messages|emails) in (your )?(inbox|this folder)|your inbox is empty/i.test(text) ? ready([]) : say({ state: 'wait' });
  return ready(rows.slice(0, 30).map((row) => {
    const senders = row.querySelector('[data-test-id="senders"]');
    const subject = row.querySelector('[data-test-id="message-subject"]');
    const snippet = row.querySelector('[data-test-id="snippet"]');
    const time = row.querySelector('time[datetime]') || row.querySelector('[data-test-id="message-date"]');
    const href = row.getAttribute('href') || (row.querySelector('a[href*="/messages/"]') || { getAttribute: () => '' }).getAttribute('href') || '';
    return {
      id: (href.match(/\/messages\/([^/?#]+)/) || [])[1] || row.getAttribute('data-test-id-message') || '',
      sender: senders ? senders.innerText.trim() : '',
      subject: subject ? subject.innerText.trim() : '',
      text: snippet ? (snippet.getAttribute('title') || snippet.innerText).replace(/\s+/g, ' ').trim() : '',
      when: codeWhen(time ? time.getAttribute('datetime') || time.getAttribute('title') || '' : '', time ? time.innerText.trim() : ''),
    };
  }));
}
say({ state: 'wait' });
} catch (e) {} })()"##;

/// After a code was filled (`ID` its message, `OP` read, archive or trash): opens that one message in its mailbox and
/// presses the toolbar's button, as Ask's *_code_message integrations do. Opening it marks it read. Says `wait` until
/// it has, then `done`, or `missing` when the button isn't there.
pub(crate) const TIDY: &str = r##"(() => { try {
const log = (window.__perseusLog ||= (() => { const f = document.createElement('iframe'); f.style.display = 'none'; document.documentElement.appendChild(f); return f.contentWindow.console.log.bind(f.contentWindow.console); })()), id = __ID__, op = __OP__;
const say = (s) => log('__PREFIX__' + JSON.stringify({ tidy: s }));
const names = {
  archive: ['Archive', 'Arquivar', 'Move to archive', 'Mover para o arquivo'],
  trash: ['Delete', 'Excluir', 'Move to trash', 'Mover para a lixeira', 'Trash', 'Lixeira'],
  read: ['Mark as read', 'Marcar como lida', 'Marcar como lido'],
};
const press = (selectors, labels) => {
  for (const s of selectors) { const el = document.querySelector(s); if (el) { el.click(); return true; } }
  const els = [...document.querySelectorAll('[role=button], button, [role=menuitem]')].filter((e) => e.offsetParent);
  for (const l of labels) {
    const el = els.find((e) => [e.getAttribute('aria-label'), e.getAttribute('data-tooltip'), e.getAttribute('title'), e.innerText].some((s) => (s || '').trim() === l));
    if (el) { el.click(); return true; }
  }
  return false;
};
const key = '__perseusTidy' + id;
const host = location.host;
if (host === 'mail.google.com') {
  const hex = BigInt(id.slice(id.indexOf(':') + 1)).toString(16);
  const open = document.querySelector('[data-message-id="#' + id + '"], [data-legacy-message-id="' + hex + '"]');
  if (!open) { if (location.hash !== '#all/' + hex) location.hash = '#all/' + hex; return say('wait'); }
  // Gmail marks the open message read a moment after it shows.
  if (!window[key]) { window[key] = 1; return say('wait'); }
  if (op === 'read') return say('done');
  return say(press([], names[op]) ? 'done' : 'missing');
}
if (host.startsWith('outlook.')) {
  if (!window[key]) {
    const row = [...document.querySelectorAll('[data-convid]')].find((node) => node.getAttribute('data-convid') === id);
    if (!row) return say('missing');
    row.click(); window[key] = 1; return say('wait');
  }
  if (op === 'read') { press([], names.read); return say('done'); }
  return say(press([], names[op]) ? 'done' : 'missing');
}
if (host === 'mail.proton.me') {
  const m = location.pathname.match(/^\/u\/(\d+)\//);
  if (!m) return say('wait');
  if (!location.pathname.includes('/all-mail/' + id)) { location.href = '/u/' + m[1] + '/all-mail/' + id; return say('wait'); }
  const sel = { archive: '[data-testid="toolbar:movetoarchive"]', trash: '[data-testid="toolbar:movetotrash"]', read: '[data-testid="toolbar:read"]' };
  if (op === 'read') { press([sel.read], names.read); return say('done'); }
  return say(press([sel[op]], names[op]) ? 'done' : 'wait');
}
if (host === 'mail.yahoo.com') {
  if (!location.pathname.includes('/messages/' + id)) { location.href = '/d/folders/1/messages/' + id; return say('wait'); }
  const sel = { archive: '[data-test-id="toolbar-archive"]', trash: '[data-test-id="toolbar-delete"]' };
  if (op === 'read') return say('done');
  return say(press([sel[op]], names[op]) ? 'done' : 'wait');
}
say('missing');
} catch (e) {} })()"##;

/// Put in each page's main frame: a code field taking the focus says where it is. `PREFIX` is the console prefix.
pub const FIELD_SCRIPT: &str = r##"(() => { try {
const log = console.log.bind(console);
const boxes = () => [...document.querySelectorAll('input')].filter((i) => i.maxLength === 1 && i.getClientRects().length);
const codey = (i) => {
  if (!(i instanceof HTMLInputElement) || !/^(text|tel|number|)$/.test(i.type)) return false;
  if (i.autocomplete === 'one-time-code') return true;
  if (i.maxLength === 1) return boxes().length >= 4;
  const s = [i.name, i.id, i.placeholder, i.getAttribute('aria-label'), i.autocomplete].join(' ');
  return /otp|one.?time|totp|2fa|mfa|verif|passcode|security.?code|auth.?code|sms|c[oó]digo|\bcode\b|token|\bpin\b/i.test(s);
};
// Every focus and click: the offer may have gone (another tab, a dismissal) and comes back with the field.
const report = (e) => {
  const f = e.target;
  if (!codey(f)) return;
  window.__perseusCode = f;
  let r = f.getBoundingClientRect();
  if (f.maxLength === 1) {
    const all = boxes().map((b) => b.getBoundingClientRect());
    r = { left: Math.min(...all.map((b) => b.left)), top: Math.min(...all.map((b) => b.top)), right: Math.max(...all.map((b) => b.right)), bottom: Math.max(...all.map((b) => b.bottom)) };
  }
  log('PREFIX' + JSON.stringify({ x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }));
};
addEventListener('focusin', report, true);
addEventListener('pointerdown', report, true);
} catch (e) {} })()"##;

/// Fills `code` into the field that asked (`FIELD_SCRIPT`), one character a box when it's a row of boxes.
pub fn fill_script(code: &str) -> String {
    format!(r#"(() => {{
const c = {}, f = window.__perseusCode;
if (!f || !f.isConnected) return;
const set = (el, v) => {{ Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v); el.dispatchEvent(new Event('input', {{ bubbles: true }})); el.dispatchEvent(new Event('change', {{ bubbles: true }})); }};
if (f.maxLength === 1) {{
  const boxes = [...document.querySelectorAll('input')].filter((i) => i.maxLength === 1 && i.getClientRects().length);
  boxes.forEach((b, k) => {{ if (k < c.length) set(b, c[k]); }});
  (boxes[Math.min(c.length, boxes.length) - 1] || f).focus();
}} else {{ f.focus(); set(f, c); }}
}})()"#, serde_json::to_string(code).unwrap_or_default())
}

/// What a mailbox was found to be, for Settings and the offer.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Status {
    /// Not looked at this run.
    #[default]
    Unknown,
    Checking,
    Connected,
    SignedOut,
    /// Its page never showed a list (or changed past reading).
    NotFound,
}

/// A code found: the code, who sent it, when (ms since the epoch, if the list said), and its mailbox and message.
#[derive(Clone)]
pub struct Found {
    pub code: String,
    pub sender: String,
    pub when: Option<f64>,
    pub slot: usize,
    pub id: String,
}

pub struct Offer {
    pub tab: u32,
    /// The field, in page points.
    pub field: Rect,
    pub since: f64,
    /// Codes count from here, ms since the epoch.
    pub since_ms: f64,
    pub found: Option<Found>,
}

/// The mailboxes' pages: their state, and the work they're doing.
#[derive(Default)]
pub struct Mail {
    pub status: [Status; 4],
    /// Reads so far (Gmail's search moves a second each), and when the last was.
    pub reads: u32,
    pub read_at: f64,
    /// Settings' check of where you're signed in runs until this.
    pub probe_until: f64,
    /// The code's mail being tidied after its fill: mailbox, message, what to do, since when.
    pub tidy: Option<(usize, String, &'static str, f64)>,
    /// Codes filled already: a site that asks again wants a new one.
    pub used: Vec<String>,
    /// Field reports are let be until then: the fill itself focuses the field.
    pub quiet_until: f64,
    /// Where you were signed out at the last look has been read from Settings.
    pub remembered: bool,
}

/// Mailboxes found signed out at the last look (kept in Settings, `mail_signed_in`) aren't opened to look for codes;
/// Settings › Passwords looks at them all again.
fn remembered(app: &mut App) {
    if app.mail.remembered {
        return;
    }
    app.mail.remembered = true;
    let kept: Vec<char> = app.opt("mail_signed_in").chars().collect();
    for (s, st) in app.mail.status.iter_mut().enumerate() {
        if *st == Status::Unknown && kept.get(s) == Some(&'n') {
            *st = Status::SignedOut;
        }
    }
}

/// Keeps what each mailbox was last found to be: y signed in, n signed out, ? not known.
fn remember(app: &mut App) {
    let now: String = app.mail.status.iter().map(|s| match s { Status::Connected => 'y', Status::SignedOut => 'n', _ => '?' }).collect();
    let mut kept: Vec<char> = app.opt("mail_signed_in").chars().chain(std::iter::repeat('?')).take(4).collect();
    for (k, c) in kept.iter_mut().zip(now.chars()) {
        if c != '?' {
            *k = c;
        }
    }
    let kept: String = kept.into_iter().collect();
    if kept != app.opt("mail_signed_in") {
        app.push(crate::Act::Set("mail_signed_in", kept));
    }
}

pub(crate) fn epoch_ms() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0) }

/// A code field took the focus in tab `tab`: the search starts (again).
pub fn start(app: &mut App, tab: u32, field: Rect) {
    if crate::store::private() || !app.flag("email_codes") || tab != app.active || app.a.now < app.mail.quiet_until {
        return;
    }
    remembered(app);
    // The field says so again (focus, a resize): the same search goes on, under it where it is now.
    if let Some(o) = app.code.as_mut().filter(|o| o.tab == tab) {
        o.field = field;
        return;
    }
    app.code = Some(Offer { tab, field, since: app.a.now, since_ms: epoch_ms() - SINCE_MIN * 60_000.0, found: None });
    for s in app.mail.status.iter_mut().filter(|s| **s != Status::SignedOut) {
        *s = Status::Checking;
    }
    app.mail.read_at = -EVERY;
}

/// Settings › Passwords opened: finds once where you're signed in.
pub fn probe(app: &mut App) {
    if crate::store::private() || app.mail.probe_until > 0.0 {
        return;
    }
    app.mail.probe_until = app.a.now + PROBE;
    app.mail.remembered = true;
    app.mail.status = [Status::Checking; 4];
    app.mail.read_at = -EVERY;
}

/// A mailbox's page answered (`SCRAPER` or `TIDY`).
pub fn answered(app: &mut App, id: u32, json: &str) {
    let Some(slot) = MAILS.iter().position(|m| m.0 == id) else { return };
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    if let Some(said) = v["tidy"].as_str() {
        if said != "wait" && app.mail.tidy.as_ref().is_some_and(|t| t.0 == slot) {
            app.mail.tidy = None;
        }
        return;
    }
    match v["state"].as_str() {
        Some("out") => app.mail.status[slot] = Status::SignedOut,
        Some("ready") => app.mail.status[slot] = Status::Connected,
        _ => return,
    }
    remember(app);
    let Some(o) = &mut app.code else { return };
    for c in v["codes"].as_array().into_iter().flatten() {
        let found = Found {
            code: c["code"].as_str().unwrap_or_default().to_string(),
            sender: c["sender"].as_str().unwrap_or_default().chars().take(32).collect(),
            when: c["when"].as_f64(),
            slot,
            id: c["id"].as_str().unwrap_or_default().to_string(),
        };
        // The newest wins; a code with no time only when there's none yet.
        let newer = match &o.found {
            None => true,
            Some(f) => found.when.unwrap_or(0.0) > f.when.unwrap_or(0.0),
        };
        if newer && !found.code.is_empty() && !app.mail.used.contains(&found.code) {
            o.found = Some(found);
        }
    }
}

/// Each frame: keeps a page open for each mailbox some work needs, reads them every few seconds, and lets the offer go
/// with its tab.
pub fn tick(app: &mut App, ctx: &egui::Context) {
    let now = app.a.now;
    if let Some(o) = &app.code {
        let gone = o.tab != app.active || app.tab(o.tab).is_none() || now - o.since > WAIT + if o.found.is_some() { 60.0 } else { 6.0 };
        if gone {
            app.code = None;
        }
    }
    if app.mail.tidy.as_ref().is_some_and(|t| now - t.3 > 25.0) {
        app.mail.tidy = None;
    }
    // Reading goes on after a find: a newer code (the one just asked for) replaces an older one.
    let searching = app.code.as_ref().is_some_and(|o| now - o.since < WAIT);
    let probing = now < app.mail.probe_until;
    if !probing && app.mail.probe_until > 0.0 {
        for s in app.mail.status.iter_mut().filter(|s| **s == Status::Checking) {
            *s = Status::NotFound;
        }
    }
    if !searching {
        if let Some(o) = &app.code {
            if now - o.since >= WAIT {
                for s in app.mail.status.iter_mut().filter(|s| **s == Status::Checking) {
                    *s = Status::NotFound;
                }
            }
        }
    }
    let since = app.code.as_ref().map(|o| o.since_ms).unwrap_or_else(epoch_ms);
    let read = now - app.mail.read_at >= if app.mail.tidy.is_some() { 1.2 } else { EVERY };
    let mut any = false;
    for (slot, (id, url, _)) in MAILS.iter().enumerate() {
        let tidying = app.mail.tidy.as_ref().filter(|t| t.0 == slot).cloned();
        let wanted = tidying.is_some() || (searching && app.mail.status[slot] != Status::SignedOut) || (probing && app.mail.status[slot] == Status::Checking);
        if !wanted {
            if app.web.has(*id) {
                app.web.close(*id);
            }
            continue;
        }
        any = true;
        if !app.web.has(*id) {
            app.web.open(*id, url);
            continue;
        }
        // Not waiting for the load to end: Gmail's never does in a hidden page, and the scripts wait for the mailbox themselves.
        if !read {
            continue;
        }
        let prefix = crate::web::MAIL_PREFIX.escape_unicode().to_string();
        let js = match tidying {
            Some((_, msg, op, _)) => TIDY.replace("__PREFIX__", &prefix).replace("__ID__", &serde_json::to_string(&msg).unwrap_or_default()).replace("__OP__", &format!("'{op}'")),
            None => SCRAPER.replace("__LIB__", CODE_LIB).replace("__PREFIX__", &prefix).replace("__SINCE__", &format!("{since:.0}")).replace("__N__", &app.mail.reads.to_string()).replace("__PROBE__", if searching { "false" } else { "true" }),
        };
        app.web.run_js(*id, &js);
    }
    if any {
        if read {
            app.mail.read_at = now;
            app.mail.reads += 1;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(400));
    }
}

/// "903063" → "903 063", "81723109" → "8172 3109".
pub(crate) fn grouped(code: &str) -> String {
    match code.len() {
        6 if code.chars().all(|c| c.is_ascii_digit()) => format!("{} {}", &code[..3], &code[3..]),
        8 if code.chars().all(|c| c.is_ascii_digit()) => format!("{} {}", &code[..4], &code[4..]),
        _ => code.to_string(),
    }
}

/// "Gmail", "Gmail and Outlook", "Gmail, Outlook and Proton Mail".
pub(crate) fn names(slots: &[usize]) -> String {
    let n: Vec<&str> = slots.iter().map(|&s| MAILS[s].2).collect();
    match n.len() {
        0 => String::new(),
        1 => n[0].to_string(),
        k => crate::l10n::f("{} and {}", &[&n[..k - 1].join(", "), &n[k - 1]]),
    }
}

/// "40 s ago", "3 min ago".
pub(crate) fn ago(when: Option<f64>) -> String {
    let Some(w) = when else { return String::new() };
    let s = ((epoch_ms() - w) / 1000.0).max(0.0) as u64;
    if s < 60 { crate::l10n::f("{} s ago", &[&s]) } else { crate::l10n::f("{} min ago", &[&(s / 60)]) }
}

/// The offer under the field: looking, the code with Fill, or nothing came.
pub fn draw(app: &mut App, ctx: &egui::Context) {
    let Some(o) = &app.code else { return };
    let Some(page) = app.web.page_rect(o.tab, ctx.pixels_per_point()) else { return };
    let (field, since, found) = (o.field, o.since, o.found.clone());
    let k = OUT.at(((app.a.now - since) * 1000.0 / 180.0).min(1.0) as f32, 0.18);
    // The mailboxes found signed in; until one answers, every one that may be.
    let connected: Vec<usize> = (0..4).filter(|&s| app.mail.status[s] == Status::Connected).collect();
    let open = if connected.is_empty() { (0..4).filter(|&s| app.mail.status[s] != Status::SignedOut).collect() } else { connected };
    let waited = app.a.now - since >= WAIT;
    let looking = found.is_none() && !open.is_empty() && !waited;
    // The spinner turns while looking; otherwise only the entrance animates.
    app.live(ctx, k < 1.0 || looking, 1000);
    // Found: the mailbox and time on top, the code big with its sender under it, Fill beside. Otherwise one status.
    let (w, h) = if found.is_some() { (340.0, 96.0) } else { (320.0, 60.0) };
    let mut pos = page.min + field.left_bottom().to_vec2() + Vec2::new(0.0, 8.0);
    pos.x = pos.x.clamp(page.left() + 8.0, (page.right() - w - 8.0).max(page.left()));
    if pos.y + h > page.bottom() - 8.0 {
        pos.y = page.min.y + field.top() - 8.0 - h;
    }
    let r = Rect::from_min_size(pos, Vec2::new(w, h));
    let round = 16.0;
    app.cover(r, round);
    let (title, detail) = match &found {
        Some(f) => (grouped(&f.code), f.sender.clone()),
        None if open.is_empty() => (crate::l10n::t("Sign in to your email").to_string(), crate::l10n::t("Gmail, Outlook, Proton Mail or Yahoo Mail, in this browser").to_string()),
        None if waited => (crate::l10n::t("No code arrived").to_string(), crate::l10n::f("Nothing new in {}", &[&names(&open)])),
        None => (crate::l10n::t("Looking for a code…").to_string(), crate::l10n::f("Checking {}", &[&names(&open)])),
    };
    let mail_icon = found.as_ref().and_then(|f| {
        let host = crate::web::host(MAILS[f.slot].1);
        crate::pages::site_icon(app, ctx, &host)
    });
    let mut fill = false;
    let mut dismiss = false;
    egui::Area::new(Id::new("code_offer")).order(Order::Tooltip).fixed_pos(r.min).show(ctx, |ui| {
        let p = ui.painter().clone();
        ui.set_opacity(k);
        draw::shadow(&p, r, draw::cr(round as u8), &draw::sh_toast(app.light), k);
        p.rect_filled(r, draw::cr(round as u8), app.c(C::toast_card));
        p.rect_stroke(r, draw::cr(round as u8), Stroke::new(1.0, app.c(C::line)), StrokeKind::Inside);
        ui.allocate_rect(r, Sense::click());
        let pad = 16.0;
        if let Some(f) = &found {
            // Header: where it came from and when.
            let hy = r.top() + 20.0;
            let ic = Pos2::new(r.left() + pad + 7.0, hy);
            match &mail_icon {
                Some(tex) => { p.image(tex.id(), Rect::from_center_size(ic, Vec2::splat(14.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE); }
                None => icon(ui, "mail", ic, 13.0, app.c(C::text_secondary)),
            }
            let mut head = crate::l10n::f("Code from {}", &[&MAILS[f.slot].2]);
            if f.when.is_some() {
                head = format!("{head} · {}", ago(f.when));
            }
            text(ui, &p, Pos2::new(r.left() + pad + 22.0, hy), Align2::LEFT_CENTER, &head, ty::NOTE, W::Medium, app.c(C::text_tertiary), Some(r.width() - 2.0 * pad - 60.0));
            let xr = Rect::from_center_size(Pos2::new(r.right() - pad - 6.0, hy), Vec2::splat(24.0));
            if app.icon_button(ui, xr, "code_x", "x", 12.0, "Dismiss", None, true) {
                dismiss = true;
            }
            // Body: the code, its sender under it, and Fill.
            let label = crate::l10n::t("Fill").to_string();
            let bw = (draw::text_w(ui, &label, ty::BODY, W::Semi) + 32.0).max(76.0);
            let br = Rect::from_min_size(Pos2::new(r.right() - pad - bw, r.top() + 44.0), Vec2::new(bw, 36.0));
            let room = br.left() - r.left() - pad - 12.0;
            text(ui, &p, Pos2::new(r.left() + pad, r.top() + 52.0), Align2::LEFT_CENTER, &title, 24.0, W::Semi, app.c(C::text), Some(room));
            text(ui, &p, Pos2::new(r.left() + pad, r.top() + 76.0), Align2::LEFT_CENTER, &detail, ty::SMALL, W::Regular, app.c(C::text_secondary), Some(room));
            let (res, hv) = app.hot(ui, br, "code_fill", Sense::click());
            p.rect_filled(br, draw::cr(radius::XL + 3), lerp_color(app.c(C::ink), app.c(C::ink_hover), hv));
            text(ui, &p, br.center(), Align2::CENTER_CENTER, &label, ty::BODY, W::Semi, app.c(C::on_ink), None);
            fill |= res.on_hover_text(crate::l10n::t("Put the code in the field")).clicked();
        } else {
            let c = Pos2::new(r.left() + pad + 10.0, r.center().y);
            if looking {
                // A quarter-turn arc going round: still looking.
                let a0 = (app.a.now * std::f64::consts::TAU * 0.9) as f32;
                let pts: Vec<Pos2> = (0..=20).map(|i| { let a = a0 + i as f32 / 20.0 * 4.4; c + Vec2::new(a.cos(), a.sin()) * 8.0 }).collect();
                p.circle_stroke(c, 8.0, Stroke::new(2.0, app.c(C::line)));
                p.add(egui::Shape::line(pts, Stroke::new(2.0, app.c(C::text_secondary))));
            } else {
                icon(ui, "mail", c, 16.0, app.c(C::text_secondary));
            }
            let tx = c.x + 22.0;
            let room = r.right() - pad - 32.0 - tx;
            text(ui, &p, Pos2::new(tx, r.center().y - 9.0), Align2::LEFT_CENTER, &title, ty::BODY, W::Medium, app.c(C::text), Some(room));
            text(ui, &p, Pos2::new(tx, r.center().y + 10.0), Align2::LEFT_CENTER, &detail, ty::SMALL, W::Regular, app.c(C::text_tertiary), Some(room));
            let xr = Rect::from_center_size(Pos2::new(r.right() - pad - 6.0, r.center().y), Vec2::splat(24.0));
            if app.icon_button(ui, xr, "code_x", "x", 12.0, "Dismiss", None, true) {
                dismiss = true;
            }
        }
    });
    if fill {
        if let Some(f) = found {
            app.web.run_js(app.active, &fill_script(&f.code));
            app.mail.used.push(f.code.clone());
            app.mail.quiet_until = app.a.now + 2.0;
            let op = match app.opt("code_mail_action") {
                "read" => Some("read"),
                "archive" => Some("archive"),
                "trash" => Some("trash"),
                _ => None,
            };
            if let Some(op) = op.filter(|_| !f.id.is_empty()) {
                app.mail.tidy = Some((f.slot, f.id, op, app.a.now));
                app.mail.read_at = -EVERY;
            }
        }
        dismiss = true;
    }
    if dismiss {
        app.code = None;
    }
}
