<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import type { FallbackEntry } from '@freellmapi/shared'
import { apiFetch } from '@/lib/api'
import { platformInfo } from '@/lib/platforms'
import { ACCEPT_ATTRIBUTE, AttachmentError, readAttachment, type Attachment } from '@/lib/attachments'
import { completeChat, history, parseTools, type ChatMessage } from '@/lib/playChat'
import { useI18n } from '@/i18n'

const { t } = useI18n()
const models = ref<FallbackEntry[]>([])
const custom = ref<{ id: number; name: string }[]>([])
const provider = ref('auto')
const model = ref('')
const loadError = ref('')
const providerName = (id: string) => platformInfo(id)?.label
  ?? custom.value.find(p => 'custom:' + p.id === id)?.name ?? id
const providers = computed(() => [...new Set(models.value.map(m => m.platform))]
  .sort((a, b) => providerName(a).localeCompare(providerName(b))))
const deployments = computed(() => models.value.filter(m => m.platform === provider.value))
const deployment = computed(() => deployments.value.find(m => m.modelId === model.value))
const modelLabel = computed(() => provider.value === 'auto'
  ? t('playground.autoModel') : deployment.value?.displayName || deployment.value?.modelId)
watch(provider, () => { model.value = deployments.value.length === 1 ? deployments.value[0].modelId : '' })

onMounted(async () => {
  try {
    await Promise.all([
      apiFetch<FallbackEntry[]>('/api/fallback').then(rows => { models.value = rows.filter(m => m.enabled) }),
      apiFetch<typeof custom.value>('/api/providers').then(rows => { custom.value = rows }),
    ])
  } catch (err) {
    loadError.value = err instanceof Error ? err.message : String(err)
  }
})

const messages = ref<ChatMessage[]>([])
const prompt = ref('')
const system = ref('')
const stream = ref(true)
const temperature = ref<number | ''>('')
const maxTokens = ref<number | ''>('')
const definitions = ref('')
const tools = computed(() => parseTools(definitions.value))
const choice = ref('auto')
const parallel = ref(true)
const results = ref<string[]>([])
const log = ref<HTMLElement>()
const input = ref<HTMLTextAreaElement>()
const fileInput = ref<HTMLInputElement>()
const attachments = ref<Attachment[]>([])
const attachError = ref('')
const reading = ref(false)
const busy = ref(false)
let request: AbortController | undefined

const last = computed(() => messages.value.at(-1))
const pending = computed(() => !busy.value && !last.value?.error ? last.value?.calls : undefined)
const canSend = computed(() => !busy.value && !reading.value && modelLabel.value && tools.value &&
  (pending.value ? pending.value.every((_, i) => results.value[i]?.trim())
    : prompt.value.trim() || attachments.value.length))

watch(definitions, () => { choice.value = 'auto' })
watch(() => [messages.value.length, last.value?.content, last.value?.calls, last.value?.error], () => {
  if (log.value) log.value.scrollTop = log.value.scrollHeight
}, { flush: 'post' })
onUnmounted(() => request?.abort())

function insertExample() {
  definitions.value = JSON.stringify([{
    type: 'function',
    function: { name: 'get_time', parameters: { type: 'object', properties: {} } },
  }], null, 2)
}

async function attach(event: Event) {
  const picker = event.target as HTMLInputElement
  const files = Array.from(picker.files ?? [])
  picker.value = ''
  reading.value = true
  attachError.value = ''
  for (const file of files) {
    try {
      attachments.value.push(await readAttachment(file))
    } catch (err) {
      attachError.value = err instanceof AttachmentError ? t(err.key, err.params) : t('playground.attachReadFailed')
    }
  }
  reading.value = false
}

function clear() {
  messages.value = []
  results.value = []
  attachError.value = ''
  nextTick(() => input.value?.focus())
}

function onKeyDown(event: KeyboardEvent) {
  if (event.key !== 'Enter' || event.shiftKey || event.isComposing) return
  event.preventDefault()
  input.value?.form?.requestSubmit()
}

