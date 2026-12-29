<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import type { MetadataSource } from '@freellmapi/shared'
import { apiFetch } from '@/lib/api'
import { t } from '@/i18n'
import { message, timestamp, useData } from './common'

interface Run {
  id: number
  source: string
  status: string
  completedAt: string
  summary: Record<string, number> | null
}

const statuses: Record<string, string> = {
  fetched: 'synced', notModified: 'synced', never: 'notSynced', notConfigured: 'notConfigured',
  disabled: 'disabled', backoff: 'waiting', persistenceFailed: 'saveFailed', duplicateIdentity: 'duplicates',
}
function status(code: string) {
  if (code === 'refreshing' || code === 'busy') return t('fallback.syncing')
  if (code === 'cancelled') return t('explore.cancelled')
  if (code === 'cached') return t('explore.cached')
  return t('sources.status.' + (statuses[code] || 'failed'))
}
function explain(code: string) {
  const key = 'sources.error.' + (code === 'duplicateIdentity' ? 'duplicates' : code)
  return t(key) === key ? code : t(key)
}

const { data: sources, pending, error, reload } = useData<MetadataSource[]>(() => '/api/metadata/sources')
const { data: runs, error: runsError, reload: reloadRuns } = useData<Run[]>(() => '/api/metadata/sync/status')
const drafts = ref<Record<string, number>>({})
const busy = ref(false)
const failure = ref('')
const flash = ref('')
function refresh() {
  reload()
  reloadRuns()
}
const poll = window.setInterval(() => { if (!busy.value && !pending.value) refresh() }, 30000)
onBeforeUnmount(() => window.clearInterval(poll))

async function update(id?: string, patch?: Partial<Pick<MetadataSource, 'enabled' | 'ttlSeconds'>>) {
  busy.value = true
  failure.value = flash.value = ''
  try {
    if (id) {
      await apiFetch('/api/metadata/sources/' + encodeURIComponent(id), { method: 'PATCH', body: JSON.stringify(patch) })
      if (patch?.ttlSeconds) delete drafts.value[id]
      flash.value = t('metadata.saved')
    } else {
      await apiFetch('/api/metadata/sync', { method: 'POST' })
      flash.value = t('explore.synced')
    }
    refresh()
  } catch (e) {
    failure.value = message(e)
  } finally {
    busy.value = false
  }
}
function toggle(event: Event, source: MetadataSource) {
  const checkbox = event.target as HTMLInputElement
  checkbox.checked = source.enabled
  void update(source.id, { enabled: !source.enabled })
}
function edit(event: Event, id: string) {
  drafts.value[id] = Number((event.target as HTMLInputElement).value)
}
</script>

<template>
  <section class="stack">
    <div class="row split">
      <h2>{{ t('metadata.sources') }}</h2>
      <button class="btn btn-primary" :disabled="busy || pending" @click="update()">{{ t('metadata.refresh') }}</button>
    </div>
    <p class="muted">{{ t('sources.description') }}</p>
    <p v-if="error || runsError" role="alert">{{ error || runsError }} <button class="btn" @click="refresh">{{ t('metadata.retry') }}</button></p>
    <p v-if="failure" role="alert">{{ failure }}</p>
    <p v-else-if="busy || pending || flash" role="status">{{ busy || pending ? t('metadata.loading') : flash }}</p>
    <article v-for="s in sources" :key="s.id" class="panel panel-pad stack">
      <div class="row split">
        <h3>{{ s.id }} · {{ s.attribution }}</h3>
        <span class="badge">{{ status(s.enabled ? s.status : 'disabled') }}</span>
        <label><input type="checkbox" :aria-label="t('sources.enable') + ' ' + s.id" :checked="s.enabled"
          :disabled="busy || pending" @change="toggle($event, s)" /> {{ t('sources.enable') }}</label>
      </div>
      <p class="muted compact">{{ t(s.configured ? 'metadata.configured' : 'metadata.notConfigured') }} ·
        {{ s.license }} · {{ s.domains.join(', ') }}
      </p>
      <p class="compact">{{ t('sources.lastSuccess') }} {{ timestamp(s.lastSuccess) }} · {{ t('sources.lastFailure') }} {{ timestamp(s.lastFailure) }}</p>
      <p v-if="!s.configured && s.id === 'huggingface'">{{ t('sources.error.notConfigured') }}</p>
      <p v-else-if="s.error">{{ explain(s.error) }}</p>
      <form class="row controls" @submit.prevent="update(s.id, { ttlSeconds: drafts[s.id] })">
        <label class="field">{{ t('sources.intervalSeconds') }}
          <input class="input" type="number" required min="300" max="604800"
            :aria-label="t('sources.intervalTitle') + ' ' + s.id" :value="drafts[s.id] ?? s.ttlSeconds"
            :disabled="busy" @input="edit($event, s.id)" />
        </label>
        <button class="btn" :disabled="busy || pending || !drafts[s.id] || drafts[s.id] === s.ttlSeconds">{{ t('sources.save') }}</button>
        <span class="muted compact">{{ t('sources.intervalRange', { min: 300, max: 604800 }) }}</span>
      </form>
    </article>
    <h2>{{ t('sources.runs.title') }}</h2>
    <p v-if="!runs?.length" class="muted">{{ t('sources.noRuns') }}</p>
    <div v-else class="panel panel-pad scroll">
      <table class="table">
        <thead><tr><th v-for="key in ['when', 'source', 'status', 'fetched', 'matched', 'changed']" :key="key" scope="col">{{ t('sources.runs.' + key) }}</th></tr></thead>
        <tbody>
          <tr v-for="run in runs.slice(0, 12)" :key="run.id">
            <td>{{ timestamp(run.completedAt) }}</td><td>{{ run.source }}</td><td>{{ status(run.status) }}</td>
            <td v-for="key in ['fetched', 'matched', 'changed']" :key="key">{{ run.summary?.[key] ?? '—' }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>
