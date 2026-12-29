<script setup lang="ts">
import { ExternalLink } from '@lucide/vue'
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import type { MetadataModel } from '@freellmapi/shared'
import { t } from '@/i18n'
import { capabilities, capability, number, pageSize, price, useData } from '@/components/explore/common'
import { summarize, type Item } from '@/components/explore/metrics'
import ModelDetail from '@/components/explore/ModelDetail.vue'
import { home } from '@/components/explore/model-index'
import Comparison from '@/components/explore/Comparison.vue'
import SourceControls from '@/components/explore/SourceControls.vue'
import MatchReview from '@/components/explore/MatchReview.vue'
import Simulator from '@/components/explore/Simulator.vue'
import '@/components/explore/explore.css'

const tab = ref(useRoute().query.tab === 'simulator' ? 'simulator' : 'explorer')
const defaults = { query: '', provider: '', capability: '', context: '', free: false, sort: 'name' }
const filters = ref({ ...defaults })
const sorts = ['name', 'quality', 'coding', 'speed', 'ttft', 'price', 'reliability', 'context', 'recency']
const contexts = { 8000: '8K', 32000: '32K', 128000: '128K', 1000000: '1M' }
const offset = ref(0)
watch(filters, () => { offset.value = 0 }, { deep: true })
const chips = computed(() => {
  const f = filters.value
  const keys = ['query', 'provider', 'capability', 'context'] as const
  return keys.filter(key => !!f[key]).map(key => ({
    key,
    label: t('metadata.chips.' + key, { value: key === 'capability' ? capability(f[key]) : f[key] }),
  }))
})
const activeCount = computed(() => chips.value.length + Number(filters.value.free))
const { data, error, pending, reload } = useData<{ data: MetadataModel[]; total: number }>(() => {
  if (tab.value !== 'explorer') return null
  const f = filters.value
  const params = new URLSearchParams({
    query: f.query.trim(), provider: f.provider.trim(), capability: f.capability, sort: f.sort,
    limit: String(pageSize), offset: String(offset.value),
  })
  if (f.free) params.set('free', 'true')
  if (f.context) params.set('minContext', f.context)
  return '/api/metadata/explorer?' + params
}, 250)

const groups = computed(() => data.value?.data.map(summarize) ?? [])
const deployments = computed(() => groups.value.flatMap(g => g.deployments))
const stats = computed(() => ({
  deployments: deployments.value.length,
  providers: new Set(deployments.value.map(d => d.provider)).size,
  withQuality: deployments.value.filter(d => d.quality != null).length,
}))
const free = computed(() => deployments.value.filter(d => d.freeTier).length)
const maxSpeed = computed(() => Math.max(1, ...deployments.value.map(d => d.speed ?? 0)))
const total = computed(() => data.value?.total ?? 0)
const max = 4
const selection = ref<Item[]>([])
const comparing = ref(false)
function selected(id: number) {
  return selection.value.some(item => item.id === id)
}
function toggle({ id, label }: Item) {
  if (selected(id)) selection.value = selection.value.filter(item => item.id !== id)
  else if (selection.value.length < max) selection.value.push({ id, label })
}
</script>

