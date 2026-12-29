<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { t } from '@/i18n'
import { generateJoinCode, getJoinCodeStatus, revokeJoinCode } from '@/lib/api'
import { useAction } from '@/lib/manage'
import IssuedSecret from './IssuedSecret.vue'

const enabled = ref<boolean>()
const issued = ref('')
const { busy, error, run } = useAction()
const link = computed(() => window.location.origin + import.meta.env.BASE_URL + '?join=' + encodeURIComponent(issued.value))

async function load() {
  enabled.value = (await getJoinCodeStatus()).enabled
}
onMounted(() => run(load))

function generate() {
  if (enabled.value && !confirm(t('keys.joinCode.regenerateTitle') + '\n' + t('keys.joinCode.regenerateDescription'))) return
  run(async () => {
    const result = await generateJoinCode()
    enabled.value = result.enabled
    issued.value = result.code
  })
}

function revoke() {
  if (!confirm(t('keys.joinCode.revokeTitle') + '\n' + t('keys.joinCode.revokeDescription'))) return
  run(async () => { enabled.value = (await revokeJoinCode()).enabled })
}
</script>

<template>
  <section class="panel panel-pad stack">
    <div class="row">
      <strong>{{ t('keys.joinCode.title') }}</strong>
      <span v-if="enabled != null" class="badge">{{ enabled ? t('keys.joinCode.active') : t('keys.joinCode.inactive') }}</span>
    </div>
    <div class="muted">{{ t('keys.joinCode.description') }}</div>
    <div v-if="error" role="alert">
      {{ error }} <button class="btn" @click="run(load)">{{ t('manage.retry') }}</button>
    </div>
    <div class="row">
      <button class="btn" :disabled="busy || enabled == null" @click="generate">
        {{ enabled ? t('keys.joinCode.regenerate') : t('keys.joinCode.generate') }}
      </button>
      <button v-if="enabled" class="btn btn-danger" :disabled="busy" @click="revoke">{{ t('keys.joinCode.revoke') }}</button>
    </div>
    <IssuedSecret v-if="issued" :secret="issued" :link="link" @close="issued = ''" />
  </section>
</template>
