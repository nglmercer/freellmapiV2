import type { Platform } from '@freellmapi/shared'

export interface PlatformInfo {
  value: Platform
  label: string
}

/** Active platforms — must match the Rust provider registry. */
export const PLATFORMS: PlatformInfo[] = [
  { value: 'google', label: 'Google' },
  { value: 'groq', label: 'Groq' },
  { value: 'cerebras', label: 'Cerebras' },
  { value: 'sambanova', label: 'SambaNova' },
  { value: 'nvidia', label: 'NVIDIA' },
  { value: 'mistral', label: 'Mistral' },
  { value: 'openrouter', label: 'OpenRouter' },
  { value: 'github', label: 'GitHub Models' },
  { value: 'cohere', label: 'Cohere' },
  { value: 'cloudflare', label: 'Cloudflare' },
  { value: 'zhipu', label: 'Z.ai' },
  { value: 'ollama', label: 'Ollama' },
  { value: 'kilo', label: 'Kilo' },
  { value: 'pollinations', label: 'Pollinations' },
  { value: 'llm7', label: 'LLM7' },
]

export function platformInfo(value: string) {
  return PLATFORMS.find((p) => p.value === value)
}
