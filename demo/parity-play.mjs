import assert from 'node:assert/strict'
import { expect } from '@playwright/test'

const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='
const picture = { name: 'sample.png', mimeType: 'image/png', buffer: Buffer.from(png, 'base64') }
const audio = { name: 'sample.wav', mimeType: 'audio/wav', buffer: Buffer.from('UklGRiYAAABXQVZFZm10IBAAAAABAAEAQB8AAIA+AAACABAAZGF0YQIAAAAAAA==', 'base64') }
const button = (page, name) => page.getByRole('button', { name, exact: true })
const label = (page, name) => page.getByLabel(name, { exact: true })
const mobile = async page => {
  await page.setViewportSize({ width: 320, height: 760 })
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), 'Mobile overflow')
  await page.setViewportSize({ width: 1280, height: 800 })
}

async function chat(page) {
  const requests = []
  const delta = data => 'data: ' + JSON.stringify({ choices: [{ index: 0, delta: data }] }) + '\r\n\r\n'
  const headers = { 'X-Routed-Via': 'groq/org/demo', 'X-Fallback-Attempts': '2' }
  const stream = body => ({ contentType: 'text/event-stream', headers, body })
  const parallel = ['calendar', 'weather'].map(name => ({
    type: 'function', id: 'call_' + name, thought_signature: 'signature_' + name,
    function: { name, arguments: '{}' },
  }))
  const responses = [
    stream(delta({ content: 'Hello ' }) + delta({ content: '🪐' }) + 'data: [DONE]\n\n'),
    stream(delta({ tool_calls: [{ index: 0, type: 'function', id: 'call_1', function: { name: 'get_time', arguments: '{' } }] })
      + delta({ tool_calls: [{ index: 0, function: { arguments: '}' } }] }) + 'data: [DONE]'),
    { json: { choices: [{ message: { content: 'It is noon.' } }], _routed_via: { platform: 'custom:1', model: 'beta' } } },
    stream(delta({ content: 'partial' })),
    { status: 502, json: { error: { upstream_status: 429, message: 'Slow down' } } },
    stream(parallel.map(call => delta({ tool_calls: [call] })).join('') + 'data: [DONE]\n\n'),
    stream(delta({ content: 'Sunny on Monday.' }) + 'data: [DONE]\n\n'),
  ]
  await page.route('**/api/providers', route => route.fulfill({ json: [{ id: 1, name: 'Test provider' }] }))
  await page.route('**/api/fallback', route => route.fulfill({ json: [
    { platform: 'groq', modelDbId: 1, modelId: 'org/demo', enabled: true },
    { platform: 'groq', modelDbId: 2, modelId: 'disabled', enabled: false },
    { platform: 'custom:1', modelDbId: 3, modelId: 'alpha', enabled: true },
    { platform: 'custom:1', modelDbId: 4, modelId: 'beta', enabled: true },
  ] }))
  await page.route('**/v1/chat/completions', route => {
    requests.push(route.request().postDataJSON())
    return route.fulfill(responses.shift())
  })
  await page.goto('/playground')
  const prompt = page.getByPlaceholder(/Type a message/)
  const upload = page.locator('input[type=file]')
  await upload.setInputFiles({ name: 'test.pdf', mimeType: 'application/pdf', buffer: Buffer.from('pdf') })
  await expect(page.getByRole('alert')).toContainText('not supported')
  const doc = { name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('Notes') }
  await upload.setInputFiles({ ...doc, buffer: Buffer.alloc(1024 * 1024 + 1) })
  await expect(page.getByRole('alert')).toContainText('larger than 1 MB')
  await upload.setInputFiles(doc)
  await button(page, 'Remove notes.txt').click()
  await upload.setInputFiles([doc, picture, audio])
  await button(page, 'Remove sample.wav').waitFor()
  await prompt.fill('Inspect')
  await prompt.press('Shift+Enter')
  await prompt.press('Enter')
  await expect(page.getByRole('log')).toContainText('Hello 🪐')
  await expect(page.getByRole('log')).toContainText('2 fallbacks')
  await expect(page.getByRole('log')).toContainText('groq/org/demo')
  assert.deepEqual(requests[0], { stream: true, messages: [{ role: 'user', content: [
    { type: 'text', text: 'Inspect\n\n--- notes.txt ---\nNotes' },
    { type: 'image_url', image_url: { url: 'data:image/png;base64,' + png } },
    { type: 'input_audio', input_audio: { data: audio.buffer.toString('base64'), format: 'wav' } },
  ] }] })

  await label(page, 'Provider').selectOption('groq')
  await expect(label(page, 'Model')).toHaveValue('org/demo')
  await label(page, 'Provider').selectOption({ label: 'Test provider' })
  await prompt.fill('Time?')
  await expect(button(page, 'Send')).toBeDisabled()
  await label(page, 'Model').selectOption('beta')
  await page.locator('summary').filter({ hasText: 'Chat settings' }).click()
  await page.locator('#tools').fill('bad json')
  await expect(button(page, 'Send')).toBeDisabled()
  await page.locator('#tools').clear()
  await button(page, 'Insert example').click()
  await label(page, 'Tool choice').selectOption('fn:get_time')
  await label(page, 'Temperature').fill('0')
  await label(page, 'Maximum output tokens').fill('120')
  await label(page, 'System prompt').fill('Be brief.')
  await mobile(page)
  await button(page, 'Send').click()
  await label(page, 'Result for get_time (call_1)').fill('12:00')
  assert.equal(requests[1].provider, 'custom:1')
  assert.equal(requests[1].model, 'beta')
  assert.equal(requests[1].temperature, 0)
  assert.equal(requests[1].max_tokens, 120)
  assert.deepEqual(requests[1].messages[0], { role: 'system', content: 'Be brief.' })
  assert.equal(requests[1].messages[2].content, 'Hello 🪐')
  assert.equal(requests[1].tool_choice.function.name, 'get_time')
  await label(page, 'Stream response').uncheck()
  await label(page, 'Tool choice').selectOption('auto')
  await button(page, 'Send results').click()
  await expect(page.getByRole('log')).toContainText('It is noon.')
  assert.equal(requests[2].stream, false)
  assert.equal(requests[2].messages.at(-2).tool_calls[0].function.arguments, '{}')
  assert.deepEqual(requests[2].messages.at(-1), { role: 'tool', content: '12:00', tool_call_id: 'call_1' })
  await button(page, 'Clear').click()
  await label(page, 'Stream response').check()
  await prompt.fill('Incomplete')
  await button(page, 'Send').click()
  await expect(page.getByRole('log')).toContainText('partial')
  await expect(page.getByRole('alert')).toContainText('ended before')
  await prompt.fill('Retry')
  await button(page, 'Send').click()
  await expect(page.getByRole('log')).toContainText('HTTP 429: Slow down')
  assert(!JSON.stringify(requests[4]).includes('partial'))

  // Google can stream each complete function call in its own event, without an index.
  await button(page, 'Clear').click()
  await page.locator('#tools').fill(JSON.stringify(parallel.map(call => ({
    type: 'function', function: { name: call.function.name },
  }))))
  await prompt.fill('Weather on my next free day?')
  await button(page, 'Send').click()
  await label(page, 'Result for calendar (call_calendar)').fill('Monday')
  await label(page, 'Result for weather (call_weather)').fill('Sunny')
  await button(page, 'Send results').click()
  await expect(page.getByRole('log')).toContainText('Sunny on Monday.')
  assert.deepEqual(requests.at(-1).messages.slice(-3), [
    { role: 'assistant', content: null, tool_calls: parallel },
    { role: 'tool', content: 'Monday', tool_call_id: 'call_calendar' },
    { role: 'tool', content: 'Sunny', tool_call_id: 'call_weather' },
  ])

  // Playwright's route.fulfill buffers the entire body. Simulate a still-open
  // fetch stream with a split UTF-8 character and verify rendering before EOF.
  await page.evaluate(() => {
    const fetch = window.fetch
    window.fetch = async (url, options) => {
      if (!String(url).endsWith('/v1/chat/completions')) return fetch(url, options)
      const payload = 'data: ' + JSON.stringify({ choices: [{ delta: { content: 'Split 🌐' } }] }) + '\n\n'
      const bytes = new TextEncoder().encode(payload)
      return new Response(new ReadableStream({
        start(controller) {
          for (const byte of bytes) controller.enqueue(Uint8Array.of(byte))
          options.signal.addEventListener('abort', () => controller.error(options.signal.reason))
        },
      }), { headers: { 'Content-Type': 'text/event-stream' } })
    }
  })
  await prompt.fill('Stream')
  await button(page, 'Send').click()
  await expect(page.getByRole('log')).toContainText('Split 🌐')
  await prompt.fill('Next draft')
  await button(page, 'Stop').click()
  await expect(page.getByRole('log')).toContainText('Stopped')
  await button(page, 'Clear').click()
  await expect(prompt).toHaveValue('Next draft')
  await button(page, 'ES').click()
  await expect(label(page, 'Transmitir respuesta en tiempo real')).toBeChecked()
  await expect(button(page, 'Enviar')).toBeEnabled()
  await button(page, 'EN').click()
}