async function send() {
  if (!canSend.value) return
  if (pending.value) {
    const replies = pending.value.map((call, i): ChatMessage => ({
      role: 'tool', callId: call.id, content: results.value[i],
    }))
    messages.value.push(...replies)
    results.value = []
  } else {
    messages.value.push({ role: 'user', content: prompt.value.trim(), attachments: attachments.value })
    prompt.value = ''
    attachments.value = []
    attachError.value = ''
  }
  const body = {
    messages: history(messages.value, system.value),
    stream: stream.value,
    provider: deployment.value?.platform,
    model: deployment.value?.modelId,
    temperature: temperature.value === '' ? undefined : temperature.value,
    max_tokens: maxTokens.value || undefined,
    ...(tools.value?.length ? {
      tools: tools.value,
      tool_choice: choice.value.startsWith('fn:')
        ? { type: 'function', function: { name: choice.value.slice(3) } } : choice.value,
      parallel_tool_calls: parallel.value,
    } : {}),
  }
  busy.value = true
  messages.value.push({ role: 'assistant', content: '' })
  const reply = messages.value[messages.value.length - 1]
  request = new AbortController()
  try {
    await completeChat(body, reply, request.signal)
  } catch (err) {
    reply.error = request.signal.aborted ? t('play.stopped')
      : t(reply.content ? 'playground.streamError' : 'playground.error', {
        message: err instanceof Error ? err.message : String(err),
      })
  } finally {
    busy.value = false
    request = undefined
    nextTick(() => input.value?.focus())
  }
}
</script>

