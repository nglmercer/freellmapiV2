<script setup lang="ts">
import { computed } from 'vue'
import type { FallbackEntry } from '@freellmapi/shared'
import { t } from '@/i18n'
import { capability, number, price, timestamp } from './common'
import { quality, speed } from './fallback'

const props = defineProps<{ entry: FallbackEntry; maxSpeed: number }>()
const metrics = computed(() => props.entry.metrics)
const score = computed(() => quality(props.entry))
const rate = computed(() => speed(props.entry))
const success = computed(() => props.entry.reliability?.successRate)
const limits = computed(() => [
  props.entry.rpmLimit && t('fallback.rpm', { count: props.entry.rpmLimit }),
  props.entry.rpdLimit && t('fallback.rpd', { count: props.entry.rpdLimit }),
].filter(Boolean).join(' · '))
</script>

<template>
  <dl class="facts compact">
    <div>
      <dt>{{ t('fallback.quality') }}</dt>
      <dd v-if="score != null">{{ number(score) }}<progress aria-hidden="true" :value="score" max="100" /></dd>
      <dd v-else class="muted">{{ t(entry.qualityState === 'needs_source' ? 'explore.needSource' : 'fallback.state.noData') }}</dd>
    </div>
    <div>
      <dt>{{ t('fallback.speed') }}</dt>
      <dd v-if="rate != null">{{ number(rate, ' tok/s') }}<progress aria-hidden="true" :value="rate" :max="maxSpeed || 1" /></dd>
      <dd v-else class="muted">{{ t(entry.speedState === 'awaiting_requests' ? 'fallback.short.awaiting' : 'fallback.state.noData') }}</dd>
    </div>
    <div>
      <dt>{{ t('fallback.metrics.reliability') }}</dt>
      <dd v-if="success != null">{{ (100 * success).toFixed(1) }}%<progress aria-hidden="true" :value="success" max="1" /></dd>
      <dd v-else class="muted">{{ t('fallback.state.noSamples') }}</dd>
    </div>
    <div><dt>{{ t('fallback.metrics.context') }}</dt><dd>{{ number(metrics?.contextWindow) }}</dd></div>
  </dl>
  <details class="compact">
    <summary>{{ t('fallback.details.summary') }}</summary>
    <dl class="facts">
      <div><dt>{{ t('fallback.metrics.ttft') }}</dt><dd>{{ number(metrics?.ttftMs, ' ms') }}</dd></div>
      <div><dt>{{ t('fallback.metrics.latency') }}</dt><dd>{{ number(metrics?.latencyMs, ' ms') }}</dd></div>
      <div><dt>{{ t('fallback.metrics.coding') }}</dt><dd>{{ number(metrics?.codingScore) }}</dd></div>
      <div><dt>{{ t('fallback.details.sampleCount') }}</dt><dd>{{ entry.speed?.sampleCount ?? entry.reliability?.sampleCount ?? 0 }}</dd></div>
      <div><dt>{{ t('metadata.price') }}</dt><dd>{{ price(metrics?.priceInput, metrics?.priceOutput) }}</dd></div>
      <div><dt>{{ t('fallback.details.size') }}</dt><dd>{{ entry.sizeLabel || '—' }}</dd></div>
      <div><dt>{{ t('fallback.details.budget') }}</dt><dd>{{ entry.monthlyTokenBudget || '—' }}</dd></div>
      <div><dt>{{ t('fallback.details.rateLimits') }}</dt><dd>{{ limits || '—' }}</dd></div>
      <div v-for="(metric, key) in {quality:entry.quality, speed:entry.speed}" :key="key">
        <dt>{{ t('metadata.source') }} · {{ t('fallback.' + key) }}</dt>
        <dd>{{ metric?.source || '—' }} · {{ timestamp(metric?.updatedAt) }}</dd>
        <dd v-if="metric?.confidence != null">{{ t('fallback.details.confidence') }} {{ Math.round(100 * metric.confidence) }}%</dd>
      </div>
      <div><dt>{{ t('fallback.details.rateLimitHits') }}</dt><dd>{{ entry.rateLimitHits }}</dd></div>
      <div><dt>{{ t('metadata.capabilities') }}</dt><dd>{{ metrics?.capabilities?.map(capability).join(', ') || t('metadata.noCapabilityData') }}</dd></div>
    </dl>
  </details>
</template>
