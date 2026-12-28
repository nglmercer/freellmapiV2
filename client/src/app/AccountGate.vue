<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { apiFetch, UNAUTHORIZED_EVENT } from '@/lib/api'
import AuthPanel from './AuthPanel.vue'

const ready = ref(false)
const authed = ref(false)
const needsSetup = ref(false)
const router = useRouter()

async function refresh() {
  try {
    const account = await apiFetch<{ hasAccount: boolean }>('/api/account-status')
    if (!account.hasAccount) {
      authed.value = false
      ready.value = true
      return
    }
    const setup = await apiFetch<{ isSetup: boolean; keyCount: number }>(
      '/api/settings/setup-status',
    )
    needsSetup.value = !setup.isSetup
    authed.value = true
    if (!setup.isSetup && router.currentRoute.value.path !== '/setup') {
      await router.replace('/setup')
    }
  } catch {
    authed.value = false
  } finally {
    ready.value = true
  }
}

function onUnauthorized() {
  authed.value = false
}

onMounted(() => {
  window.addEventListener(UNAUTHORIZED_EVENT, onUnauthorized)
  void refresh()
})
onUnmounted(() => window.removeEventListener(UNAUTHORIZED_EVENT, onUnauthorized))
</script>

<template>
  <div v-if="!ready" class="auth-wrap">
    <div class="panel panel-pad auth-card stack">
      <div class="skeleton" style="width: 40%" />
      <div class="skeleton" />
      <div class="skeleton" style="width: 70%" />
    </div>
  </div>
  <AuthPanel v-else-if="!authed" @done="refresh" />
  <slot v-else />
</template>
