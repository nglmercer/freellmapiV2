<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { apiFetch } from '@/lib/api'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const tab = ref<'explorer' | 'sources' | 'matches' | 'simulator'>('explorer')
const query = ref('')
const groups = ref<any[]>([])
const sources = ref<any[]>([])
const matches = ref<any[]>([])
const simResult = ref<any>(null)
const error = ref('')
const flash = ref('')
const busy = ref(false)

async function loadExplorer() {
  const qs = new URLSearchParams({ limit: '50', query: query.value })
  const res = await apiFetch<any>(`/api/metadata/explorer?${qs}`)
  groups.value = res.data || res.groups || res || []
}
async function loadSources() {
  sources.value = await apiFetch('/api/metadata/sources')
}
async function loadMatches() {
  const res = await apiFetch<any>('/api/metadata/matches?status=unmatched&limit=50')
  matches.value = res.data || res || []
}

async function refresh() {
  error.value = ''
  try {
    if (tab.value === 'explorer') await loadExplorer()
    if (tab.value === 'sources') await loadSources()
    if (tab.value === 'matches') await loadMatches()
  } catch (e: any) {
    error.value = e.message
  }
}
onMounted(refresh)
watch(tab, refresh)

async function syncSources() {
  busy.value = true
  try {
    await apiFetch('/api/metadata/sync', { method: 'POST', body: '{}' })
    flash.value = 'Metadata sync requested (includes public-index)'
    await loadSources()
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}

function contextValue(d: any): string | number {
  if (d.contextWindow != null) return d.contextWindow
  const metrics = Array.isArray(d.metrics) ? d.metrics : []
  const hit = metrics.find((m: any) => m.metric === 'context.total')
  const raw = hit?.value?.value ?? hit?.value
  return raw ?? '—'
}

function matchStatus(m: any): string {
  return m.status || m.matchStatus || m.decision || 'unmatched'
}

async function simulate() {
  busy.value = true
  try {
    simResult.value = await apiFetch('/api/routing/simulate', {
      method: 'POST',
      body: JSON.stringify({ strategy: 'balanced' }),
    })
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="stack">
    <div>
      <h1 class="page-title">{{ t('metadata.explorer') || 'Models' }}</h1>
      <p class="page-sub">
        Model intelligence from the public agent-maintained index plus open catalogs.
        Artificial Analysis is no longer used.
      </p>
    </div>
    <div class="tabs">
      <button v-for="name in ['explorer','sources','matches','simulator']" :key="name" type="button" class="tab" :class="{ active: tab === name }" @click="tab = name as any">{{ name }}</button>
    </div>
    <p v-if="flash" class="flash">{{ flash }}</p>
    <p v-if="error" style="color:var(--danger)">{{ error }}</p>

    <div v-if="tab === 'explorer'" class="stack">
      <div class="row">
        <input v-model="query" class="input" style="flex:1" placeholder="Search models" @keyup.enter="loadExplorer" />
        <button class="btn" @click="loadExplorer">Search</button>
      </div>
      <div v-for="(g, i) in groups" :key="i" class="panel panel-pad stack">
        <strong>{{ g.name || g.canonicalName || g.id || 'Group' }}</strong>
        <div class="muted">{{ g.deployments?.length || g.models?.length || 0 }} deployments</div>
        <table class="table" v-if="g.deployments || g.models">
          <thead><tr><th>Platform</th><th>Model</th><th>Context</th><th>Free</th></tr></thead>
          <tbody>
            <tr v-for="d in (g.deployments || g.models)" :key="d.id || d.modelId">
              <td>{{ d.provider || d.platform }}</td>
              <td>{{ d.modelId || d.displayName }}</td>
              <td>{{ contextValue(d) }}</td>
              <td>{{ d.freeTier ?? d.free ?? '—' }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <div v-if="!groups.length" class="empty">No catalog groups. Sync metadata sources first.</div>
    </div>

    <div v-else-if="tab === 'sources'" class="stack">
      <div class="row" style="justify-content:flex-end">
        <button class="btn btn-primary" :disabled="busy" @click="syncSources">Sync sources</button>
      </div>
      <table class="table panel panel-pad">
        <thead><tr><th>Source</th><th>Enabled</th><th>Configured</th><th>Attribution</th></tr></thead>
        <tbody>
          <tr v-for="s in sources" :key="s.id || s.name">
            <td>
              <strong>{{ s.id || s.name }}</strong>
              <div v-if="(s.id || s.name) === 'public-index'" class="muted">Agent-maintained repository index</div>
            </td>
            <td>{{ s.enabled }}</td>
            <td>{{ s.configured }}</td>
            <td class="muted">{{ s.attribution || '—' }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div v-else-if="tab === 'matches'" class="stack">
      <table class="table panel panel-pad">
        <thead><tr><th>Source</th><th>Model</th><th>Status</th></tr></thead>
        <tbody>
          <tr v-for="m in matches" :key="m.id">
            <td>{{ m.source }}</td>
            <td>{{ m.sourceModelId || m.modelId }}</td>
            <td>{{ matchStatus(m) }}</td>
          </tr>
        </tbody>
      </table>
      <div v-if="!matches.length" class="empty">No unmatched rows.</div>
    </div>

    <div v-else class="stack">
      <button class="btn btn-primary" :disabled="busy" @click="simulate">Simulate routing</button>
      <pre v-if="simResult" class="bubble">{{ JSON.stringify(simResult, null, 2) }}</pre>
    </div>
  </div>
</template>
