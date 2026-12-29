<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { t } from '@/i18n'
import { apiFetch } from '@/lib/api'
import { type Provider, useAction } from '@/lib/manage'
import ManageDialog from '@/components/ManageDialog.vue'
import ProviderWizard from '@/components/ProviderWizard.vue'

const capabilities = ['vision', 'speech', 'transcription', 'translation', 'image_generation', 'image_edit', 'embeddings', 'video_generation']
const providers = ref<Provider[]>([])
const editor = ref<Provider>()
const headers = ref<{ name: string; value: string }[]>([])
const wizard = ref('')
const { busy, error, run } = useAction()

async function load() {
  providers.value = await apiFetch('/api/providers')
}
onMounted(() => run(load))

function edit(provider?: Provider) {
  error.value = ''
  headers.value = Object.entries(provider?.extraHeaders ?? {}).map(([name, value]) => ({ name, value }))
  editor.value = {
    id: provider?.id ?? 0,
    name: provider?.name ?? '',
    baseUrl: provider?.baseUrl ?? '',
    timeoutMs: provider?.timeoutMs ?? 15000,
    enabled: provider?.enabled ?? true,
    capabilities: [...(provider?.capabilities ?? ['chat'])],
    extraHeaders: null,
  }
}

function close() {
  editor.value = undefined
  headers.value = []
  error.value = ''
}

function mutate(id: number, method: 'PATCH' | 'DELETE' | 'POST', body?: object) {
  run(async () => {
    await apiFetch(id ? '/api/providers/' + id : '/api/providers', { method, body: JSON.stringify(body) })
    close()
    await load()
  })
}

function save() {
  if (!editor.value) return
  const { id, name, baseUrl, enabled, timeoutMs, capabilities } = editor.value
  const pairs = headers.value.map(h => [h.name.trim(), h.value])
  mutate(id, id ? 'PATCH' : 'POST', {
    name: name.trim(),
    baseUrl: baseUrl.trim().replace(/\/+$/, ''),
    timeoutMs,
    enabled,
    capabilities,
    extraHeaders: pairs.length ? Object.fromEntries(pairs) : id ? null : undefined,
  })
}

function remove(provider: Provider) {
  if (confirm(provider.name + '\n' + t('providers.deleteConfirm'))) mutate(provider.id, 'DELETE')
}
</script>

<template>
  <div class="stack" style="overflow-wrap:anywhere">
    <div class="row justify-between">
      <h1 class="page-title">{{ t('providers.title') }}</h1>
      <button class="btn btn-primary" :disabled="busy" @click="edit()">{{ t('providers.addProvider') }}</button>
    </div>
    <p class="page-sub">{{ t('providers.description') }}</p>
    <div v-if="error && !editor" role="alert">
      {{ error }} <button class="btn" @click="run(load)">{{ t('manage.retry') }}</button>
    </div>
    <div v-else-if="busy && !providers.length" role="status">{{ t('providers.loading') }}</div>
    <div v-else-if="!providers.length" class="panel empty">{{ t('providers.emptyState') }}</div>
    <article v-for="p in providers" :key="p.id" class="panel panel-pad stack">
      <div class="row">
        <strong>{{ p.name }}</strong>
        <span class="badge">{{ p.enabled ? t('providers.active') : t('providers.disabled') }}</span>
        <code>{{ p.baseUrl }}</code>
        <small class="muted">{{ p.timeoutMs }} ms</small>
      </div>
      <div v-if="p.extraHeaders" class="row">
        <span class="muted">{{ t('providers.form.extraHeaders') }}</span>
        <code v-for="name in Object.keys(p.extraHeaders)" :key="name" class="badge">{{ name }}</code>
      </div>
      <div class="row">
        <RouterLink :to="'/providers/' + p.id + '/models'" class="btn">{{ t('providers.models') }}</RouterLink>
        <button class="btn" @click="wizard = 'custom:' + p.id">{{ t('keys.addProvider') }}</button>
        <button class="btn" :disabled="busy" @click="edit(p)">{{ t('providers.edit') }}</button>
        <label>
          <input type="checkbox" :checked="p.enabled" :disabled="busy" @click.prevent="mutate(p.id, 'PATCH', { enabled: !p.enabled })" />
          {{ t('providers.form.enabled') }}
        </label>
        <button class="btn btn-danger" :disabled="busy" @click="remove(p)">{{ t('manage.delete') }}</button>
      </div>
    </article>
    <ManageDialog v-if="editor" :title="editor.id ? t('providers.edit') : t('providers.addProvider')" :busy="busy" @close="close">
      <form class="stack" @submit.prevent="save">
        <label class="field">
          {{ t('providers.form.name') }}
          <input v-model="editor.name" required maxlength="100" class="input" :placeholder="t('providers.form.namePlaceholder')" autofocus />
        </label>
        <label class="field">
          {{ t('providers.form.baseUrl') }}
          <input v-model="editor.baseUrl" required type="url" class="input" :placeholder="t('providers.form.baseUrlPlaceholder')" />
        </label>
        <label class="field">
          {{ t('providers.form.timeout') }}
          <input v-model.number="editor.timeoutMs" required type="number" min="1000" max="300000" class="input" />
        </label>
        <div class="row justify-between">
          <strong>{{ t('providers.form.extraHeaders') }}</strong>
          <button type="button" class="btn" @click="headers.push({ name: '', value: '' })">{{ t('manage.addHeader') }}</button>
        </div>
        <div v-for="(header, index) in headers" :key="index" class="row">
          <input v-model="header.name" class="input" required pattern="\S+" :aria-label="t('providers.form.headerNamePlaceholder')" :placeholder="t('providers.form.headerNamePlaceholder')" />
          <input v-model="header.value" type="password" autocomplete="off" class="input" :aria-label="t('providers.form.headerValuePlaceholder')" :placeholder="t('providers.form.headerValuePlaceholder')" />
          <button type="button" class="btn btn-danger" @click="headers.splice(index, 1)">{{ t('keys.remove') }}</button>
        </div>
        <details>
          <summary>{{ t('manage.capabilities') }}</summary>
          <div class="row">
            <label v-for="cap in capabilities" :key="cap">
              <input v-model="editor.capabilities" type="checkbox" :value="cap" />
              {{ t('manage.' + cap) }}
            </label>
          </div>
        </details>
        <label><input v-model="editor.enabled" type="checkbox" /> {{ t('providers.form.enabled') }}</label>
        <div v-if="error" role="alert">{{ error }}</div>
        <div class="row">
          <button class="btn btn-primary" :disabled="busy || !editor.name.trim()">
            {{ busy ? t('providers.saving') : editor.id ? t('providers.update') : t('providers.create') }}
          </button>
          <button type="button" class="btn" :disabled="busy" @click="close">{{ t('providers.cancel') }}</button>
        </div>
      </form>
    </ManageDialog>
    <ProviderWizard v-if="wizard" :platform="wizard" @close="wizard = ''" />
  </div>
</template>

<style scoped>
.row > .input { flex: 1 1 8rem; min-width: 0; }
</style>
