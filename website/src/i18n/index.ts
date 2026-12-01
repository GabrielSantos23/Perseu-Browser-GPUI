// The site's words in two languages. Both dictionaries have the same keys:
// `pt-br.ts` is typed against `en.ts`, so a forgotten string fails the build.
import { en, type TranslationKey } from "./en";
import { ptBR } from "./pt-br";

export type Lang = "en" | "pt-br";

export const LANGS: Lang[] = ["en", "pt-br"];
export const DEFAULT_LANG: Lang = "en";

const DICTS: Record<Lang, Record<TranslationKey, string>> = {
  en,
  "pt-br": ptBR,
};

export type { TranslationKey };

/** The string for `key`, with `{name}` placeholders filled in. */
export function t(lang: Lang, key: TranslationKey, vars: Record<string, string | number> = {}): string {
  const text = DICTS[lang]?.[key] ?? en[key] ?? key;
  return text.replace(/\{(\w+)\}/g, (whole, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : whole,
  );
}

/** The language `lang`'s site calls itself, for <html lang>. */
export const htmlLang = (lang: Lang): string => (lang === "pt-br" ? "pt-BR" : "en");

/** The other language, and what its link says. */
export const otherLang = (lang: Lang): Lang => (lang === "pt-br" ? "en" : "pt-br");

/** `path` on the site in `lang`: /privacy -> /pt-br/privacy, and back. */
export function localePath(lang: Lang, path: string): string {
  const bare = path.replace(/^\/pt-br(?=\/|$)/, "") || "/";
  const clean = bare.startsWith("/") ? bare : `/${bare}`;
  if (lang === "en") return clean;
  return clean === "/" ? "/pt-br/" : `/pt-br${clean}`;
}

/** The translation key for the language switch, from the language you are in. */
export function switchLabel(lang: Lang): TranslationKey {
  return lang === "pt-br" ? "common.toEnglish" : "common.toPortuguese";
}

export function switchAria(lang: Lang): TranslationKey {
  return lang === "pt-br" ? "common.toEnglishAria" : "common.toPortugueseAria";
}
