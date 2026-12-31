/** What the AI client sends to a server, and what it makes of its errors. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'

import {
  AI_API_KEY_REQUIRED,
  aiChatCompletion,
  aiTestConnection,
  migrateAiSettings,
  normalizeAiBaseUrl,
  parseAiSettingsJson,
} from '../src/utils/aiClient.js'

const LAN = 'http://192.168.1.5:11434/v1'
const savedFetch = globalThis.fetch

/** Stands in for the server; *refuse* returns [status, error text] or null. */
function serve(refuse = () => null) {
  const srv = { bodies: [], urls: [] }
  const answer = (status, body) => new Response(body, {
    status, headers: { 'content-type': 'application/json' },
  })
  globalThis.fetch = async (url, init) => {
    srv.urls.push(String(url))
    if (init.method === 'GET') return answer(200, '{"data":[{"id":"m"}]}')
    const body = JSON.parse(init.body)
    srv.bodies.push(body)
    const err = refuse(body)
    if (err) return answer(...err)
    return answer(200, '{"choices":[{"message":{"role":"assistant","content":"done"}}]}')
  }
  return srv
}

function reasoningModel(body) {
  if (!('max_tokens' in body)) return null
  return [400, JSON.stringify({ error: {
    message: "Unsupported parameter: 'max_tokens' is not supported with this model. "
      + "Use 'max_completion_tokens' instead.",
    type: 'invalid_request_error',
    param: 'max_tokens',
    code: 'unsupported_parameter',
  } })]
}

const ask = opts => aiChatCompletion({ query: 'q', baseUrl: LAN, model: 'm', ...opts })
const probe = opts => aiTestConnection({ baseUrl: LAN, model: 'm', ...opts })

describe('AI requests and provider errors', () => {
  afterEach(() => {
    globalThis.fetch = savedFetch
  })

  it('repeats a request without max_tokens for a model that refuses it', async () => {
    const srv = serve(reasoningModel)
    assert.equal((await ask({ apiKey: 'k', maxTokens: 500 })).content, 'done')
    assert.deepEqual(srv.bodies.map(b => 'max_tokens' in b), [true, false])

    srv.bodies.length = 0
    assert.match(await probe({ apiKey: 'k' }), /Connected/)
    // Both probes, the chat and the tools, are repeated without the limit.
    assert.deepEqual(
      srv.bodies.map(b => ['max_tokens' in b, 'tools' in b]),
      [[true, false], [false, false], [true, true], [false, true]],
    )
  })

  it('gets along with a model that refuses max_tokens and tools', async () => {
    const srv = serve(body => ('tools' in body
      ? [400, '{"error":"m does not support tools"}']
      : reasoningModel(body)))
    const turn = await ask({
      apiKey: 'k', maxTokens: 500, tools: [{ type: 'function', function: { name: 't' } }],
    })
    assert.equal(turn.content, 'done')
    assert.equal(srv.bodies.length, 3)
  })

  it('does not repeat a request after another 400', async () => {
    const srv = serve(() => [400, '{"error":"unknown model"}'])
    await assert.rejects(ask({ apiKey: 'k', maxTokens: 9 }), /HTTP 400: unknown model/)
    assert.equal(srv.bodies.length, 1)
  })

  it('shows a long provider error', async () => {
    const message = `You exceeded your current quota. ${'See the rate limits. '.repeat(40)}`
    const body = JSON.stringify([{ error: { code: 429, message, status: 'RESOURCE_EXHAUSTED' } }], null, 2)
    serve(() => [429, body])
    for (const call of [ask, probe]) {
      await assert.rejects(call({ apiKey: 'k' }), (err) => {
        assert.match(err.message, /HTTP 429: You exceeded your current quota\./)
        assert.ok(err.message.length < 900)
        return true
      })
    }
  })

  it('needs no key in the LAN when authentication is None', async () => {
    const srv = serve()
    for (const opts of [{ preset: 'ollama' }, { preset: 'custom', authMode: 'none' }]) {
      assert.equal((await ask(opts)).content, 'done')
      assert.match(await probe(opts), /Connected/)
    }
    srv.bodies.length = 0
    for (const authMode of ['', 'api_key', 'browser']) {
      const opts = { preset: 'openai', authMode }
      await assert.rejects(ask(opts), { message: AI_API_KEY_REQUIRED })
      await assert.rejects(probe(opts), { message: AI_API_KEY_REQUIRED })
    }
    assert.deepEqual(srv.bodies, [])
  })

  it('passes the chosen authentication on from the panel and the settings', () => {
    for (const [file, call] of [
      ['AiAssistantPanel.vue', 'aiChatCompletion({'],
      ['SettingsDialog.vue', 'await aiTestConnection({'],
    ]) {
      const src = readFileSync(new URL(`../src/components/${file}`, import.meta.url), 'utf8')
      const at = src.indexOf(call)
      assert.ok(at > 0, file)
      assert.match(src.slice(at, at + 700), /authMode: active\.authMode/, file)
    }
  })

  it('keeps a chat URL below /api (Open WebUI)', async () => {
    const url = 'http://localhost:3000/api/chat/completions'
    const root = 'http://localhost:3000/api'
    assert.equal(normalizeAiBaseUrl(url), root)
    // Stored settings are normalized again when they are used.
    const imported = parseAiSettingsJson({ preset: 'custom', base_url: url })
    assert.equal(normalizeAiBaseUrl(imported.presets.custom.baseUrl), root)
    const migrated = migrateAiSettings({ ollamaUrl: url })
    assert.equal(normalizeAiBaseUrl(migrated.aiPresets.ollama.baseUrl), root)
    assert.equal(
      parseAiSettingsJson({ preset: 'custom', base_url: 'http://h:1/v1/' }).presets.custom.baseUrl,
      'http://h:1/v1',
    )
    const srv = serve()
    await probe({ baseUrl: url })
    assert.deepEqual([...new Set(srv.urls)], [`${root}/models`, url])
  })
})
