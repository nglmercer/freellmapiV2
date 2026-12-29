import type { FallbackEntry } from '@freellmapi/shared'
import { platformInfo } from '@/lib/platforms'

export interface Budget {
  totalBudget: number
  totalUsed: number
  models: { displayName: string; platform: string; budget: number }[]
}

export const presets = ['manual', 'balanced', 'quality', 'fastest', 'reliability']
export const bulkActions = {
  enableAll: 'enable-all',
  enableFree: 'enable-free',
  disableAll: 'disable-all',
}
export type BulkAction = keyof typeof bulkActions
export const defaults = { search: '', platform: '', tier: 'All', state: 'All', ranking: 'All' }
export const rankings = ['All', 'Ranked', 'Unranked', 'HighConfidence', 'HasQuality', 'HasSpeed', 'LocalPerformance']
export const provider = (id: string) => platformInfo(id)?.label ?? id
export const configured = (e: FallbackEntry) => e.keyCount > 0
export const quality = (e: FallbackEntry) => e.quality?.score ?? e.intelligenceScore
export const speed = (e: FallbackEntry) => e.speed?.tokensPerSecond ?? e.speedTokensPerSec

export function filterEntries(rows: FallbackEntry[], filters: typeof defaults) {
  const { search, platform, tier, state, ranking } = filters
  const query = search.trim().toLowerCase()
  return rows.filter(e => {
    if (query && ![e.modelId, e.displayName, e.platform, provider(e.platform)].join(' ').toLowerCase().includes(query)) return false
    if (platform && platform !== e.platform) return false
    if (tier !== 'All' && (tier === 'Free') !== e.freeTier) return false
    if (state !== 'All' && (state === 'Enabled') !== e.enabled) return false
    switch (ranking) {
      case 'Ranked': return quality(e) != null || speed(e) != null
      case 'Unranked': return quality(e) == null && speed(e) == null
      case 'HighConfidence': return (e.rankingConfidence ?? 0) >= .8
      case 'HasQuality': return quality(e) != null
      case 'HasSpeed': return speed(e) != null
      case 'LocalPerformance': return !!e.locallyMeasured || !!e.speed?.sampleCount || !!e.reliability?.sampleCount
      default: return true
    }
  })
}

// The PUT endpoint expects the entire chain. Keep hidden rows in their slots.
export function reorder(all: FallbackEntry[], visible: FallbackEntry[], from: number, to: number) {
  const ordered = [...visible]
  ordered.splice(to, 0, ...ordered.splice(from, 1))
  const ids = new Set(visible.map(e => e.modelDbId))
  let cursor = 0
  return all.map((entry, index) => ({
    ...(ids.has(entry.modelDbId) ? ordered[cursor++] : entry),
    priority: index + 1,
  }))
}
