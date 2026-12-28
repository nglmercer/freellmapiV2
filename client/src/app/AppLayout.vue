<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from '@/i18n'
import { signOut } from '@/lib/api'

const route = useRoute()
const router = useRouter()
const { t, locale, setLocale } = useI18n()
const isSetup = computed(() => route.path === '/setup')

const links = [
  { to: '/playground', key: 'app.nav.playground', label: 'Playground' },
  { to: '/media', key: 'app.nav.media', label: 'Media' },
  { to: '/keys', key: 'app.nav.keys', label: 'Keys' },
  { to: '/fallback', key: 'app.nav.fallback', label: 'Fallback' },
  { to: '/models', key: 'metadata.explorer', label: 'Models' },
  { to: '/analytics', key: 'app.nav.analytics', label: 'Analytics' },
]

async function logout() {
  try { await signOut() } catch { /* ignore */ }
  location.reload()
}
</script>

<template>
  <RouterView v-if="isSetup" />
  <div v-else class="app-shell">
    <header class="app-header">
      <div class="app-header-inner">
        <div class="row">
          <span class="brand-dot" />
          <span class="brand-name">FreeLLMAPI</span>
        </div>
        <nav class="nav">
          <RouterLink v-for="l in links" :key="l.to" :to="l.to">{{ t(l.key) || l.label }}</RouterLink>
        </nav>
        <div class="header-actions">
          <button class="btn btn-ghost" type="button" @click="setLocale(locale === 'en' ? 'es' : 'en')">
            {{ locale.toUpperCase() }}
          </button>
          <button class="btn btn-ghost" type="button" @click="logout">{{ t('auth.signOut') || 'Sign out' }}</button>
        </div>
      </div>
    </header>
    <main class="app-main">
      <RouterView />
    </main>
  </div>
</template>