<template>
  <div class="stack explore">
    <div>
      <h1 class="page-title">{{ t('metadata.title') }}</h1>
      <p class="page-sub">{{ t('explore.description') }} <a :href="home" target="_blank" rel="noreferrer">Model Index <ExternalLink :size="13" aria-hidden="true" /></a></p>
    </div>
    <div class="tabs">
      <button v-for="name in ['explorer', 'sources', 'matches', 'simulator']" :key="name"
        class="tab" :class="{ active: tab === name }" :aria-pressed="tab === name" @click="tab = name">
        {{ t('metadata.' + name) }}
      </button>
    </div>
    <SourceControls v-if="tab === 'sources'" />
    <MatchReview v-else-if="tab === 'matches'" />
    <Simulator v-else-if="tab === 'simulator'" />
    <template v-else>
      <div class="panel panel-pad stack">
        <dl class="facts">
          <div><dt>{{ t('metadata.stats.models') }}</dt><dd>{{ total }} · {{ t('metadata.stats.onPage', { count: groups.length }) }}</dd></div>
          <div v-for="(count, key) in stats" :key="key">
            <dt>{{ t('metadata.stats.' + key) }}</dt>
            <dd>{{ count }} <span v-if="key === 'deployments'">· {{ t('metadata.stats.free', { count: free }) }}</span></dd>
          </div>
        </dl>
        <div class="row controls divider">
          <label class="field grow">{{ t('metadata.search') }}
            <input v-model="filters.query" type="search" maxlength="200" class="input" />
          </label>
          <label class="field">{{ t('metadata.provider') }}<input v-model="filters.provider" class="input" /></label>
          <label class="field">{{ t('metadata.capability') }}
            <select v-model="filters.capability" class="select">
              <option value="">{{ t('metadata.anyCapability') }}</option>
              <option v-for="c in capabilities" :key="c" :value="c">{{ capability(c) }}</option>
            </select>
          </label>
          <label class="field">{{ t('metadata.minContext') }}
            <select v-model="filters.context" class="select">
              <option value="">{{ t('metadata.any') }}</option>
              <option v-for="(label, n) in contexts" :key="n" :value="String(n)">{{ label }}</option>
            </select>
          </label>
          <label class="field">{{ t('metadata.sort') }}
            <select v-model="filters.sort" class="select">
              <option v-for="key in sorts" :key="key" :value="key">{{ t('metadata.' + key) }}</option>
            </select>
          </label>
          <label><input v-model="filters.free" type="checkbox" /> {{ t('metadata.free') }}</label>
        </div>
        <div v-if="activeCount || filters.sort !== 'name'" class="row compact">
          <span>{{ t('metadata.filters.active', { count: activeCount }) }}</span>
          <button v-for="chip in chips" :key="chip.key" class="btn" :aria-label="t('metadata.filters.remove', { label: chip.label })"
            @click="filters[chip.key] = ''">{{ chip.label }} ×</button>
          <button v-if="filters.free" class="btn" @click="filters.free = false">{{ t('metadata.free') }} ×</button>
          <button class="btn btn-ghost" @click="filters = { ...defaults }">{{ t('metadata.filters.clearAll') }}</button>
        </div>
      </div>
      <div class="row split compact">
        <p role="status">
          <span v-if="pending">{{ t('metadata.loading') }}</span>
          <span v-else-if="groups.length">{{ t('metadata.range', { from: offset + 1, to: offset + groups.length, total }) }}</span>
        </p>
        <p>{{ t('metadata.selectUpTo', { max }) }}</p>
      </div>
      <p v-if="error" role="alert">{{ error }} <button class="btn" @click="reload">{{ t('metadata.retry') }}</button></p>
      <p v-else-if="!groups.length && !pending" class="empty">{{ t(activeCount ? 'metadata.emptyFiltered' : 'metadata.empty') }}</p>
      <div v-else class="stack" :aria-busy="pending">
        <details v-for="g in groups" :key="g.key" class="panel panel-pad">
          <summary>
            <strong>{{ g.name }}</strong> · <code>{{ g.key }}</code> · {{ g.providers }}
            <span class="badge">{{ g.deployments.length }} {{ t('metadata.deployments') }} · {{ t('metadata.stats.free', { count: g.free }) }}</span>
            <span class="row compact muted" style="margin-top:.5rem">
              <span>{{ t('metadata.quality') }} {{ number(g.quality) }}</span>
              <span>{{ t('metadata.speed') }} {{ number(g.speed, ' tok/s') }}</span>
              <span>{{ t('metadata.context') }} {{ number(g.context) }}</span>
              <span>{{ t('metadata.priceShort') }} {{ price(g.input, g.output) }}</span>
            </span>
          </summary>
          <div class="stack">
            <article v-for="d in g.deployments" :key="d.id" class="stack divider">
              <div class="row split">
                <div class="row compact">
                  <strong>{{ d.label }}</strong> #{{ d.id }}
                  <span class="badge">{{ t(d.freeTier ? 'fallback.tier.free' : 'fallback.tier.paid') }}</span>
                  <span v-if="!d.enabled" class="badge">{{ t('metadata.disabled') }}</span>
                </div>
                <label><input type="checkbox" :aria-label="t('metadata.compare') + ' ' + d.label"
                  :checked="selected(d.id)" :disabled="!selected(d.id) && selection.length >= max" @change="toggle(d)" /> {{ t('metadata.compare') }}</label>
              </div>
              <dl class="facts compact">
                <div><dt>{{ t('metadata.quality') }}</dt>
                  <dd v-if="d.quality != null">{{ number(d.quality) }}<progress aria-hidden="true" :value="d.quality" max="100" /></dd>
                  <dd v-else>{{ t('fallback.state.noData') }}</dd>
                </div>
                <div><dt>{{ t('metadata.speed') }}</dt>
                  <dd v-if="d.speed != null">{{ number(d.speed, ' tok/s') }}<progress aria-hidden="true" :value="d.speed" :max="maxSpeed" /></dd>
                  <dd v-else>{{ t('metadata.hints.speed') }}</dd>
                </div>
                <div><dt>{{ t('metadata.context') }}</dt><dd>{{ d.context == null ? t('metadata.hints.context') : number(d.context) }}</dd></div>
                <div><dt>{{ t('metadata.price') }}</dt><dd>{{ d.input == null && d.output == null ? t('metadata.unknownPrice') : price(d.input, d.output) }}</dd></div>
              </dl>
              <div class="row compact">
                <span v-for="c in d.supported" :key="c" class="badge">{{ capability(c) }}</span>
                <span v-if="!d.supported.length" class="muted">{{ t('metadata.noCapabilityData') }}</span>
              </div>
              <ModelDetail :id="d.id" />
            </article>
          </div>
        </details>
      </div>
      <nav v-if="total || offset" class="row split" :aria-label="t('metadata.pagination')">
        <button class="btn" :disabled="pending || !offset" @click="offset -= pageSize">{{ t('metadata.previous') }}</button>
        <span>{{ t('metadata.page', { page: offset / pageSize + 1, pages: Math.ceil(total / pageSize) }) }}</span>
        <button class="btn" :disabled="pending || offset + pageSize >= total" @click="offset += pageSize">{{ t('metadata.next') }}</button>
      </nav>
      <aside v-if="selection.length" class="panel panel-pad stack compact compare">
        <div class="row compact">
          <span role="status">{{ t('metadata.stats.comparing', { count: selection.length, max }) }}</span>
          <button v-for="item in selection" :key="item.id" class="btn"
            :aria-label="t('metadata.removeCompare', { label: item.label })" @click="toggle(item)">{{ item.label }} ×</button>
        </div>
        <div class="row compact">
          <button class="btn btn-primary" :disabled="selection.length < 2" @click="comparing = true">{{ t('metadata.compareSelected') }}</button>
          <button class="btn" @click="selection = []">{{ t('metadata.stats.clearComparison') }}</button>
          <span v-if="selection.length === max">{{ t('metadata.limitReached', { max }) }}</span>
        </div>
      </aside>
      <Comparison v-if="comparing" :items="selection" @close="comparing = false" />
    </template>
  </div>
</template>
