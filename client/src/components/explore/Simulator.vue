<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { t } from '@/i18n'
import { apiFetch } from '@/lib/api'
import { capabilities, capability, message, useData } from './common'

const strategies = ['manual', 'balanced', 'quality', 'fastest', 'most-reliable', 'lowest-latency', 'cheapest',
  'best-coding', 'best-reasoning', 'free-only', 'weighted']
const supported = [...capabilities, 'streaming', 'embeddings']
const defaults = { quality: 0.35, speed: 0.15, reliability: 0.2, latency: 0.1, price: 0.1, availability: 0.1 }
interface Policy {
  strategy: string | null
  requiredCapabilities: string[]
  freeOnly: boolean
  allowedProviders: string[]
  weights: typeof defaults | null
  maxCostUsd: number | null
}
interface Simulation {
  selectedModelId: number | null
  decisions: {
    modelDbId: number
    eligible: boolean
    rejectionReasons: string[]
    score: number | null
    estimatedCostUsd: number | null
  }[]
}

const strategy = ref('')
const required = ref<string[]>([])
const free = ref(false)
const providers = ref('')
const weights = ref({ ...defaults })
const cost = ref<number | ''>('')
const input = ref(1000)
const output = ref(500)
const busy = ref(false)
const saved = ref(false)
const failure = ref('')
const result = ref<Simulation>()
const { data, pending, error, reload } = useData<Policy>(() => '/api/routing/policy')
watch(data, policy => {
  if (!policy) return
  strategy.value = policy.strategy ?? ''
  required.value = policy.requiredCapabilities ?? []
  free.value = policy.freeOnly ?? false
  providers.value = policy.allowedProviders?.join(', ') ?? ''
  cost.value = policy.maxCostUsd ?? ''
  weights.value = { ...defaults, ...policy.weights }
})

const policy = computed(() => ({
  strategy: strategy.value || null,
  requiredCapabilities: required.value,
  freeOnly: free.value,
  allowedProviders: providers.value.split(',').map(s => s.trim()).filter(Boolean),
  weights: weights.value,
  ...(cost.value !== '' ? { maxCostUsd: cost.value } : {}),
}))
watch([policy, input, output], () => {
  saved.value = false
  failure.value = ''
  result.value = undefined
}, { deep: true })

function explain(code: string) {
  if (code.startsWith('capability:')) return capability(code.split(':')[1]) + ' · ' + t('explore.unsupported')
  const key = 'explore.reasons.' + code
  return t(key) === key ? code : t(key)
}

async function run(event: SubmitEvent) {
  const apply = (event.submitter as HTMLButtonElement | null)?.value === 'save'
  failure.value = ''
  saved.value = false
  result.value = undefined
  if (!Object.values(weights.value).some(w => w > 0)) {
    failure.value = t('explore.invalidWeights')
    return
  }
  busy.value = true
  try {
    if (apply) {
      await apiFetch('/api/routing/policy', { method: 'PATCH', body: JSON.stringify(policy.value) })
      saved.value = true
    } else {
      // PATCH null clears the override, but POST null reuses the saved policy.
      // Resolve inheritance for this preview without changing live routing.
      const previewStrategy = policy.value.strategy ??
        (await apiFetch<{ strategy: string }>('/api/fallback/strategy', { cache: 'no-store' })).strategy
      if (!previewStrategy) throw new Error(t('explore.inheritUnavailable'))
      result.value = await apiFetch<Simulation>('/api/routing/simulate', {
        method: 'POST',
        body: JSON.stringify({ ...policy.value, strategy: previewStrategy, inputTokens: input.value, outputTokens: output.value }),
      })
    }
  } catch (e) {
    failure.value = message(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <section class="stack">
    <h2>{{ t('metadata.simulator') }}</h2>
    <p v-if="pending" role="status">{{ t('metadata.loading') }}</p>
    <p v-else-if="error" role="alert">{{ error }} <button class="btn" @click="reload">{{ t('metadata.retry') }}</button></p>
    <form v-else class="panel panel-pad" @submit.prevent="run">
      <fieldset class="stack" :disabled="busy" style="min-width:0;border:0;padding:0;margin:0">
        <div class="row controls">
          <label class="field">{{ t('metadata.strategy') }}
            <select v-model="strategy" class="select">
              <option value="">{{ t('explore.inherit') }}</option>
              <option v-if="strategy === 'reliability'" value="reliability">{{ t('explore.strategies.reliability') }}</option>
              <option v-for="s in strategies" :key="s" :value="s">{{ t('explore.strategies.' + s) }}</option>
            </select>
          </label>
          <label class="field">{{ t('metadata.inputTokens') }}<input class="input" required v-model.number="input" type="number" min="0" max="100000000" /></label>
          <label class="field">{{ t('metadata.outputTokens') }}<input class="input" required v-model.number="output" type="number" min="0" max="100000000" /></label>
          <label><input v-model="free" type="checkbox" /> {{ t('metadata.free') }}</label>
        </div>
        <div class="row compact" role="group" :aria-label="t('metadata.capability')">
          <strong>{{ t('metadata.capability') }}</strong>
          <label v-for="c in supported" :key="c"><input type="checkbox" v-model="required" :value="c" /> {{ capability(c) }}</label>
        </div>
        <div><button class="btn btn-primary" type="submit" value="simulate">{{ t('metadata.simulate') }}</button></div>
        <details class="divider">
          <summary>{{ t('metadata.advanced') }}</summary>
          <div class="stack">
            <div class="row">
              <label class="field">{{ t('metadata.maxCost') }}<input class="input" type="number" min="0" step="any" v-model.number="cost" /></label>
              <label class="field grow">{{ t('metadata.allowedProviders') }}<input class="input" v-model="providers" /></label>
            </div>
            <div class="facts">
              <label v-for="(_, key) in weights" :key="key" class="field">{{ t('explore.weights.' + key) }}
                <input class="input" type="number" min="0" max="1" step="any" required v-model.number="weights[key]" />
              </label>
            </div>
            <p class="muted">{{ t('metadata.policyNote') }}</p>
            <div><button type="submit" value="save" class="btn">{{ t('metadata.savePolicy') }}</button></div>
          </div>
        </details>
      </fieldset>
    </form>
    <p v-if="failure" role="alert">{{ failure }}</p>
    <p v-if="saved" role="status" class="flash">{{ t('metadata.saved') }}</p>
    <div v-if="result" class="panel panel-pad scroll stack">
      <p role="status">{{ t('metadata.selected') }} · <strong>{{ result.selectedModelId ?? t('metadata.noCandidate') }}</strong></p>
      <table class="table">
        <thead><tr>
          <th scope="col">#</th><th scope="col">{{ t('metadata.status') }}</th>
          <th scope="col">{{ t('explore.score') }}</th><th scope="col">{{ t('explore.cost') }}</th>
        </tr></thead>
        <tbody>
          <tr v-for="d in result.decisions" :key="d.modelDbId">
            <th scope="row">{{ d.modelDbId }}</th>
            <td>{{ t(d.eligible ? 'metadata.eligible' : 'metadata.excluded') }} <span class="muted">{{ d.rejectionReasons.map(explain).join(', ') }}</span></td>
            <td>{{ d.score?.toFixed(3) ?? t('metadata.unknown') }}</td>
            <td>{{ d.estimatedCostUsd == null ? t('metadata.unknownPrice') : '$' + d.estimatedCostUsd }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>
