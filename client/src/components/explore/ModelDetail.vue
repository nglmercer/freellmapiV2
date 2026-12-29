<script setup lang="ts">
import { computed, ref } from 'vue'
import type { MetadataMetric } from '@freellmapi/shared'
import { t } from '@/i18n'
import { capabilities, capability, number, timestamp, useData } from './common'
import { metricText, type Observation } from './metrics'
import Evidence from './Evidence.vue'
import IndexEvidence from './IndexEvidence.vue'
import type { ModelIndex } from './model-index'

interface Detail {
  modelIndex?: ModelIndex | null
  metrics: MetadataMetric[]
  candidates: Observation[]
  windows: { minutes: number; sampleCount: number; p50LatencyMs: number | null; p95LatencyMs: number | null }[]
}
type Point = Pick<MetadataMetric, 'value' | 'unit' | 'source' | 'benchmarkVersion'> & { changedAt: string }

const props = defineProps<{ id: number }>()
const open = ref(false)
function toggle(event: Event) {
  open.value = (event.target as HTMLDetailsElement).open
}
const speed = 'performance.output_tps'
const metric = ref(speed)
const { data, pending, error, reload } = useData<Detail>(() => open.value ? '/api/models/' + props.id + '/metadata' : null)
const names = computed(() => [...new Set([speed, ...(data.value?.metrics.map(m => m.metric) ?? [])])])
const { data: history, pending: loadingHistory, error: historyError, reload: retryHistory } =
  useData<{ data: Point[] }>(() => open.value && data.value
    ? '/api/models/' + props.id + '/history?metric=' + encodeURIComponent(metric.value) + '&window=30' : null)

function support(name: string) {
  const field = data.value?.metrics.find(m => m.metric === 'capability.' + name && m.scope === 'providerDeployment')
  const state = field?.value?.value
  return t(state === true ? 'metadata.supported' : state === false ? 'metadata.unsupported' : 'metadata.unknown')
}

const line = computed(() => {
  const points = [...(history.value?.data ?? [])].reverse()
  if (points.length < 2 || points.some(p => p.source !== points[0].source ||
    p.benchmarkVersion !== points[0].benchmarkVersion || p.unit !== points[0].unit || p.value?.type !== 'number')) return ''
  const values = points.map(p => Number(p.value.value))
  const max = Math.max(...values)
  if (max <= 0) return ''
  return values.map((value, i) => [i * 400 / (points.length - 1), 95 - 90 * value / max].join(',')).join(' ')
})
</script>

<template>
  <details @toggle="toggle">
    <summary>{{ t('metadata.details') }}</summary>
    <p v-if="pending" role="status">{{ t('metadata.loading') }}</p>
    <p v-else-if="error" role="alert">{{ error }} <button class="btn" @click="reload">{{ t('metadata.retry') }}</button></p>
    <div v-else-if="open && data" class="stack compact">
      <h3>{{ t('metadata.capabilities') }}</h3>
      <dl class="facts">
        <div v-for="cap in capabilities" :key="cap"><dt>{{ capability(cap) }}</dt><dd>{{ support(cap) }}</dd></div>
      </dl>
      <h3 class="divider">{{ t('metadata.evidence') }}</h3>
      <Evidence :metrics="data.metrics" />
      <details v-if="data.candidates?.length">
        <summary>{{ t('metadata.candidates') }}</summary>
        <Evidence :metrics="data.candidates" />
      </details>
      <IndexEvidence v-if="data.modelIndex" :index="data.modelIndex" />
      <h3 class="divider">{{ t('metadata.localPerformance') }}</h3>
      <dl class="facts">
        <div v-for="w in data.windows" :key="w.minutes">
          <dt>{{ t('metadata.windowLabel', { minutes: w.minutes }) }} · {{ w.sampleCount }} {{ t('metadata.samples') }}</dt>
          <dd>p50 {{ number(w.p50LatencyMs, ' ms') }} · p95 {{ number(w.p95LatencyMs, ' ms') }}</dd>
        </div>
      </dl>
      <div class="row split divider">
        <h3>{{ t('metadata.history') }}</h3>
        <label class="field">{{ t('metadata.metric') }}
          <select v-model="metric" class="select"><option v-for="name in names" :key="name" :value="name">{{ name }}</option></select>
        </label>
      </div>
      <p v-if="loadingHistory" role="status">{{ t('metadata.loading') }}</p>
      <p v-else-if="historyError" role="alert">{{ historyError }} <button class="btn" @click="retryHistory">{{ t('metadata.retry') }}</button></p>
      <template v-else-if="history?.data.length">
        <svg v-if="line" role="img" :aria-label="metric + ' · ' + history.data[0].source" viewBox="0 0 400 100" width="100%" height="150">
          <polyline :points="line" fill="none" stroke="currentColor" stroke-width="2" />
        </svg>
        <div style="max-height:14rem;overflow:auto">
          <div v-for="(point, i) in history.data" :key="i" class="row split">
            <span>{{ timestamp(point.changedAt) }}</span><strong>{{ metricText(point) }}</strong>
            <span>{{ point.source }} {{ point.benchmarkVersion }}</span>
          </div>
        </div>
      </template>
      <p v-else>{{ t('metadata.noHistory') }}</p>
    </div>
  </details>
</template>
