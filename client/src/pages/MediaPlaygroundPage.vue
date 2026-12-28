<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const tab = ref<'speech' | 'transcription' | 'image' | 'embeddings' | 'video'>('speech')
const output = ref('')
const audioUrl = ref('')
const error = ref('')
const busy = ref(false)
const text = ref('Hello from FreeLLMAPI')
const voice = ref('alloy')
const embedInput = ref('semantic search demo')

function base() {
  return import.meta.env.BASE_URL.replace(/\/$/, '')
}

async function callJson(path: string, body?: unknown) {
  busy.value = true
  error.value = ''
  output.value = ''
  if (audioUrl.value) {
    URL.revokeObjectURL(audioUrl.value)
    audioUrl.value = ''
  }
  try {
    const res = await fetch(`${base()}${path}`, {
      method: body === undefined ? 'GET' : 'POST',
      headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
      credentials: 'same-origin',
      body: body === undefined ? undefined : JSON.stringify(body),
    })
    const json = await res.json().catch(() => null)
    if (!res.ok) throw new Error(json?.error?.message || json?.error || res.statusText)
    output.value = JSON.stringify(json, null, 2)
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}

async function generateSpeech() {
  busy.value = true
  error.value = ''
  output.value = ''
  if (audioUrl.value) {
    URL.revokeObjectURL(audioUrl.value)
    audioUrl.value = ''
  }
  try {
    const res = await fetch(`${base()}/v1/audio/speech`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      credentials: 'same-origin',
      body: JSON.stringify({ input: text.value, model: 'auto', voice: voice.value }),
    })
    if (!res.ok) {
      const json = await res.json().catch(() => null)
      throw new Error(json?.error?.message || json?.error || res.statusText)
    }
    const blob = await res.blob()
    audioUrl.value = URL.createObjectURL(blob)
    output.value = `Audio ready (${blob.type || 'audio'}, ${blob.size} bytes)`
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
      <button
        v-for="name in ['speech','transcription','image','embeddings','video']"
        :key="name"
        type="button"
        class="tab"
        :class="{ active: tab === name }"
        @click="tab = name as any"
      >{{ name }}</button>
    </div>
    <div class="panel panel-pad stack">
      <template v-if="tab === 'speech'">
        <textarea v-model="text" class="textarea" />
        <div class="field" style="max-width:16rem">
          <label>Voice</label>
          <select v-model="voice" class="select">
            <option value="alloy">alloy</option>
            <option value="echo">echo</option>
            <option value="fable">fable</option>
            <option value="onyx">onyx</option>
            <option value="nova">nova</option>
            <option value="shimmer">shimmer</option>
          </select>
        </div>
        <button class="btn btn-primary" :disabled="busy" @click="generateSpeech">Generate speech</button>
        <audio v-if="audioUrl" :src="audioUrl" controls style="width:100%" />
      </template>
      <template v-else-if="tab === 'embeddings'">
        <textarea v-model="embedInput" class="textarea" />
        <button class="btn btn-primary" :disabled="busy" @click="callJson('/v1/embeddings', { input: embedInput, model: 'auto' })">Embed</button>
      </template>
      <template v-else-if="tab === 'image'">
        <textarea v-model="text" class="textarea" />
        <button class="btn btn-primary" :disabled="busy" @click="callJson('/v1/images/generations', { prompt: text, model: 'auto' })">Generate image</button>
      </template>
      <template v-else>
        <p class="muted">Use the REST /v1 media endpoints with an API key for full multipart flows. This tab lists configured media models.</p>
        <button class="btn" :disabled="busy" @click="callJson('/api/media-models')">List media models</button>
      </template>
      <pre v-if="output" class="bubble">{{ output }}</pre>
      <p v-if="error" style="color: var(--danger)">{{ error }}</p>
    </div>
  </div>
</template>
