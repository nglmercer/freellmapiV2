<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { t } from '@/i18n'
import { apiFetch } from '@/lib/api'
import { type Provider, type ProviderKey, isAnonymous, keyStatus, providerOptions, useAction } from '@/lib/manage'
import ManageDialog from './ManageDialog.vue'
import ProviderKeyForm from './ProviderKeyForm.vue'

const props = defineProps<{ platform?: string }>()
const emit = defineEmits<{ close: [] }>()
const selected = ref(props.platform ?? '')
const search = ref('')
const providers = ref<Provider[]>([])
const keys = ref<ProviderKey[]>([])
const pending = ref(false)
const notice = ref('')
const { busy, error, run } = useAction()
const disabled = computed(() => busy.value || pending.value)
const options = computed(() => providerOptions(providers.value))
const current = computed(() => options.value.find(p => p.value === selected.value))
const stored = computed(() => keys.value.filter(key => key.platform === selected.value))
const groups = computed(() => {
  const query = search.value.toLowerCase().trim()
  const matches = options.value
    .filter(p => (p.label + ' ' + p.value).toLowerCase().includes(query))
    .map(p => ({ ...p, count: keys.value.filter(k => k.platform === p.value).length }))
  return [
    { title: t('wizard.configured'), items: matches.filter(p => p.count) },
    { title: t('wizard.available'), items: matches.filter(p => !p.count) },
  ].filter(group => group.items.length)
})

async function load() {
  keys.value = await apiFetch('/api/keys')
  providers.value = await apiFetch('/api/providers')
}

onMounted(() => run(load))

function choose(platform: string) {
  selected.value = platform
  notice.value = error.value = ''
}

function saved() {
  notice.value = t('wizard.saved')
  run(load)
}

function remove(id: number) {
  if (!confirm(t('manage.removeKey'))) return
  run(async () => {
    await apiFetch('/api/keys/' + id, { method: 'DELETE' })
    notice.value = t('wizard.removed')
    await load()
  })
}

function sync() {
  run(async () => {
    await apiFetch('/api/metadata/sync', { method: 'POST' })
    notice.value = t('manage.refresh')
  })
}
</script>

<template>
  <ManageDialog :title="t('wizard.title')" :busy="disabled" @close="emit('close')">
    <div class="muted">{{ t('wizard.description') }}</div>
    <div v-if="error" role="alert">
      {{ error }} <button class="btn" @click="run(load)">{{ t('manage.retry') }}</button>
    </div>
    <div v-else-if="notice" role="status" class="flash">{{ notice }}</div>
    <template v-if="current">
      <div class="row">
        <strong>{{ current.label }}</strong>
        <span v-if="stored.length" class="badge">{{ t('wizard.configuredBadge') }}</span>
      </div>
      <ProviderKeyForm :platform="current.value" @saved="saved" @pending="pending = $event" />
      <strong>{{ t('wizard.existingKeys') }}</strong>
      <div v-if="!stored.length && !busy" class="muted">{{ t('wizard.noKeysYet') }}</div>
      <div v-for="key in stored" :key="key.id" class="row">
        <code>{{ key.maskedKey }}</code>
        <span>{{ key.label }}</span>
        <span class="badge">{{ t('keys.status.' + keyStatus(key)) }}</span>
        <button class="btn btn-danger" :disabled="disabled" @click="remove(key.id)">{{ t('wizard.removeKey') }}</button>
      </div>
    </template>
    <template v-else>
      <input v-model="search" class="input" type="search" :placeholder="t('wizard.search')" :aria-label="t('wizard.search')" autofocus />
      <div v-if="!groups.length" class="muted">{{ t('wizard.noMatch') }}</div>
      <section v-for="group in groups" :key="group.title" class="stack">
        <strong>{{ group.title }} ({{ group.items.length }})</strong>
        <div class="choices">
          <button v-for="p in group.items" :key="p.value" class="btn row justify-between" :disabled="disabled" @click="choose(p.value)">
            {{ p.label }}
            <small v-if="p.count">{{ t('wizard.keyCount', { count: p.count }) }}</small>
            <small v-else-if="isAnonymous(p.value)">{{ t('wizard.anonymousShort') }}</small>
          </button>
        </div>
      </section>
      <div class="row">
        <small class="muted">{{ t('manage.index') }}</small>
        <button class="btn" :disabled="disabled" @click="sync">{{ t('metadata.refresh') }}</button>
      </div>
    </template>
    <div class="row justify-between">
      <button v-if="current" class="btn" :disabled="disabled" @click="choose('')">{{ t('wizard.back') }}</button>
      <button class="btn" :disabled="disabled" @click="emit('close')">{{ t('wizard.done') }}</button>
    </div>
  </ManageDialog>
</template>

<style scoped>
.choices { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(14rem, 100%), 1fr)); gap: 0.5rem; }
</style>
