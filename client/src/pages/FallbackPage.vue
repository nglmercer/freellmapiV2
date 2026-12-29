<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import type { FallbackEntry } from '@freellmapi/shared'
import { apiFetch } from '@/lib/api'
import { t } from '@/i18n'
import ManageDialog from '@/components/ManageDialog.vue'
import ProviderWizard from '@/components/ProviderWizard.vue'
import ChainMetrics from '@/components/explore/ChainMetrics.vue'
import TokenBudget from '@/components/explore/TokenBudget.vue'
import { message, useData } from '@/components/explore/common'
import {
  bulkActions, configured, defaults, filterEntries, presets, provider, quality, rankings, reorder, speed,
  type Budget, type BulkAction,
} from '@/components/explore/fallback'
import '@/components/explore/explore.css'

const entries = ref<FallbackEntry[]>([])
const filters = ref({ ...defaults })
const showHidden = ref(false)
const strategy = ref('')
const sort = ref('balanced')
const flash = ref('')
const error = ref('')
const busy = ref(false)
const loaded = ref(false)
const wizard = ref<string | null>(null)
const action = ref<BulkAction>()
const drag = ref<number>()
const target = ref<number>()
const dirty = ref(false)
let timer: number | undefined
const blocked = computed(() => busy.value || dirty.value)
const active = computed(() => entries.value.filter(configured))
const hidden = computed(() => entries.value.filter(e => !configured(e)))
const hiddenLabels = computed(() => [...new Set(hidden.value.map(e => provider(e.platform)))].join(', '))
const scope = computed(() => showHidden.value ? entries.value : active.value)
const platforms = computed(() => [...new Set(scope.value.map(e => e.platform))].sort())
const visible = computed(() => filterEntries(scope.value, filters.value))
const maxSpeed = computed(() => Math.max(0, ...visible.value.map(e => speed(e) ?? 0)))
const free = computed(() => active.value.filter(e => e.freeTier).length)
const stats = computed(() => ({
  inChain: active.value.length,
  enabled: active.value.filter(e => e.enabled).length,
  qualityScored: active.value.filter(e => quality(e) != null).length,
  speedMeasured: active.value.filter(e => speed(e) != null).length,
}))
const { data: policy, error: policyError, reload: reloadPolicy } =
  useData<{ strategy: string | null }>(() => '/api/routing/policy')
const usage = useData<Budget>(() => '/api/fallback/token-usage')
const { data: budget, error: budgetError } = usage

async function load() {
  busy.value = true
  loaded.value = false
  error.value = ''
  try {
    const [rows, config] = await Promise.all([
      apiFetch<FallbackEntry[]>('/api/fallback'),
      apiFetch<{ strategy: string }>('/api/fallback/strategy'),
    ])
    entries.value = rows
    strategy.value = config.strategy
    loaded.value = true
    dirty.value = false
  } catch (e) {
    error.value = message(e)
  } finally {
    busy.value = false
  }
}
onMounted(load)
onBeforeUnmount(() => window.clearTimeout(timer))
onBeforeRouteLeave(async () => {
  if (!dirty.value) return true
  if (!busy.value) await save()
  return !dirty.value
})

function discard() {
  window.clearTimeout(timer)
  dirty.value = false
  void load()
}

function changed() {
  flash.value = error.value = ''
  dirty.value = true
  window.clearTimeout(timer)
  timer = window.setTimeout(save, 800)
}

function move(from: number | undefined, to: number) {
  drag.value = target.value = undefined
  if (busy.value || from == null || from === to || !visible.value[from] || !visible.value[to]) return
  entries.value = reorder(entries.value, visible.value, from, to)
  changed()
}

async function save() {
  if (!dirty.value || busy.value) return
  window.clearTimeout(timer)
  busy.value = true
  error.value = ''
  try {
    const payload = entries.value.map(({ modelDbId, enabled }, i) => ({ modelDbId, priority: i + 1, enabled }))
    await apiFetch('/api/fallback', { method: 'PUT', body: JSON.stringify(payload) })
    // Rust saves the manual priority and selects manual routing on every PUT.
    strategy.value = 'manual'
    flash.value = t('fallback.save.saved')
    dirty.value = false
    usage.reload()
  } catch (e) {
    error.value = t('fallback.save.error', { message: message(e) })
  } finally {
    busy.value = false
  }
}

