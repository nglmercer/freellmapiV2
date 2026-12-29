import { expect } from '@playwright/test'

export async function run(page) {
  const button = (name, scope = page) => scope.getByRole('button', { name, exact: true })
  const label = name => page.getByLabel(name, { exact: true })
  const text = name => page.getByText(name, { exact: true })
  const combo = name => page.getByRole('combobox', { name, exact: true })
  const select = (name, option) => combo(name).selectOption(option)
  const click = name => button(name).click()
  const mobile = async () => {
    await page.setViewportSize({ width: 320, height: 700 })
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(1)
    await page.setViewportSize({ width: 1280, height: 800 })
  }
  const mutate = async (name, path) => {
    const response = page.waitForResponse(r => new URL(r.url()).pathname === path && r.request().method() !== 'GET')
    await click(name)
    const result = await response
    expect(result.ok(), path).toBe(true)
    return result.request().postDataJSON()
  }
  const create = async (path, data) => {
    const response = await page.request.post(path, { data })
    expect(response.ok(), await response.text()).toBe(true)
    return response.json()
  }
  const read = async path => (await page.request.get(path)).json()

  // The temporary Rust server creates actual database rows, without credentials.
  const { provider } = await create('/api/providers', { name: 'Local fixture', baseUrl: 'http://127.0.0.1:1/v1' })
  for (const displayName of ['Alpha', 'Beta', 'Gamma']) {
    await create('/api/providers/' + provider.id + '/models', {
      modelId: 'local-' + displayName.toLowerCase(), displayName, monthlyTokenBudget: '100K', contextWindow: 32000,
    })
  }
  const original = await read('/api/fallback')
  expect(original).toHaveLength(3)
  const [alpha, beta, gamma] = original.map(e => e.modelDbId)
  let failNext = false
  await page.route('**/api/fallback', async route => {
    if (route.request().method() === 'PUT') {
      if (failNext) {
        failNext = false
        return route.fulfill({ status: 500, json: { error: 'Temporary error' } })
      }
      return route.continue()
    }
    // Supplement the actual chain with one unconfigured row and simulated telemetry.
    const rows = await (await route.fetch()).json()
    return route.fulfill({ json: rows.map(e => ({
      ...e, keyCount: Number(e.modelDbId !== beta), configured: e.modelDbId !== beta,
      freeTier: e.modelDbId === alpha, locallyMeasured: e.modelDbId === gamma,
      speed: e.modelDbId === gamma ? { sampleCount: 6, tokensPerSecond: 21 } : e.speed,
    })) })
  })
  await page.route('**/api/fallback/token-usage', route => route.fulfill({ json: {
    totalUsed: 25000, totalBudget: 200000, models: original.filter(e => e.modelDbId !== beta).map(e => ({
      displayName: e.displayName, platform: e.platform, budget: 100000,
    })),
  } }))
  await page.route('**/api/models/sync', route => route.fulfill({ json: { added: 1, updated: 0, disabled: 0 } }))
  await page.route('**/api/models/enable-free', route => route.fulfill({ json: { freeEnabled: 1, paidDisabled: 2 } }))

  await page.goto('/fallback')
  await expect(text('Gamma')).toBeVisible()
  await expect(text('Beta')).toHaveCount(0)
  await expect(page.getByText(/175,000 remaining/)).toBeVisible()
  await page.getByText(/Used — 25,000/).click()
  await expect(page.getByText(/87,500 remaining/).first()).toBeVisible()
  await click('Show 1 unconfigured')
  await expect(text('Beta')).toBeVisible()
  await click('Hide unconfigured')
  await select('Ranking', 'LocalPerformance')
  await expect(page.getByRole('article')).toHaveCount(1)
  await expect(text('Gamma')).toBeVisible()
  await click('Clear filters')
  await select('Tier', 'Free')
  await expect(page.getByRole('article')).toHaveCount(1)
  await expect(text('Alpha')).toBeVisible()
  await click('Clear filters')
  await select('Strategy', 'quality')
  await expect(combo('Strategy')).toHaveValue('quality')
  await click('Move Gamma up')
  await label('Disable model Alpha').uncheck()
  await expect(text('All changes saved')).toBeVisible()
  await expect(combo('Strategy')).toHaveValue('manual')
  expect((await read('/api/fallback')).map(e => [e.modelDbId, e.priority, e.enabled]))
    .toEqual([[gamma, 1, true], [beta, 2, true], [alpha, 3, false]])
  failNext = true
  await label('Enable model Alpha').check()
  await expect(page.getByRole('alert')).toContainText('Temporary error')
  await click('Retry')
  await expect(text('All changes saved')).toBeVisible()
  await page.locator('.grip').last().dragTo(page.getByRole('article').first())
  await expect(page.getByRole('article').first()).toContainText('Alpha')
  await click('Discard')
  await expect(page.getByRole('article').first()).toContainText('Gamma')
  await select('Sort', 'fastest')
  await mutate('Apply sort', '/api/fallback/sort/fastest')
  await expect(combo('Strategy')).toHaveValue('fastest')
  await click('Disable all')
  await click('Cancel')
  await click('Enable free only')
  expect(await mutate('Confirm', '/api/models/enable-free')).toEqual({ confirm: true })
  await expect(text('1 free enabled, 2 paid disabled')).toBeVisible()
  await click('Sync models')
  await expect(page.getByText(/Sync complete/)).toBeVisible()
  await page.getByRole('article').first().getByText('Details', { exact: true }).click()
  await expect(text('Measured requests').first()).toBeVisible()
  await mobile()
  await click('Configure providers')
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')

  await page.goto('/models')
  await expect(page.getByText(/Showing 1–3 of 3/)).toBeVisible()
  await click('Routing simulator')
  await select('Strategy', 'weighted')
  await label('Tools').check()
  await label('Free only').check()
  await label('Input tokens').fill('2400')
  await text('Policy and weights').click()
  await label('Maximum USD per request').fill('0.5')
  await label('Allowed providers (comma separated)').fill('local, groq')
  await label('Availability').fill('0.25')
  const simulation = await mutate('Simulate', '/api/routing/simulate')
  expect(simulation).toMatchObject({
    strategy: 'weighted', requiredCapabilities: ['tools'], freeOnly: true, maxCostUsd: 0.5,
    inputTokens: 2400, outputTokens: 500, allowedProviders: ['local', 'groq'], weights: { availability: 0.25 },
  })
  await expect(text('No eligible deployment')).toBeVisible()
  await expect(page.locator('tbody tr')).toHaveCount(3)
  await mobile()
  const policy = await mutate('Apply routing policy', '/api/routing/policy')
  expect(policy.inputTokens).toBeUndefined()
  expect(policy.outputTokens).toBeUndefined()
  expect(await read('/api/routing/policy')).toMatchObject(policy)
  await page.goto('/fallback')
  await expect(page.getByText(/sets a separate strategy/)).toBeVisible()
  await page.getByRole('link', { name: 'Routing simulator' }).click()
  await expect(label('Tools')).toBeChecked()
  await expect(combo('Strategy')).toHaveValue('weighted')
  await select('Strategy', '')
  // Preview must use the chain's strategy without saving or clearing the override.
  expect((await read('/api/fallback/strategy')).strategy).toBe('fastest')
  const preview = page.waitForResponse(r => new URL(r.url()).pathname === '/api/routing/simulate')
  await click('Simulate')
  const response = await preview
  expect(response.ok()).toBe(true)
  expect((await response.json()).decisions.map(d => d.strategy)).toEqual(['fastest', 'fastest', 'fastest'])
  expect(response.request().postDataJSON()).toEqual({ ...policy, strategy: 'fastest', inputTokens: 1000, outputTokens: 500 })
  expect(await read('/api/routing/policy')).toMatchObject(policy)
  // An unavailable strategy must not silently fall back to the saved override.
  const unexpected = []
  const recordPreview = request => {
    if (new URL(request.url()).pathname === '/api/routing/simulate') unexpected.push(request.url())
  }
  page.on('request', recordPreview)
  await page.route('**/api/fallback/strategy', route => route.fulfill({ json: {} }), { times: 1 })
  await click('Simulate')
  await expect(page.getByRole('alert')).toContainText('Could not load the fallback strategy')
  page.off('request', recordPreview)
  expect(unexpected).toEqual([])
  await text('Policy and weights').click()
  expect(await mutate('Apply routing policy', '/api/routing/policy')).toEqual({ ...policy, strategy: null })
  expect((await read('/api/routing/policy')).strategy).toBeNull()

  // Only these local metadata mutations are passed through to SQLite.
  await page.route(/\/api\/metadata\/(sources\/public-index|matches\/\d+\/resolve)$/, route =>
    new URL(route.request().url()).hostname === '127.0.0.1' ? route.continue() : route.abort())
  await page.route('**/api/metadata/sync', route => route.fulfill({ json: { sources: [] } }))
  await page.route('**/api/metadata/sync/status', route => route.fulfill({ json: [{
    id: 44, source: 'public-index', status: 'fetched', completedAt: '2026-06-30T00:00:00Z',
    summary: { fetched: 48, matched: 9, changed: 1 },
  }] }))
  await click('Sources')
  await expect(page.getByText(/huggingface_metadata_repos/)).toBeVisible()
  const source = page.getByRole('article').filter({ has: page.getByRole('heading', { name: /public-index/ }) })
  const ttl = label('Refresh interval public-index')
  await ttl.fill('299')
  expect(await ttl.evaluate(el => el.checkValidity())).toBe(false)
  await ttl.fill('3600')
  await button('Save', source).click()
  await expect(button('Save', source)).toBeDisabled()
  const enabled = label('Enable source public-index')
  await enabled.click()
  await expect(enabled).not.toBeChecked()
  await expect(source.getByText('Disabled', { exact: true })).toBeVisible()
  expect((await read('/api/metadata/sources')).find(s => s.id === 'public-index'))
    .toMatchObject({ ttlSeconds: 3600, enabled: false })
  await click('Refresh enabled sources')
  await expect(page.getByText(/Source refresh finished/)).toBeVisible()
  await expect(page.locator('tbody tr')).toContainText('48')
  await mobile()

  await create('/api/models/requests', { modelId: 'fixture-request', reason: 'Check deployment identity' })
  const [match] = (await read('/api/metadata/matches?status=unmatched')).data
  await click('Match review')
  await expect(button('Approve link')).toBeDisabled()
  await expect(button('Reject')).toBeDisabled()
  await click('Audit history')
  await expect(page.getByText(/Check deployment identity/)).toBeVisible()
  await label('Reason for this decision').fill('Different revision')
  await label('Canonical ID').fill('99999999')
  await click('Approve link')
  await expect(page.getByRole('alert')).toContainText('Unknown canonical model')
  expect(await mutate('Reject', '/api/metadata/matches/' + match.id + '/resolve'))
    .toEqual({ reject: true, reason: 'Different revision' })
  await select('Status', 'rejected')
  await click('Audit history')
  await expect(page.getByText(/Different revision/)).toBeVisible()
  await mobile()

  // A local identity alias provides a real canonical ID without adding scores.
  const { canonicalModelId } = await create('/api/models/rankings/aliases', {
    modelDbId: alpha, source: 'fixture-local', sourceModelId: 'known-alias',
  })
  const reason = 'Validated alias against fixture identity'
  await label('Reason for this decision').fill(reason)
  await label('Canonical ID').fill(String(canonicalModelId))
  expect(await mutate('Approve link', '/api/metadata/matches/' + match.id + '/resolve'))
    .toEqual({ canonicalModelId, reason })
  await select('Status', 'matched')
  await click('Audit history')
  await expect(page.getByText(/Validated alias against fixture identity/)).toBeVisible()
  const audit = await read('/api/metadata/matches/' + match.id + '/audit')
  expect(audit.data[0]).toMatchObject({ decision: 'matched', canonicalModelId, reason })

  // Catalog fixtures exercise page boundaries and provenance without inventing
  // any public-index benchmark scores. The two model versions must stay separate.
  const context = {
    id: 1, metric: 'context.total', scope: 'providerDeployment', value: { type: 'number', value: 32000 },
    source: 'fixture-catalog', benchmarkVersion: 'one', confidence: 0.9, verified: false,
    fetchedAt: '2026-06-30T00:00:00Z', freshness: 'fresh', unit: 'tokens', selectionReason: 'Declared limit',
  }
  const vision = { ...context, id: 2, metric: 'capability.vision', value: { type: 'boolean', value: false }, unit: 'boolean' }
  const models = Array.from({ length: 26 }, (_, i) => ({
    key: 'c:' + (i + 1), name: 'Group ' + (i + 1), deployments: [{
      id: i + 1, provider: 'fixture', modelId: 'model-' + (i + 1), enabled: true, freeTier: true,
      metrics: [{ ...context, benchmarkVersion: i === 25 ? 'two' : 'one' }, vision],
    }],
  }))
  await page.route('**/api/metadata/explorer?*', route => {
    const params = new URL(route.request().url()).searchParams
    const offset = Number(params.get('offset'))
    const limit = Number(params.get('limit'))
    const rows = params.has('minContext') ? [models[0]] : models
    return route.fulfill({ json: { data: rows.slice(offset, offset + limit), total: rows.length } })
  })
  await page.route('**/api/models/compare?*', route => {
    const ids = new URL(route.request().url()).searchParams.get('ids').split(',')
    return route.fulfill({ json: { data: ids.map(id => models[Number(id) - 1].deployments[0]) } })
  })
  await page.route('**/api/models/1/metadata', route => route.fulfill({ json: {
    metrics: [context, vision],
    candidates: [{ ...context, source: 'candidate-catalog', selected: false }],
    windows: [{ minutes: 15, sampleCount: 12, p50LatencyMs: 245, p95LatencyMs: 488 }],
  } }))
  await page.route('**/api/models/1/history?*', route => {
    const params = new URL(route.request().url()).searchParams
    const data = params.get('metric') === context.metric && params.get('window') === '30'
      ? [32000, 8000].map((n, i) => ({ ...context, changedAt: '2026-06-2' + (9 - i) + 'T00:00:00Z', value: { type: 'number', value: n } }))
      : []
    return route.fulfill({ json: { data } })
  })
  await click('Models')
  await expect(text('Page 1 of 2')).toBeVisible()
  await text('Group 1').click()
  await text('Metrics and local performance').first().click()
  await expect(page.getByText(/p50 245 ms/)).toBeVisible()
  await text('All source observations').click()
  await expect(page.getByText(/candidate-catalog/)).toBeVisible()
  await select('Metric', 'context.total')
  await expect(page.getByRole('img', { name: /context.total/ })).toBeVisible()
  await mobile()
  await label('Compare fixture · model-1').check()
  await click('Next')
  await expect(text('Page 2 of 2')).toBeVisible()
  await text('Group 26').click()
  await label('Compare fixture · model-26').check()
  await click('Sources')
  await click('Models')
  await click('Compare selected')
  const comparison = page.getByRole('dialog')
  await expect(comparison.getByText('N/A', { exact: true })).toHaveCount(2)
  await expect(comparison.getByText('Unsupported', { exact: true })).toHaveCount(2)
  await mobile()
  await click('Close')
  await click('Clear comparison')
  await label('Search models and aliases').fill('fixture')
  await label('Provider ID').fill('fixture')
  await select('Required capability', 'tools')
  await select('Sort', 'speed')
  await label('Free only').check()
  const filtered = page.waitForRequest(r => r.url().includes('minContext=32000'))
  await select('Minimum context', '32000')
  expect(Object.fromEntries(new URL((await filtered).url()).searchParams)).toEqual({
    query: 'fixture', provider: 'fixture', capability: 'tools', minContext: '32000',
    free: 'true', sort: 'speed', offset: '0', limit: '25',
  })
  await expect(text('Page 1 of 1')).toBeVisible()
  await click('Clear all')
  await expect(text('Page 1 of 2')).toBeVisible()
  await click('ES')
  await expect(button('Simulador de rutas')).toBeVisible()
  await mobile()
}
