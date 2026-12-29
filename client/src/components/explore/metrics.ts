import type { MetadataMetric, MetadataModel } from '@freellmapi/shared'
import { t } from '@/i18n'
import { number } from './common'

export interface Item { id: number; label: string }
export type Observation = MetadataMetric & { selected?: boolean; sourceModelId?: string }

export function metricText(metric: Pick<MetadataMetric, 'unit' | 'value'>) {
  const value = metric.value?.value
  if (value == null) return '—'
  if (typeof value === 'boolean') return t(value ? 'metadata.supported' : 'metadata.unsupported')
  const text = Array.isArray(value) ? value.join(', ') : typeof value === 'number' ? number(value) : String(value)
  return ['text', 'json', 'boolean'].includes(metric.unit) ? text : (text + ' ' + metric.unit).trim()
}

export function summarize(group: MetadataModel) {
  const deployments = group.deployments.map(d => {
    function read(name: string) {
      const value = d.metrics.find(m => m.metric === name)?.value?.value
      return typeof value === 'number' ? value : null
    }
    return {
      ...d,
      label: d.provider + ' · ' + d.modelId,
      quality: read('benchmark.manual.intelligence') ?? read('benchmark.public.intelligence'),
      context: read('context.total'),
      speed: read('performance.output_tps'),
      input: read('price.input'),
      output: read('price.output'),
      supported: d.metrics.filter(m => m.metric.startsWith('capability.') && m.value?.value === true)
        .map(m => m.metric.slice('capability.'.length)),
    }
  })
  function best(field: 'quality' | 'context' | 'speed' | 'input' | 'output') {
    const values = deployments.map(d => d[field]).filter(n => n != null)
    if (!values.length) return null
    return field === 'input' || field === 'output' ? Math.min(...values) : Math.max(...values)
  }
  return {
    ...group, deployments,
    providers: [...new Set(deployments.map(d => d.provider))].join(', '),
    free: deployments.filter(d => d.freeTier).length,
    quality: best('quality'), speed: best('speed'), context: best('context'),
    input: best('input'), output: best('output'),
  }
}

// Missing or incomparable observations stay blank. Preserve zero and false.
export function compare(deployments: { id: number; metrics: MetadataMetric[] }[]) {
  const rows = new Map<string, { key: string; sample: MetadataMetric; cells: Map<number, MetadataMetric> }>()
  for (const deployment of deployments) {
    for (const m of deployment.metrics) {
      const key = JSON.stringify([m.metric, m.scope, m.source, m.benchmarkVersion, m.unit])
      const row = rows.get(key) ?? { key, sample: m, cells: new Map() }
      row.cells.set(deployment.id, m)
      rows.set(key, row)
    }
  }
  return [...rows.values()].sort((a, b) => a.key.localeCompare(b.key))
}
