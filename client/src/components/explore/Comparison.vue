<script setup lang="ts">
import { computed } from 'vue'
import type { MetadataMetric } from '@freellmapi/shared'
import { t } from '@/i18n'
import { scoreRows, taskName, type ModelIndex } from './model-index'
import { number, useData } from './common'
import { compare, metricText, type Item } from './metrics'
import ManageDialog from '@/components/ManageDialog.vue'

const props = defineProps<{ items: Item[] }>()
const emit = defineEmits<{ close: [] }>()
const { data, pending, error, reload } = useData<{ data: { id: number; metrics: MetadataMetric[]; modelIndex?: ModelIndex | null }[] }>(
  () => '/api/models/compare?ids=' + props.items.map(item => item.id).join(','),
)
const rows = computed(() => compare(data.value?.data ?? []))
const scores = computed(() => scoreRows(data.value?.data ?? []))
</script>

<template>
  <ManageDialog :title="t('metadata.compareTitle')" @close="emit('close')">
    <p class="muted">{{ t('metadata.compareNote') }}</p>
    <p v-if="pending" role="status">{{ t('metadata.loading') }}</p>
    <p v-else-if="error" role="alert">{{ error }} <button class="btn" @click="reload">{{ t('metadata.retry') }}</button></p>
    <div v-else-if="rows.length || scores.length" class="scroll">
      <p v-if="scores.length">{{ t('explore.taskScope') }} · <a href="https://livebench.ai/" target="_blank" rel="noreferrer">LiveBench</a> · CC BY 4.0</p>
      <table class="table">
        <thead><tr>
          <th scope="col">{{ t('metadata.metric') }}</th>
          <th v-for="item in items" :key="item.id" scope="col">{{ item.label }} #{{ item.id }}</th>
        </tr></thead>
        <tbody>
          <tr v-for="row in rows" :key="row.key">
            <th scope="row">
              <code>{{ row.sample.metric }}</code>
              <div>{{ t('metadata.' + row.sample.scope) }} · {{ row.sample.source }} {{ row.sample.benchmarkVersion }}</div>
            </th>
            <td v-for="item in items" :key="item.id">{{ row.cells.has(item.id) ? metricText(row.cells.get(item.id)!) : 'N/A' }}</td>
          </tr>
          <tr v-for="row in scores" :key="row.task">
            <th scope="row">LiveBench · {{ row.task.slice(3, 13) }}<div>{{ taskName(row.task) }}</div></th>
            <td v-for="item in items" :key="item.id">
              <span v-if="!row.cells.has(item.id)">—</span>
              <div v-for="run in row.cells.get(item.id)" :key="run.subject">
                <strong>{{ number(run.score) }}</strong> <small>{{ run.subject }}</small>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <p v-else>{{ t('metadata.noMetrics') }}</p>
    <button class="btn" @click="emit('close')">{{ t('common.close') }}</button>
  </ManageDialog>
</template>
