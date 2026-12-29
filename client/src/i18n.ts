import { computed, ref } from 'vue'
import en from './locales/en/translation.json'
import es from './locales/es/translation.json'

type Dict = Record<string, unknown>
const catalogs: Record<string, Dict> = { en, es }
const sections = import.meta.glob<Dict>('./locales/*/{explore,manage,play}.json', {
  eager: true,
  import: 'default',
})
for (const [path, section] of Object.entries(sections)) {
  const [, , lang, filename] = path.split('/')
  catalogs[lang][filename.slice(0, -5)] = section
}

const stored = localStorage.getItem('freellmapi.lang') ?? localStorage.getItem('i18n_lng')
export const locale = ref(stored === 'es' ? 'es' : 'en')
document.documentElement.lang = locale.value

function lookup(dict: Dict, key: string): string | undefined {
  // Some catalog entries use literal dotted names such as "help.groq".
  if (typeof dict[key] === 'string') return dict[key]
  const dot = key.indexOf('.')
  if (dot < 0) return
  const next = dict[key.slice(0, dot)]
  if (next && typeof next === 'object') return lookup(next as Dict, key.slice(dot + 1))
}

export function t(key: string, vars?: Record<string, string | number>): string {
  const plural = vars?.count === undefined ? key : key + (Number(vars.count) === 1 ? '_one' : '_other')
  const selected = catalogs[locale.value]
  const raw = lookup(selected, plural) ?? lookup(selected, key) ??
    lookup(en, plural) ?? lookup(en, key) ?? key
  return raw.replace(/{{\s*(\w+)\s*}}/g, (token, name) =>
    vars && Object.hasOwn(vars, name) ? String(vars[name]) : token)
}

export function setLocale(next: string) {
  if (next !== 'en' && next !== 'es') return
  locale.value = next
  document.documentElement.lang = next
  localStorage.setItem('freellmapi.lang', next)
  localStorage.setItem('i18n_lng', next)
}

export function useI18n() {
  return { locale, t, setLocale, languages: computed(() => Object.keys(catalogs)) }
}

export function formatDateTime(raw: string) {
  // SQLite datetime('now') has no timezone suffix, but stores UTC.
  const stamp = /^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d$/.test(raw) ? raw.replace(' ', 'T') + 'Z' : raw
  return new Date(stamp).toLocaleString(locale.value)
}
