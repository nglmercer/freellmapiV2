<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { apiFetch } from '@/lib/api'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const capabilities = ['speech', 'transcription', 'translation', 'image_generation', 'image_edit', 'embeddings', 'video_generation']
interface Declaration {
  id: number
  platform: string
  modelId: string
  capability: string
  priority: number
  enabled: boolean
}
const rows = ref<Declaration[]>([])
const draft = ref({ platform: '', modelId: '', capability: 'speech', enabled: true, priority: 0 })
const editing = ref(false)
const busy = ref(false)
const error = ref('')

function reset() {
  editing.value = false
  draft.value.modelId = ''
  draft.value.priority = 0
  draft.value.enabled = true
}

function edit(row: Declaration) {
  const { platform, modelId, capability, priority, enabled } = row
  draft.value = { platform, modelId, capability, priority, enabled }
  editing.value = true
}

async function update(action: 'read' | 'save' | 'delete', id?: number) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    if (action === 'save') {
      await apiFetch('/api/media-models', { method: 'POST', body: JSON.stringify(draft.value) })
      reset()
    } else if (action === 'delete') {
      await apiFetch('/api/media-models/' + id, { method: 'DELETE' })
    }
    rows.value = (await apiFetch<{ data: Declaration[] }>('/api/media-models')).data
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}
onMounted(() => update('read'))
</script>

<template>
  <div class="stack">
    <div>
      <h2>{{ t('media.declare.title') }}</h2>
      <p class="muted">{{ t('media.declare.description') }}</p>
    </div>
    <form class="row" @submit.prevent="update('save')">
      <div class="field">
        <label for="media-platform">{{ t('media.declare.platform') }}</label>
        <input id="media-platform" v-model.trim="draft.platform" class="input" :disabled="busy || editing" required />
      </div>
      <div class="field">
        <label for="media-model-id">{{ t('media.declare.modelId') }}</label>
        <input id="media-model-id" v-model.trim="draft.modelId" class="input" :disabled="busy || editing" maxlength="200" required />
      </div>
      <div class="field">
        <label for="media-operation">{{ t('play.operation') }}</label>
        <select id="media-operation" v-model="draft.capability" class="select" :disabled="busy || editing">
          <option v-for="cap in capabilities" :key="cap" :value="cap">{{ cap }}</option>
        </select>
      </div>
      <div class="field">
        <label for="media-priority">{{ t('play.priority') }}</label>
        <input id="media-priority" v-model.number="draft.priority" class="input" type="number" required :disabled="busy" />
      </div>
      <label><input v-model="draft.enabled" type="checkbox" :disabled="busy" /> {{ t('play.enabled') }}</label>
      <button class="btn btn-primary" type="submit" :disabled="busy || !draft.platform || !draft.modelId">
        {{ editing ? t('play.save') : t('media.declare.submit') }}
      </button>
      <button v-if="editing" class="btn" type="button" :disabled="busy" @click="reset">{{ t('common.cancel') }}</button>
    </form>
    <span v-if="error" role="alert" style="color: var(--danger)">{{ error }}</span>
    <span v-if="busy" role="status">{{ t('common.loading') }}</span>
    <p v-else-if="!rows.length && !error" class="muted">{{ t('media.declare.empty') }}</p>
    <div v-for="row in rows" :key="row.id" class="row">
      <code>{{ row.modelId }}</code>
      <span class="muted">{{ row.platform }} · {{ row.capability }} · {{ t('play.priority') }} {{ row.priority }}</span>
      <span v-if="row.enabled" class="badge">{{ t('play.enabled') }}</span>
      <button class="btn" type="button" :disabled="busy || editing" @click="edit(row)">{{ t('play.edit') }}</button>
      <button class="btn btn-danger" type="button" :disabled="busy || editing" @click="update('delete', row.id)">{{ t('media.declare.remove') }}</button>
    </div>
  </div>
</template>

<style scoped>
h2 { font-size: 1.05rem; margin: 0; }
.field { max-width: 100%; }
.row { overflow-wrap: anywhere; }
#media-priority { width: 7rem; }
</style>
