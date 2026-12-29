<script setup lang="ts">
import { computed, onUnmounted, ref } from 'vue'
import { apiFetch } from '@/lib/api'
import { useI18n } from '@/i18n'

interface Job {
  id: string
  status: string
  error?: string | null
}
const props = defineProps<{ model: string }>()
const emit = defineEmits<{ busy: [value: boolean] }>()
const { t } = useI18n()
const terminal = ['completed', 'cancelled', 'deleted', 'failed', 'expired']
const base = import.meta.env.BASE_URL.replace(/\/$/, '')
const prompt = ref('')
const jobId = ref('')
const job = ref<Job>()
const active = computed(() => job.value && !terminal.includes(job.value.status))
const busy = ref(false)
const error = ref('')
let timer: number | undefined
let retry: { body: string; key: string } | undefined
const controller = new AbortController()

onUnmounted(() => {
  clearTimeout(timer)
  controller.abort()
})

function path(id: string) {
  return '/v1/videos/' + encodeURIComponent(id)
}

async function transact(action: 'create' | 'lookup' | 'poll' | 'delete') {
  if (busy.value) return
  clearTimeout(timer)
  busy.value = true
  if (action !== 'poll') emit('busy', true)
  error.value = ''
  const signal = controller.signal
  try {
    if (action === 'create') {
      // Reuse the idempotency key if the response was lost after acceptance.
      const body = JSON.stringify({ model: props.model, prompt: prompt.value })
      if (retry?.body !== body) {
        const key = crypto.randomUUID?.() ?? crypto.getRandomValues(new Uint32Array(4)).join('-')
        retry = { body, key }
      }
      job.value = await apiFetch<Job>('/v1/videos', {
        method: 'POST', headers: { 'Idempotency-Key': retry.key }, body, signal,
      })
      retry = undefined
    } else if (action === 'delete' && job.value) {
      job.value = await apiFetch<Job>(path(job.value.id), { method: 'DELETE', signal })
    } else {
      const id = action === 'poll' && job.value ? job.value.id : jobId.value
      job.value = await apiFetch<Job>(path(id), { signal })
    }
    if (action !== 'poll') jobId.value = job.value.id
    if (!signal.aborted && active.value) timer = window.setTimeout(() => transact('poll'), 3000)
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
    if (action !== 'poll') emit('busy', false)
  }
}
</script>

<template>
  <div class="stack">
    <form v-if="model" class="stack" @submit.prevent="transact('create')">
      <textarea v-model="prompt" class="textarea" :placeholder="t('media.video.prompt')" :aria-label="t('media.video.prompt')" required />
      <div class="row">
        <button type="submit" class="btn btn-primary" :disabled="busy || active || !prompt.trim()">{{ t('media.generate') }}</button>
      </div>
    </form>
    <form class="row" @submit.prevent="transact('lookup')">
      <label for="video-id">{{ t('play.videoId') }}</label>
      <input id="video-id" v-model.trim="jobId" class="input" pattern="[A-Za-z0-9_\-]+" required />
      <button type="submit" class="btn" :disabled="busy || !jobId">{{ t('play.check') }}</button>
    </form>
    <span v-if="error" role="alert" style="color: var(--danger)">{{ error }}</span>
    <div v-if="job" class="stack">
      <div role="status"><code>{{ job.id }}</code> · {{ t('media.video.status') }} · {{ job.status }}</div>
      <span v-if="job.error" role="alert" style="color: var(--danger)">{{ job.error }}</span>
      <video v-if="job.status === 'completed'" controls :src="base + path(job.id) + '/content'" />
      <div v-if="active || job.status === 'completed'" class="row">
        <button class="btn btn-danger" type="button" :disabled="busy" @click="transact('delete')">{{ t('media.video.delete') }}</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.input, video { max-width: 100%; }
code { overflow-wrap: anywhere; }
</style>
