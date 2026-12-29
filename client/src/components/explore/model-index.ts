export const home = 'https://remakelive.github.io/model-index/'
export interface ModelIndex {
  meta: {
    commit: string; retrievedAt: string; qualityAt: string; probesAt: string
    start: string; end: string; probesUrl: string
  }
  deployment: {
    id: string; seed?: boolean; status?: string; provider?: string
    context?: number; maxOutput?: number; inputUsd?: number; outputUsd?: number
    tools?: boolean; structuredOutput?: boolean; reasoning?: boolean
    probe?: { tokensPerSecond: number; ttftMs: number; n: number; days: number }
  }
  evaluations: { subject: string; url: string; scores: Record<string, number> }[] | null
}

// Keep every run, including different effort settings on the same release.
export function scoreRows(items: { id: number; modelIndex?: ModelIndex | null }[]) {
  type Run = { subject: string; score: number }
  const rows = new Map<string, Map<number, Run[]>>()
  for (const item of items) {
    for (const { subject, scores } of item.modelIndex?.evaluations ?? []) {
      for (const [task, score] of Object.entries(scores)) {
        if (!rows.has(task)) rows.set(task, new Map())
        const cells = rows.get(task)!
        if (!cells.has(item.id)) cells.set(item.id, [])
        cells.get(item.id)!.push({ subject, score })
      }
    }
  }
  return [...rows].map(([task, cells]) => ({ task, cells }))
}

export function taskName(task: string) {
  return task.slice(14).replaceAll('-', ' ')
}
