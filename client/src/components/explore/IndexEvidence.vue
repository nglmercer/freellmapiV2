<script setup lang="ts">
import { ExternalLink } from '@lucide/vue'
import { computed } from 'vue'
import { t } from '@/i18n'
import { capability, number, price, timestamp } from './common'
import { home, taskName, type ModelIndex } from './model-index'

const props = defineProps<{ index: ModelIndex }>()
const row = computed(() => props.index.deployment)
const meta = computed(() => props.index.meta)
const features = computed(() => [
  ['tools', row.value.tools], ['reasoning', row.value.reasoning], ['structured_output', row.value.structuredOutput],
] as const)
</script>

<template>
  <section class="stack compact index-evidence" aria-label="Model Index">
    <div class="row split">
      <h3><a :href="home + '#model/' + row.id" target="_blank" rel="noreferrer">Model Index <ExternalLink :size="13" aria-hidden="true" /></a></h3>
      <div class="row compact">
        <a :href="'https://github.com/RemakeLive/model-index/tree/' + meta.commit" target="_blank" rel="noreferrer">
          {{ t('explore.snapshot') }} {{ meta.commit.slice(0, 7) }}
        </a>
        <a :href="home + '#contribute/' + row.id" target="_blank" rel="noreferrer">{{ t('explore.contribute') }} <ExternalLink :size="13" aria-hidden="true" /></a>
      </div>
    </div>
    <p v-if="row.seed" class="muted">{{ t('explore.seed') }}</p>
    <template v-else>
      <p v-if="row.status === 'deprecated'" role="note">{{ t('explore.deprecated') }}</p>
      <p class="muted"><a href="https://models.dev/" target="_blank" rel="noreferrer">models.dev</a> · {{ row.provider }} · {{ timestamp(meta.retrievedAt) }}</p>
      <dl class="facts">
        <div><dt>{{ t('metadata.context') }}</dt><dd>{{ number(row.context) }}</dd></div>
        <div><dt>{{ t('explore.maxOutput') }}</dt><dd>{{ number(row.maxOutput) }}</dd></div>
        <div><dt>{{ t('explore.catalogPrice') }}</dt><dd>{{ price(row.inputUsd, row.outputUsd) }}</dd></div>
        <div v-for="[name, state] in features" :key="name">
          <dt>{{ capability(name) }}</dt>
          <dd>{{ t(state == null ? 'metadata.unknown' : state ? 'metadata.supported' : 'metadata.unsupported') }}</dd>
        </div>
      </dl>
      <p class="muted">{{ t('explore.scope') }}</p>
      <template v-if="row.probe">
        <h3 class="divider">{{ t('explore.probes') }} · {{ meta.start }} – {{ meta.end }}</h3>
        <dl class="facts">
          <div><dt>{{ t('metadata.speed') }}</dt><dd>{{ number(row.probe.tokensPerSecond, ' tok/s') }}</dd></div>
          <div><dt>TTFT</dt><dd>{{ number(row.probe.ttftMs, ' ms') }}</dd></div>
          <div><dt>{{ t('metadata.samples') }}</dt><dd>{{ row.probe.n }}</dd></div>
        </dl>
        <p class="muted">
          <a :href="meta.probesUrl" target="_blank" rel="noreferrer">Jonathan Wrede · CC0</a> · {{ t('explore.shortProbe') }}
        </p>
      </template>
      <template v-if="index.evaluations?.length">
        <h3 class="divider">LiveBench · {{ t('explore.tasks') }}</h3>
        <p class="muted">{{ t('explore.taskScope') }} <a href="https://creativecommons.org/licenses/by/4.0/" target="_blank" rel="noreferrer">CC BY 4.0</a></p>
        <details v-for="run in index.evaluations" :key="run.subject">
          <summary>{{ run.subject }}</summary>
          <dl class="facts">
            <div v-for="(score, task) in run.scores" :key="task">
              <dt>{{ taskName(String(task)) }}</dt>
              <dd>{{ number(score) }}<progress aria-hidden="true" :value="score" max="100" /></dd>
            </div>
          </dl>
          <a :href="run.url" target="_blank" rel="noreferrer">LiveBench CSV · {{ timestamp(meta.qualityAt) }} <ExternalLink :size="13" aria-hidden="true" /></a>
        </details>
      </template>
    </template>
  </section>
</template>
