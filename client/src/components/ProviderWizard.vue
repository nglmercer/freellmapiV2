<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { apiFetch } from '@/lib/api'

const emit = defineEmits<{ close: [] }>()
const step = ref<'providers' | 'key'>('providers')
const platforms = ref<string[]>([])
const selected = ref('')
const key = ref('')
const label = ref('')
const error = ref('')
const busy = ref(false)

onMounted(async () => {
  try {
    const res = await apiFetch<any>('/api/keys/platforms').catch(() => null)
    platforms.value = res?.platforms || res || [
      'google','groq','cerebras','sambanova','nvidia','mistral','openrouter','github','cohere','cloudflare','zhipu'
    ]
    selected.value = platforms.value[0] || 'groq'
  } catch {
    platforms.value = ['google','groq','cerebras','mistral','openrouter']
    selected.value = 'groq'
  }
})

async function saveKey() {
  busy.value = true
  error.value = ''
  try {
    await apiFetch('/api/keys', {
      method: 'POST',
      body: JSON.stringify({ platform: selected.value, key: key.value, label: label.value || selected.value }),
    })
    emit('close')
  } catch (e: any) {
    error.value = e.message
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="auth-wrap" style="position:fixed;inset:0;background:rgb(0 0 0 / 35%);z-index:50" @click.self="emit('close')">
    <div class="panel panel-pad auth-card stack">
      <div class="row" style="justify-content: space-between">
        <strong>Provider wizard</strong>
        <button class="btn btn-ghost" @click="emit('close')">Close</button>
      </div>
      <p class="muted">Add provider keys. Quality scores come from the public model index — no third-party benchmark key required.</p>
      <div class="tabs">
        <button type="button" class="tab" :class="{ active: step === 'providers' }" @click="step = 'providers'">Providers</button>
        <button type="button" class="tab" :class="{ active: step === 'key' }" @click="step = 'key'">Key</button>
      </div>
      <div v-if="step === 'providers'" class="stack">
        <div class="field">
          <label>Platform</label>
          <select v-model="selected" class="select">
            <option v-for="p in platforms" :key="p" :value="p">{{ p }}</option>
          </select>
        </div>
        <button class="btn btn-primary" @click="step = 'key'">Next</button>
      </div>
      <div v-else class="stack">
        <div class="field">
          <label>Label</label>
          <input v-model="label" class="input" />
        </div>
        <div class="field">
          <label>API key</label>
          <input v-model="key" class="input" type="password" />
        </div>
        <p v-if="error" style="color:var(--danger)">{{ error }}</p>
        <div class="row">
          <button class="btn" @click="step = 'providers'">Back</button>
          <button class="btn btn-primary" :disabled="busy || !key" @click="saveKey">Save</button>
        </div>
      </div>
    </div>
  </div>
</template>
