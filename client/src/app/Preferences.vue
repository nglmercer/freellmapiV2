<script setup lang="ts">
import { computed, ref } from 'vue'
import { Moon, Sun } from '@lucide/vue'
import { useI18n } from '@/i18n'

const { locale, setLocale, t } = useI18n()
const nextLanguage = computed(() => locale.value === 'en' ? 'es' : 'en')
const dark = ref(document.documentElement.classList.contains('dark'))

function toggleTheme() {
  dark.value = !dark.value
  document.documentElement.classList.toggle('dark', dark.value)
  localStorage.setItem('theme', dark.value ? 'dark' : 'light')
}
</script>

<template>
  <button class="btn btn-ghost" type="button" :lang="nextLanguage"
    :title="nextLanguage === 'es' ? 'Español' : 'English'" @click="setLocale(nextLanguage)">
    {{ nextLanguage.toUpperCase() }}
  </button>
  <button class="btn btn-ghost" type="button" :aria-label="t('app.toggleTheme')" :aria-pressed="dark" @click="toggleTheme">
    <Sun v-if="dark" :size="16" aria-hidden="true" />
    <Moon v-else :size="16" aria-hidden="true" />
  </button>
</template>
