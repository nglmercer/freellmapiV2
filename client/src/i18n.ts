import { computed, ref } from 'vue'
import en from './locales/en/translation.json'
import es from './locales/es/translation.json'

type Dict = Record<string, unknown>
const catalogs: Record<string, Dict> = { en: en as Dict, es: es as Dict }

const stored = typeof localStorage !== 'undefined' ? localStorage.getItem('freellmapi.lang') : null
export const locale = ref(stored && catalogs[stored] ? stored : 'en')

function lookup(dict: Dict, key: string): string | undefined {
  const parts = key.split('.')
  let cur: unknown = dict
  for (const p of parts) {
    if (!cur || typeof cur !== 'object') return undefined
    cur = (cur as Dict)[p]
  }
  return typeof cur === 'string' ? cur : undefined
}

export function t(key: string, vars?: Record<string, string | number>): string {
  const raw =
    lookup(catalogs[locale.value] ?? {}, key) ??
    lookup(catalogs.en, key) ??
    key
  if (!vars) return raw
  return Object.entries(vars).reduce(
    (s, [k, v]) => s.replace(new RegExp(`{{\\s*${k}\\s*}}`, 'g'), String(v)),
    raw,
  )
}

export function setLocale(next: string) {
  if (!catalogs[next]) return
  locale.value = next
  localStorage.setItem('freellmapi.lang', next)
}

export function useI18n() {
  return {
    locale,
    t,
    setLocale,
    languages: computed(() => Object.keys(catalogs)),
  }
}
