import assert from 'node:assert/strict'
import { afterEach, beforeEach, describe, it } from 'node:test'

import {
  AI_PRESET_GEMINI,
  AI_PRESET_OLLAMA,
  AI_PRESET_OPENAI,
  aiChatCompletion,
  aiListModels,
  aiReachabilityTip,
  aiSameOriginProxyBase,
} from '../src/utils/aiClient.js'

const PAGE = 'http://localhost:5173'
const OLLAMA = 'http://localhost:11434/v1'
const savedFetch = globalThis.fetch
const savedWindow = globalThis.window
let requests

const answer = (status, type, body) => new Response(body, { status, headers: { 'content-type': type } })
const chatAnswer = () => answer(200, 'application/json',
  JSON.stringify({ choices: [{ message: { role: 'assistant', content: 'hi' } }] }))

/** The page's own server answers with *own*, every other one like an AI server. */
function serve(own) {
  globalThis.fetch = async (url, init) => {
    requests.push([String(url), init.headers.Authorization || ''])
    if (String(url).startsWith(PAGE)) return own()
    return String(url).endsWith('/models')
      ? answer(200, 'application/json', '{"data":[{"id":"m"}]}')
      : chatAnswer()
  }
}

const ask = opts => aiChatCompletion({ messages: [{ role: 'user', content: 'q' }], model: 'm', ...opts })

describe('AI calls through the proxy of the page', () => {
  beforeEach(() => {
    requests = []
    globalThis.window = { location: new URL(PAGE) }
  })
  afterEach(() => {
    globalThis.fetch = savedFetch
    if (savedWindow === undefined) delete globalThis.window
    else globalThis.window = savedWindow
  })

  it('uses the proxy only for the server it forwards to', () => {
    const base = aiSameOriginProxyBase
    assert.equal(base(AI_PRESET_OPENAI, 'https://api.openai.com/v1'), `${PAGE}/proxy/openai/v1`)
    assert.equal(base(AI_PRESET_GEMINI, 'https://generativelanguage.googleapis.com/v1beta/openai'),
      `${PAGE}/proxy/gemini/v1beta/openai`)
    assert.equal(base(AI_PRESET_OLLAMA, OLLAMA), `${PAGE}/ollama/v1`)
    assert.equal(base(AI_PRESET_OLLAMA, 'http://127.0.0.1:11434/v1'), `${PAGE}/ollama/v1`)
    assert.equal(base(AI_PRESET_OPENAI, 'https://llm.mycompany.example/v1'), null)
    assert.equal(base(AI_PRESET_GEMINI, 'https://api.openai.com/v1'), null)
    assert.equal(base(AI_PRESET_OLLAMA, 'http://192.168.1.50:11434/v1'), null)
    assert.equal(base(AI_PRESET_OLLAMA, 'http://localhost:8080/v1'), null)
  })

  it('sends the key of a company server to that server only', async () => {
    serve(chatAnswer)
    const opts = { preset: AI_PRESET_OPENAI, baseUrl: 'https://llm.mycompany.example/v1', apiKey: 'company-key' }
    await ask(opts)
    await aiListModels(opts.baseUrl, opts)
    assert.deepEqual(requests, [
      ['https://llm.mycompany.example/v1/chat/completions', 'Bearer company-key'],
      ['https://llm.mycompany.example/v1/models', 'Bearer company-key'],
    ])
    assert.doesNotMatch(aiReachabilityTip(opts.baseUrl), /npm run/)
  })

  it('goes to the set address when the page comes from a plain web server', async () => {
    const plain = [
      () => answer(404, 'text/html', '<html></html>'),
      () => answer(501, 'text/html;charset=utf-8', '<html></html>'),
      () => answer(405, 'text/plain', 'Method Not Allowed'),
      () => answer(200, 'text/html', '<html></html>'),
    ]
    for (const own of plain) {
      requests = []
      serve(own)
      const opts = { preset: AI_PRESET_OLLAMA, baseUrl: OLLAMA }
      assert.equal((await ask(opts)).content, 'hi')
      assert.deepEqual(await aiListModels(OLLAMA, opts), ['m'])
      assert.deepEqual(requests.map(r => r[0]), [
        `${PAGE}/ollama/v1/chat/completions`, `${OLLAMA}/chat/completions`,
        `${PAGE}/ollama/v1/models`, `${OLLAMA}/models`,
      ])
    }
  })

  it('reports an error of the AI server behind the proxy', async () => {
    serve(() => answer(404, 'application/json', '{"error":{"message":"model not found"}}'))
    await assert.rejects(ask({ preset: AI_PRESET_OLLAMA, baseUrl: OLLAMA }), /404.*model not found/)
    assert.equal(requests.length, 1)
  })
})
