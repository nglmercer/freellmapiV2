<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ApiError, apiFetch, UNAUTHORIZED_EVENT, type AccountStatus } from '@/lib/api'
import { invitation, loadFailure } from '@/router'
import { t } from '@/i18n'
import AuthPanel from './AuthPanel.vue'

const router = useRouter()
const state = ref<'loading' | 'signedOut' | 'ready' | 'failed'>('loading')
const hasAccount = ref(false)

function onUnauthorized() {
  if (state.value === 'ready') state.value = 'signedOut'
}

async function refresh() {
  state.value = 'loading'
  try {
    hasAccount.value = (await apiFetch<AccountStatus>('/api/account-status')).hasAccount
    if (!hasAccount.value) {
      state.value = 'signedOut'
      return
    }
    const setup = await apiFetch<{ isSetup: boolean }>('/api/settings/setup-status')
    if (!setup.isSetup && router.currentRoute.value.path !== '/setup') {
      await router.replace('/setup')
    }
    invitation.value = ''
    state.value = 'ready'
  } catch (error) {
    state.value = error instanceof ApiError && error.status === 401 ? 'signedOut' : 'failed'
  }
}

function retry() {
  if (loadFailure.value) location.reload()
  else void refresh()
}

onMounted(async () => {
  window.addEventListener(UNAUTHORIZED_EVENT, onUnauthorized)
  try {
    await router.isReady()
  } catch {
    state.value = 'failed'
    return
  }
  await refresh()
})
onUnmounted(() => window.removeEventListener(UNAUTHORIZED_EVENT, onUnauthorized))
</script>

<template>
  <div v-if="state === 'loading'" class="auth-wrap" role="status">{{ t('app.loading') }}</div>
  <div v-else-if="state === 'failed'" class="auth-wrap">
    <div class="panel panel-pad auth-card stack">
      <p role="alert">{{ t(loadFailure ? 'app.pageLoadError' : 'auth.unreachable') }}</p>
      <button class="btn" @click="retry">{{ t('app.reload') }}</button>
    </div>
  </div>
  <AuthPanel v-else-if="state === 'signedOut'" :has-account="hasAccount" :invitation="invitation"
    @done="refresh" @consumed="invitation = ''" />
  <slot v-else />
</template>
