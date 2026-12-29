<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { locale, t } from '@/i18n'
import Preferences from '@/app/Preferences.vue'
import { apiFetch } from '@/lib/api'
import { type Provider, type ProviderKey, providerOptions, useAction } from '@/lib/manage'
import ProviderKeyForm from '@/components/ProviderKeyForm.vue'
import ProxyKeysPanel from '@/components/ProxyKeysPanel.vue'

const router = useRouter()
const step = ref(1)
const platform = ref('')
const pending = ref(false)
const keys = ref<ProviderKey[]>([])
const custom = ref<Provider[]>([])
const options = computed(() => providerOptions(custom.value))
const count = computed(() => new Set(keys.value.map(k => k.platform)).size)
const { busy, error, run } = useAction()
const disabled = computed(() => busy.value || pending.value)
const welcome = ['providerKeys', 'unifiedApiKey', 'startUsing']
const nextSteps = ['tryPlayground', 'addMoreProviders', 'configureFallback']

async function load() {
  keys.value = await apiFetch('/api/keys')
  custom.value = await apiFetch('/api/providers')
}
onMounted(() => run(load))

function providerName(value: string) {
  return options.value.find(p => p.value === value)?.label ?? value
}

function saved() {
  platform.value = ''
  run(load)
}

function remove(id: number) {
  if (!confirm(t('manage.removeKey'))) return
  run(async () => {
    await apiFetch('/api/keys/' + id, { method: 'DELETE' })
    await load()
  })
}

function complete(destination: string) {
  run(async () => {
    await apiFetch('/api/settings/setup-complete', { method: 'POST' })
    await router.replace(destination)
  })
}
</script>

<template>
  <div class="auth-wrap">
    <div class="panel panel-pad stack setup">
      <div class="row justify-between">
        <strong>{{ t('app.brand') }} · {{ t('app.initialSetup') }}</strong>
        <div class="row"><Preferences /></div>
      </div>
      <div class="row">
        <small>{{ t('manage.steps', { step }) }}</small>
        <progress :value="step" max="4" :aria-label="t('app.initialSetup')" />
      </div>
      <div v-if="error" role="alert">{{ error }}</div>
      <template v-if="step === 1">
        <h1 class="page-title">{{ t('setup.welcome.title') }}</h1>
        <div class="muted">{{ t('setup.welcome.description') }}</div>
        <strong>{{ t('setup.welcome.whatYoullConfigure') }}</strong>
        <div v-for="topic in welcome" :key="topic" class="field">
          <span>{{ t('setup.welcome.' + topic) }}</span>
          <small class="muted">{{ t('setup.welcome.' + topic + 'Description') }}</small>
        </div>
        <div class="flash"><strong>{{ t('setup.welcome.tipPrefix') }}</strong> {{ t('setup.welcome.tipSuffix') }}</div>
        <button class="btn btn-primary" @click="step = 2">{{ t('setup.welcome.button') }}</button>
      </template>
      <template v-else-if="step === 2">
        <h1 class="page-title">{{ t('setup.addKeys.title') }}</h1>
        <div class="muted">{{ t('setup.addKeys.description') }}</div>
        <label class="field">
          {{ t('setup.addKeys.providerLabel') }}
          <select v-model="platform" class="select" :disabled="disabled">
            <option value="">{{ t('setup.addKeys.providerPlaceholder') }}</option>
            <option v-for="option in options" :key="option.value" :value="option.value">{{ option.label }}</option>
          </select>
        </label>
        <ProviderKeyForm v-if="platform" :key="platform" :platform="platform" setup @pending="pending = $event" @saved="saved" />
        <strong v-if="keys.length">{{ t('setup.addKeys.addedProviders', { count }) }}</strong>
        <div v-for="key in keys" :key="key.id" class="row">
          <span>{{ providerName(key.platform) }} {{ key.label }}</span>
          <code>{{ key.maskedKey }}</code>
          <button class="btn btn-danger" :disabled="disabled" @click="remove(key.id)">{{ t('setup.addKeys.remove') }}</button>
        </div>
        <div class="row justify-between">
          <button class="btn" :disabled="disabled" @click="step = 1">{{ t('setup.addKeys.back') }}</button>
          <button class="btn btn-primary" :disabled="disabled" @click="step = 3">
            {{ keys.length ? t('setup.addKeys.continue') : t('manage.skip') }}
          </button>
        </div>
      </template>
      <template v-else-if="step === 3">
        <h1 class="page-title">{{ t('setup.unifiedKey.title') }}</h1>
        <div class="muted">{{ t('setup.unifiedKey.description') }}</div>
        <ProxyKeysPanel />
        <div class="row justify-between">
          <button class="btn" @click="step = 2">{{ t('setup.unifiedKey.back') }}</button>
          <button class="btn btn-primary" @click="step = 4">{{ t('setup.unifiedKey.continue') }}</button>
        </div>
      </template>
      <template v-else>
        <h1 class="page-title">{{ t('setup.complete.title') }}</h1>
        <div class="muted">{{ t('setup.complete.description', { count, plural: count === 1 ? '' : locale === 'es' ? 'es' : 's' }) }}</div>
        <strong>{{ t('setup.complete.whatsNext') }}</strong>
        <div v-for="topic in nextSteps" :key="topic" class="field">
          <span>{{ t('setup.complete.' + topic) }}</span>
          <small class="muted">{{ t('setup.complete.' + topic + 'Desc') }}</small>
        </div>
        <div class="row justify-between">
          <button class="btn" :disabled="busy" @click="complete('/keys')">{{ t('setup.complete.goToKeys') }}</button>
          <button class="btn btn-primary" :disabled="busy" @click="complete('/playground')">{{ t('setup.complete.openPlayground') }}</button>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.setup { width: min(36rem, 100%); min-width: 0; overflow-wrap: anywhere; }
progress { flex: 1; accent-color: var(--accent); }
</style>
