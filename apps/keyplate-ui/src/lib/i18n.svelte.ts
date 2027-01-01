import { LOCALES, type LocaleBundle, type LocaleMeta, type LocaleNode } from "virtual:keyplate-locales";

const STORAGE_KEY = "keyplate.locale";
const FALLBACK_LOCALE = "en";

function detectSystemLocale(): string {
  if (typeof navigator === "undefined") return FALLBACK_LOCALE;
  const candidates = navigator.languages?.length ? navigator.languages : [navigator.language];
  for (const lang of candidates) {
    if (!lang) continue;
    const normalized = lang.toLowerCase();
    if (LOCALES[normalized]) return normalized;
    const base = normalized.split("-")[0];
    if (LOCALES[base]) return base;
  }
  return FALLBACK_LOCALE;
}

function readStoredPreference(): string {
  if (typeof localStorage === "undefined") return "auto";
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (!saved || saved === "auto") return "auto";
    return LOCALES[saved] ? saved : "auto";
  } catch {
    return "auto";
  }
}

function resolveLocale(pref: string): string {
  if (pref !== "auto" && LOCALES[pref]) return pref;
  const sys = detectSystemLocale();
  if (LOCALES[sys]) return sys;
  return LOCALES[FALLBACK_LOCALE] ? FALLBACK_LOCALE : Object.keys(LOCALES)[0] ?? FALLBACK_LOCALE;
}

function syncHtmlLang(code: string) {
  if (typeof document !== "undefined") {
    document.documentElement.lang = code;
  }
}

const initialPreference = readStoredPreference();
const initialLocale = resolveLocale(initialPreference);
let preference = $state<string>(initialPreference);
let activeLocale = $state<string>(initialLocale);
syncHtmlLang(initialLocale);

export function availableLocales(): LocaleMeta[] {
  return Object.values(LOCALES)
    .map((b: LocaleBundle) => b._meta)
    .filter((m): m is LocaleMeta => Boolean(m?.code))
    .sort((a, b) => a.native_name.localeCompare(b.native_name));
}

export function getLocalePreference(): string {
  return preference;
}

export function getLocale(): string {
  return activeLocale;
}

export function setLocalePreference(next: string): void {
  const clean = next === "auto" || LOCALES[next] ? next : "auto";
  preference = clean;
  activeLocale = resolveLocale(clean);
  syncHtmlLang(activeLocale);
  if (typeof localStorage !== "undefined") {
    try {
      localStorage.setItem(STORAGE_KEY, clean);
    } catch {
      // ignora errori storage in ambienti ristretti
    }
  }
}

function lookup(bundle: LocaleBundle | undefined, key: string): string | null {
  if (!bundle) return null;
  let current: unknown = bundle;
  for (const part of key.split(".")) {
    if (!current || typeof current !== "object" || !(part in current)) {
      return null;
    }
    current = (current as Record<string, LocaleNode>)[part];
  }
  return typeof current === "string" ? current : null;
}

export function t(key: string, params?: Record<string, string | number>): string {
  const template =
    lookup(LOCALES[activeLocale], key) ??
    lookup(LOCALES[FALLBACK_LOCALE], key) ??
    key;

  if (!params) return template;
  return template.replace(/\{([a-zA-Z0-9_]+)\}/g, (match, name: string) =>
    Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match
  );
}