<template>
  <div class="stack">
    <div>
      <h1 class="page-title">{{ t('playground.title') }}</h1>
      <p class="page-sub">{{ t('playground.description') }}</p>
    </div>
    <form class="panel panel-pad stack" @submit.prevent="send">
      <div class="row">
        <div class="field">
          <label for="chat-provider">{{ t('playground.providerLabel') }}</label>
          <select id="chat-provider" v-model="provider" class="select" :disabled="busy">
            <option value="auto">{{ t('playground.autoModel') }}</option>
            <option v-for="id in providers" :key="id" :value="id">{{ providerName(id) }}</option>
          </select>
        </div>
        <div v-if="provider !== 'auto'" class="field">
          <label for="chat-model">{{ t('playground.modelLabel') }}</label>
          <select id="chat-model" v-model="model" class="select" :disabled="busy">
            <option disabled value="">{{ t('playground.chooseModel') }}</option>
            <option v-for="m in deployments" :key="m.modelDbId" :value="m.modelId">{{ m.displayName || m.modelId }}</option>
          </select>
        </div>
        <label><input v-model="stream" type="checkbox" :disabled="busy" /> {{ t('play.stream') }}</label>
        <button v-if="messages.length" type="button" class="btn" :disabled="busy" @click="clear">{{ t('playground.clear') }}</button>
      </div>
      <span v-if="loadError" role="alert">{{ loadError }}</span>
      <details>
        <summary>{{ t('play.settings') }}</summary>
        <fieldset class="stack" :disabled="busy">
          <div class="field">
            <label for="system">{{ t('play.system') }}</label>
            <textarea id="system" v-model="system" class="textarea" rows="2" />
          </div>
          <div class="row">
            <div class="field">
              <label for="temperature">{{ t('play.temperature') }}</label>
              <input id="temperature" v-model.number="temperature" type="number" class="input" min="0" max="2" step="any" />
            </div>
            <div class="field">
              <label for="max-tokens">{{ t('play.maxTokens') }}</label>
              <input id="max-tokens" v-model.number="maxTokens" type="number" class="input" min="1" />
            </div>
          </div>
          <div class="field">
            <div class="row">
              <label for="tools">{{ t('play.tools') }}</label>
              <button v-if="!definitions.trim()" class="btn" type="button" @click="insertExample">{{ t('play.example') }}</button>
            </div>
            <textarea id="tools" v-model="definitions" class="textarea" rows="3" spellcheck="false" :aria-invalid="!tools" />
            <span v-if="!tools" role="alert">{{ t('play.badTools') }}</span>
            <small class="muted">{{ t('play.toolHint') }}</small>
          </div>
          <div v-if="tools?.length" class="row">
            <label for="choice">{{ t('play.choice') }}</label>
            <select id="choice" v-model="choice" class="select">
              <option v-for="v in ['auto', 'none', 'required']" :key="v" :value="v">{{ v }}</option>
              <option v-for="tool in tools" :key="tool.function.name" :value="'fn:' + tool.function.name">{{ tool.function.name }}</option>
            </select>
            <label><input v-model="parallel" type="checkbox" /> {{ t('play.parallel') }}</label>
          </div>
        </fieldset>
      </details>
      <div ref="log" class="chat-log" role="log" :aria-label="t('playground.title')">
        <div v-if="!messages.length" class="empty">
          <div>{{ t('playground.sendMessagePrompt') }}</div>
          <small>{{ modelLabel ? t('playground.usingModelPrompt', { model: modelLabel }) : t('playground.chooseModel') }}</small>
        </div>
        <div v-for="(m, i) in messages" :key="i" class="bubble" :class="{ user: m.role === 'user' }">
          <strong class="muted">{{ t('play.' + m.role) }} {{ m.callId }}</strong>
          <div v-for="(a, j) in m.attachments" :key="j">
            <img v-if="a.kind === 'image'" :src="a.dataUrl" :alt="a.name" />
            <audio v-else-if="a.kind === 'audio'" controls :src="a.dataUrl" :aria-label="a.name" />
            <span v-else>{{ a.name }}</span>
          </div>
          <div>{{ m.content }}</div>
          <div v-for="(call, j) in m.calls" :key="j">
            <code>{{ call.function.name }} · {{ call.id }}</code>
            <div>{{ call.function.arguments }}</div>
          </div>
          <div v-if="m.error" role="alert">{{ m.error }}</div>
          <small v-if="m.meta" class="muted">
            {{ m.meta.route }} · {{ m.meta.latency }} ms
            <span v-if="m.meta.attempts > 0"> · {{ t('playground.fallback', { count: m.meta.attempts }) }}</span>
          </small>
        </div>
      </div>
      <template v-if="pending">
        <div v-for="(call, i) in pending" :key="call.id" class="field">
          <label :for="'result-' + i">{{ t('play.result', { name: call.function.name, id: call.id }) }}</label>
          <textarea :id="'result-' + i" v-model="results[i]" class="textarea" rows="2" required />
        </div>
      </template>
      <template v-else>
        <div v-if="attachments.length" class="row">
          <span v-for="(a, i) in attachments" :key="i">
            {{ a.name }}
            <button type="button" class="btn" :aria-label="t('playground.removeAttachment') + ' ' + a.name" @click="attachments.splice(i, 1)">
              {{ t('playground.removeAttachment') }}
            </button>
          </span>
        </div>
        <span v-if="attachError" role="alert">{{ attachError }}</span>
        <textarea ref="input" v-model="prompt" class="textarea" rows="2" :aria-label="t('playground.inputPlaceholder')"
          :placeholder="t('playground.inputPlaceholder')" @keydown="onKeyDown" />
      </template>
      <div class="row">
        <input ref="fileInput" type="file" multiple hidden :accept="ACCEPT_ATTRIBUTE" @change="attach" />
        <button v-if="!pending" type="button" class="btn" :disabled="busy || reading" @click="fileInput?.click()">{{ t('playground.attach') }}</button>
        <button type="submit" class="btn btn-primary" :disabled="!canSend">
          {{ busy ? t('playground.sending') : pending ? t('play.sendResults') : t('playground.send') }}
        </button>
        <button v-if="busy" type="button" class="btn" @click="request?.abort()">{{ t('play.stop') }}</button>
      </div>
    </form>
  </div>
</template>

<style scoped>
summary { cursor: pointer; font-size: 0.925rem; }
fieldset { border: 0; padding: 1rem 0 0; margin: 0; min-width: 0; }
.field, .select, img, audio { max-width: 100%; }
img { max-height: 15rem; }
.textarea { min-height: 3rem; }
#tools { font-family: var(--mono); }
.bubble, .row { overflow-wrap: anywhere; }
[role="alert"] { color: var(--danger); }
</style>
