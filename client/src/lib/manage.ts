import { ref } from 'vue'
import type { ApiKey } from '@freellmapi/shared'
import { t } from '@/i18n'
import { PLATFORMS } from './platforms'

export interface Provider {
  id: number
  name: string
  baseUrl: string
  timeoutMs: number
  extraHeaders: Record<string, string> | null
  enabled: boolean
  capabilities: string[]
}

export type ProviderKey = Omit<ApiKey, 'platform'> & { platform: string }
export interface ProviderOption { value: string; label: string }

export function providerOptions(custom: Provider[]): ProviderOption[] {
  return [...PLATFORMS, ...custom.map(p => ({ value: 'custom:' + p.id, label: p.name }))]
}

export function isAnonymous(platform: string) {
  return ['pollinations', 'kilo', 'llm7'].includes(platform)
}

export function keyStatus(key: ProviderKey) {
  return key.maskedKey === '[decrypt failed]' ? 'undecryptable' : key.status
}

export function useAction() {
  const busy = ref(false)
  const error = ref('')
  async function run(action: () => Promise<void>) {
    if (busy.value) return
    busy.value = true
    error.value = ''
    try {
      await action()
    } catch (e) {
      error.value = e instanceof Error ? e.message : t('wizard.failed')
    } finally {
      busy.value = false
    }
  }
  return { busy, error, run }
}
