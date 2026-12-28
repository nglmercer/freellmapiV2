<script setup lang="ts">
import { ref } from 'vue'
import { createAccount, joinWithCode, signInWithPassword } from '@/lib/api'
import { useI18n } from '@/i18n'

const emit = defineEmits<{ done: [] }>()
const { t } = useI18n()
const mode = ref<'signin' | 'create' | 'join'>('signin')
const username = ref('')
const password = ref('')
const code = ref('')
const error = ref('')
const busy = ref(false)

async function submit() {
  busy.value = true
  error.value = ''
  try {
    if (mode.value === 'create') await createAccount({ username: username.value, password: password.value })
    else if (mode.value === 'join') await joinWithCode(code.value)
    else await signInWithPassword({ username: username.value, password: password.value })
    emit('done')
  } catch (e: any) {
    error.value = e?.message || 'Failed'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="auth-wrap">
    <form class="panel panel-pad auth-card stack" @submit.prevent="submit">
      <div class="row">
        <span class="brand-dot" />
        <strong class="brand-name">FreeLLMAPI</strong>
      </div>
      <p class="muted">{{ t('auth.subtitle') || 'Sign in to manage providers, keys, and routing.' }}</p>
      <div class="tabs">
        <button type="button" class="tab" :class="{ active: mode === 'signin' }" @click="mode = 'signin'">Sign in</button>
        <button type="button" class="tab" :class="{ active: mode === 'create' }" @click="mode = 'create'">Create</button>
        <button type="button" class="tab" :class="{ active: mode === 'join' }" @click="mode = 'join'">Join</button>
      </div>
      <template v-if="mode !== 'join'">
        <div class="field">
          <label>Username</label>
          <input v-model="username" class="input" autocomplete="username" required />
        </div>
        <div class="field">
          <label>Password</label>
          <input v-model="password" class="input" type="password" autocomplete="current-password" required />
        </div>
      </template>
      <div v-else class="field">
        <label>Join code</label>
        <input v-model="code" class="input" required />
      </div>
      <p v-if="error" class="flash" style="color: var(--danger)">{{ error }}</p>
      <button class="btn btn-primary" :disabled="busy">{{ busy ? '…' : 'Continue' }}</button>
    </form>
  </div>
</template>
