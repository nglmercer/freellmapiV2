<script setup lang="ts">
import { t } from '@/i18n'
import { timestamp } from './common'
import { metricText, type Observation } from './metrics'

defineProps<{ metrics: Observation[] }>()
</script>

<template>
  <div v-if="metrics.length" class="scroll">
    <table class="table">
      <thead><tr>
        <th v-for="name in ['metric', 'value', 'source', 'scope', 'updated']" :key="name" scope="col">{{ t('metadata.' + name) }}</th>
      </tr></thead>
      <tbody>
        <tr v-for="m in metrics" :key="m.id + m.metric + m.scope">
          <th scope="row"><code>{{ m.metric }}</code><div>{{ m.selectionReason }}</div></th>
          <td>{{ metricText(m) }}</td>
          <td>
            {{ m.source }} {{ m.sourceModelId }} {{ m.benchmarkVersion }}
            <span v-if="m.conflict" class="badge">{{ t('metadata.conflict') }}</span>
            <span v-if="m.selected" class="badge">{{ t('explore.effective') }}</span>
          </td>
          <td>{{ t('metadata.' + m.scope) }} · {{ m.verified ? t('metadata.verified') : Math.round(m.confidence * 100) + '%' }}</td>
          <td>{{ timestamp(m.fetchedAt) }} <span v-if="m.freshness === 'stale'" class="badge">{{ t('metadata.stale') }}</span></td>
        </tr>
      </tbody>
    </table>
  </div>
  <p v-else>{{ t('metadata.noMetrics') }}</p>
</template>
