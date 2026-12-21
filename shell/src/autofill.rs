//! Addresses and cards kept for filling forms (Settings › Privacy & security › Addresses & cards), sealed to the
//! Windows account like the passwords. A page's script says when a field of a form that takes one is gone into
//! (`DETECT`); ui/autofill.luau offers what's kept, and a click fills it into the frame that asked, a card only after
//! Windows Hello. A card's security code is never kept or filled.
use serde_json::{json, Map, Value};

/// What an address has, named as HTML's `autocomplete` names it.
const ADDRESS: &[&str] = &["name", "email", "tel", "street-address", "address-line2", "address-level2", "address-level1", "postal-code", "country-name"];

#[derive(Default, Clone, PartialEq, Debug)]
pub struct Kept {
    pub addresses: Vec<Map<String, Value>>,
    pub cards: Vec<Map<String, Value>>,
}

fn path() -> std::path::PathBuf { crate::store::profile().join("autofill.dat") }

/// Only the fields `names` lists, trimmed; none when `needed` is missing.
fn entry(v: &Value, names: &[&str], needed: &str) -> Option<Map<String, Value>> {
    let m: Map<String, Value> = names.iter().filter_map(|n| Some((n.to_string(), v.get(*n)?.as_str().map(str::trim).filter(|s| !s.is_empty())?.into()))).collect();
    m.contains_key(needed).then_some(m)
}
fn address(v: &Value) -> Option<Map<String, Value>> { entry(v, ADDRESS, "street-address") }
/// A card with its number's check digit right and a date: digits only, "07" and "2029".
fn card(v: &Value) -> Option<Map<String, Value>> {
    let digits = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").chars().filter(char::is_ascii_digit).collect::<String>();
    let (number, month, year) = (digits("cc-number"), digits("cc-exp-month").parse::<u32>().ok()?, digits("cc-exp-year").parse::<u32>().ok()?);
    let year = if year < 100 { 2000 + year } else { year };
    if !(12..=19).contains(&number.len()) || !luhn(&number) || !(1..=12).contains(&month) || !(2000..2100).contains(&year) { return None }
    let mut m = entry(v, &["cc-name"], "cc-name").unwrap_or_default();
    m.insert("cc-number".into(), number.into());
    m.insert("cc-exp-month".into(), format!("{month:02}").into());
    m.insert("cc-exp-year".into(), year.to_string().into());
    Some(m)
}
fn luhn(number: &str) -> bool {
    number.bytes().rev().enumerate().map(|(i, b)| { let d = u32::from(b - b'0') * (1 + i as u32 % 2); if d > 9 { d - 9 } else { d } }).sum::<u32>() % 10 == 0
}

impl Kept {
    /// What's kept, and whether it may be written over: a file that doesn't open is left alone.
    pub fn load() -> Option<Kept> {
        if crate::store::private() { return Some(Kept::default()) }
        match std::fs::read(path()) {
            Ok(d) => Some(Kept::parse(&serde_json::from_slice(&crate::passwords::dpapi(&d, false)?).ok()?)),
            Err(e) => (e.kind() == std::io::ErrorKind::NotFound).then(Kept::default),
        }
    }
    fn parse(v: &Value) -> Kept {
        let list = |k: &str, of: fn(&Value) -> Option<Map<String, Value>>| v[k].as_array().into_iter().flatten().filter_map(of).collect();
        Kept { addresses: list("addresses", address), cards: list("cards", card) }
    }
    fn save(&self) -> bool {
        if crate::store::private() { return false }
        let tmp = path().with_extension("tmp");
        crate::passwords::dpapi(json!({"addresses": self.addresses, "cards": self.cards}).to_string().as_bytes(), true)
            .is_some_and(|d| std::fs::write(&tmp, d).and_then(|()| std::fs::rename(&tmp, path())).is_ok())
    }

