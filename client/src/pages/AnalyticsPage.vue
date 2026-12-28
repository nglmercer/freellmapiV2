<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { apiFetch } from '@/lib/api'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const summary = ref<any>(null)
const timeline = ref<any[]>([])
const error = ref('')

onMounted(async () => {
  try {
    summary.value = await apiFetch('/api/analytics/summary')
    const tl = await apiFetch<any>('/api/analytics/timeline')
    timeline.value = tl.data || tl || []
  } catch (e: any) {
    error.value = e.message
  }
})
</script>

<template>
  <div class="stack">
    <div>
      <h1 class="page-title">{{ t('app.nav.analytics') || 'Analytics' }}</h1>
      <p class="page-sub">Request volume, errors, and provider mix.</p>
    </div>
    <p v-if="error" style="color:var(--danger)">{{ error }}</p>
    <div class="row">
      <div class="panel panel-pad" style="flex:1;min-width:10rem">
        <div class="muted">Requests</div>
        <strong style="font-size:1.4rem">{{ summary?.totalRequests ?? summary?.requests ?? '—' }}</strong>
      </div>
      <div class="panel panel-pad" style="flex:1;min-width:10rem">
        <div class="muted">Errors</div>
        <strong style="font-size:1.4rem">{{ summary?.errors ?? summary?.errorCount ?? '—' }}</strong>
      </div>
      <div class="panel panel-pad" style="flex:1;min-width:10rem">
        <div class="muted">Tokens</div>
        <strong style="font-size:1.4rem">{{ summary?.tokens ?? summary?.totalTokens ?? '—' }}</strong>
      </div>
    </div>
    <div class="panel panel-pad">
      <h2 style="margin:0 0 0.75rem;font-size:1rem">Timeline</h2>
      <table class="table">
        <thead><tr><th>Time</th><th>Count</th><th>Errors</th></tr></thead>
        <tbody>
          <tr v-for="(p,i) in timeline" :key="i">
            <td>{{ p.bucket || p.time || p.ts }}</td>
            <td>{{ p.count || p.requests }}</td>
            <td>{{ p.errors || 0 }}</td>
          </tr>
        </tbody>
      </table>
      <div v-if="!timeline.length" class="empty">No analytics samples yet.</div>
    </div>
  </div>
</template>
