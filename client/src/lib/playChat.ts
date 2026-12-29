import { t } from '@/i18n'
import { buildContent, type Attachment } from './attachments'

interface ToolDefinition {
  type: 'function'
  function: { name: string }
}

export function parseTools(raw: string): ToolDefinition[] | null {
  if (!raw.trim()) return []
  try {
    const tools = JSON.parse(raw)
    if (!Array.isArray(tools) || tools.some(tool =>
      tool?.type !== 'function' || typeof tool.function?.name !== 'string' || !tool.function.name.trim()
    )) return null
    return new Set(tools.map(tool => tool.function.name)).size === tools.length ? tools : null
  } catch {
    return null
  }
}

interface ToolCall {
  id: string
  type: 'function'
  function: { name: string; arguments: string }
  thought_signature?: string
}

export interface ChatMessage {
  role: 'user' | 'assistant' | 'tool'
  content: string
  attachments?: Attachment[]
  calls?: ToolCall[]
  callId?: string
  meta?: { route: string; latency: number; attempts: number }
  error?: string
}

export function history(messages: ChatMessage[], system: string) {
  const setup = system.trim() ? [{ role: 'system', content: system.trim() }] : []
  return [...setup, ...messages.filter(m => !m.error).map(m => ({
    role: m.role,
    content: m.calls?.length && !m.content ? null : buildContent(m.content, m.attachments ?? []),
    tool_calls: m.calls,
    tool_call_id: m.callId,
  }))]
}

interface Part {
  content?: string | null
  tool_calls?: (Partial<ToolCall> & { index?: number })[]
}

interface Chunk {
  error?: string | { message?: string }
  _routed_via?: { platform: string; model: string }
  choices?: { delta?: Part; message?: Part }[]
}

/** The proxy emits one JSON object per data line, followed by [DONE]. */
async function* chunks(response: Response): AsyncGenerator<Chunk> {
  if (response.headers.get('content-type')?.includes('application/json')) {
    yield await response.json()
    return
  }
  if (!response.body) throw new Error(t('play.invalidReply'))
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader()
  let buffer = ''
  try {
    while (true) {
      const { value, done } = await reader.read()
      const lines = (buffer + (value ?? '')).split('\n')
      if (!done) buffer = lines.pop() ?? ''
      for (const line of lines) {
        if (!line.startsWith('data:')) continue
        const data = line.slice(5).trim()
        if (data === '[DONE]') return
        if (data) yield JSON.parse(data)
      }
      if (done) throw new Error(t('playground.incompleteStream'))
    }
  } finally {
    await reader.cancel().catch(() => {})
  }
}

export async function completeChat(body: object, reply: ChatMessage, signal: AbortSignal) {
  const base = import.meta.env.BASE_URL.replace(/\/$/, '')
  const start = performance.now()
  const response = await fetch(`${base}/v1/chat/completions`, {
    method: 'POST', credentials: 'same-origin', signal,
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
  if (!response.ok) {
    const detail = (await response.json().catch(() => null))?.error
    const status = Number.isInteger(detail?.upstream_status) ? detail.upstream_status : response.status
    const message = typeof detail === 'string' ? detail : detail?.message ?? t('playground.unknownError')
    throw new Error(`HTTP ${status}: ${message}`)
  }
  reply.meta = {
    route: response.headers.get('X-Routed-Via') ?? '',
    latency: Math.round(performance.now() - start),
    attempts: Number(response.headers.get('X-Fallback-Attempts')),
  }

  // OpenAI streams indexed fragments. The Google adapter sends complete calls
  // with IDs but no index, possibly one call at position zero in each event.
  const calls = new Map<number | string, ToolCall>()
  const positions = new Map<number, number | string>()
  for await (const chunk of chunks(response)) {
    if (chunk.error) throw new Error(typeof chunk.error === 'string'
      ? chunk.error : chunk.error.message ?? t('playground.unknownError'))
    const route = chunk._routed_via
    if (route) reply.meta.route = `${route.platform}/${route.model}`
    const choice = chunk.choices?.[0]
    const part = choice?.delta ?? choice?.message
    if (part?.content) reply.content += part.content
    if (!part?.tool_calls?.length) continue
    for (const [position, delta] of part.tool_calls.entries()) {
      const slot = delta.index ?? (delta.id || positions.get(position)) ?? position
      positions.set(position, slot)
      const prior = calls.get(slot)
      calls.set(slot, {
        type: 'function',
        id: delta.id || prior?.id || '',
        thought_signature: delta.thought_signature ?? prior?.thought_signature,
        function: {
          name: (prior?.function.name ?? '') + (delta.function?.name ?? ''),
          arguments: (prior?.function.arguments ?? '') + (delta.function?.arguments ?? ''),
        },
      })
    }
    reply.calls = Array.from(calls.values())
  }
  if ((!reply.content && !calls.size) || reply.calls?.some(call => !call.id || !call.function.name)) {
    throw new Error(t('play.invalidReply'))
  }
}