    /// Settings' form: `{kind, i, …fields}`, `i` the address it changes, none for a new one. An error to say.
    pub fn put(v: &Value) -> Result<(), &'static str> {
        let mut kept = Kept::load().ok_or("Couldn't open what's saved")?;
        if v["kind"] == "card" {
            let card = card(v).ok_or("This card's number or date isn't right")?;
            kept.cards.retain(|c| c["cc-number"] != card["cc-number"]);
            kept.cards.push(card);
        } else {
            let new = address(v).ok_or("An address needs a street")?;
            match v["i"].as_u64().and_then(|i| kept.addresses.get_mut(i as usize)) { Some(old) => *old = new, None => kept.addresses.push(new) }
        }
        kept.save().then_some(()).ok_or("Couldn't save it")
    }
    pub fn delete(kind: &str, i: usize) {
        let Some(mut kept) = Kept::load() else { return };
        let list = if kind == "card" { &mut kept.cards } else { &mut kept.addresses };
        if i < list.len() { list.remove(i); kept.save(); }
    }
    /// For the interface: the addresses whole, of a card only its last digits, name and date.
    pub fn shown(&self) -> Value {
        let s = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        json!({"addresses": self.addresses, "cards": self.cards.iter().map(|c| {
            let number = s(c, "cc-number");
            json!({"last": number[number.len() - 4..], "name": s(c, "cc-name"), "exp": format!("{}/{}", s(c, "cc-exp-month"), &s(c, "cc-exp-year")[2..])})
        }).collect::<Vec<_>>()})
    }
}

/// `of(field)`: which part of an address or a card a field takes, by its `autocomplete`, else by its name and label (English,
/// Portuguese and Spanish); "" for none. `form(field)`: the shown fields of its form that take one of the same kind.
/// shortcut: a number, district or complement asked for in fields of their own is left to the person.
const FIELDS: &str = r#"
const shown = (i) => i.getClientRects().length > 0 && (!i.checkVisibility || i.checkVisibility({ opacityProperty: true, visibilityProperty: true }));
const TOKENS = { name: 1, 'given-name': 1, 'family-name': 1, email: 1, tel: 1, 'tel-national': 1, 'street-address': 1, 'address-line1': 1, 'address-line2': 1, 'address-level2': 1, 'address-level1': 1, 'postal-code': 1, country: 1, 'country-name': 1,
  'cc-name': 1, 'cc-number': 1, 'cc-exp': 1, 'cc-exp-month': 1, 'cc-exp-year': 1 };
const NAMES = [['', /cvv|cvc|csc|security.?code|c[oó]d(igo)?.?(de.?)?seguran|search|busca|coupon|cupom|user.?name|company|empresa/i],
  ['cc-number', /card.?(number|num|no\b)|cc.?(number|num)|n[uú]m(ero)?.{0,4}(cart|tarj)/i], ['cc-name', /card.?holder|name.?on.?card|cc.?name|(nome|nombre|titular).{0,12}(cart|tarj)/i],
  ['cc-exp-month', /exp\w*.{0,6}(month|mm\b)|(m[eê]s|mes).{0,6}(val|venc)/i], ['cc-exp-year', /exp\w*.{0,6}(year|yy)|(ano|año).{0,6}(val|venc)/i], ['cc-exp', /expir|exp.?date|cc.?exp|validade|vencim/i],
  ['email', /e-?mail|correo/i], ['tel', /phone|\btel|celular|telefone|m[oó]vil/i], ['postal-code', /zip|postal|postcode|\bcep\b/i], ['country', /country|\bpa[ií]s\b/i],
  ['address-line2', /address.?(line.?)?2|apt|suite|complemento/i], ['address-line1', /street|address|endere[cç]o|logradouro|direcci[oó]n|\brua\b/i],
  ['address-level2', /city|cidade|ciudad|town/i], ['address-level1', /state|province|estado|provincia|\buf\b/i],
  ['given-name', /first.?name|given.?name|primeiro.?nome/i], ['family-name', /last.?name|family.?name|surname|sobrenome|apellido/i], ['name', /full.?name|your.?name|nome.?completo|^\s*(name|nome|nombre)\b/i]];
const of = (i) => {
  if (!(i instanceof HTMLInputElement || i instanceof HTMLSelectElement || i instanceof HTMLTextAreaElement) || i.disabled || i.readOnly || (i instanceof HTMLInputElement && !/^(text|email|tel|number|month|)$/.test(i.type))) return '';
  const token = (i.autocomplete || '').toLowerCase().split(/\s+/).pop();
  if (TOKENS[token]) return token;
  if (/^(cc-csc|one-time-code|username|organization|new-password|current-password|bday)/.test(token)) return '';
  const words = [i.name, i.id, i.getAttribute('aria-label'), i.placeholder, i.labels && i.labels[0] && i.labels[0].textContent].map((w) => (w || '').slice(0, 80));
  for (const w of words) for (const [t, r] of NAMES) if (w && r.test(w.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[_-]+/g, ' '))) return t;
  return '';
};
const isCard = (t) => t.startsWith('cc-');
const form = (i) => [...(i.form || document).querySelectorAll('input,select,textarea')].filter((x) => shown(x) && of(x) && isCard(of(x)) === isCard(of(i)));
"#;

