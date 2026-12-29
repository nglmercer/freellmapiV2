<script setup lang="ts">
import { computed } from 'vue'
import type { MetadataMetric } from '@freellmapi/shared'
import { t } from '@/i18n'
import { useData } from './common'
import { compare, metricText, type Item } from './metrics'
import ManageDialog from '@/components/ManageDialog.vue'

const props = defineProps<{ items: Item[] }>()
const emit = defineEmits<{ close: [] }>()
const { data, pending, error, reload } = useData<{ data: { id: number; metrics: MetadataMetric[] }[] }>(
  () => '/api/models/compare?ids=' + props.items.map(item => item.id).join(','),
)
const rows = computed(() => compare(data.value?.data ?? []))
</script>

<template>
  <ManageDialog :title="t('metadata.compareTitle')" @close="emit('close')">
    <p class="muted">{{ t('metadata.compareNote') }}</p>
    <p v-if="pending" role="status">{{ t('metadata.loading') }}</p>
    <p v-else-if="error" role="alert">{{ error }} <button class="btn" @click="reload">{{ t('metadata.retry') }}</button></p>
    <div v-else-if="rows.length" class="scroll">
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
        </tbody>
      </table>
    </div>
    <p v-else>{{ t('metadata.noMetrics') }}</p>
    <button class="btn" @click="emit('close')">{{ t('common.close') }}</button>
  </ManageDialog>
</template>
