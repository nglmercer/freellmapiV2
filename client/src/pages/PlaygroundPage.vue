<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { apiFetch } from '@/lib/api'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const models = ref<any[]>([])
/** Selection key: "auto" or `${platform}::${modelId}` */
const selection = ref('auto')
const prompt = ref('Say hello in one sentence.')
const messages = ref<{ role: string; content: string }[]>([])
const busy = ref(false)
const error = ref('')

const selected = computed(() => {
  if (selection.value === 'auto') return null
  return models.value.find((m) => `${m.platform}::${m.modelId}` === selection.value) ?? null
})

onMounted(async () => {
  try {
    const res = await apiFetch<any>('/api/models')
    const list = Array.isArray(res) ? res : res.data ?? []
    models.value = list
    if (list.length) {
      selection.value = `${list[0].platform}::${list[0].modelId}`
    }
  } catch (e: any) {
    error.value = e.message
  }
})

async function send() {
  if (!prompt.value.trim()) return
  busy.value = true
  error.value = ''
  const user = { role: 'user', content: prompt.value }
  messages.value.push(user)
  const body: Record<string, unknown> = {
    messages: messages.value,
    stream: false,
  }
  if (selected.value) {
    body.model = selected.value.modelId
    body.provider = selected.value.platform
  } else {
    body.model = 'auto'
  }
  try {
    const res = await fetch(`${import.meta.env.BASE_URL.replace(/\/$/, '')}/v1/chat/completions`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      credentials: 'same-origin',
      body: JSON.stringify(body),
    })
    const json = await res.json()
    if (!res.ok) throw new Error(json?.error?.message || json?.error || res.statusText)
    const content = json.choices?.[0]?.message?.content ?? JSON.stringify(json)
    messages.value.push({ role: 'assistant', content })
    prompt.value = ''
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
      <h1 class="page-title">{{ t('app.nav.playground') || 'Playground' }}</h1>
      <p class="page-sub">OpenAI-compatible chat against the local FreeLLMAPI proxy.</p>
    </div>
    <div class="panel panel-pad stack">
      <div class="row">
        <div class="field" style="min-width: 16rem; flex: 1">
          <label>Deployment</label>
          <select v-model="selection" class="select">
            <option value="auto">auto</option>
            <option
              v-for="m in models"
              :key="`${m.platform}::${m.modelId}`"
              :value="`${m.platform}::${m.modelId}`"
            >
              {{ m.displayName || m.modelId }} ({{ m.platform }})
            </option>
          </select>
        </div>
      </div>
      <div class="chat-log">
        <div v-for="(m, i) in messages" :key="i" class="bubble" :class="{ user: m.role === 'user' }">
          <strong class="muted">{{ m.role }}</strong>
          <div>{{ m.content }}</div>
        </div>
        <div v-if="!messages.length" class="empty">Send a prompt to start.</div>
      </div>
      <textarea v-model="prompt" class="textarea" />
      <div class="row">
        <button class="btn btn-primary" :disabled="busy" @click="send">{{ busy ? 'Sending…' : 'Send' }}</button>
        <span v-if="error" class="muted" style="color: var(--danger)">{{ error }}</span>
      </div>
    </div>
  </div>
</template>
