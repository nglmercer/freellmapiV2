<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { apiFetch } from '@/lib/api'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const entries = ref<any[]>([])
const strategy = ref('balanced')
const flash = ref('')
const error = ref('')
const busy = ref(false)

async function load() {
  try {
    const res = await apiFetch<any>('/api/fallback')
    entries.value = res.entries || res.data || (Array.isArray(res) ? res : [])
    const strat = await apiFetch<{ strategy: string }>('/api/fallback/strategy').catch(() => null)
    if (strat?.strategy) strategy.value = strat.strategy
    else if (res.strategy) strategy.value = res.strategy
  } catch (e: any) {
    error.value = e.message
  }
}
onMounted(load)

async function syncModels() {
  busy.value = true
  try {
    await apiFetch('/api/models/sync', { method: 'POST', body: '{}' })
    flash.value = 'Model sync started'
    await load()
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}

async function saveStrategy() {
  await apiFetch('/api/fallback/strategy', {
    method: 'POST',
    body: JSON.stringify({ strategy: strategy.value }),
  })
}

async function save() {
  busy.value = true
  error.value = ''
  try {
    await saveStrategy()
    await apiFetch('/api/fallback', {
      method: 'PUT',
      body: JSON.stringify(
        entries.value.map((e, i) => ({
          modelDbId: e.modelDbId,
          priority: i,
          enabled: e.enabled !== false,
        })),
      ),
    })
    flash.value = 'Fallback chain saved'
    await load()
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}

function move(i: number, dir: -1 | 1) {
  const j = i + dir
  if (j < 0 || j >= entries.value.length) return
  const copy = entries.value.slice()
  ;[copy[i], copy[j]] = [copy[j], copy[i]]
  entries.value = copy
}
</script>

<template>
  <div class="stack">
    <div class="row" style="justify-content: space-between">
      <div>
        <h1 class="page-title">{{ t('app.nav.fallback') || 'Fallback' }}</h1>
        <p class="page-sub">Ordered free-tier chain with quality/speed from the public model index.</p>
      </div>
      <div class="row">
        <button class="btn" :disabled="busy" @click="syncModels">Sync models</button>
        <button class="btn btn-primary" :disabled="busy" @click="save">Save</button>
      </div>
    </div>
    <p v-if="flash" class="flash">{{ flash }}</p>
    <p v-if="error" style="color:var(--danger)">{{ error }}</p>
    <div class="panel panel-pad stack">
      <div class="field" style="max-width:16rem">
        <label>Strategy</label>
        <select v-model="strategy" class="select">
          <option value="balanced">balanced</option>
          <option value="quality">quality</option>
          <option value="fastest">fastest</option>
          <option value="reliability">reliability</option>
          <option value="manual">manual</option>
        </select>
      </div>
      <table class="table">
        <thead>
          <tr>
            <th>#</th><th>Model</th><th>Platform</th><th>Quality</th><th>Speed</th><th>State</th><th></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(e, i) in entries" :key="e.modelDbId">
            <td>{{ i + 1 }}</td>
            <td>{{ e.displayName || e.modelId }}</td>
            <td>{{ e.platform }}</td>
            <td>{{ e.quality?.score ?? '—' }}</td>
            <td>{{ e.speed?.tokensPerSecond ?? '—' }}</td>
            <td><span class="badge">{{ e.qualityState || '—' }}</span></td>
            <td class="row">
              <button class="btn btn-ghost" @click="move(i, -1)">↑</button>
              <button class="btn btn-ghost" @click="move(i, 1)">↓</button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-if="!entries.length" class="empty">No fallback entries. Sync models after adding keys.</div>
    </div>
  </div>
</template>
