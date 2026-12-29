// Run with "bun run test:dashboard". Each suite gets a fresh Rust app and browser context.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs'
import path from 'node:path'
import { createInterface } from 'node:readline'
import { chromium } from '@playwright/test'

const dist = path.resolve(process.env.DASHBOARD_DIST || 'client/dist')
const fixture = path.resolve(process.env.CARGO_TARGET_DIR || 'target', 'debug', 'examples',
  process.platform === 'win32' ? 'dashboard_fixture.exe' : 'dashboard_fixture')
assert(existsSync(fixture) && existsSync(path.join(dist, 'index.html')), 'Run bun run test:dashboard first')
const suites = ['auth', 'analytics', 'manage', 'play', 'explore', 'smoke', 'baseline', 'index']
const selected = process.argv.slice(2)
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH })
try {
  for (const name of selected.length ? selected : suites) {
    assert(suites.includes(name), 'Unknown suite ' + name)
    const { run } = await import('./parity-' + name + '.mjs')
    mkdirSync('target', { recursive: true })
    const temp = mkdtempSync(path.resolve('target/dashboard-'))
    const child = spawn(fixture, [dist, path.join(temp, 'fixture.db'), name], {
      cwd: temp, stdio: ['ignore', 'pipe', 'inherit'],
    })
    const exit = once(child, 'exit')
    try {
      const output = createInterface({ input: child.stdout })
      const [baseURL] = await Promise.race([
        once(output, 'line', { signal: AbortSignal.timeout(20000) }),
        exit.then(() => { throw Error('Dashboard exited before startup') }),
      ])
      assert.match(baseURL, /^http:\/\/127\.0\.0\.1:\d+$/)
      const context = await browser.newContext({ baseURL, locale: 'en-US', serviceWorkers: 'block' })
      const errors = []
      context.on('page', p => p.on('pageerror', e => errors.push(e.message)))
      // Suites install page routes for provider-dependent calls before navigating.
      await context.route('**/*', route => {
        const request = route.request()
        const url = new URL(request.url())
        if (url.origin !== baseURL) return route.abort()
        if ((url.pathname.startsWith('/v1/') && url.pathname !== '/v1/models') ||
            (request.method() !== 'GET' && /^\/api\/(keys|providers|health|models|metadata)\b/.test(url.pathname))) {
          errors.push('Unexpected upstream action ' + url.pathname)
          return route.abort()
        }
        return route.continue()
      })
      const page = await context.newPage()
      page.setDefaultTimeout(7000)
      if (name !== 'auth') {
        const owner = await page.request.post('/api/account/create', {
          data: { username: 'dashboard.test', password: 'local-test-only' },
        })
        assert(owner.ok(), await owner.text())
        assert((await page.request.post('/api/settings/setup-complete')).ok())
      }
      await run(page)
      await context.close()
      assert.deepEqual(errors, [])
      console.log('PASS ' + name)
    } finally {
      child.kill()
      await exit
      rmSync(temp, { recursive: true, force: true })
    }
  }
} finally {
  await browser.close()
}
