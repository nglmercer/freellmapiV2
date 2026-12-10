import { useState, useRef, useEffect } from 'react'
import { useQuery } from '@tanstack/react-query'
import { apiFetch } from '@/lib/api'
import { platformInfo } from '@/lib/platforms'
import { Button } from '@/components/ui/button'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { PageHeader } from '@/components/page-header'
import { useTranslations } from '@/hooks/useTranslations'
import { ACCEPT_ATTRIBUTE, AttachmentError, buildContent, readAttachment, type Attachment } from '@/lib/attachments'
import type { FallbackEntry } from '../../../shared/types'

interface ChatMessage {
  role: 'user' | 'assistant'
  content: string
  /** Files attached to a user message. */
  attachments?: Attachment[]
  meta?: {
    platform?: string
    model?: string
    latency?: number
    fallbackAttempts?: number
  }
}

function toContent(m: ChatMessage) {
  return buildContent(m.content, m.attachments ?? [])
}

async function sendTimedChat(body: Record<string, unknown>) {
  const base = import.meta.env.BASE_URL.replace(/\/$/, '')
  const start = performance.now()
  const response = await fetch(`${base}/v1/chat/completions`, {
    method: 'POST',
    // The dashboard session cookie authorizes the playground.
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
  return { response, latency: Math.round(performance.now() - start) }
}

export default function PlaygroundPage() {
  const { t } = useTranslations()
  const [messages, setMessages] = useState<ChatMessage[]>([])
  const [input, setInput] = useState('')
  const [loading, setLoading] = useState(false)
  const [selectedProvider, setSelectedProvider] = useState('auto')
  const [selectedModel, setSelectedModel] = useState('')
  const [attachments, setAttachments] = useState<Attachment[]>([])
  const [attachError, setAttachError] = useState<string | null>(null)
  const messagesEndRef = useRef<HTMLDivElement>(null)
  const inputRef = useRef<HTMLTextAreaElement>(null)
  const fileRef = useRef<HTMLInputElement>(null)

  const { data: fallbackEntries = [] } = useQuery<FallbackEntry[]>({
    queryKey: ['fallback'],
    queryFn: () => apiFetch('/api/fallback'),
  })

  const { data: customProviders = [] } = useQuery<Array<{ id: number; name: string }>>({
    queryKey: ['custom-providers'],
    queryFn: () => apiFetch('/api/providers'),
  })
  const providerLabel = (provider: string) => platformInfo(provider)?.label
    ?? customProviders.find(p => `custom:${p.id}` === provider)?.name
    ?? provider

  const availableModels = fallbackEntries.filter(e => e.enabled)
  const providers = [...new Set(availableModels.map(m => m.platform))]
    .sort((a, b) => providerLabel(a).localeCompare(providerLabel(b)))
  const providerModels = availableModels.filter(m => m.platform === selectedProvider)
  const deployment = providerModels.find(m => m.modelId === selectedModel)
  const canSend = selectedProvider === 'auto' || Boolean(deployment)

  function selectProvider(provider: string) {
    setSelectedProvider(provider)
    const models = availableModels.filter(m => m.platform === provider)
    setSelectedModel(models.length === 1 ? models[0].modelId : '')
  }

  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' })
  }, [messages])

  const handleSend = async () => {
    const text = input.trim()
    if ((!text && attachments.length === 0) || loading || !canSend) return

    const userMsg: ChatMessage = { role: 'user', content: text, attachments }
    const newMessages = [...messages, userMsg]
    setMessages(newMessages)
    setInput('')
    setAttachments([])
    setLoading(true)
    inputRef.current?.focus()

    try {
      const body: Record<string, unknown> = {
        messages: newMessages.map(m => ({ role: m.role, content: toContent(m) })),
        stream: true
      }
      if (deployment) {
        body.model = deployment.modelId
        body.provider = deployment.platform
      }

      const { response: res, latency } = await sendTimedChat(body)
      const routedVia = res.headers.get('X-Routed-Via')
      const fallbackAttempts = res.headers.get('X-Fallback-Attempts')

      if (!res.ok) {
        const err = await res.json().catch(() => null)
        const upstream = err?.error?.upstream_status
        const status = Number.isInteger(upstream) ? upstream : res.status
        const detail = typeof err?.error?.message === 'string'
          ? err.error.message
          : t('playground.unknownError')
        setMessages([...newMessages, {
          role: 'assistant',
          content: t('playground.error', { message: `HTTP ${status}: ${detail}` }),
        }])
        return
      }

      const reader = res.body?.getReader()
      if (!reader) throw new Error('No response body')

      const decoder = new TextDecoder()
      let assistantMsg: ChatMessage = {
        role: 'assistant',
        content: '',
        meta: {
          platform: routedVia?.split('/')[0],
          model: routedVia?.split('/').slice(1).join('/'),
          latency,
          fallbackAttempts: fallbackAttempts ? parseInt(fallbackAttempts) : undefined,
        }
      }

      setMessages([...newMessages, assistantMsg])

      let buffer = ''
      let isDone = false
      while (!isDone) {
        const { done, value } = await reader.read()
        if (done) break

        buffer += decoder.decode(value, { stream: true })
        const lines = buffer.split('\n')
        buffer = lines.pop() ?? ''

        for (const line of lines) {
          const trimmed = line.trim()
          if (!trimmed || !trimmed.startsWith('data: ')) continue

          const dataStr = trimmed.slice(6)
          if (dataStr === '[DONE]') {
            isDone = true
            break
          }

          let data
          try {
            data = JSON.parse(dataStr)
          } catch (e) {
            console.error('Error parsing SSE chunk', e)
            continue
          }
          if (data?.error) {
            throw new Error(data.error.message ?? t('playground.unknownError'))
          }
          const content = data?.choices?.[0]?.delta?.content ?? ''
          const route = data?._routed_via
          if (content || route) {
            assistantMsg = {
              ...assistantMsg,
              content: assistantMsg.content + content,
              meta: route ? {
                ...assistantMsg.meta,
                platform: route.platform,
                model: route.model,
              } : assistantMsg.meta,
            }
            const message = assistantMsg
            setMessages(msgs => [...msgs.slice(0, -1), message])
          }
        }
      }
      if (!isDone) throw new Error(t('playground.incompleteStream'))
    } catch (e) {
      const err = e instanceof Error ? e : new Error(String(e))
      setMessages(msgs => {
        const lastMsg = msgs[msgs.length - 1]
        if (lastMsg?.role === 'assistant' && lastMsg.content) {
          const updated = [...msgs]
          updated[updated.length - 1] = {
            ...lastMsg,
            content: lastMsg.content + `\n\n${t('playground.streamError', { message: err.message })}`
          }
          return updated
        }
        return [...msgs, {
          role: 'assistant',
          content: t('playground.error', { message: err.message }),
        }]
      })
    } finally {
      setLoading(false)
      setTimeout(() => inputRef.current?.focus(), 0)
    }
  }

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      handleSend()
    }
  }

  const handleClear = () => {
    setMessages([])
    inputRef.current?.focus()
  }

  const activeModelLabel = selectedProvider === 'auto'
    ? t('playground.autoModel')
    : deployment?.displayName

  const fallbackLabel = activeModelLabel
    ? t('playground.usingModelPrompt', { model: activeModelLabel })
    : t('playground.chooseModel')

  return (
    <div className="flex flex-col h-[calc(100vh-8rem)]">
      <PageHeader
        title={t('playground.title')}
        description={t('playground.description')}
        actions={
          <>
            <Select value={selectedProvider} onValueChange={(v) => selectProvider(v ?? 'auto')} disabled={loading}>
              <SelectTrigger aria-label={t('playground.providerLabel')} className="max-w-full sm:w-[180px]">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="auto">{t('playground.autoModel')}</SelectItem>
                {providers.map(provider => (
                  <SelectItem key={provider} value={provider}>{providerLabel(provider)}</SelectItem>
                ))}
              </SelectContent>
            </Select>
            {selectedProvider !== 'auto' && (
              <Select value={selectedModel || null} onValueChange={(v) => setSelectedModel(v ?? '')} disabled={loading}>
                <SelectTrigger aria-label={t('playground.modelLabel')} className="max-w-full sm:w-[220px]">
                  <SelectValue placeholder={t('playground.chooseModel')} />
                </SelectTrigger>
                <SelectContent>
                  {providerModels.map(m => (
                    <SelectItem key={m.modelDbId} value={m.modelId}>{m.displayName}</SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}
            {messages.length > 0 && (
              <Button variant="outline" size="sm" onClick={handleClear}>
                {t('playground.clear')}
              </Button>
            )}
          </>
        }
      />

      <div className="flex-1 flex flex-col rounded-lg border bg-card overflow-hidden min-h-0">
        <div className="flex-1 overflow-y-auto p-6 space-y-4">
          {messages.length === 0 ? (
            <div className="flex items-center justify-center h-full text-center">
              <div className="space-y-2 max-w-sm">
                <p className="text-base font-medium">{t('playground.sendMessagePrompt')}</p>
                <p className="text-sm text-muted-foreground">{fallbackLabel}</p>
              </div>
            </div>
          ) : (
            <>
              {messages.map((msg, i) => (
                <div key={i} className={`flex ${msg.role === 'user' ? 'justify-end' : 'justify-start'}`}>
                  <div
                    className={`max-w-[78%] rounded-2xl px-4 py-2.5 text-sm leading-relaxed ${
                      msg.role === 'user'
                        ? 'bg-primary text-primary-foreground'
                        : 'bg-muted'
                    }`}
                  >
                    {msg.attachments?.map((a, i) => (
                      <div key={i} className="mb-2">
                        {a.kind === 'image' && <img src={a.dataUrl} alt={a.name} className="max-h-60 rounded-md" />}
                        {a.kind === 'audio' && <audio controls src={a.dataUrl} className="max-w-full" />}
                        {a.kind === 'document' && (
                          <span className="inline-block rounded bg-background/40 px-2 py-1 text-xs">📄 {a.name}</span>
                        )}
                      </div>
                    ))}
                    <div className="whitespace-pre-wrap">{msg.content}</div>
                    {msg.meta && (
                      <div className="flex items-center gap-2 mt-2 flex-wrap text-[11px] opacity-70 tabular-nums">
                        {msg.meta.platform && <span>{msg.meta.platform}</span>}
                        {msg.meta.model && <span className="font-mono">· {msg.meta.model}</span>}
                        {msg.meta.latency != null && <span>· {msg.meta.latency} ms</span>}
                        {msg.meta.fallbackAttempts != null && msg.meta.fallbackAttempts > 0 && (
                          <span>· {msg.meta.fallbackAttempts} {t('playground.fallback', { count: msg.meta.fallbackAttempts })}</span>
                        )}
                      </div>
                    )}
                  </div>
                </div>
              ))}
              {loading && (
                <div className="flex justify-start">
                  <div className="bg-muted rounded-2xl px-4 py-3">
                    <div className="flex gap-1">
                      <span className="size-1.5 rounded-full bg-muted-foreground/50 animate-bounce" style={{ animationDelay: '0ms' }} />
                      <span className="size-1.5 rounded-full bg-muted-foreground/50 animate-bounce" style={{ animationDelay: '150ms' }} />
                      <span className="size-1.5 rounded-full bg-muted-foreground/50 animate-bounce" style={{ animationDelay: '300ms' }} />
                    </div>
                  </div>
                </div>
              )}
              <div ref={messagesEndRef} />
            </>
          )}
        </div>

        <div className="border-t bg-background/50 p-3">
          {(attachments.length > 0 || attachError) && (
            <div className="flex flex-wrap items-center gap-2 pb-2 text-sm">
              {attachments.map((a, i) => (
                <span key={i} className="inline-flex items-center gap-2 rounded-md border px-2 py-1">
                  {a.kind === 'image' ? '🖼' : a.kind === 'audio' ? '🎵' : '📄'} {a.name}
                  <button
                    type="button"
                    className="underline text-muted-foreground"
                    onClick={() => setAttachments(list => list.filter((_, j) => j !== i))}
                  >
                    {t('playground.removeAttachment')}
                  </button>
                </span>
              ))}
              {attachError && <span className="text-destructive">{attachError}</span>}
            </div>
          )}
          <div className="flex gap-2 items-end">
            <textarea
              ref={inputRef}
              value={input}
              onChange={e => setInput(e.target.value)}
              onKeyDown={handleKeyDown}
              placeholder={t('playground.inputPlaceholder')}
              rows={1}
              className="flex-1 resize-none rounded-md border bg-background px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-ring/50 min-h-[40px] max-h-[160px]"
              style={{ height: 'auto', overflow: 'hidden' }}
              onInput={e => {
                const el = e.target as HTMLTextAreaElement
                el.style.height = 'auto'
                el.style.height = Math.min(el.scrollHeight, 160) + 'px'
              }}
            />
            <input
              ref={fileRef}
              type="file"
              multiple
              accept={ACCEPT_ATTRIBUTE}
              className="hidden"
              onChange={async e => {
                const files = Array.from(e.target.files ?? [])
                e.target.value = ''
                setAttachError(null)
                for (const file of files) {
                  try {
                    const attachment = await readAttachment(file)
                    setAttachments(list => [...list, attachment])
                  } catch (err) {
                    if (err instanceof AttachmentError) setAttachError(t(err.key, err.params))
                    else setAttachError(t('playground.attachReadFailed'))
                  }
                }
              }}
            />
            <Button
              variant="outline"
              size="default"
              onClick={() => fileRef.current?.click()}
              disabled={loading}
            >
              {t('playground.attach')}
            </Button>
            <Button onClick={handleSend} disabled={loading || !canSend || (!input.trim() && attachments.length === 0)} size="default">
              {loading ? t('playground.sending') : t('playground.send')}
            </Button>
          </div>
        </div>
      </div>
    </div>
  )
}
