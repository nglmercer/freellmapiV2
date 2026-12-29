#!/usr/bin/env node
import { chromium } from '@playwright/test'
import fs from 'node:fs'
import net from 'node:net'
import path from 'node:path'
import { spawn } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const exeSuffix = process.platform === 'win32' ? '.exe' : ''
const timeoutMs = Number(process.env.DEMO_TIMEOUT_MS || 90_000)
const initialSyncTimeoutMs = Number(process.env.DEMO_INITIAL_SYNC_TIMEOUT_MS || 180_000)
const liveChat = process.env.DEMO_LIVE_CHAT === '1'
const outDir = path.resolve(process.env.DEMO_ARTIFACTS || path.join(root, 'demo-artifacts', 'latest'))
const screenshotsDir = path.join(outDir, 'screenshots')
const videosDir = path.join(outDir, 'videos')
const runtimeDir = path.join(outDir, 'runtime')

function logStep(message) {
  console.log(`[demo] ${message}`)
}

function quoteToml(value) {
  return JSON.stringify(value)
}

async function freePort() {
  const listener = net.createServer()
  await new Promise((resolve, reject) => {
    listener.once('error', reject)
    listener.listen(0, '127.0.0.1', resolve)
  })
  const { port } = listener.address()
  await new Promise((resolve) => listener.close(resolve))
  return port
}

function serverBinary() {
  if (process.env.FREELLMAPI_SERVER_BIN) return path.resolve(process.env.FREELLMAPI_SERVER_BIN)
  const debug = path.join(root, 'target', 'debug', `server${exeSuffix}`)
  const release = path.join(root, 'target', 'release', `server${exeSuffix}`)
  if (fs.existsSync(debug)) return debug
  if (fs.existsSync(release)) return release
  throw new Error('Server binary not found. Run `npm run build:server` or set FREELLMAPI_SERVER_BIN.')
}

async function waitFor(check, description, timeout = timeoutMs) {
  const started = Date.now()
  let lastError
  while (Date.now() - started < timeout) {
    try {
      const value = await check()
      if (value) return value
    } catch (error) {
      lastError = error
    }
    await new Promise((resolve) => setTimeout(resolve, 500))
  }
  throw new Error(`Timed out waiting for ${description}${lastError ? `: ${lastError.message}` : ''}`)
}

async function waitForLog(logPath, pattern, description, timeout = timeoutMs) {
  return waitFor(() => {
    try {
      const text = fs.readFileSync(logPath, 'utf8')
      return pattern.test(text) ? text.match(pattern) : null
    } catch {
      return null
    }
  }, description, timeout)
}

async function waitForProcessExit(child, ms = 5_000) {
  if (child.exitCode !== null) return
  await Promise.race([
    new Promise((resolve) => child.once('exit', resolve)),
    new Promise((resolve) => setTimeout(resolve, ms)),
  ])
  if (child.exitCode === null) child.kill('SIGKILL')
}

async function screenshot(page, name) {
  fs.mkdirSync(screenshotsDir, { recursive: true })
  await page.screenshot({ path: path.join(screenshotsDir, name), fullPage: true })
}

async function waitForModels(baseUrl, apiKey) {
  return waitFor(async () => {
    const response = await fetch(`${baseUrl}/v1/models`, {
      headers: { Authorization: `Bearer ${apiKey}` },
    })
    if (!response.ok) return null
    const body = await response.json()
    return Array.isArray(body.data) && body.data.length > 1 ? body.data : null
  }, 'the synchronized model catalog')
}

