<script setup lang="ts">
import { computed } from 'vue'
import { t } from '@/i18n'

const props = defineProps<{
  title: string
  rows: { platform: string; value: number }[]
  errors?: boolean
  unit?: string
}>()
const max = computed(() => Math.max(1, ...props.rows.map(row => row.value)))
</script>

<template>
  <section class="panel panel-pad">
    <h2>{{ title }}</h2>
    <div v-if="!rows.length" class="empty muted">{{ t(errors ? 'analytics.noErrors' : 'analytics.noData') }}</div>
    <div v-for="row in rows" :key="row.platform" class="bar-row">
      <span>{{ row.platform }}</span>
      <div class="track" aria-hidden="true">
        <div :style="{ width: (100 * row.value / max) + '%', background: errors ? 'var(--danger)' : 'var(--accent)' }" />
      </div>
      <strong>{{ row.value }} {{ unit }}</strong>
    </div>
  </section>
</template>

<style scoped>
.bar-row { display: grid; align-items: center; grid-template-columns: minmax(4rem, 24%) 1fr auto; gap: .8rem; font-size: .9rem; margin-block: .85rem; }
.track, .track div { height: .6rem; border-radius: .4rem; }
.track { background: var(--bg); }
</style>
