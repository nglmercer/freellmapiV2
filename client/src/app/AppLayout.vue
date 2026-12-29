<script setup lang="ts">
import { onErrorCaptured, ref, watch, onMounted } from 'vue'
import { useRoute } from 'vue-router'
import { t } from '@/i18n'
import { signOut } from '@/lib/api'
import { routes, loadFailure } from '@/router'
import Preferences from './Preferences.vue'

const route = useRoute()
const failed = ref(false)
const signingOut = ref(false)
const logoutError = ref(false)

onErrorCaptured((error) => {
  console.error('Dashboard page failed', error)
  failed.value = true
  return false
})
function revealLink() {
  document.querySelector('.nav a[aria-current="page"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}
onMounted(revealLink)
watch(() => route.path, () => {
  failed.value = false
  revealLink()
}, { flush: 'post' })

async function logout() {
  signingOut.value = true
  try {
    await signOut()
    location.reload()
  } catch {
    logoutError.value = true
    signingOut.value = false
  }
}
function reload() { location.reload() }
</script>

<template>
  <div class="app-shell">
    <header v-if="route.path !== '/setup'" class="app-header">
      <div class="app-header-inner">
        <div class="row">
          <span class="brand-dot" />
          <span class="brand-name">FreeLLMAPI</span>
        </div>
        <nav class="nav">
          <RouterLink v-for="link in routes" :key="link.path" :to="link.path"
            @mouseenter="link.component().catch(() => {})" @focus="link.component().catch(() => {})">
            {{ t(link.key) }}
          </RouterLink>
        </nav>
        <div class="header-actions">
          <Preferences />
          <button class="btn btn-ghost" type="button" :disabled="signingOut" @click="logout">{{ t('auth.signOut') }}</button>
        </div>
      </div>
      <p v-if="logoutError" role="alert" class="flash">{{ t('auth.failed') }}</p>
    </header>
    <main :class="{ 'app-main': route.path !== '/setup' }">
      <div v-if="failed || loadFailure" class="empty">
        <p role="alert">{{ t('app.pageLoadError') }}</p>
        <button class="btn" @click="reload">{{ t('app.reload') }}</button>
      </div>
      <RouterView v-else :key="route.path" />
    </main>
  </div>
</template>