const artifactMarker = '.freellmapi-demo-artifacts'
const ownedArtifactEntries = new Set([
  artifactMarker,
  'screenshots',
  'videos',
  'runtime',
  'server.log',
  'summary.json',
])
if (fs.existsSync(outDir)) {
  const entries = fs.readdirSync(outDir)
  const foreign = entries.filter((entry) => !ownedArtifactEntries.has(entry))
  if ((entries.length > 0 && !entries.includes(artifactMarker)) || foreign.length > 0) {
    const visible = foreign.length > 0 ? foreign : entries
    throw new Error(
      `Refusing to clean ${outDir}: it contains files not created by this demo (${visible.join(', ')})`,
    )
  }
  for (const entry of entries) {
    fs.rmSync(path.join(outDir, entry), { recursive: true, force: true })
  }
}
fs.mkdirSync(screenshotsDir, { recursive: true })
fs.mkdirSync(videosDir, { recursive: true })
fs.mkdirSync(runtimeDir, { recursive: true })
fs.writeFileSync(path.join(outDir, artifactMarker), 'created by demo/run-demo.mjs\n')

const port = await freePort()
const baseUrl = `http://127.0.0.1:${port}`
const configPath = path.join(runtimeDir, 'config.toml')
const dbPath = path.join(runtimeDir, 'data', 'freeapi.db')
const staticDir = path.resolve(process.env.FREELLMAPI_STATIC_DIR || path.join(root, 'client', 'dist'))
if (!fs.existsSync(path.join(staticDir, 'index.html'))) {
  throw new Error(`Built dashboard not found at ${staticDir}. Run npm run build:client first.`)
}
fs.writeFileSync(configPath, `[server]
port = ${port}
bind_address = "127.0.0.1"
static_dir = ${quoteToml(staticDir)}

[logging]
enabled = true
level = "info"

[database]
path = ${quoteToml(dbPath)}
`)

const binary = serverBinary()
const serverLogPath = path.join(outDir, 'server.log')
const serverLog = fs.createWriteStream(serverLogPath)
const env = { ...process.env, FREELLMAPI_CONFIG: configPath }
for (const key of [
  'GOOGLE_API_KEY',
  'MISTRAL_API_KEY',
  'OPENROUTER_API_KEY',
  'KILO_API_KEY',
  'POLLINATIONS_API_KEY',
  'LLM7_API_KEY',
]) {
  delete env[key]
}

logStep(`starting ${binary} on ${baseUrl}`)
const serverProcess = spawn(binary, [], { cwd: runtimeDir, env, stdio: ['ignore', 'pipe', 'pipe'] })
serverProcess.stdout.pipe(serverLog)
serverProcess.stderr.pipe(serverLog)

let browser
let context
let page
let apiKey = ''
const summary = {
  baseUrl,
  binary,
  liveChat,
  checks: [],
  artifacts: {
    screenshots: path.relative(root, screenshotsDir),
    videos: path.relative(root, videosDir),
    serverLog: path.relative(root, path.join(outDir, 'server.log')),
  },
}
let errorMessage = null

