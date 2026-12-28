<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { apiFetch } from '@/lib/api'

const router = useRouter()
const providers = ref<any[]>([])
const name = ref('')
const baseUrl = ref('')
const error = ref('')

async function load() {
  providers.value = await apiFetch('/api/providers')
}
onMounted(async () => {
  try { await load() } catch (e: any) { error.value = e.message }
})

async function create() {
  try {
    await apiFetch('/api/providers', {
      method: 'POST',
      body: JSON.stringify({ name: name.value, baseUrl: baseUrl.value }),
    })
    name.value = ''
    baseUrl.value = ''
    await load()
  } catch (e: any) {
    error.value = e.message
  }
}
</script>

<template>
  <div class="stack">
    <div>
      <h1 class="page-title">Custom providers</h1>
      <p class="page-sub">OpenAI-compatible endpoints you manage yourself.</p>
    </div>
    <p v-if="error" style="color:var(--danger)">{{ error }}</p>
    <form class="panel panel-pad stack" @submit.prevent="create">
      <div class="row">
        <div class="field" style="flex:1"><label>Name</label><input v-model="name" class="input" required /></div>
        <div class="field" style="flex:2"><label>Base URL</label><input v-model="baseUrl" class="input" required placeholder="https://…" /></div>
        <button class="btn btn-primary" style="align-self:end">Add</button>
      </div>
    </form>
    <table class="table panel panel-pad">
      <thead><tr><th>Name</th><th>Base URL</th><th></th></tr></thead>
      <tbody>
        <tr v-for="p in providers" :key="p.id">
          <td>{{ p.name }}</td>
          <td><code>{{ p.baseUrl }}</code></td>
          <td><button class="btn" @click="router.push(`/providers/${p.id}/models`)">Models</button></td>
        </tr>
      </tbody>
    </table>
  </div>
</template>
