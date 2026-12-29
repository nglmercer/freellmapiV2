// Project a reviewed RemakeLive release. Never resolve a floating branch at build or run time.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { join } from 'node:path'

const commit = '569b7dedf9058b9ba7291e9ade54318f7e15ca66'
const manifestHash = '5ecb8ca6ba39d815d3e5bef00facc67ab97dc66580c2e4be5f1654309803d92f'
const projectionHash = 'b2954163c8d1330e2948833321a462bae63f5b9271a8a165ff272d830cb43c19'
const output = join(import.meta.dir, '../public-index/data/remakelive.json')
const providers = new Map([
  'google', 'groq', 'mistral', 'cerebras', 'sambanova', 'openrouter', 'cohere', 'nvidia', 'kilo',
  'cloudflare', 'github', 'zhipu', 'llm7', 'pollinations',
].map(p => [p, p]))
providers.set('cloudflare-workers-ai', 'cloudflare')

const hash = (data: string | Uint8Array) => createHash('sha256').update(data).digest('hex')
export function verified(data: Uint8Array, sha256: string, size?: number) {
  if (size !== undefined) assert.equal(data.length, size, 'Unexpected payload size')
  assert.equal(hash(data), sha256, 'Snapshot digest mismatch')
  return JSON.parse(new TextDecoder('utf8', { fatal: true }).decode(data))
}

interface Deployment {
  id: string; modelId: string; provider: string; modelRef?: string; status?: string
  context?: number; maxOutput?: number; inputUsd?: number; outputUsd?: number
  tools?: boolean; reasoning?: boolean; structuredOutput?: boolean
  tokensPerSecond?: number; ttftMs?: number; evidence: Record<string, string>
}
type Probe = Pick<Deployment, 'provider' | 'modelId' | 'tokensPerSecond' | 'ttftMs'> & {
  n: number; days: number; eligible: boolean
}
type Evaluation = { subject: string; refs: string[]; url: string; scores: Record<string, number> }
type Suite = { id: string; retrievedAt: string; rows: Evaluation[] }
type Catalog = { sources: {id: string; retrievedAt: string}[]; deployments: Deployment[] }

export function project(index: Catalog, quality: Suite, probes: Probe[]) {
  const routes: Record<string, Record<string, object>> = Object.create(null)
  const refs = new Set<string>()
  for (const d of index.deployments) {
    const platform = providers.get(d.provider)
    if (!platform) continue
    assert.equal(d.id, hash(JSON.stringify([d.provider, d.modelId])))
    assert(d.modelId && !/[\x00-\x1f]/.test(d.modelId))
    const group = routes[platform] ??= Object.create(null)
    assert(!Object.hasOwn(group, d.modelId), 'Deployment collision: ' + platform + '/' + d.modelId)
    // Seed-only identities have no independent deployment evidence.
    if (d.evidence.modelId === 'seed') {
      group[d.modelId] = { id: d.id, seed: true }
      continue
    }
    assert.equal(d.evidence.modelId, 'models-dev')
    const row: Record<string, unknown> = { id: d.id, provider: d.provider }
    for (const key of ['status', 'context', 'maxOutput', 'inputUsd', 'outputUsd', 'tools', 'structuredOutput', 'reasoning', 'modelRef'] as const) {
      if (d[key] === undefined) continue
      assert.equal(d.evidence[key], 'models-dev')
      row[key] = d[key]
    }
    for (const n of [d.context, d.maxOutput]) if (n !== undefined) assert(Number.isSafeInteger(n) && n > 0)
    if (d.maxOutput && d.context) assert(d.maxOutput <= d.context)
    if (d.modelRef) refs.add(d.modelRef)
    if (d.ttftMs !== undefined || d.tokensPerSecond !== undefined) {
      assert.equal(d.evidence.ttftMs, 'llm-bench')
      assert.equal(d.evidence.tokensPerSecond, 'llm-bench')
      const matches = probes.filter(p => p.provider === d.provider && p.modelId === d.modelId && p.eligible)
      assert.equal(matches.length, 1)
      const { n, days, ttftMs, tokensPerSecond } = matches[0]
      assert(n >= 5 && days >= 3 && ttftMs && ttftMs > 0 && tokensPerSecond && tokensPerSecond > 0)
      assert(ttftMs === d.ttftMs && tokensPerSecond === d.tokensPerSecond)
      row.probe = { n, days, ttftMs, tokensPerSecond }
    }
    group[d.modelId] = row
  }
  const evaluations: Record<string, Omit<Evaluation, 'refs'>[]> = Object.create(null)
  for (const { subject, refs: links, url, scores } of quality.rows) {
    for (const ref of links) {
      if (!refs.has(ref)) continue
      assert(url.startsWith('https://livebench.ai/'))
      for (const [key, value] of Object.entries(scores)) {
        assert(/^lb-\d{4}-\d\d-\d\d-/.test(key) && value >= 0 && value <= 100)
      }
      const runs = evaluations[ref] ??= []
      runs.push({ subject, url, scores })
    }
  }
  return { routes, evaluations }
}