try {
  await waitFor(async () => {
    const response = await fetch(`${baseUrl}/api/ping`).catch(() => null)
    return response?.ok ? true : null
  }, 'server startup')
  summary.checks.push('server startup')

  logStep('waiting for the initial model sync')
  const syncResult = await waitForLog(
    serverLogPath,
    /\[ModelSync\] Initial sync (done|failed)/,
    'initial model sync',
    initialSyncTimeoutMs,
  )
  if (syncResult?.[1] !== 'done') throw new Error('Initial model sync failed; inspect server.log')
  summary.checks.push('initial model sync')

  logStep('waiting for initial metadata ingestion')
  await waitForLog(
    serverLogPath,
    /\[ModelMetadata\] Initial refresh done/,
    'initial metadata ingestion',
    initialSyncTimeoutMs,
  )
  summary.checks.push('initial metadata ingestion')

  browser = await chromium.launch({ headless: process.env.DEMO_HEADED !== '1' })
  context = await browser.newContext({
    locale: 'en-US',
    viewport: { width: 1280, height: 800 },
    recordVideo: { dir: videosDir, size: { width: 1280, height: 800 } },
  })
  page = await context.newPage()
  page.setDefaultTimeout(15_000)

  logStep('creating the owner account')
  await page.goto(baseUrl)
  await page.locator('#auth-username').waitFor()
  await page.locator('#auth-username').fill('demo.admin')
  await page.locator('#auth-password').fill('demo-password-123')
  await page.locator('#auth-confirm').fill('demo-password-123')
  await page.getByRole('button', { name: 'Create account' }).click()
  summary.checks.push('owner account creation')

  logStep('opening the guided setup')
  await page.getByRole('button', { name: 'Get Started' }).waitFor()
  await screenshot(page, '01-setup-welcome.png')
  await page.getByRole('button', { name: 'Get Started' }).click()

  logStep('enabling the anonymous Kilo provider')
  await page.getByText('Add Provider Keys').waitFor()
  await screenshot(page, '02-add-provider.png')
  await page.getByRole('combobox').selectOption('kilo')
  await page.getByRole('button', { name: 'Enable Provider' }).click()
  await page.getByText(/Added provider/).first().waitFor({ timeout: timeoutMs })
  summary.checks.push('anonymous provider enablement')
  await screenshot(page, '03-provider-enabled.png')
  await page.getByRole('button', { name: 'Continue' }).click()

  logStep('creating a unified API key')
  await page.getByText('Your Unified API Key').waitFor()
  await page.getByRole('button', { name: 'Create key' }).click()
  // Keep the one-time key out of screenshots and the recorded video.
  await page.addStyleTag({ content: '[data-slot="dialog-popup"] code { color: transparent !important; background: #555; text-shadow: none; }' })
  await page.locator('#api-key-name').fill('playwright-demo')
  await page.locator('[data-slot="dialog-popup"]').getByRole('button', { name: 'Create key' }).click()
  const secret = page.locator('[data-slot="dialog-popup"] code').first()
  await secret.waitFor()
  apiKey = (await secret.textContent())?.trim() || ''
  if (!apiKey) throw new Error('The unified API key was not shown')
  summary.checks.push('unified API key creation')
  await screenshot(page, '04-unified-key.png')
  await page.getByRole('button', { name: 'Done' }).click()
  await page.getByRole('button', { name: 'Continue' }).click()

  logStep('finishing setup and opening the playground')
  await page.getByText('Setup Complete').waitFor()
  await screenshot(page, '05-setup-complete.png')
  await page.getByRole('button', { name: 'Open Playground' }).click()
  await page.getByText('Send a message to get started.').waitFor()
  summary.checks.push('playground navigation')

  logStep('verifying the authenticated OpenAI-compatible model list')
  const models = await waitForModels(baseUrl, apiKey)
  if (models[0]?.id !== 'auto') throw new Error('The virtual auto model is missing from /v1/models')
  summary.modelCount = models.length
  summary.checks.push(`authenticated /v1/models (${models.length} models)`)

  if (liveChat) {
    logStep('running the optional live chat probe through the playground')
    await page.getByPlaceholder(/Type a message/).fill('Reply with exactly: DEMO_OK')
    await page.getByRole('button', { name: 'Send' }).click()
    await page.getByText(/DEMO_OK/).first().waitFor({ timeout: 120_000 })
    summary.checks.push('live chat probe')
    await screenshot(page, '06-playground-chat.png')
  } else {
    await screenshot(page, '06-playground.png')
    summary.skipped = ['live chat probe; set DEMO_LIVE_CHAT=1 to enable it']
  }

  logStep('demo completed successfully')
} catch (error) {
  errorMessage = error instanceof Error ? error.message : String(error)
  if (page && !page.isClosed()) {
    await screenshot(page, '99-error.png').catch(() => {})
  }
  process.exitCode = 1
} finally {
  summary.success = errorMessage === null
  if (errorMessage) summary.error = errorMessage
  if (context) await context.close().catch(() => {})
  if (browser) await browser.close().catch(() => {})
  serverProcess.kill('SIGTERM')
  await waitForProcessExit(serverProcess)
  serverLog.end()
  fs.writeFileSync(path.join(outDir, 'summary.json'), `${JSON.stringify(summary, null, 2)}\n`)
}

if (errorMessage) {
  console.error(`[demo] failed: ${errorMessage}`)
}
console.log(`[demo] artifacts: ${outDir}`)