export async function run(page) {
  await chat(page)
  await media(page)
}

async function media(page) {
  const tab = name => page.getByRole('tab', { name, exact: true }).click()
  const submit = page.locator('#media-panel button[type=submit]').first()
  await page.goto('/media')
  await expect(page.getByTestId('media-unavailable')).toContainText('speech')
  await expect(button(page, 'Generate')).toHaveCount(0)
  await tab('Declared models')
  await page.getByText('No models declared yet.').waitFor()
  await mobile(page)
  // Actual SQLite declarations and /v1/models capability filter. No upstream key.
  await label(page, 'Provider (e.g. groq or custom:1)').fill('groq')
  await label(page, 'Model id').fill('test-voice')
  await button(page, 'Declare').click()
  await page.getByText('test-voice', { exact: true }).waitFor()
  await button(page, 'Edit').click()
  await label(page, 'Priority').fill('5')
  await button(page, 'Save').click()
  await page.getByText(/speech · Priority 5/).waitFor()
  for (const operation of ['transcription', 'translation']) {
    await label(page, 'Model id').fill('test-' + operation)
    await label(page, 'Operation').selectOption(operation)
    await button(page, 'Declare').click()
    await page.getByText('test-' + operation, { exact: true }).waitFor()
  }
  await tab('Speech')
  await expect(label(page, 'Model')).toHaveValue('test-voice')
  const sent = {}
  await page.route('**/v1/audio/*', route => {
    const req = route.request()
    const action = req.url().split('/').pop()
    sent[action] = req.postData()
    if (action === 'speech') return route.fulfill({ contentType: 'audio/wav', body: audio.buffer })
    return route.fulfill({ json: { text: action === 'translations' ? 'English' : 'Español' } })
  })
  await label(page, 'Text to speak').fill('Hello.')
  await label(page, 'Voice').fill('voice-one')
  await label(page, 'Audio format').selectOption('wav')
  await submit.click()
  await expect(page.locator('audio')).toHaveAttribute('src', /^blob:/)
  assert.deepEqual(JSON.parse(sent.speech), { model: 'test-voice', input: 'Hello.', voice: 'voice-one', response_format: 'wav' })
  await tab('Transcription')
  await expect(button(page, 'Transcribe')).toBeDisabled()
  await label(page, 'Audio file').setInputFiles(audio)
  await submit.click()
  await page.locator('.bubble').getByText('Español').waitFor()
  assert.match(sent.transcriptions, /name="model"\r\n\r\ntest-transcription/)
  assert.match(sent.transcriptions, /name="file"; filename="sample.wav"/)
  await label(page, 'Translate').check()
  await expect(label(page, 'Model')).toHaveValue('test-translation')
  await label(page, 'Audio file').setInputFiles(audio)
  await submit.click()
  await page.locator('.bubble').getByText('English').waitFor()
  assert.match(sent.translations, /test-translation/)
  await tab('Declared models')
  await page.getByText('test-voice', { exact: true }).locator('..').getByRole('button', { name: 'Remove' }).click()
  await expect(page.getByText('test-voice', { exact: true })).toHaveCount(0)
  await tab('Speech')
  await expect(page.getByTestId('media-unavailable')).toContainText('speech')

  await page.route('**/v1/models?capability=*', route => {
    const cap = new URL(route.request().url()).searchParams.get('capability')
    return route.fulfill({ json: { object: 'list', data: [{ id: cap + '-1', owned_by: 'custom:1' }] } })
  })
  await page.route('**/v1/images/*', route => {
    sent[route.request().url().split('/').pop()] = route.request().postData()
    return route.fulfill({ json: { data: [{ b64_json: png }] } })
  })
  await tab('Images')
  await label(page, 'Describe the image').fill('A blue moon')
  await submit.click()
  await expect(page.getByAltText('Generated image')).toHaveAttribute('src', 'data:image/png;base64,' + png)
  assert.deepEqual(JSON.parse(sent.generations), { model: 'image_generation-1', prompt: 'A blue moon' })
  await button(page, 'Edit').click()
  await expect(label(page, 'Model')).toHaveValue('image_edit-1')
  await expect(submit).toBeDisabled()
  await label(page, 'Source image').setInputFiles(picture)
  await submit.click()
  await page.getByAltText('Generated image').waitFor()
  assert.match(sent.edits, /name="image"; filename="sample.png"/)
  assert.match(sent.edits, /name="prompt"\r\n\r\nA blue moon/)
  assert.match(sent.edits, /name="model"\r\n\r\nimage_edit-1/)
  await page.route('**/v1/embeddings', route => {
    sent.embeddings = route.request().postDataJSON()
    return route.fulfill({ json: { data: [{ embedding: [0.25, 0.75] }, { embedding: [0.75, 0.25] }] } })
  })
  await tab('Embeddings')
  await label(page, 'One input per line').fill(' a \n\nb')
  await submit.click()
  await page.getByText('2 vectors, dimension 2').waitFor()
  assert.deepEqual(sent.embeddings, { model: 'embeddings-1', input: ['a', 'b'] })

  const operations = []
  const keys = []
  await page.route('**/v1/videos**', route => {
    const req = route.request()
    const path = new URL(req.url()).pathname
    operations.push(req.method() + ' ' + path)
    if (path.endsWith('/content')) return route.fulfill({ contentType: 'video/mp4', body: Buffer.from('mock') })
    if (req.method() === 'POST') {
      sent.video = req.postDataJSON()
      keys.push(req.headers()['idempotency-key'])
      if (keys.length === 1) return route.fulfill({ status: 503, json: { error: { message: 'Busy' } } })
      return route.fulfill({ json: { id: 'video_' + keys.length, status: 'queued' } })
    }
    const id = path.split('/').pop()
    if (req.method() === 'DELETE') return route.fulfill({ json: { id, status: id === 'video_2' ? 'deleted' : 'cancelled', deleted: true } })
    return route.fulfill({ json: { id, status: 'completed' } })
  })
  await tab('Video')
  await label(page, 'Describe the video').fill('Waves')
  await submit.click()
  await page.getByText('Busy', { exact: true }).waitFor()
  await submit.click()
  await expect(page.locator('#media-panel [role=status]')).toContainText('queued')
  assert.match(keys[0], /^[a-f\d-]{36}$/)
  assert.equal(keys[0], keys[1])
  assert.deepEqual(sent.video, { model: 'video_generation-1', prompt: 'Waves' })
  await mobile(page)
  await expect(page.locator('video')).toHaveAttribute('src', '/v1/videos/video_2/content', { timeout: 6500 })
  await expect.poll(() => operations).toContain('GET /v1/videos/video_2/content')
  await button(page, 'Cancel or delete').click()
  await expect(page.locator('#media-panel [role=status]')).toContainText('deleted')
  await submit.click()
  await expect(page.locator('#media-panel [role=status]')).toContainText('queued')
  assert.notEqual(keys[1], keys[2])
  await button(page, 'Cancel or delete').click()
  await expect(page.locator('#media-panel [role=status]')).toContainText('cancelled')
  assert(operations.includes('DELETE /v1/videos/video_3'))
  await label(page, 'Video job ID').fill('video_prior')
  await button(page, 'Check status').click()
  await expect(page.locator('video')).toHaveAttribute('src', '/v1/videos/video_prior/content')
  await button(page, 'ES').click()
  await expect(button(page, 'Cancelar o eliminar')).toBeVisible()
  await page.getByRole('tab', { name: 'Vídeo' }).press('ArrowRight')
  await expect(page.getByRole('tab', { name: 'Modelos declarados' })).toHaveAttribute('aria-selected', 'true')
  await mobile(page)
}
