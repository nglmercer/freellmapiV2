<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { locale, t } from '@/i18n'
import { apiFetch } from '@/lib/api'
import { type Provider, type ProviderKey, keyStatus, providerOptions, useAction } from '@/lib/manage'
import JoinCodePanel from '@/components/JoinCodePanel.vue'
import ManageDialog from '@/components/ManageDialog.vue'
import ProviderKeyForm from '@/components/ProviderKeyForm.vue'
import ProviderWizard from '@/components/ProviderWizard.vue'
import ProxyKeysPanel from '@/components/ProxyKeysPanel.vue'

interface Health {
  keys: Pick<ProviderKey, 'id' | 'status' | 'lastCheckedAt' | 'enabled'>[]
  platforms: {
    platform: string
    hasProvider: boolean
    healthyKeys: number
    invalidKeys: number
    rateLimitedKeys: number
    enabledKeys: number
    errorKeys: number
    unknownKeys: number
  }[]
}

const keys = ref<ProviderKey[]>([])
const providers = ref<Provider[]>([])
const health = ref<Health>({ keys: [], platforms: [] })
const active = ref(0)
const wizard = ref(false)
const replace = ref<ProviderKey>()
const replacing = ref(false)
const { busy, error, run } = useAction()
const options = computed(() => providerOptions(providers.value))
const rows = computed(() => {
  const byId = new Map(health.value.keys.map(k => [k.id, k]))
  return keys.value.map(k => ({ ...k, ...byId.get(k.id) }))
})
const groups = computed(() => Array.from(new Set(rows.value.map(k => k.platform)), platform => ({
  platform, keys: rows.value.filter(k => k.platform === platform),
})))
const healthy = computed(() => rows.value.filter(k => keyStatus(k) === 'healthy').length)
const attention = computed(() => rows.value.filter(k => !['healthy', 'unknown'].includes(keyStatus(k))).length)
const stats = computed(() => [
  { label: 'providers', value: groups.value.length, detail: t('keys.keyCount', { count: rows.value.length }) },
  { label: 'healthy', value: healthy.value, detail: Math.round(healthy.value * 100 / (rows.value.length || 1)) + '%' },
  { label: 'attention', value: attention.value, detail: t('keys.stats.attentionDetail') },
  { label: 'apiKeys', value: active.value, detail: t('keys.stats.apiKeysDetail') },
])

function providerName(value: string) {
  return options.value.find(p => p.value === value)?.label ?? value
}

function checkedAt(raw: string) {
  // SQLite datetime('now') has no timezone suffix, but stores UTC.
  const stamp = /^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d$/.test(raw) ? raw.replace(' ', 'T') + 'Z' : raw
  return new Date(stamp).toLocaleString(locale.value)
}

async function load() {
  keys.value = await apiFetch('/api/keys')
  health.value = await apiFetch('/api/health')
  providers.value = await apiFetch('/api/providers')
}

let interval: number
onMounted(() => {
  run(load)
  interval = window.setInterval(() => {
    if (!document.hidden && !wizard.value && !replace.value) run(load)
  }, 30000)
})
onUnmounted(() => clearInterval(interval))

function refresh() {
  wizard.value = false
  replace.value = undefined
  run(load)
}

function mutate(path: string, method: 'POST' | 'PATCH' | 'DELETE', body?: object) {
  run(async () => {
    await apiFetch(path, { method, body: JSON.stringify(body) })
    await load()
  })
}

function remove(key: ProviderKey) {
  if (confirm(t('manage.removeKey') + '\n' + (key.label || key.maskedKey))) mutate('/api/keys/' + key.id, 'DELETE')
}
</script>

