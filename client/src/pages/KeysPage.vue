<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { apiFetch, generateJoinCode, getJoinCodeStatus, revokeJoinCode } from '@/lib/api'
import { useI18n } from '@/i18n'
import ProviderWizard from '@/components/ProviderWizard.vue'

interface ProxyKey {
  id: string
  name: string
  prefix: string
  revoked: boolean
  created_at: number
}

const { t } = useI18n()
const keys = ref<any[]>([])
const platforms = ref<any[]>([])
const proxyKeys = ref<ProxyKey[]>([])
const join = ref<{ enabled: boolean; code?: string }>({ enabled: false })
const flash = ref('')
const showWizard = ref(false)
const error = ref('')
const newKeyName = ref('')
const issuedSecret = ref('')
const busy = ref(false)

const activeProxyKeys = computed(() => proxyKeys.value.filter((k) => !k.revoked))

async function load() {
  error.value = ''
  try {
    keys.value = await apiFetch('/api/keys')
    const health = await apiFetch<{ platforms: any[]; keys: any[] }>('/api/health')
    platforms.value = health.platforms || []
    const listed = await apiFetch<{ api_keys: ProxyKey[] }>('/api/auth/api-key/list').catch(() => ({
      api_keys: [] as ProxyKey[],
    }))
    proxyKeys.value = listed.api_keys || []
    join.value = await getJoinCodeStatus()
  } catch (e: any) {
    error.value = e.message
  }
}

onMounted(load)

async function makeJoin() {
  join.value = await generateJoinCode()
  flash.value = `Join code: ${join.value.code}`
}
async function clearJoin() {
  join.value = await revokeJoinCode()
  flash.value = 'Join code revoked'
}

async function createProxyKey() {
  busy.value = true
  error.value = ''
  try {
    const name = newKeyName.value.trim() || 'dashboard'
    const res = await apiFetch<{ key: string }>('/api/auth/api-key/create', {
      method: 'POST',
      body: JSON.stringify({ name }),
    })
    issuedSecret.value = res.key
    newKeyName.value = ''
    flash.value = 'Proxy API key created — copy it now; it will not be shown again.'
    await load()
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}

async function revokeProxyKey(id: string) {
  await apiFetch('/api/auth/api-key/revoke', {
    method: 'POST',
    body: JSON.stringify({ id }),
  })
  flash.value = 'Proxy API key revoked'
  await load()
}

/** Better Auth returns created_at as unix seconds. */
function formatCreatedAt(raw: number | string | undefined) {
  if (raw == null || raw === '') return '—'
  const n = typeof raw === 'string' ? Number(raw) : raw
  if (!Number.isFinite(n)) return '—'
  const ms = n < 1e12 ? n * 1000 : n
  return new Date(ms).toLocaleString()
}
</script>

<template>
  <div class="stack">
    <div class="row" style="justify-content: space-between">
      <div>
        <h1 class="page-title">{{ t('app.nav.keys') || 'Keys' }}</h1>
        <p class="page-sub">Provider credentials, health, join codes, and proxy API keys.</p>
      </div>
      <button class="btn btn-primary" @click="showWizard = true">Add providers</button>
    </div>
    <p v-if="flash" class="flash">{{ flash }}</p>
    <p v-if="error" style="color: var(--danger)">{{ error }}</p>

    <div class="panel panel-pad stack">
      <h2 style="margin:0;font-size:1rem">Provider keys</h2>
      <table class="table">
        <thead><tr><th>Platform</th><th>Label</th><th>Status</th><th>Masked</th></tr></thead>
        <tbody>
          <tr v-for="k in keys" :key="k.id">
            <td>{{ k.platform }}</td>
            <td>{{ k.label }}</td>
            <td><span class="badge">{{ k.status }}</span></td>
            <td><code>{{ k.maskedKey }}</code></td>
          </tr>
        </tbody>
      </table>
      <div v-if="!keys.length" class="empty">No provider keys yet.</div>
    </div>

    <div class="panel panel-pad stack">
      <h2 style="margin:0;font-size:1rem">Health by platform</h2>
      <table class="table">
        <thead>
          <tr>
            <th>Platform</th>
            <th>Provider</th>
            <th>Healthy</th>
            <th>Invalid</th>
            <th>Rate limited</th>
            <th>Enabled</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="h in platforms" :key="h.platform">
            <td>{{ h.platform }}</td>
            <td>{{ h.hasProvider ? 'yes' : 'no' }}</td>
            <td>{{ h.healthyKeys }}</td>
            <td>{{ h.invalidKeys }}</td>
            <td>{{ h.rateLimitedKeys }}</td>
            <td>{{ h.enabledKeys }}</td>
          </tr>
        </tbody>
      </table>
      <div v-if="!platforms.length" class="empty">No health rows yet.</div>
    </div>

    <div class="panel panel-pad stack">
      <div class="row" style="justify-content: space-between">
        <h2 style="margin:0;font-size:1rem">Proxy API keys</h2>
        <div class="row">
          <input v-model="newKeyName" class="input" placeholder="name" style="width:10rem" />
          <button class="btn btn-primary" :disabled="busy" @click="createProxyKey">Create</button>
        </div>
      </div>
      <div v-if="issuedSecret" class="flash">
        <div class="muted">New secret</div>
        <code style="word-break:break-all">{{ issuedSecret }}</code>
      </div>
      <table class="table">
        <thead><tr><th>Name</th><th>Prefix</th><th>Created</th><th></th></tr></thead>
        <tbody>
          <tr v-for="k in activeProxyKeys" :key="k.id">
            <td>{{ k.name }}</td>
            <td><code>{{ k.prefix }}</code></td>
            <td>{{ formatCreatedAt(k.created_at) }}</td>
            <td><button class="btn btn-danger" @click="revokeProxyKey(k.id)">Revoke</button></td>
          </tr>
        </tbody>
      </table>
      <div v-if="!activeProxyKeys.length" class="empty">No active proxy API keys.</div>
    </div>

    <div class="panel panel-pad stack">
      <div class="row" style="justify-content: space-between">
        <h2 style="margin:0;font-size:1rem">Join code</h2>
        <div class="row">
          <button class="btn" @click="makeJoin">Generate</button>
          <button class="btn btn-danger" @click="clearJoin">Revoke</button>
        </div>
      </div>
      <p class="muted">Enabled: {{ join.enabled ? 'yes' : 'no' }}</p>
    </div>

    <ProviderWizard v-if="showWizard" @close="showWizard = false; load()" />
  </div>
</template>