async function changeChain(kind: 'bulk' | 'syncResult' | 'sort' | 'strategy', path: string, body?: object) {
  if (blocked.value) return
  busy.value = true
  flash.value = error.value = ''
  try {
    const result = await apiFetch<Record<string, number>>(path, { method: 'POST', body: JSON.stringify(body) })
    if (kind === 'bulk') {
      flash.value = t('fallback.bulk.result.' + action.value, {
        count: result.modelsUpdated ?? 1, models: result.modelsUpdated, fallback: result.fallbackEntriesUpdated,
        free: result.freeEnabled, paid: result.paidDisabled,
      })
    } else if (kind === 'syncResult') {
      const changes = ['added', 'updated', 'disabled'].filter(k => result[k])
        .map(k => t('fallback.syncResult.' + (k === 'disabled' ? 'removed' : k), { count: result[k] }))
      flash.value = changes.length ? t('fallback.syncResult.result', { changes: changes.join(', ') }) : t('fallback.syncResult.none')
    } else flash.value = t('metadata.saved')
    await load()
    usage.reload()
  } catch (e) {
    error.value = kind === 'strategy' ? message(e) : t('fallback.' + kind + '.error', { message: message(e) })
  } finally {
    busy.value = false
    action.value = undefined
  }
}

function setStrategy(event: Event) {
  const select = event.target as HTMLSelectElement
  const selected = select.value
  select.value = strategy.value
  void changeChain('strategy', '/api/fallback/strategy', { strategy: selected })
}

function closeWizard() {
  wizard.value = null
  usage.reload()
  void load()
}
</script>

