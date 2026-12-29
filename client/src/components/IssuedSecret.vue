<script setup lang="ts">
import { ref } from 'vue'
import { t } from '@/i18n'
import ManageDialog from './ManageDialog.vue'

defineProps<{ secret: string; link?: string }>()
const emit = defineEmits<{ close: [] }>()
const copied = ref('')
const failed = ref(false)

async function copy(value: string) {
  failed.value = false
  try {
    await navigator.clipboard.writeText(value)
    copied.value = value
  } catch {
    failed.value = true
  }
}
</script>

<template>
  <ManageDialog :title="link ? t('keys.joinCode.newCodeTitle') : t('keys.apiKeys.newKeyTitle')" @close="emit('close')">
    <div class="muted">{{ link ? t('keys.joinCode.newCodeDescription') : t('keys.apiKeys.newKeyDescription') }}</div>
    <div class="row">
      <code>{{ secret }}</code>
      <button class="btn" @click="copy(secret)">{{ copied === secret ? t('keys.apiKeys.copied') : t('keys.apiKeys.copy') }}</button>
    </div>
    <template v-if="link">
      <strong>{{ t('keys.joinCode.link') }}</strong>
      <div class="row">
        <code>{{ link }}</code>
        <button class="btn" @click="copy(link)">{{ copied === link ? t('keys.joinCode.copied') : t('keys.joinCode.copyLink') }}</button>
      </div>
    </template>
    <div v-if="failed" role="alert">{{ t('manage.copyError') }}</div>
    <button class="btn btn-primary" @click="emit('close')">{{ t('keys.apiKeys.dismiss') }}</button>
  </ManageDialog>
</template>

<style scoped>
code { user-select: all; flex: 1; }
</style>
