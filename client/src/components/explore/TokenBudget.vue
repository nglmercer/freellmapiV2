<script setup lang="ts">
import { computed } from 'vue'
import { t } from '@/i18n'
import { number } from './common'
import { provider, type Budget } from './fallback'

const props = defineProps<{ budget: Budget }>()
const remaining = computed(() => Math.max(0, props.budget.totalBudget - props.budget.totalUsed))
const percent = computed(() => Math.round(100 * remaining.value / props.budget.totalBudget))
const models = computed(() => props.budget.models.filter(m => m.budget > 0).map((m, index) => ({
  ...m,
  color: 'hsl(' + (160 + index * 137) % 360 + ' 42% 45%)',
  label: t('fallback.tokenBudget.segment', {
    name: m.displayName,
    platform: provider(m.platform),
    tokens: number(Math.round(m.budget / props.budget.totalBudget * remaining.value)),
  }),
})))
</script>

<template>
  <section class="panel panel-pad stack compact">
    <div class="row split">
      <h2>{{ t('fallback.tokenBudget.title') }}</h2>
      <span>{{ t('fallback.tokenBudget.remaining', { remaining: number(remaining) }) }} ·
        {{ t('fallback.tokenBudget.of', { remainingPct: percent, total: number(budget.totalBudget) }) }}</span>
    </div>
    <div aria-hidden="true" style="display:flex;height:.65rem;border-radius:1rem;overflow:hidden;background:var(--border)">
      <span v-for="(m, i) in models" :key="i" :title="m.label"
        :style="{ backgroundColor: m.color, width: 100 * m.budget / budget.totalBudget * remaining / budget.totalBudget + '%' }" />
    </div>
    <details>
      <summary>{{ t('fallback.tokenBudget.usedTitle', { tokens: number(budget.totalUsed) }) }} · {{ t('fallback.details.summary') }}</summary>
      <p class="muted">{{ t('explore.estimate') }}</p>
      <div v-for="(m, i) in models" :key="i" class="row compact">
        <span :style="{ color: m.color }" aria-hidden="true">●</span>{{ m.label }}
      </div>
    </details>
  </section>
</template>