/// Says "card" or "address" when a field of a form that takes one is gone into. An email or a name alone is no address.
pub fn detect() -> String {
    format!(r#"((say) => {{ try {{ {FIELDS}
addEventListener('focusin', (e) => {{
  const i = e.target, t = of(i);
  if (!t) return;
  const all = form(i).map(of);
  if (isCard(t) ? all.includes('cc-number') : all.some((x) => /^(street-address|address-l|postal)/.test(x)) && all.length > 1) say(isCard(t) ? 'card' : 'address');
}}, true);
}} catch (e) {{}} }})"#)
}

/// Fills `entry` into the form of the field in focus, only in a page of `origin`: shown fields, as if typed.
pub fn fill(origin: &str, entry: &Map<String, Value>) -> String {
    format!(r#"(() => {{ if (location.origin !== {}) return;
const v = {}; {FIELDS}
const from = document.activeElement && of(document.activeElement) ? document.activeElement : [...document.querySelectorAll('input,select,textarea')].find((i) => shown(i) && of(i) && isCard(of(i)) === ('cc-number' in v));
if (!from || isCard(of(from)) !== ('cc-number' in v)) return;
const same = (a, b) => (a || '').trim().toLowerCase() === (b || '').trim().toLowerCase();
const parts = (v.name || '').split(/\s+/), mm = v['cc-exp-month'], yyyy = v['cc-exp-year'] || '';
const all = form(from), line2 = all.some((i) => of(i) === 'address-line2');
const want = (i, t) => {{
  if (t === 'given-name') return parts[0];
  if (t === 'family-name') return parts.slice(1).join(' ');
  if (t === 'tel-national') return v.tel;
  if (t === 'country') return v['country-name'];
  if (t === 'address-line1' || t === 'street-address') return v['street-address'] && [v['street-address'], line2 ? '' : v['address-line2']].filter(Boolean).join(i instanceof HTMLTextAreaElement ? '\n' : ', ');
  if (t === 'cc-exp') return i.type === 'month' ? yyyy + '-' + mm : mm + '/' + (i.maxLength === 7 || /y{{4}}|a{{4}}/i.test(i.placeholder) ? yyyy : yyyy.slice(2));
  if (t === 'cc-exp-year') return i.maxLength === 2 || /^(yy|aa)$/i.test(i.placeholder) ? yyyy.slice(2) : yyyy;
  return v[t];
}};
const named = (code, name) => ['en', 'pt', 'es', document.documentElement.lang || 'en'].some((l) => {{ try {{ return same(new Intl.DisplayNames([l], {{ type: 'region' }}).of(code.toUpperCase()), name); }} catch (e) {{ return false; }} }});
for (const i of all) {{
  const t = of(i), x = want(i, t);
  if (!x) continue;
  if (i instanceof HTMLSelectElement) {{
    const o = [...i.options].find((o) => same(o.value, x) || same(o.text, x) || (/^cc-exp-/.test(t) && o.value && (+o.value === +x || +o.value === +x % 100))
      || (/^country/.test(t) && /^[a-z]{{2}}$/i.test(o.value) && named(o.value, x)));
    if (!o) continue;
    i.value = o.value;
  }} else Object.getOwnPropertyDescriptor(Object.getPrototypeOf(i), 'value').set.call(i, x);
  i.dispatchEvent(new Event('input', {{ bubbles: true }})); i.dispatchEvent(new Event('change', {{ bubbles: true }}));
}}
}})()"#, json!(origin), Value::Object(entry.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_kept_without_its_code_and_shown_by_its_end() {
        let typed = json!({"cc-name": " Ana ", "cc-number": "4242 4242 4242 4242", "cc-exp-month": "7", "cc-exp-year": "29", "cc-csc": "123"});
        let c = card(&typed).unwrap();
        assert_eq!(Value::Object(c.clone()), json!({"cc-name": "Ana", "cc-number": "4242424242424242", "cc-exp-month": "07", "cc-exp-year": "2029"}));
        let kept = Kept { addresses: vec![], cards: vec![c] };
        assert_eq!(kept.shown()["cards"], json!([{"last": "4242", "name": "Ana", "exp": "07/29"}]));
        assert_eq!(Kept::parse(&json!({"cards": kept.cards})), kept);
        for (k, v) in [("cc-number", "4242 4242 4242 4243"), ("cc-exp-month", "13"), ("cc-exp-year", "")] {
            let mut bad = typed.clone();
            bad[k] = v.into();
            assert!(card(&bad).is_none(), "{k}");
        }
        assert!(address(&json!({"name": "Ana"})).is_none());
    }
}
