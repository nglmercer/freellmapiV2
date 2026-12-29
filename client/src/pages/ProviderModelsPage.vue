<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import type { Model } from '@freellmapi/shared'
import { locale, t } from '@/i18n'
import { apiFetch } from '@/lib/api'
import { type Provider, useAction } from '@/lib/manage'
import ManageDialog from '@/components/ManageDialog.vue'

type ModelFields = Pick<Model, 'modelId' | 'displayName' | 'contextWindow' | 'enabled'>
type CustomModel = Model & { intelligenceScore: number | null; speedTokensPerSec: number | null }

const route = useRoute()
const providerId = Number(route.params.id)
const root = '/api/providers/' + providerId + '/models'
const provider = ref<Provider>()
const models = ref<CustomModel[]>([])
const editor = ref<ModelFields>()
const editing = ref(false)
const { busy, error, run } = useAction()

async function load() {
  const providers = await apiFetch<Provider[]>('/api/providers')
  provider.value = providers.find(p => p.id === providerId)
  if (provider.value) models.value = await apiFetch(root)
}
onMounted(() => run(load))

function edit(initial?: CustomModel) {
  error.value = ''
  editing.value = !!initial
  editor.value = {
    modelId: initial?.modelId ?? '',
    displayName: initial?.displayName ?? '',
    contextWindow: initial?.contextWindow ?? null,
    enabled: initial?.enabled ?? true,
  }
}

function close() {
  editor.value = undefined
  error.value = ''
}

function mutate(method: 'PATCH' | 'DELETE' | 'POST', id?: string, body?: object) {
  run(async () => {
    const path = id ? root + '/' + encodeURIComponent(id) : root
    await apiFetch(path, { method, body: JSON.stringify(body) })
    close()
    await load()
  })
}

function save() {
  if (!editor.value) return
  const { modelId, displayName, contextWindow, enabled } = editor.value
  const data = { displayName: displayName.trim() || modelId.trim(), contextWindow: contextWindow || null, enabled }
  if (editing.value) mutate('PATCH', modelId, data)
  else mutate('POST', undefined, { ...data, modelId: modelId.trim() })
}

function remove(model: CustomModel) {
  if (confirm(t('providerModels.deleteConfirm', { name: model.displayName }))) mutate('DELETE', model.modelId)
}

function metric(name: 'quality' | 'speed', value: number | null, rank: number | null) {
  if (value == null) return t('providerModels.' + name + 'Unknown')
  const unit = name === 'speed' ? ' tok/s' : ''
  return t('providerModels.' + name) + ' ' + value.toFixed(1) + unit + (rank == null ? '' : ' · #' + rank)
}
</script>

<template>
  <div class="stack" style="overflow-wrap:anywhere">
    <RouterLink to="/providers">← {{ t('providerModels.backToProviders') }}</RouterLink>
    <div v-if="error && !editor" role="alert">
      {{ error }} <button class="btn" @click="run(load)">{{ t('manage.retry') }}</button>
    </div>
    <div v-else-if="!provider" class="muted">{{ busy ? t('providerModels.loading') : t('providerModels.notFound') }}</div>
    <template v-if="provider">
      <div class="row justify-between">
        <h1 class="page-title">{{ provider.name }} · {{ t('providers.models') }}</h1>
        <button class="btn btn-primary" :disabled="busy" @click="edit()">{{ t('providerModels.addModel') }}</button>
      </div>
      <p class="page-sub">{{ t('providerModels.description') }}</p>
      <div v-if="!models.length && !busy && !error" class="panel empty">{{ t('providerModels.emptyState') }}</div>
      <article v-for="model in models" :key="model.modelId" class="panel panel-pad stack">
        <div class="row">
          <strong>{{ model.displayName }}</strong>
          <code>{{ model.modelId }}</code>
          <span class="badge">{{ model.enabled ? t('providerModels.active') : t('providerModels.disabled') }}</span>
        </div>
        <div class="row muted">
          <span v-if="model.contextWindow">{{ t('providerModels.contextTokens', { count: model.contextWindow.toLocaleString(locale) }) }}</span>
          <span>{{ metric('quality', model.intelligenceScore, model.intelligenceRank) }}</span>
          <span>{{ metric('speed', model.speedTokensPerSec, model.speedRank) }}</span>
        </div>
        <div class="row">
          <label>
            <input type="checkbox" :checked="model.enabled" :disabled="busy" @click.prevent="mutate('PATCH', model.modelId, { enabled: !model.enabled })" />
            {{ t('providers.form.enabled') }}
          </label>
          <button class="btn" :disabled="busy" @click="edit(model)">{{ t('providers.edit') }}</button>
          <button class="btn btn-danger" :disabled="busy" @click="remove(model)">{{ t('manage.delete') }}</button>
        </div>
      </article>
    </template>
    <ManageDialog v-if="editor" :title="editing ? t('providers.edit') : t('providerModels.addModel')" :busy="busy" @close="close">
      <form class="stack" @submit.prevent="save">
        <label class="field">
          {{ t('providerModels.form.modelId') }}
          <input v-model="editor.modelId" class="input" required :disabled="editing" :placeholder="t('providerModels.form.modelIdPlaceholder')" />
        </label>
        <label class="field">
          {{ t('providerModels.form.displayName') }}
          <input v-model="editor.displayName" class="input" :placeholder="editor.modelId || t('providerModels.form.displayNamePlaceholder')" />
        </label>
        <label class="field">
          {{ t('providerModels.form.contextWindow') }}
          <input v-model.number="editor.contextWindow" class="input" type="number" min="1" :placeholder="t('providerModels.form.contextWindowPlaceholder')" />
        </label>
        <label><input v-model="editor.enabled" type="checkbox" /> {{ t('providerModels.form.enabled') }}</label>
        <div v-if="error" role="alert">{{ error }}</div>
        <div class="row">
          <button class="btn btn-primary" :disabled="busy || !editor.modelId.trim()">
            {{ busy ? t('providerModels.saving') : editing ? t('providerModels.update') : t('providerModels.addModelButton') }}
          </button>
          <button type="button" class="btn" :disabled="busy" @click="close">{{ t('providerModels.cancel') }}</button>
        </div>
      </form>
    </ManageDialog>
  </div>
</template>
