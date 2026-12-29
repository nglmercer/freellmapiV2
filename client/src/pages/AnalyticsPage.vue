<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import type { AnalyticsSummary, PlatformStats, RequestLog, TimelinePoint } from '@freellmapi/shared'
import { apiFetch } from '@/lib/api'
import { formatDateTime, useI18n } from '@/i18n'
import AnalyticsBars from '@/components/AnalyticsBars.vue'

type ModelStats = PlatformStats & { modelId: string; displayName: string }
type ErrorRow = Pick<RequestLog, 'id' | 'platform' | 'error' | 'createdAt'>
type Distribution = { byPlatform: { platform: string; count: number }[] }
const { t, locale } = useI18n()
const range = ref('7d')
const loading = ref(false)
const failed = ref(false)
const summary = ref<AnalyticsSummary>()
const platforms = ref<PlatformStats[]>()
const timeline = ref<TimelinePoint[]>()
const models = ref<ModelStats[]>()
const errors = ref<ErrorRow[]>()
const distribution = ref<Distribution>()
let controller: AbortController | undefined

async function load() {
  controller?.abort()
  controller = new AbortController()
  const { signal } = controller
  loading.value = true
  failed.value = false

  async function read<T>(endpoint: string, target: { value: T | undefined }) {
    target.value = undefined
    try {
      const data = await apiFetch<T>('/api/analytics/' + endpoint + '?range=' + range.value, { signal })
      if (!signal.aborted) target.value = data
    } catch {
      if (!signal.aborted) failed.value = true
    }
  }

  await Promise.all([
    read('summary', summary), read('by-platform', platforms), read('timeline', timeline),
    read('by-model', models), read('errors', errors), read('error-distribution', distribution),
  ])
  if (!signal.aborted) loading.value = false
}

watch(range, load, { immediate: true })
onUnmounted(() => controller?.abort())

function tokens(n: number) {
  return n.toLocaleString(locale.value, { notation: 'compact', maximumFractionDigits: 1 })
}
const stats = computed(() => {
  const s = summary.value
  return s ? [
    ['requests', s.totalRequests.toLocaleString(locale.value)],
    ['successRate', s.successRate + '%'],
    ['inputTokens', tokens(s.totalInputTokens)],
    ['outputTokens', tokens(s.totalOutputTokens)],
    ['avgLatency', s.avgLatencyMs + ' ms'],
    ['estimatedSavings', s.estimatedCostSavings.toLocaleString(locale.value, { style: 'currency', currency: 'USD' })],
  ] : []
})
const series = computed(() => {
  const rows = timeline.value || []
  const max = Math.max(1, ...rows.map(row => Math.max(row.failureCount, row.successCount)))
  return (['successCount', 'failureCount'] as const).map(key => ({
    key,
    points: rows.map((row, i) => ({
      x: rows.length === 1 ? 500 : 12 + 976 * i / (rows.length - 1),
      y: 148 - 136 * row[key] / max,
      title: row.timestamp + ' · ' + row[key],
    })),
  }))
})
</script>

