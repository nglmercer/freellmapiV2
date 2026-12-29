<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import type { MetadataMetric } from '@freellmapi/shared'
import { apiFetch } from '@/lib/api'
import { t } from '@/i18n'
import { message, pageSize, timestamp, useData } from './common'
import { metricText } from './metrics'

interface Match {
  id: number
  source: string
  sourceModelId: string
  modelId: string
  provider: string | null
  canonicalHint: string | null
  fields: Pick<MetadataMetric, 'metric' | 'unit' | 'value' | 'scope' | 'benchmarkVersion'>[]
}
interface Audit {
  id: number
  decision: string
  canonicalModelId: number | null
  reason: string
  createdAt: string
}
const statuses = ['unmatched', 'ambiguous', 'matched', 'rejected', 'canonicalOnly']
const status = ref('unmatched')
const offset = ref(0)
const auditId = ref<number>()
const canonical = ref<number | ''>('')
const reason = ref('')
const failure = ref('')
const busy = ref(false)
const saved = ref(false)
const canReject = computed(() => !busy.value && !!reason.value.trim() && new TextEncoder().encode(reason.value.trim()).length <= 1000)
const canLink = computed(() => canReject.value && Number.isSafeInteger(canonical.value) && Number(canonical.value) > 0)
const { data, pending, error, reload } = useData<{ data: Match[] }>(() =>
  '/api/metadata/matches?status=' + status.value + '&limit=' + pageSize + '&offset=' + offset.value)
const { data: audit, pending: auditPending, error: auditError } = useData<{ data: Audit[] }>(() =>
  auditId.value ? '/api/metadata/matches/' + auditId.value + '/audit' : null)
function reset() {
  reason.value = ''
  canonical.value = ''
  auditId.value = undefined
  failure.value = ''
}
watch(status, () => { offset.value = 0 })
watch([status, offset], () => { reset(); saved.value = false })

async function resolve(id: number, reject: boolean) {
  if (!(reject ? canReject.value : canLink.value)) return
  busy.value = true
  failure.value = ''
  saved.value = false
  const decision = reject ? { reject: true } : { canonicalModelId: canonical.value }
  try {
    await apiFetch('/api/metadata/matches/' + id + '/resolve', {
      method: 'POST',
      body: JSON.stringify({ ...decision, reason: reason.value.trim() }),
    })
    reset()
    saved.value = true
    reload()
  } catch (e) {
    failure.value = message(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <section class="stack">
    <h2>{{ t('metadata.matches') }}</h2>
    <p class="muted">{{ t('metadata.matchNote') }}</p>
    <div class="row controls">
      <label class="field">{{ t('metadata.status') }}
        <select class="select" v-model="status" :disabled="busy">
          <option v-for="key in statuses" :key="key" :value="key">{{ t('explore.' + key) }}</option>
        </select>
      </label>
      <label class="field">{{ t('metadata.canonicalId') }}
        <input class="input" type="number" min="1" v-model.number="canonical" :disabled="busy" />
      </label>
      <label class="field grow">{{ t('metadata.reason') }}
        <input class="input" maxlength="1000" v-model="reason" :disabled="busy" />
      </label>
    </div>
    <p v-if="failure" role="alert">{{ failure }}</p>
    <p v-else-if="saved" role="status">{{ t('metadata.saved') }}</p>
    <p v-if="pending" role="status">{{ t('metadata.loading') }}</p>
    <p v-else-if="error" role="alert">{{ error }} <button class="btn" @click="reload">{{ t('metadata.retry') }}</button></p>
    <p v-else-if="!data?.data.length" class="empty">{{ t('explore.noMatches') }}</p>
    <template v-else>
      <article v-for="m in data.data" :key="m.id" class="panel panel-pad stack">
        <div class="row split">
          <strong>{{ m.source }} · {{ m.sourceModelId }}</strong>
          <span>{{ m.provider }} {{ m.modelId }}</span>
          <span v-if="m.canonicalHint" class="muted">{{ t('metadata.hint') }} · {{ m.canonicalHint }}</span>
        </div>
        <details v-if="m.fields?.length">
          <summary>{{ t('metadata.evidence') }}</summary>
          <p v-for="(field, i) in m.fields" :key="i">{{ field.metric }} · {{ metricText(field) }} · {{ t('metadata.' + field.scope) }} {{ field.benchmarkVersion }}</p>
        </details>
        <div class="row">
          <button class="btn btn-primary" :disabled="!canLink" @click="resolve(m.id, false)">{{ t('metadata.link') }}</button>
          <button class="btn btn-danger" :disabled="!canReject" @click="resolve(m.id, true)">{{ t('metadata.reject') }}</button>
          <button class="btn" :aria-expanded="auditId === m.id" @click="auditId = auditId === m.id ? undefined : m.id">{{ t('metadata.audit') }}</button>
        </div>
        <div v-if="auditId === m.id" class="stack compact">
          <p v-if="auditPending" role="status">{{ t('metadata.loading') }}</p>
          <p v-else-if="auditError" role="alert">{{ auditError }}</p>
          <p v-else-if="!audit?.data.length">{{ t('explore.noAudit') }}</p>
          <template v-else>
            <p v-for="a in audit.data" :key="a.id">{{ timestamp(a.createdAt) }} · {{ a.decision }} · {{ a.canonicalModelId ?? '—' }} · {{ a.reason }}</p>
          </template>
        </div>
      </article>
    </template>
    <nav class="row split" :aria-label="t('metadata.pagination')">
      <button class="btn" :disabled="busy || pending || !offset" @click="offset -= pageSize">{{ t('metadata.previous') }}</button>
      <button class="btn" :disabled="busy || pending || !!error || (data?.data.length ?? 0) < pageSize" @click="offset += pageSize">{{ t('metadata.next') }}</button>
    </nav>
  </section>
</template>