async function generate(dir?: string) {
  const read = async (name: string) => {
    if (dir) return Bun.file(join(dir, name)).bytes()
    const r = await fetch('https://raw.githubusercontent.com/RemakeLive/model-index/' + commit + '/public/api/v1/' + name)
    assert(r.ok, name + ' HTTP ' + r.status)
    return r.bytes()
  }
  const m = verified(await read('manifest.json'), manifestHash)
  assert.equal(m.version, '1.0.0')
  assert.equal(m.conflicts, 0)
  const [index, benchmarks, timings] = await Promise.all([m, m.benchmarks, m.measurements].map(async file =>
    verified(await read(file.url), file.sha256, file.bytes)))
  for (const file of [index, benchmarks, timings]) {
    assert.equal(file.version, m.version)
    assert.equal(file.catalogRevision ?? file.revision, m.revision)
  }
  const quality: Suite = benchmarks.suites.find((s: Suite) => s.id === 'quality')
  const retrievedAt = index.sources.find((s: {id: string}) => s.id === 'models-dev').retrievedAt
  for (const date of [retrievedAt, quality.retrievedAt, timings.retrievedAt]) {
    const age = Date.parse(m.asOf) - Date.parse(date)
    assert(age >= 0 && age <= 7 * 86400000, 'Review source dates before updating the pin')
  }
  const meta = { commit, revision: m.revision, retrievedAt, qualityAt: quality.retrievedAt,
    probesAt: timings.retrievedAt, start: timings.summary.start, end: timings.summary.end, probesUrl: timings.url }
  const { routes, evaluations } = project(index, quality, timings.routes)
  // One record per line for human review of future upgrades.
  const lines = ['{"meta":' + JSON.stringify(meta) + ',"routes":{']
  const records = (values: Record<string, object>) =>
    Object.entries(values).map(([k,v]) => JSON.stringify(k) + ':' + JSON.stringify(v)).join(',\n')
  lines.push(Object.entries(routes).map(([k,v]) => JSON.stringify(k) + ':{\n' + records(v) + '\n}').join(',\n'))
  lines.push('},"evaluations":{', records(evaluations), '}}')
  return lines.join('\n') + '\n'
}

if (import.meta.main) {
  const [mode, dir] = Bun.argv.slice(2)
  if (mode === '--generate' || mode === '--check') {
    const body = await generate(dir)
    console.log('Generated projection SHA-256', hash(body))
    if (mode === '--generate') await Bun.write(output, body)
    else assert(body === await Bun.file(output).text(), 'Committed projection differs from pinned release')
  } else assert.equal(mode, '--offline')
  const snapshot = verified(await Bun.file(output).bytes(), projectionHash)
  assert.equal(snapshot.meta.commit, commit)
  console.log('Model Index', commit, Object.values<object>(snapshot.routes).flatMap(Object.keys).length, 'routes')
}