<template>
  <div class="analytics stack">
    <div class="row">
      <div style="flex:1 1 20rem">
        <h1 class="page-title">{{ t('analytics.title') }}</h1>
        <span class="muted">{{ t('analytics.description') }}</span>
      </div>
      <div class="row">
        <button v-for="r in ['24h', '7d', '30d']" :key="r" class="tab" :aria-pressed="range === r"
          :class="{ active: range === r }" @click="range = r">{{ t('analytics.timeRange.' + r) }}</button>
      </div>
    </div>
    <div v-if="loading" class="skeleton" role="status" :aria-label="t('app.loading')" />
    <div v-if="failed" class="row flash" role="alert">
      {{ t('auth.failed') }} <button class="btn" @click="load">{{ t('app.reload') }}</button>
    </div>
    <div v-if="summary" class="stats">
      <div v-for="stat in stats" :key="stat[0]" class="panel panel-pad">
        <span class="muted">{{ t('analytics.' + stat[0]) }}</span>
        <strong>{{ stat[1] }}</strong>
      </div>
    </div>
    <div v-if="platforms" class="plots">
      <AnalyticsBars :title="t('analytics.requestsByProvider')"
        :rows="platforms.map(p => ({ platform: p.platform, value: p.requests }))" />
      <AnalyticsBars :title="t('analytics.avgLatencyByProvider')" unit="ms"
        :rows="platforms.map(p => ({ platform: p.platform, value: p.avgLatencyMs }))" />
    </div>
    <section v-if="timeline" class="panel panel-pad">
      <h2>{{ t('analytics.requestsOverTime') }}</h2>
      <div v-if="!timeline.length" class="empty muted">{{ t('analytics.noData') }}</div>
      <template v-else>
        <div class="row">
          <span class="successCount">● {{ t('analytics.success') }}</span>
          <span class="failureCount">◆ {{ t('analytics.failures') }}</span>
        </div>
        <svg viewBox="0 0 1000 160" width="100%" aria-hidden="true">
          <g v-for="line in series" :key="line.key" :class="line.key">
            <polyline fill="none" stroke="currentColor" stroke-width="3"
              :stroke-dasharray="line.key === 'failureCount' ? '9 6' : undefined"
              :points="line.points.map(p => p.x + ',' + p.y).join(' ')" />
            <circle v-for="point in line.points" :key="point.x" :cx="point.x" :cy="point.y" r="5" fill="currentColor">
              <title>{{ point.title }}</title>
            </circle>
          </g>
        </svg>
        <div class="row muted" style="justify-content:space-between">
          <small>{{ timeline[0].timestamp }}</small>
          <small v-if="timeline.length > 1">{{ timeline[timeline.length - 1].timestamp }}</small>
        </div>
        <details>
          <summary>{{ t('analytics.requestsOverTime') }}</summary>
          <div class="scroll" tabindex="0">
            <table class="table">
              <thead><tr>
                <th>{{ t('analytics.recentErrorsTable.time') }}</th><th>{{ t('analytics.requests') }}</th>
                <th>{{ t('analytics.success') }}</th><th>{{ t('analytics.failures') }}</th>
              </tr></thead>
              <tbody><tr v-for="p in timeline" :key="p.timestamp">
                <td>{{ p.timestamp }}</td><td>{{ p.requests }}</td><td>{{ p.successCount }}</td><td>{{ p.failureCount }}</td>
              </tr></tbody>
            </table>
          </div>
        </details>
      </template>
    </section>
    <section v-if="models" class="panel panel-pad">
      <h2>{{ t('analytics.perModelBreakdown') }}</h2>
      <div v-if="!models.length" class="empty muted">{{ t('analytics.noData') }}</div>
      <div v-else class="scroll" tabindex="0">
        <table class="table">
          <thead><tr>
            <th v-for="key in ['model', 'provider', 'requests', 'success', 'latency', 'inTokens', 'outTokens']" :key="key">
              {{ t('analytics.table.' + key) }}
            </th>
          </tr></thead>
          <tbody><tr v-for="model in models" :key="model.platform + '/' + model.modelId">
            <td>{{ model.displayName }}</td><td>{{ model.platform }}</td><td>{{ model.requests }}</td>
            <td>{{ model.successRate }}%</td><td>{{ model.avgLatencyMs }} ms</td>
            <td>{{ tokens(model.totalInputTokens) }}</td><td>{{ tokens(model.totalOutputTokens) }}</td>
          </tr></tbody>
        </table>
      </div>
    </section>
    <div class="plots">
      <AnalyticsBars v-if="distribution" :title="t('analytics.errorsByProvider')" errors
        :rows="distribution.byPlatform.map(p => ({ platform: p.platform, value: p.count }))" />
      <section v-if="errors" class="panel panel-pad">
        <h2>{{ t('analytics.recentErrors') }}</h2>
        <div v-if="!errors.length" class="empty muted">{{ t('analytics.noErrors') }}</div>
        <div v-else class="scroll" tabindex="0">
          <table class="table">
            <thead><tr>
              <th v-for="key in ['provider', 'message', 'time']" :key="key">{{ t('analytics.recentErrorsTable.' + key) }}</th>
            </tr></thead>
            <tbody><tr v-for="e in errors.slice(0, 20)" :key="e.id">
              <td>{{ e.platform }}</td><td>{{ e.error }}</td>
              <td>{{ formatDateTime(e.createdAt) }}</td>
            </tr></tbody>
          </table>
        </div>
      </section>
    </div>
  </div>
</template>

<style>
.analytics { font-variant-numeric: tabular-nums; }
.analytics h2 { font-size: 1rem; margin: 0 0 1rem; }
.analytics .plots, .analytics .stats { display: grid; gap: .75rem; grid-template-columns: repeat(2, minmax(0, 1fr)); }
.analytics .stats { grid-template-columns: repeat(auto-fit, minmax(min(9rem, 100%), 1fr)); font-size: .85rem; }
.analytics .stats strong { display: block; font-size: 1.25rem; margin-top: .4rem; }
.analytics .successCount { color: var(--accent); }
.analytics .failureCount { color: var(--danger); }
.analytics .scroll { max-height: 22rem; overflow: auto; }
.analytics .table { overflow-wrap: normal; }
.analytics td { max-width: 22rem; word-break: break-word; }
.analytics details { margin-top: 1rem; }
@media (max-width: 48rem) { .analytics .plots { grid-template-columns: 1fr; } }
</style>
