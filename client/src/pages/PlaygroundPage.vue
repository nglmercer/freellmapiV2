<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { apiFetch } from '@/lib/api'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const models = ref<any[]>([])
const model = ref('')
const prompt = ref('Say hello in one sentence.')
const messages = ref<{ role: string; content: string }[]>([])
const busy = ref(false)
const error = ref('')

onMounted(async () => {
  try {
    const res = await apiFetch<{ data: any[] }>('/api/models?limit=200')
    models.value = res.data || (res as any) || []
    if (Array.isArray(res)) models.value = res as any
    const list = (res as any).data ?? res
    if (Array.isArray(list) && list.length) {
      models.value = list
      model.value = list[0].modelId || list[0].id || ''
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
  const body = {
    model: model.value || 'auto',
    messages: messages.value,
    stream: false,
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
          <label>Model</label>
          <select v-model="model" class="select">
            <option value="auto">auto</option>
            <option v-for="m in models" :key="m.id || m.modelId" :value="m.modelId || m.id">
              {{ m.displayName || m.modelId || m.id }} ({{ m.platform }})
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
