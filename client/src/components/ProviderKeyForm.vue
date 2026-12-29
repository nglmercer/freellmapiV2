<script setup lang="ts">
import { computed, ref } from 'vue'
import { t } from '@/i18n'
import { apiFetch } from '@/lib/api'
import { isAnonymous, useAction } from '@/lib/manage'

const props = defineProps<{ platform: string; setup?: boolean; replaceId?: number }>()
const emit = defineEmits<{ saved: []; pending: [busy: boolean] }>()
const key = ref('')
const account = ref('')
const label = ref('')
const reveal = ref(false)
const { busy, error, run } = useAction()
const anonymous = computed(() => isAnonymous(props.platform))
const cloudflare = computed(() => props.platform === 'cloudflare')
const valid = computed(() => anonymous.value || (key.value.trim() && (!cloudflare.value || account.value.trim())))
const submitText = computed(() => {
  if (busy.value) return t('wizard.saving')
  if (props.replaceId) return t('keys.save')
  if (anonymous.value) return props.setup ? t('setup.addKeys.enableProvider') : t('wizard.enable')
  return props.setup ? t('setup.addKeys.addKey') : t('wizard.save')
})

async function submit() {
  if (!valid.value || busy.value) return
  emit('pending', true)
  await run(async () => {
    const secret = anonymous.value ? 'anonymous' : (cloudflare.value ? account.value.trim() + ':' : '') + key.value.trim()
    if (props.replaceId) {
      await apiFetch('/api/keys/' + props.replaceId, { method: 'PATCH', body: JSON.stringify({ key: secret }) })
    } else {
      await apiFetch('/api/keys', {
        method: 'POST', body: JSON.stringify({ platform: props.platform, key: secret, label: label.value.trim() }),
      })
    }
    key.value = account.value = label.value = ''
    reveal.value = false
  })
  emit('pending', false)
  if (!error.value) emit('saved')
}
</script>

<template>
  <form class="stack" @submit.prevent="submit">
    <div v-if="anonymous" class="muted">{{ t('wizard.anonymousNote') }}</div>
    <template v-else>
      <label v-if="cloudflare" class="field">
        {{ t('wizard.accountId') }}
        <input v-model="account" required class="input" autocomplete="off" :placeholder="t('wizard.accountIdPlaceholder')" />
      </label>
      <div class="field">
        <label for="provider-key">{{ cloudflare ? t('setup.addKeys.tokenLabel') : t('wizard.apiKey') }}</label>
        <div class="row">
          <input id="provider-key" v-model="key" style="min-width:0;flex:1 1 10rem" class="input" required :type="reveal ? 'text' : 'password'" autocomplete="off" :placeholder="cloudflare ? t('setup.addKeys.tokenPlaceholder') : t('wizard.keyPlaceholder')" />
          <button type="button" class="btn" @click="reveal = !reveal">{{ reveal ? t('wizard.hideKey') : t('wizard.showKey') }}</button>
        </div>
        <small v-if="!platform.startsWith('custom:')" class="muted">{{ t('setup.addKeys.help.' + platform) }}</small>
      </div>
    </template>
    <label v-if="!replaceId && (!anonymous || setup)" class="field">
      {{ t('wizard.label') }}
      <input v-model="label" class="input" :placeholder="t('wizard.labelPlaceholder')" />
    </label>
    <div v-if="error" role="alert">{{ error }}</div>
    <button class="btn btn-primary" :disabled="busy || !valid">{{ submitText }}</button>
  </form>
</template>
