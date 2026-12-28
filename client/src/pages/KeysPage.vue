<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { apiFetch, generateJoinCode, getJoinCodeStatus, revokeJoinCode } from '@/lib/api'
import { useI18n } from '@/i18n'
import ProviderWizard from '@/components/ProviderWizard.vue'

const { t } = useI18n()
const keys = ref<any[]>([])
const health = ref<any[]>([])
const proxyKeys = ref<any[]>([])
const join = ref<{ enabled: boolean; code?: string }>({ enabled: false })
const flash = ref('')
const showWizard = ref(false)
const error = ref('')

async function load() {
  error.value = ''
  try {
    keys.value = await apiFetch('/api/keys')
    health.value = await apiFetch('/api/health')
    proxyKeys.value = (await apiFetch<any[]>('/api/settings/api-keys').catch(() => [])) as any[]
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
      <h2 style="margin:0;font-size:1rem">Health</h2>
      <table class="table">
        <thead><tr><th>Platform</th><th>Status</th><th>Detail</th></tr></thead>
        <tbody>
          <tr v-for="(h,i) in health" :key="i">
            <td>{{ h.platform || h.name }}</td>
            <td>{{ h.status || h.ok }}</td>
            <td class="muted">{{ h.message || h.error || '—' }}</td>
          </tr>
        </tbody>
      </table>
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
