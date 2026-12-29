<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import { apiFetch } from '@/lib/api'
import { useI18n } from '@/i18n'
import MediaDeclarations from '@/components/MediaDeclarations.vue'
import VideoJob from '@/components/VideoJob.vue'

const { t } = useI18n()
const tabs = ['speech', 'transcription', 'image', 'embeddings', 'video', 'declare'] as const
const tab = ref<typeof tabs[number]>('speech')
const edit = ref(false)
const translate = ref(false)
const capability = computed(() => {
  switch (tab.value) {
    case 'image': return edit.value ? 'image_edit' : 'image_generation'
    case 'video': return 'video_generation'
    case 'transcription': return translate.value ? 'translation' : 'transcription'
    case 'declare': return ''
    default: return tab.value
  }
})
const loading = ref(false)
const loadError = ref('')
const busy = ref(false)
const error = ref('')
const models = ref<{ id: string; owners: string[] }[]>([])
const model = ref('')
const voice = ref('alloy')
const format = ref('mp3')
const speech = ref('')
const prompt = ref('')
const lines = ref('')
const file = ref<File>()
const audio = ref('')
const image = ref('')
const transcript = ref('')
const vectors = ref<{ count: number; dimension: number; preview: string }>()
const controller = new AbortController()
const retry = ref(0)
const needsUpload = computed(() => tab.value === 'transcription' || capability.value === 'image_edit')
const ready = computed(() => {
  if (!model.value || busy.value || (needsUpload.value && !file.value)) return false
  switch (tab.value) {
    case 'speech': return speech.value.trim() && voice.value.trim()
    case 'image': return prompt.value.trim()
    case 'embeddings': return lines.value.trim()
    default: return true
  }
})

function resetOutput() {
  if (audio.value) URL.revokeObjectURL(audio.value)
  audio.value = ''
  image.value = ''
  transcript.value = ''
  vectors.value = undefined
  error.value = ''
}

onUnmounted(() => {
  controller.abort()
  resetOutput()
})

function switchTab(event: KeyboardEvent) {
  if (busy.value) return
  const current = tabs.indexOf(tab.value)
  const next = { ArrowLeft: current - 1, ArrowRight: current + 1, Home: 0, End: tabs.length - 1 }
  if (!Object.hasOwn(next, event.key)) return
  event.preventDefault()
  tab.value = tabs[(next[event.key as keyof typeof next] + tabs.length) % tabs.length]
  document.getElementById('tab-' + tab.value)?.focus()
}

watch([capability, retry], async ([cap], _, cleanup) => {
  const load = new AbortController()
  cleanup(() => load.abort())
  resetOutput()
  file.value = undefined
  models.value = []
  model.value = ''
  loadError.value = ''
  loading.value = !!cap
  if (!cap) return
  try {
    const { data } = await apiFetch<{ data: { id: string; owned_by: string }[] }>(
      '/v1/models?capability=' + encodeURIComponent(cap), { signal: load.signal },
    )
    if (load.signal.aborted) return
    // The media routes select by model ID. Identical IDs share a fallback chain.
    const choices = new Map<string, string[]>()
    for (const row of data) {
      if (!choices.has(row.id)) choices.set(row.id, [])
      choices.get(row.id)!.push(row.owned_by)
    }
    models.value = Array.from(choices, ([id, owners]) => ({ id, owners }))
    model.value = models.value[0]?.id ?? ''
  } catch (err) {
    if (!load.signal.aborted) loadError.value = err instanceof Error ? err.message : String(err)
  } finally {
    if (!load.signal.aborted) loading.value = false
  }
}, { immediate: true })

function upload(event: Event) {
  file.value = (event.target as HTMLInputElement).files?.[0]
  resetOutput()
}

// Browser-generated multipart boundaries and binary audio preclude the JSON-only apiFetch.
async function post(path: string, body: FormData | Record<string, unknown>) {
  const base = import.meta.env.BASE_URL.replace(/\/$/, '')
  const response = await fetch(base + path, {
    method: 'POST', credentials: 'same-origin', signal: controller.signal,
    headers: body instanceof FormData ? undefined : { 'Content-Type': 'application/json' },
    body: body instanceof FormData ? body : JSON.stringify(body),
  })
  if (!response.ok) {
    const detail = (await response.json().catch(() => null))?.error
    throw new Error(typeof detail === 'string' ? detail : detail?.message ?? `HTTP ${response.status}`)
  }
  return response
}

