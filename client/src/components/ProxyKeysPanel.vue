<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { locale, t } from '@/i18n'
import { apiFetch } from '@/lib/api'
import { useAction } from '@/lib/manage'
import IssuedSecret from './IssuedSecret.vue'
import ManageDialog from './ManageDialog.vue'

interface ProxyKey {
  id: string
  name: string
  prefix: string
  revoked: boolean
  created_at: number
}

const emit = defineEmits<{ count: [count: number] }>()
const active = ref<ProxyKey[]>([])
const name = ref('')
const issued = ref('')
const creating = ref(false)
const { busy, error, run } = useAction()

async function load() {
  const data = await apiFetch<{ api_keys: ProxyKey[] }>('/api/auth/api-key/list')
  active.value = data.api_keys.filter(key => !key.revoked)
  emit('count', active.value.length)
}

onMounted(() => run(load))

function close() {
  creating.value = false
  name.value = ''
  error.value = ''
}

function create() {
  run(async () => {
    const result = await apiFetch<{ key: string }>('/api/auth/api-key/create', {
      method: 'POST', body: JSON.stringify({ name: name.value.trim() }),
    })
    close()
    issued.value = result.key
    await load()
  })
}

function revoke(key: ProxyKey) {
  if (!confirm([key.name, t('keys.apiKeys.revokeTitle'), t('keys.apiKeys.revokeDescription')].join('\n'))) return
  run(async () => {
    await apiFetch('/api/auth/api-key/revoke', { method: 'POST', body: JSON.stringify({ id: key.id }) })
    await load()
  })
}

function created(value: number) {
  return new Date(value < 1e12 ? value * 1000 : value).toLocaleString(locale.value)
}
</script>

<template>
  <section class="panel panel-pad stack">
    <div class="row justify-between">
      <strong>{{ t('keys.apiKeys.count', { count: active.length }) }}</strong>
      <button class="btn btn-primary" :disabled="busy" @click="creating = true">{{ t('keys.apiKeys.create') }}</button>
    </div>
    <div v-if="!creating && error" role="alert">
      {{ error }} <button class="btn" @click="run(load)">{{ t('manage.retry') }}</button>
    </div>
    <div v-if="active.length" style="overflow-x:auto">
      <table class="table">
        <thead>
          <tr><th>{{ t('keys.apiKeys.name') }}</th><th>{{ t('keys.apiKeys.prefix') }}</th><th>{{ t('keys.apiKeys.created') }}</th><th>{{ t('keys.apiKeys.actions') }}</th></tr>
        </thead>
        <tbody>
          <tr v-for="key in active" :key="key.id">
            <td>{{ key.name }}</td>
            <td><code>{{ key.prefix }}…</code></td>
            <td>{{ created(key.created_at) }}</td>
            <td><button class="btn btn-danger" :disabled="busy" @click="revoke(key)">{{ t('keys.apiKeys.revoke') }}</button></td>
          </tr>
        </tbody>
      </table>
    </div>
    <div v-else-if="!busy && !error" class="muted">{{ t('keys.apiKeys.empty') }}</div>
    <ManageDialog v-if="creating" :title="t('keys.apiKeys.createTitle')" :busy="busy" @close="close">
      <form class="stack" @submit.prevent="create">
        <div class="muted">{{ t('keys.apiKeys.createDescription') }}</div>
        <label class="field">
          {{ t('keys.apiKeys.name') }}
          <input id="api-key-name" v-model="name" class="input" autofocus required maxlength="100" :placeholder="t('keys.apiKeys.namePlaceholder')" />
        </label>
        <div v-if="error" role="alert">{{ error }}</div>
        <div class="row">
          <button type="button" class="btn" :disabled="busy" @click="close">{{ t('keys.cancel') }}</button>
          <button class="btn btn-primary" :disabled="busy || !name.trim()">{{ busy ? t('keys.apiKeys.creating') : t('keys.apiKeys.create') }}</button>
        </div>
      </form>
    </ManageDialog>
    <IssuedSecret v-if="issued" :secret="issued" @close="issued = ''" />
  </section>
</template>
