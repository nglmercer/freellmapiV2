<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { apiFetch } from '@/lib/api'
import ProviderWizard from '@/components/ProviderWizard.vue'

const router = useRouter()
const step = ref(0)
const showWizard = ref(false)
const unifiedKey = ref('')
const flash = ref('')
const error = ref('')

async function complete() {
  try {
    if (unifiedKey.value) {
      await apiFetch('/api/settings/api-keys', {
        method: 'POST',
        body: JSON.stringify({ name: 'default', key: unifiedKey.value }),
      }).catch(() => null)
    }
    await apiFetch('/api/settings/setup-status', {
      method: 'POST',
      body: JSON.stringify({ completed: true }),
    }).catch(async () => {
      await apiFetch('/api/settings', {
        method: 'PATCH',
        body: JSON.stringify({ setupCompleted: true }),
      })
    })
    flash.value = 'Setup complete'
    await router.replace('/playground')
  } catch (e: any) {
    error.value = e.message
  }
}
</script>

<template>
  <div class="auth-wrap">
    <div class="panel panel-pad auth-card stack" style="width:min(560px,100%)">
      <div class="row"><span class="brand-dot" /><strong class="brand-name">FreeLLMAPI setup</strong></div>
      <p class="muted">Add provider keys, optionally create a proxy API key, then start routing free-tier models. Quality metadata is loaded from the public model index in-repo — no Artificial Analysis account needed.</p>
      <div class="tabs">
        <button type="button" class="tab" :class="{ active: step === 0 }" @click="step = 0">1. Welcome</button>
        <button type="button" class="tab" :class="{ active: step === 1 }" @click="step = 1">2. Keys</button>
        <button type="button" class="tab" :class="{ active: step === 2 }" @click="step = 2">3. Finish</button>
      </div>
      <div v-if="step === 0" class="stack">
        <p>This dashboard manages provider credentials, fallback chains, and OpenAI-compatible /v1 access.</p>
        <button class="btn btn-primary" @click="step = 1">Continue</button>
      </div>
      <div v-else-if="step === 1" class="stack">
        <button class="btn" @click="showWizard = true">Open provider wizard</button>
        <div class="field">
          <label>Optional proxy API key name/value note</label>
          <input v-model="unifiedKey" class="input" placeholder="Leave blank to create later in Keys" />
        </div>
        <button class="btn btn-primary" @click="step = 2">Next</button>
      </div>
      <div v-else class="stack">
        <p class="muted">You can refine fallback order and sync the public index from Models anytime.</p>
        <button class="btn btn-primary" @click="complete">Enter dashboard</button>
      </div>
      <p v-if="flash" class="flash">{{ flash }}</p>
      <p v-if="error" style="color:var(--danger)">{{ error }}</p>
    </div>
    <ProviderWizard v-if="showWizard" @close="showWizard = false" />
  </div>
</template>
