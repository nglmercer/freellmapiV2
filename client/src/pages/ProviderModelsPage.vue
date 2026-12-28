<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { apiFetch } from '@/lib/api'

const route = useRoute()
const id = route.params.id
const models = ref<any[]>([])
const modelId = ref('')
const error = ref('')

async function load() {
  models.value = await apiFetch(`/api/providers/${id}/models`)
}
onMounted(async () => {
  try { await load() } catch (e: any) { error.value = e.message }
})

async function add() {
  try {
    await apiFetch(`/api/providers/${id}/models`, {
      method: 'POST',
      body: JSON.stringify({ modelId: modelId.value }),
    })
    modelId.value = ''
    await load()
  } catch (e: any) {
    error.value = e.message
  }
}
</script>

<template>
  <div class="stack">
    <h1 class="page-title">Provider models</h1>
    <p class="page-sub">Provider #{{ id }}</p>
    <p v-if="error" style="color:var(--danger)">{{ error }}</p>
    <form class="row" @submit.prevent="add">
      <input v-model="modelId" class="input" style="flex:1" placeholder="model id" required />
      <button class="btn btn-primary">Add</button>
    </form>
    <table class="table panel panel-pad">
      <thead><tr><th>Model</th><th>Enabled</th></tr></thead>
      <tbody>
        <tr v-for="m in models" :key="m.id || m.modelId">
          <td>{{ m.modelId || m.id }}</td>
          <td>{{ m.enabled }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>