<template>
  <div class="stack explore">
    <div class="row split">
      <div>
        <h1 class="page-title">{{ t('fallback.title') }}</h1>
        <p class="page-sub">{{ t('explore.chain') }}</p>
      </div>
      <div class="row">
        <button class="btn" :disabled="blocked" @click="wizard = ''">{{ t('fallback.configureProviders') }}</button>
        <button class="btn btn-primary" :disabled="blocked" @click="changeChain('syncResult', '/api/models/sync')">{{ t('fallback.sync') }}</button>
      </div>
    </div>
    <ProviderWizard v-if="wizard !== null" :platform="wizard || undefined" @close="closeWizard" />
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-if="flash" role="status" class="flash">{{ flash }}</p>
    <p v-if="busy" role="status">{{ t(dirty ? 'fallback.save.saving' : 'fallback.loading') }}</p>
    <button v-if="!loaded && !busy" class="btn" @click="load">{{ t('metadata.retry') }}</button>
    <template v-if="loaded">
      <dl class="panel panel-pad facts">
        <div v-for="(count, key) in stats" :key="key">
          <dt>{{ t('fallback.stats.' + key) }}</dt>
          <dd><strong>{{ count }}</strong> ·
            <span v-if="key === 'inChain'">{{ t('fallback.stats.freeCount', { count: free }) }}</span>
            <span v-else>{{ active.length ? Math.round(100 * count / active.length) : 0 }}%</span>
          </dd>
        </div>
      </dl>
      <p v-if="policyError" role="alert">{{ policyError }} <button class="btn" @click="reloadPolicy">{{ t('metadata.retry') }}</button></p>
      <div v-if="policy?.strategy" class="row split flash">
        <span>{{ t('explore.override', { strategy: t('explore.strategies.' + policy.strategy) }) }}</span>
        <RouterLink to="/models?tab=simulator" class="btn">{{ t('metadata.simulator') }}</RouterLink>
      </div>
      <div class="panel panel-pad stack">
        <div class="row controls">
          <label class="field">{{ t('metadata.strategy') }}
            <select class="select" :value="strategy" :disabled="blocked" @change="setStrategy">
              <option v-for="key in presets" :key="key" :value="key">{{ t('fallback.bulk.sort.' + key) }}</option>
            </select>
          </label>
          <label class="field">{{ t('fallback.bulk.sort.label') }}
            <select v-model="sort" class="select" :disabled="blocked">
              <option v-for="key in [...presets, 'budget']" :key="key" :value="key">{{ t('fallback.bulk.sort.' + key) }}</option>
            </select>
          </label>
          <button class="btn" :disabled="blocked" @click="changeChain('sort', '/api/fallback/sort/' + sort)">{{ t('explore.sort') }}</button>
          <div class="row compact" role="group" :aria-label="t('fallback.bulk.title')">
            <button v-for="(path, key) in bulkActions" :key="path" class="btn" :class="{ 'btn-danger': key === 'disableAll' }"
              :disabled="blocked || (key === 'enableFree' && !free)" @click="action = key">{{ t('fallback.bulk.' + key) }}</button>
          </div>
        </div>
        <ManageDialog v-if="action" :title="t('fallback.bulk.confirm.title.' + action)" :busy="busy" @close="action = undefined">
          <p>{{ t('fallback.bulk.confirm.' + action) }}</p>
          <div class="row">
            <button class="btn" :disabled="busy" @click="action = undefined">{{ t('fallback.bulk.cancel') }}</button>
            <button class="btn btn-primary" :disabled="busy" @click="changeChain('bulk', '/api/models/' + bulkActions[action], { confirm: true })">{{ t('fallback.bulk.proceed') }}</button>
          </div>
        </ManageDialog>
        <div class="row controls divider">
          <label class="field grow">{{ t('fallback.filters.search') }}
            <input v-model="filters.search" class="input" type="search" />
          </label>
          <label class="field">{{ t('fallback.filters.platform') }}
            <select v-model="filters.platform" class="select">
              <option value="">{{ t('fallback.filters.platformAll') }}</option>
              <option v-for="id in platforms" :key="id" :value="id">{{ provider(id) }}</option>
            </select>
          </label>
          <label class="field">{{ t('fallback.filters.tier') }}
            <select v-model="filters.tier" class="select">
              <option v-for="id in ['All', 'Free', 'Paid']" :key="id" :value="id">{{ t('fallback.filters.tier' + id) }}</option>
            </select>
          </label>
          <label class="field">{{ t('fallback.filters.state') }}
            <select v-model="filters.state" class="select">
              <option v-for="id in ['All', 'Enabled', 'Disabled']" :key="id" :value="id">{{ t('fallback.filters.state' + id) }}</option>
            </select>
          </label>
          <label class="field">{{ t('fallback.filters.ranking') }}
            <select v-model="filters.ranking" class="select">
              <option v-for="id in rankings" :key="id" :value="id">{{ t('fallback.filters.ranking' + id) }}</option>
            </select>
          </label>
          <button class="btn" @click="filters = { ...defaults }">{{ t('fallback.filters.clear') }}</button>
        </div>
        <div v-if="hidden.length" class="row split compact">
          <span>{{ t(showHidden ? 'fallback.unconfiguredShown' : 'fallback.unconfiguredNote', { count: hidden.length, platforms: hiddenLabels }) }}</span>
          <button class="btn" @click="showHidden = !showHidden; filters.platform = ''">{{ t(showHidden ? 'fallback.hideUnconfigured' : 'fallback.showUnconfigured', { count: hidden.length }) }}</button>
        </div>
      </div>
      <TokenBudget v-if="budget && budget.totalBudget > 0" :budget="budget" />
      <p v-if="budgetError" role="alert">{{ budgetError }} <button class="btn" @click="usage.reload">{{ t('metadata.retry') }}</button></p>
      <div class="row split">
        <h2>{{ t('fallback.order.title') }} · {{ visible.length }}</h2>
        <div v-if="dirty" class="row">
          <button class="btn" :disabled="busy" @click="discard">{{ t('fallback.discard') }}</button>
          <button class="btn btn-primary" :disabled="busy" @click="save">{{ t(error ? 'fallback.save.retry' : 'fallback.saveOrder') }}</button>
        </div>
      </div>
      <div v-if="!visible.length" class="empty">{{ t(scope.length ? 'fallback.filters.empty' : 'fallback.emptyState') }}</div>
      <article v-for="(entry, i) in visible" :key="entry.modelDbId" class="panel panel-pad stack"
        :class="{ 'drop-target': target === i }" @dragover.prevent="target = i" @drop.prevent="move(drag, i)">
        <div class="row split">
          <div class="row compact">
            <span class="grip" :title="t('fallback.dragToReorder')" :draggable="!busy"
              @dragstart="drag = i" @dragend="drag = target = undefined">⠿ {{ entry.priority }}</span>
            <strong>{{ entry.displayName }}</strong>
            <span class="muted">{{ provider(entry.platform) }} · {{ entry.modelId }}</span>
            <span class="badge">{{ t(entry.freeTier ? 'fallback.tier.free' : 'fallback.tier.paid') }}</span>
            <span v-if="entry.penalty" class="badge">{{ t('fallback.penalty', { count: entry.penalty }) }}</span>
          </div>
          <div class="row compact">
            <label v-if="configured(entry)">
              <input v-model="entry.enabled" type="checkbox" :disabled="busy" :aria-label="t(entry.enabled ? 'fallback.disable' : 'fallback.enable') + ' ' + entry.displayName" @change="changed" />
              {{ t('fallback.stats.enabled') }}
            </label>
            <button v-else class="btn" :disabled="blocked" @click="wizard = entry.platform">{{ t('fallback.configure', { provider: provider(entry.platform) }) }}</button>
            <button class="btn" :aria-label="t('explore.up', { name: entry.displayName })" :disabled="busy || i === 0" @click="move(i, i - 1)">↑</button>
            <button class="btn" :aria-label="t('explore.down', { name: entry.displayName })" :disabled="busy || i === visible.length - 1" @click="move(i, i + 1)">↓</button>
          </div>
        </div>
        <ChainMetrics :entry="entry" :max-speed="maxSpeed" />
      </article>
    </template>
  </div>
</template>
