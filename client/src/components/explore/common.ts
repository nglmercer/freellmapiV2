import { ref, shallowRef, watch } from 'vue'
import { apiFetch } from '@/lib/api'
import { formatDateTime, locale, t } from '@/i18n'

export const capabilities = ['tools', 'vision', 'reasoning', 'structured_output', 'audio_input', 'video_input']
export const pageSize = 25

export function capability(name: string) {
  const key = name === 'embeddings' ? 'explore.embeddings' : 'fallback.capability.' + name
  const label = t(key)
  return key === label ? name : label
}

export function timestamp(value?: string | null) {
  return value ? formatDateTime(value) : '—'
}

export function number(value?: number | null, unit = '') {
  return value == null ? '—' : value.toLocaleString(locale.value, { maximumFractionDigits: 6 }) + unit
}

export function price(input?: number | null, output?: number | null) {
  const usd = (n?: number | null) => n == null ? '—' : '$' + n
  return usd(input) + ' / ' + usd(output)
}

export function message(error: unknown) {
  return error instanceof Error ? error.message : String(error)
}

// Filters and pagers can change faster than a request completes. Only the
// current request can update the UI, including its failure and loading state.
export function useData<T>(path: () => string | null, debounce = 0) {
  const data = shallowRef<T>()
  const pending = ref(false)
  const error = ref('')
  const revision = ref(0)
  const reload = () => { revision.value++ }
  watch([path, revision], ([url], _, cleanup) => {
    error.value = ''
    pending.value = !!url
    if (!url) return
    const controller = new AbortController()
    const { signal } = controller
    const timer = window.setTimeout(async () => {
      try {
        const result = await apiFetch<T>(url, { signal })
        if (!signal.aborted) data.value = result
      } catch (e) {
        if (!signal.aborted) error.value = message(e)
      } finally {
        if (!signal.aborted) pending.value = false
      }
    }, debounce)
    cleanup(() => {
      window.clearTimeout(timer)
      controller.abort()
    })
  }, { immediate: true })
  return { data, pending, error, reload }
}
