<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { ApiError, createAccount, joinWithCode, signInWithPassword } from '@/lib/api'
import { t } from '@/i18n'
import Preferences from './Preferences.vue'

const props = defineProps<{ hasAccount: boolean; invitation: string }>()
const emit = defineEmits<{ done: []; consumed: [] }>()
const joining = ref(Boolean(props.invitation && props.hasAccount))
const username = ref('')
const password = ref('')
const confirm = ref('')
const code = ref(props.invitation)
const error = ref('')
const busy = ref(false)

async function submit() {
  if (busy.value) return
  if (!props.hasAccount && password.value !== confirm.value) {
    error.value = t('auth.passwordMismatch')
    return
  }
  busy.value = true
  error.value = ''
  try {
    if (joining.value) await joinWithCode(code.value.trim())
    else {
      const authenticate = props.hasAccount ? signInWithPassword : createAccount
      await authenticate({ username: username.value.trim(), password: password.value })
    }
    emit('done')
  } catch (e) {
    if (e instanceof ApiError && e.status === 401) {
      error.value = t(joining.value ? 'auth.invalidCode' : 'auth.invalidCredentials')
    } else {
      error.value = e instanceof ApiError ? e.message : t('auth.unreachable')
    }
  } finally {
    busy.value = false
  }
}

onMounted(() => {
  if (joining.value) {
    emit('consumed')
    void submit()
  }
})
</script>

<template>
  <main class="auth-wrap">
    <form class="panel panel-pad auth-card stack" @submit.prevent="submit">
      <div class="row">
        <span class="brand-dot" />
        <strong class="brand-name">FreeLLMAPI</strong>
        <div class="header-actions"><Preferences /></div>
      </div>
      <div>
        <h1 class="page-title">{{ t(hasAccount ? 'auth.signInTitle' : 'auth.createTitle') }}</h1>
        <p class="muted">{{ t(hasAccount ? 'auth.signInDescription' : 'auth.createDescription') }}</p>
      </div>
      <div v-if="hasAccount" class="row">
        <button v-for="join in [false, true]" :key="String(join)" type="button" class="tab"
          :disabled="busy" :aria-pressed="joining === join" :class="{ active: joining === join }"
          @click="joining = join; error = ''">{{ t(join ? 'auth.tabJoin' : 'auth.tabPassword') }}</button>
      </div>
      <p v-else-if="invitation" class="flash">{{ t('auth.joinNeedsAccount') }}</p>
      <template v-if="!joining">
        <div class="field">
          <label for="auth-username">{{ t('auth.username') }}</label>
          <input id="auth-username" v-model="username" class="input" autocomplete="username" required />
          <small v-if="!hasAccount" class="muted">{{ t('auth.usernameHint') }}</small>
        </div>
        <div class="field">
          <label for="auth-password">{{ t('auth.password') }}</label>
          <input id="auth-password" v-model="password" class="input" type="password"
            :autocomplete="hasAccount ? 'current-password' : 'new-password'" required />
          <small v-if="!hasAccount" class="muted">{{ t('auth.passwordHint') }}</small>
        </div>
        <div v-if="!hasAccount" class="field">
          <label for="auth-confirm">{{ t('auth.confirmPassword') }}</label>
          <input id="auth-confirm" v-model="confirm" class="input" type="password" autocomplete="new-password" required />
        </div>
      </template>
      <div v-else class="field">
        <label for="auth-code">{{ t('auth.joinCode') }}</label>
        <input id="auth-code" v-model="code" class="input" autocomplete="off" spellcheck="false" required />
        <small class="muted">{{ t('auth.joinHint') }}</small>
      </div>
      <p v-if="error" role="alert" class="flash">{{ error }}</p>
      <button class="btn btn-primary" type="submit"
        :disabled="busy || (joining ? !code.trim() : !username.trim() || !password || (!hasAccount && !confirm))">
        {{ busy ? t('app.loading') : t(joining ? 'auth.joinButton' : hasAccount ? 'auth.signInButton' : 'auth.createButton') }}
      </button>
    </form>
  </main>
</template>
