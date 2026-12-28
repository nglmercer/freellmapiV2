<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const tab = ref<'speech' | 'transcription' | 'image' | 'embeddings' | 'video'>('speech')
const output = ref('')
const error = ref('')
const busy = ref(false)
const text = ref('Hello from FreeLLMAPI')
const embedInput = ref('semantic search demo')

async function call(path: string, body: unknown) {
  busy.value = true
  error.value = ''
  output.value = ''
  try {
    const res = await fetch(`${import.meta.env.BASE_URL.replace(/\/$/, '')}${path}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      credentials: 'same-origin',
      body: JSON.stringify(body),
    })
    const json = await res.json()
    if (!res.ok) throw new Error(json?.error?.message || json?.error || res.statusText)
    output.value = JSON.stringify(json, null, 2)
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="stack">
    <div>
      <h1 class="page-title">{{ t('app.nav.media') || 'Media' }}</h1>
      <p class="page-sub">Speech, image, embeddings and video routes under /v1.</p>
    </div>
    <div class="tabs">
      <button v-for="name in ['speech','transcription','image','embeddings','video']" :key="name" type="button" class="tab" :class="{ active: tab === name }" @click="tab = name as any">{{ name }}</button>
    </div>
    <div class="panel panel-pad stack">
      <template v-if="tab === 'speech'">
        <textarea v-model="text" class="textarea" />
        <button class="btn btn-primary" :disabled="busy" @click="call('/v1/audio/speech', { input: text, model: 'auto' })">Generate speech</button>
      </template>
      <template v-else-if="tab === 'embeddings'">
        <textarea v-model="embedInput" class="textarea" />
        <button class="btn btn-primary" :disabled="busy" @click="call('/v1/embeddings', { input: embedInput, model: 'auto' })">Embed</button>
      </template>
      <template v-else-if="tab === 'image'">
        <textarea v-model="text" class="textarea" />
        <button class="btn btn-primary" :disabled="busy" @click="call('/v1/images/generations', { prompt: text, model: 'auto' })">Generate image</button>
      </template>
      <template v-else>
        <p class="muted">Use the REST /v1 media endpoints with an API key for full multipart flows. This tab exercises JSON-friendly routes.</p>
        <button class="btn" :disabled="busy" @click="call('/api/media-models', {})">List media models</button>
      </template>
      <pre v-if="output" class="bubble">{{ output }}</pre>
      <p v-if="error" style="color: var(--danger)">{{ error }}</p>
    </div>
  </div>
</template>