async function generate() {
  if (!ready.value) return
  busy.value = true
  resetOutput()
  const id = model.value
  try {
    if (tab.value === 'speech') {
      const response = await post('/v1/audio/speech', {
        model: id, input: speech.value, voice: voice.value, response_format: format.value,
      })
      const blob = await response.blob()
      if (!controller.signal.aborted) audio.value = URL.createObjectURL(blob)
    } else if (tab.value === 'embeddings') {
      const input = lines.value.split('\n').map(line => line.trim()).filter(Boolean)
      const response = await post('/v1/embeddings', { model: id, input })
      const { data }: { data: { embedding: number[] }[] } = await response.json()
      const first = data[0]?.embedding
      if (!first?.length) throw new Error(t('play.invalidReply'))
      vectors.value = {
        count: data.length, dimension: first.length,
        preview: first.slice(0, 8).map(n => n.toFixed(4)).join(', ') + (first.length > 8 ? ', …' : ''),
      }
    } else if (tab.value === 'transcription' && file.value) {
      const form = new FormData()
      form.append('model', id)
      form.append('file', file.value)
      const response = await post(translate.value ? '/v1/audio/translations' : '/v1/audio/transcriptions', form)
      const raw = await response.text()
      try {
        const body = JSON.parse(raw)
        transcript.value = typeof body?.text === 'string' ? body.text : raw
      } catch {
        transcript.value = raw
      }
    } else if (tab.value === 'image') {
      let response: Response
      if (edit.value && file.value) {
        const form = new FormData()
        form.append('model', id)
        form.append('prompt', prompt.value)
        form.append('image', file.value)
        response = await post('/v1/images/edits', form)
      } else {
        response = await post('/v1/images/generations', { model: id, prompt: prompt.value })
      }
      const first = (await response.json()).data?.[0]
      if (first?.b64_json) image.value = 'data:image/png;base64,' + first.b64_json
      else if (first?.url) image.value = first.url
      else throw new Error(t('media.noImage'))
    }
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="stack">
    <div>
      <h1 class="page-title">{{ t('media.title') }}</h1>
      <p class="page-sub">{{ t('media.description') }}</p>
    </div>
    <div class="tabs" role="tablist" :aria-label="t('media.title')" @keydown="switchTab">
      <button v-for="name in tabs" :id="'tab-' + name" :key="name" type="button" role="tab" class="tab"
        :class="{ active: tab === name }" :aria-selected="tab === name" :tabindex="tab === name ? 0 : -1"
        aria-controls="media-panel" :disabled="busy" @click="tab = name">{{ t('media.tabs.' + name) }}</button>
    </div>
    <section id="media-panel" role="tabpanel" :aria-labelledby="'tab-' + tab" class="panel panel-pad stack">
      <MediaDeclarations v-if="tab === 'declare'" />
      <template v-else>
        <div v-if="tab === 'image'" class="row">
          <button type="button" class="tab" :class="{ active: !edit }" :aria-pressed="!edit" :disabled="busy" @click="edit = false">{{ t('media.image.generate') }}</button>
          <button type="button" class="tab" :class="{ active: edit }" :aria-pressed="edit" :disabled="busy" @click="edit = true">{{ t('media.image.edit') }}</button>
        </div>
        <label v-if="tab === 'transcription'">
          <input v-model="translate" type="checkbox" :disabled="busy" /> {{ t('play.translate') }}
        </label>
        <span v-if="loading" role="status">{{ t('common.loading') }}</span>
        <div v-else-if="loadError" class="row">
          <span role="alert">{{ loadError }}</span>
          <button type="button" class="btn" @click="retry++">{{ t('play.retry') }}</button>
        </div>
        <p v-else-if="!models.length" class="muted" data-testid="media-unavailable">{{ t('media.unavailable', { capability }) }}</p>
        <div v-else class="field">
          <label for="media-model">{{ t('playground.modelLabel') }}</label>
          <select id="media-model" v-model="model" class="select" :disabled="busy" @change="resetOutput">
            <option v-for="m in models" :key="m.id" :value="m.id">{{ m.id }} ({{ m.owners.join(', ') }})</option>
          </select>
        </div>
        <VideoJob v-if="tab === 'video'" :model="model" @busy="busy = $event" />
        <form v-else-if="model" class="stack" @submit.prevent="generate">
          <template v-if="tab === 'speech'">
            <textarea v-model="speech" class="textarea" :aria-label="t('media.speech.input')" :placeholder="t('media.speech.input')" maxlength="4096" required />
            <div class="row">
              <div class="field">
                <label for="voice">{{ t('media.speech.voice') }}</label>
                <input id="voice" v-model="voice" class="input" list="voices" required />
                <datalist id="voices">
                  <option v-for="v in ['alloy', 'echo', 'fable', 'onyx', 'nova', 'shimmer']" :key="v" :value="v" />
                </datalist>
              </div>
              <div class="field">
                <label for="format">{{ t('play.format') }}</label>
                <select id="format" v-model="format" class="select">
                  <option v-for="f in ['mp3', 'wav', 'opus', 'flac']" :key="f" :value="f">{{ f }}</option>
                </select>
              </div>
            </div>
          </template>
          <textarea v-else-if="tab === 'image'" v-model="prompt" class="textarea" :aria-label="t('media.image.prompt')" :placeholder="t('media.image.prompt')" required />
          <textarea v-else-if="tab === 'embeddings'" v-model="lines" class="textarea" :aria-label="t('media.embeddings.help')" :placeholder="t('media.embeddings.help')" required />
          <div v-if="needsUpload" class="field">
            <label for="upload">{{ tab === 'image' ? t('play.image') : t('play.audio') }}</label>
            <input id="upload" :key="capability" type="file" :accept="tab === 'image' ? 'image/png,image/jpeg,image/webp' : 'audio/*'"
              required :disabled="busy" @change="upload" />
          </div>
          <div class="row">
            <button class="btn btn-primary" type="submit" :disabled="!ready">
              {{ busy ? t('media.generating') : tab === 'embeddings' ? t('media.embeddings.run')
                : tab === 'transcription' ? translate ? t('play.translate') : t('media.transcribe') : t('media.generate') }}
            </button>
          </div>
          <span v-if="error" role="alert">{{ error }}</span>
          <audio v-if="audio" :src="audio" controls />
          <img v-if="image" :src="image" :alt="t('play.imageResult')" referrerpolicy="no-referrer" />
          <div v-if="transcript" role="status" class="bubble">{{ transcript }}</div>
          <div v-if="vectors" role="status">
            <p>{{ t('media.embeddings.vectors', { count: vectors.count, dimension: vectors.dimension }) }}</p>
            <code>[{{ vectors.preview }}]</code>
          </div>
        </form>
      </template>
    </section>
  </div>
</template>

<style scoped>
img, audio, .field, input { max-width: 100%; }
img { max-height: 28rem; object-fit: contain; }
[role="alert"] { color: var(--danger); }
.bubble { overflow-wrap: anywhere; }
</style>