<template>
  <div class="stack">
    <div class="row justify-between">
      <h1 class="page-title">{{ t('keys.title') }}</h1>
      <div class="row">
        <RouterLink class="btn" to="/providers">{{ t('providers.title') }}</RouterLink>
        <button v-if="keys.length" class="btn" :disabled="busy" @click="mutate('/api/health/check-all', 'POST')">
          {{ busy ? t('keys.checking') : t('keys.checkAll') }}
        </button>
        <button class="btn btn-primary" :disabled="busy" @click="wizard = true">{{ t('keys.addProvider') }}</button>
      </div>
    </div>
    <div class="muted">{{ t('keys.description') }}</div>
    <div class="stats">
      <div v-for="stat in stats" :key="stat.label" class="panel panel-pad field">
        <span>{{ t('keys.stats.' + stat.label) }}</span>
        <strong class="page-title">{{ stat.value }}</strong>
        <small class="muted">{{ stat.detail }}</small>
      </div>
    </div>
    <div>
      <h2>{{ t('keys.configuredProviders') }}</h2>
      <div class="muted">{{ t('keys.providerKeysDescription') }}</div>
    </div>
    <div v-if="error" role="alert">{{ error }} <button class="btn" @click="run(load)">{{ t('manage.retry') }}</button></div>
    <div v-else-if="!rows.length" class="panel empty">{{ busy ? t('keys.loading') : t('keys.emptyState') }}</div>
    <section v-for="group in groups" :key="group.platform" class="panel panel-pad stack">
      <div class="row">
        <strong>{{ providerName(group.platform) }}</strong>
        <span class="badge">{{ t('keys.keyCount', { count: group.keys.length }) }}</span>
      </div>
      <div v-for="key in group.keys" :key="key.id" class="row">
        <div class="field" style="flex:1 1 12rem">
          <div class="row">
            <code>{{ keyStatus(key) === 'undecryptable' ? t('keys.undecryptable') : key.maskedKey }}</code>
            <span>{{ key.label }}</span>
          </div>
          <small class="muted">
            {{ key.lastCheckedAt ? t('keys.lastChecked') + ' ' + checkedAt(key.lastCheckedAt) : t('keys.neverChecked') }}
          </small>
        </div>
        <span class="badge">{{ t('keys.status.' + keyStatus(key)) }}</span>
        <label>
          <input type="checkbox" :disabled="busy" :checked="key.enabled" @click.prevent="mutate('/api/keys/' + key.id, 'PATCH', { enabled: !key.enabled })" />
          {{ t('providers.form.enabled') }}
        </label>
        <button v-if="keyStatus(key) === 'undecryptable'" class="btn" :disabled="busy" @click="replace = key">{{ t('keys.replace') }}</button>
        <button class="btn" :disabled="busy" @click="mutate('/api/health/check/' + key.id, 'POST')">{{ t('keys.check') }}</button>
        <button class="btn btn-danger" :disabled="busy" @click="remove(key)">{{ t('keys.remove') }}</button>
      </div>
    </section>
    <details v-if="health.platforms.length" class="panel panel-pad">
      <summary>{{ t('manage.health') }}</summary>
      <div style="overflow-x:auto">
        <table class="table">
          <thead>
            <tr>
              <th>{{ t('keys.addKey.platformLabel') }}</th><th>{{ t('manage.registered') }}</th>
              <th>{{ t('keys.status.healthy') }}</th><th>{{ t('keys.status.invalid') }}</th>
              <th>{{ t('keys.status.rate_limited') }}</th><th>{{ t('keys.status.error') }}</th>
              <th>{{ t('keys.status.unknown') }}</th><th>{{ t('providers.form.enabled') }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="item in health.platforms" :key="item.platform">
              <td>{{ providerName(item.platform) }}</td><td>{{ item.hasProvider ? t('manage.yes') : t('manage.no') }}</td>
              <td>{{ item.healthyKeys }}</td><td>{{ item.invalidKeys }}</td><td>{{ item.rateLimitedKeys }}</td>
              <td>{{ item.errorKeys }}</td><td>{{ item.unknownKeys }}</td><td>{{ item.enabledKeys }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </details>
    <div>
      <h2>{{ t('keys.apiKeys.title') }}</h2>
      <div class="muted">{{ t('keys.apiKeys.description') }}</div>
    </div>
    <ProxyKeysPanel @count="active = $event" />
    <JoinCodePanel />
    <ManageDialog v-if="replace" :title="t('keys.replaceTitle')" :busy="replacing" @close="replace = undefined">
      <div>{{ t('keys.replaceDescription') }}</div>
      <strong>{{ providerName(replace.platform) }} {{ replace.label }}</strong>
      <ProviderKeyForm :platform="replace.platform" :replace-id="replace.id" @saved="refresh" @pending="replacing = $event" />
      <button class="btn" :disabled="replacing" @click="replace = undefined">{{ t('keys.cancel') }}</button>
    </ManageDialog>
    <ProviderWizard v-if="wizard" @close="refresh" />
  </div>
</template>

<style scoped>
.stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(12rem, 100%), 1fr)); gap: .75rem; }
h2 { margin: .5rem 0; font-size: 1.1rem; }
</style>
