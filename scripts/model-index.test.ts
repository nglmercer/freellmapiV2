import { expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { project, verified } from './model-index'

const hash = (s: string) => createHash('sha256').update(s).digest('hex')
const suite = { id: 'quality', retrievedAt: '', rows: [] }
const make = (provider: string, modelId: string) => ({
  provider, modelId, id: hash(JSON.stringify([provider, modelId])),
  evidence: { modelId: 'models-dev', tools: 'models-dev', inputUsd: 'models-dev' },
  tools: false, inputUsd: 0, freeTier: true, quality: 99,
})

test('rejects altered bytes and wrong lengths before parsing', () => {
  const bytes = new TextEncoder().encode('{}')
  expect(verified(bytes, hash('{}'), 2)).toEqual({})
  expect(() => verified(bytes, hash('{}'), 3)).toThrow()
  expect(() => verified(bytes, hash('[]'))).toThrow()
})

test('scopes by exact provider and ID, preserves zero and false without inferring access', () => {
  const deployments = ['foo', 'Foo', 'foo:free'].map(id => make('openrouter', id))
  deployments.push(make('other', 'foo'))
  const { routes } = project({ sources: [], deployments }, suite, [])
  expect(Object.keys(routes)).toEqual(['openrouter'])
  expect(Object.keys(routes.openrouter)).toEqual(['foo', 'Foo', 'foo:free'])
  expect(routes.openrouter.foo).toEqual({ id: deployments[0].id, provider: 'openrouter', tools: false, inputUsd: 0 })
})

test('review required for collisions, mismatched hashes, inverted limits and missing probe evidence', () => {
  const row = make('cloudflare-workers-ai', 'same')
  const invalid = [
    [row, make('cloudflare', 'same')],
    [{ ...row, id: 'abc' }],
    [{ ...row, context: 4, maxOutput: 5, evidence: { ...row.evidence, context: 'models-dev', maxOutput: 'models-dev' } }],
    [{ ...row, ttftMs: 7, tokensPerSecond: 34, evidence: { ...row.evidence, ttftMs: 'llm-bench', tokensPerSecond: 'llm-bench' } }],
  ]
  for (const deployments of invalid) expect(() => project({ sources: [], deployments }, suite, [])).toThrow()
})

test('committed evidence retains scope and provenance', async () => {
  const data = await Bun.file(new URL('../public-index/data/remakelive.json', import.meta.url)).json()
  type Row = { probe?: object; provider?: string; modelRef?: string }
  const groups = Object.values<Record<string, Row>>(data.routes)
  const rows = groups.flatMap(group => Object.values(group))
  expect(rows).toHaveLength(1031)
  expect(rows.filter(r => r.probe)).toHaveLength(10)
  expect(rows.filter(r => r.probe).every(r => r.provider === 'openrouter')).toBe(true)
  expect(rows.filter(r => r.modelRef && data.evaluations[r.modelRef])).toHaveLength(320)
  expect(rows.some(r => 'freeTier' in r || 'quality' in r)).toBe(false)
})
