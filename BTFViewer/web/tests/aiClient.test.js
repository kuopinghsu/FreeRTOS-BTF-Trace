import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import {
  AI_PRESET_API_KEY_ENV,
  AI_PRESET_CUSTOM,
  AI_PRESET_GEMINI,
  AI_PRESET_OLLAMA,
  AI_PRESET_OPENAI,
  aiPresetApiKeyEnv,
  AI_TEMPLATE_QUESTIONS,
  AI_TEMPLATE_MENU_GROUPS,
  AI_DEFAULT_TEMPLATE_ORDER,
  AI_START_INVESTIGATION_ID,
  AI_TEMPLATE_MRU_MAX,
  recordAiTemplateUse,
  sanitizeRecentAiTemplates,
  sanitizeAiTemplateUsage,
  suggestPrimaryAiTemplate,
  visibleAiTemplates,
  DEFAULT_AI_BASE_URL,
  DEFAULT_AI_PRESET,
  aiJumpAnnotationNote,
  aiReachabilityTip,
  aiSameOriginProxyBase,
  applyAiPreset,
  aiAuthStatus,
  aiPresetSignInUrl,
  buildAiSettingsJson,
  buildAiSystemPrompt,
  compareSectionPrompt,
  defaultAiAuthMode,
  formatAiHttpError,
  summarizeAiHttpErrorDetail,
  isLocalAiHost,
  matchModelName,
  migrateAiSettings,
  normalizeAiAuthMode,
  normalizeAiBaseUrl,
  normalizeAiPreset,
  parseAiSettingsJson,
  parseAiTlsVerify,
  stripAiSettingsJsonc,
  resolveAiSettings,
  aiTlsTip,
} from '../src/utils/aiClient.js'

describe('AI endpoint helpers', () => {
  it('aiListModels always arms a timeout even with an external signal', () => {
    const src = readFileSync(
      new URL('../src/utils/aiClient.js', import.meta.url),
      'utf8',
    )
    const fn = src.slice(src.indexOf('export async function aiListModels'))
    assert.match(fn, /AbortSignal\.timeout\(timeoutMs\)/)
    assert.match(fn, /AbortSignal\.any\(\[signal, timeoutSignal\]\)/)
  })

  it('normalizeAiBaseUrl targets the OpenAI-compatible root', () => {
    assert.equal(normalizeAiBaseUrl('http://localhost:11434'), 'http://localhost:11434/v1')
    assert.equal(normalizeAiBaseUrl('http://localhost:11434/api'), 'http://localhost:11434/v1')
    assert.equal(
      normalizeAiBaseUrl('https://api.openai.com/v1/chat/completions'),
      'https://api.openai.com/v1',
    )
    assert.equal(normalizeAiBaseUrl(''), DEFAULT_AI_BASE_URL)
  })

  it('normalizes auth modes and reports chip status', () => {
    assert.equal(defaultAiAuthMode(AI_PRESET_OLLAMA), 'none')
    assert.equal(defaultAiAuthMode(AI_PRESET_GEMINI), 'api_key')
    assert.equal(normalizeAiAuthMode('sign-in'), 'browser')
    assert.equal(normalizeAiAuthMode('', { presetId: AI_PRESET_OLLAMA }), 'none')
    const need = aiAuthStatus({
      authMode: 'api_key',
      apiKey: '',
      presetId: AI_PRESET_GEMINI,
      baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
    })
    assert.equal(need.needsAuth, true)
    assert.equal(need.label, 'Needs API key')
    const signed = aiAuthStatus({
      authMode: 'browser', apiKey: 'tok', presetId: AI_PRESET_GEMINI,
    })
    assert.equal(signed.signedIn, true)
    assert.match(aiPresetSignInUrl(AI_PRESET_GEMINI), /aistudio\.google\.com/)
    const patch = parseAiSettingsJson({
      preset: 'gemini',
      base_url: 'https://generativelanguage.googleapis.com/v1beta/openai',
      authMode: 'sign_in',
    })
    assert.equal(patch.presets.gemini.authMode, 'browser')
  })

  it('parses tls_verify / insecure_tls for self-signed gateways', () => {
    assert.equal(parseAiTlsVerify(''), true)
    assert.equal(parseAiTlsVerify('false'), false)
    assert.equal(parseAiTlsVerify(false), false)
    const patch = parseAiSettingsJson({
      preset: 'custom',
      base_url: 'https://gateway.internal/v1',
      tls_verify: false,
    })
    assert.equal(patch.presets.custom.tlsVerify, false)
    const insecure = parseAiSettingsJson({
      preset: 'custom',
      base_url: 'https://gateway.internal/v1',
      insecure_tls: true,
    })
    assert.equal(insecure.presets.custom.tlsVerify, false)
    const active = resolveAiSettings({
      aiPreset: 'custom',
      aiPresets: {
        custom: { baseUrl: 'https://gateway.internal/v1', tlsVerify: false },
      },
    })
    assert.equal(active.tlsVerify, false)
    assert.match(aiTlsTip(active.baseUrl, true), /self-signed/)
    assert.match(aiTlsTip(active.baseUrl, false), /self-signed/)
    assert.match(aiTlsTip(active.baseUrl, false), /Desktop/)
    assert.equal(aiTlsTip('http://localhost:11434/v1', true), '')
  })

  it('formatAiHttpError shows code and vendor message only', () => {
    const gemini503 = `[{
      "error": {
        "code": 503,
        "message": "This model is currently experiencing high demand. Spikes in demand are usually temporary. Please try again later.",
        "status": "UNAVAILABLE"
      }
    }]`
    const text = formatAiHttpError(503, gemini503)
    assert.equal(
      text,
      'HTTP 503: This model is currently experiencing high demand. '
      + 'Spikes in demand are usually temporary. Please try again later.',
    )
    assert.equal(summarizeAiHttpErrorDetail(gemini503).includes('high demand'), true)
    assert.doesNotMatch(text, /generativelanguage/)
    assert.equal(
      formatAiHttpError(404, '{"error":"model \\"foo\\" not found"}'),
      'HTTP 404: model "foo" not found',
    )
    const auth = formatAiHttpError(401, 'unauthorized', '', 'Check authentication.')
    assert.match(auth, /^HTTP 401: unauthorized/)
    assert.match(auth, /Check authentication/)
  })

  it('detects local hosts (no API key required)', () => {
    assert.equal(isLocalAiHost('http://localhost:11434/v1'), true)
    assert.equal(isLocalAiHost('http://127.0.0.1:11434/v1'), true)
    assert.equal(isLocalAiHost('http://0.0.0.0:11434/v1'), true)
    assert.equal(isLocalAiHost('http://[::1]:11434/v1'), true)
    assert.equal(isLocalAiHost('http://host.docker.internal:11434/v1'), true)
    assert.equal(isLocalAiHost('https://generativelanguage.googleapis.com/v1beta/openai'), false)
    assert.equal(isLocalAiHost('http://localhost.example.com/v1'), false)
  })

  it('same-origin proxy is null without a browser window', () => {
    assert.equal(aiSameOriginProxyBase(AI_PRESET_OLLAMA, 'http://localhost:11434/v1'), null)
  })

  it('buildAiSystemPrompt includes reply language', async () => {
    assert.match(buildAiSystemPrompt('English'), /Always write your entire reply in English/)
    assert.match(buildAiSystemPrompt('English'), /MODE: BALANCED/)
    assert.match(
      buildAiSystemPrompt('Japanese (日本語)'),
      /Always write your entire reply in Japanese \(日本語\)/,
    )
    const zh = buildAiSystemPrompt('Traditional Chinese (繁體中文)')
    assert.match(zh, /Traditional Chinese \(繁體中文\)/)
    assert.match(zh, /結論、證據、置信度/)
    const { aiLanguageReminder, withAiLanguageReminder } = await import('../src/utils/aiCase.js')
    const rem = aiLanguageReminder('Traditional Chinese (繁體中文)')
    assert.match(rem, /REPLY LANGUAGE \(mandatory\)/)
    assert.equal(aiLanguageReminder('English'), '')
    assert.match(
      withAiLanguageReminder('Summarize now.', 'Traditional Chinese (繁體中文)'),
      /REPLY LANGUAGE \(mandatory\)/,
    )
  })

  it('compareSectionPrompt focuses Trace Compare on the selected section', () => {
    // Summary / empty keep the base template unchanged.
    assert.equal(compareSectionPrompt('BASE', ''), 'BASE')
    assert.equal(compareSectionPrompt('BASE', 'Summary'), 'BASE')
    assert.equal(compareSectionPrompt('BASE', 'summary'), 'BASE')
    // Any other section appends a scope override naming that section.
    const sync = compareSectionPrompt('BASE', 'Sync')
    assert.match(sync, /^BASE\n\nScope override: analyse ONLY the "Sync" section/)
    assert.match(sync, /do not sweep the other sections\.$/)
    assert.match(compareSectionPrompt('BASE', 'Blocking'), /ONLY the "Blocking" section/)
  })

  it('normalizeAiPreset keeps the known presets', () => {
    assert.equal(normalizeAiPreset(undefined), DEFAULT_AI_PRESET)
    assert.equal(normalizeAiPreset('ollama'), AI_PRESET_OLLAMA)
    assert.equal(normalizeAiPreset('gemini'), AI_PRESET_GEMINI)
    assert.equal(normalizeAiPreset('openai'), AI_PRESET_OPENAI)
    assert.equal(normalizeAiPreset('chatgpt'), AI_PRESET_OPENAI)
    // Unknown vendor names stay as extra presets (Import adds them).
    assert.equal(normalizeAiPreset('deepseek'), 'deepseek')
    assert.equal(normalizeAiPreset('grok'), 'grok')
  })

  it('applyAiPreset fills URL and model', () => {
    const ollama = applyAiPreset(AI_PRESET_OLLAMA)
    assert.equal(ollama.baseUrl, 'http://localhost:11434/v1')
    const gemini = applyAiPreset(AI_PRESET_GEMINI)
    assert.match(gemini.baseUrl, /generativelanguage/)
    assert.equal(gemini.model, 'gemini-flash-lite-latest')
    const openai = applyAiPreset(AI_PRESET_OPENAI)
    assert.equal(openai.baseUrl, 'https://api.openai.com/v1')
    assert.ok(openai.model)
  })

  it('resolveAiSettings reads per-preset values with defaults', () => {
    const cfg = {
      aiPreset: AI_PRESET_GEMINI,
      aiPresets: {
        ollama: { model: 'llama3.2:3b' },
        gemini: { apiKey: 'k' },
      },
    }
    const active = resolveAiSettings(cfg)
    assert.equal(active.preset, AI_PRESET_GEMINI)
    assert.equal(active.apiKey, 'k')
    assert.equal(active.model, 'gemini-flash-lite-latest')
    const other = resolveAiSettings(cfg, AI_PRESET_OLLAMA)
    assert.equal(other.model, 'llama3.2:3b')
    assert.equal(other.apiKey, '')
  })

  it('migrateAiSettings moves pre-preset settings onto presets', () => {
    const patch = migrateAiSettings({
      aiProvider: 'openai_compatible',
      openaiPreset: 'gemini',
      openaiModel: 'gemini-3.6-flash',
      openaiApiKey: 'cloud-key',
      ollamaUrl: 'http://localhost:11434',
    })
    assert.equal(patch.aiPreset, AI_PRESET_GEMINI)
    assert.equal(patch.aiPresets.gemini.model, 'gemini-3.6-flash')
    assert.equal(patch.aiPresets.gemini.apiKey, 'cloud-key')
    assert.equal(patch.aiPresets.ollama.baseUrl, 'http://localhost:11434/v1')
    assert.equal(migrateAiSettings({ aiPreset: AI_PRESET_OLLAMA }), null)
    // A legacy OpenAI setup keeps its fields under the OpenAI preset.
    const legacyOpenai = migrateAiSettings({
      aiProvider: 'openai_compatible',
      openaiPreset: 'openai',
      openaiBaseUrl: 'https://api.openai.com/v1',
      openaiApiKey: 'sk-keep',
    })
    assert.equal(legacyOpenai.aiPreset, AI_PRESET_OPENAI)
    assert.equal(legacyOpenai.aiPresets.openai.apiKey, 'sk-keep')
    // A legacy xAI setup becomes Custom.
    const legacyXai = migrateAiSettings({
      aiProvider: 'openai_compatible',
      openaiPreset: 'xai',
      openaiBaseUrl: 'https://api.x.ai/v1',
    })
    assert.equal(legacyXai.aiPreset, AI_PRESET_CUSTOM)
    assert.equal(legacyXai.aiPresets.custom.baseUrl, 'https://api.x.ai/v1')
  })

  it('parseAiSettingsJson strips whole-line // comments', () => {
    const src = `{
  // auth_mode: none = local (no key); api_key = paste a provider key
  "preset": "gemini",
  "base_url": "https://generativelanguage.googleapis.com/v1beta/openai",
  "auth_mode": "api_key"
}`
    assert.match(src, /\/\/ auth_mode:/)
    const stripped = stripAiSettingsJsonc(src)
    assert.doesNotMatch(stripped, /\/\/ auth_mode:/)
    assert.match(stripped, /https:\/\//)
    const patch = parseAiSettingsJson(src)
    assert.equal(patch.presets.gemini.authMode, 'api_key')
  })

  it('parseAiSettingsJson reads a flat endpoint file', () => {
    const patch = parseAiSettingsJson(JSON.stringify({
      preset: 'gemini',
      base_url: 'https://generativelanguage.googleapis.com/v1beta/openai',
      model: 'gemini-flash-lite-latest',
      api_key: '',
      response_language: 'English',
    }))
    assert.equal(patch.preset, AI_PRESET_GEMINI)
    assert.equal(patch.presets.gemini.model, 'gemini-flash-lite-latest')
    assert.equal(patch.responseLanguage, 'English')
    // An empty key means "fall back to the environment", so nothing is written.
    assert.equal(patch.presets.gemini.apiKey, undefined)
  })

  it('parseAiSettingsJson accepts camelCase, vendor names, and presets maps', () => {
    const openai = parseAiSettingsJson({
      preset: 'openai',
      baseUrl: 'https://api.openai.com',
      model: 'gpt-4o-mini',
      apiKey: 'Bearer sk-test',
    })
    assert.equal(openai.preset, AI_PRESET_OPENAI)
    assert.equal(openai.presets.openai.baseUrl, 'https://api.openai.com/v1')
    assert.equal(openai.presets.openai.apiKey, 'sk-test')

    const xai = parseAiSettingsJson({ preset: 'xai', base_url: 'https://api.x.ai/v1', model: 'grok-2' })
    assert.equal(xai.preset, 'xai')
    assert.equal(xai.presets.xai.model, 'grok-2')
    assert.equal(xai.extraPresets[0].id, 'xai')

    const local = parseAiSettingsJson({ base_url: 'http://localhost:11434' })
    assert.equal(local.preset, AI_PRESET_OLLAMA)
    assert.equal(local.presets.ollama.baseUrl, 'http://localhost:11434/v1')

    const multi = parseAiSettingsJson({
      preset: 'ollama',
      presets: { gemini: { api_key: 'k' }, ollama: { model: 'm' } },
    })
    assert.equal(multi.preset, AI_PRESET_OLLAMA)
    assert.equal(multi.presets.gemini.apiKey, 'k')
    assert.equal(multi.presets.ollama.model, 'm')
  })

  it('parseAiSettingsJson imports checkbox flags when present', () => {
    const patch = parseAiSettingsJson({
      preset: 'ollama',
      model: 'qwen3.5:9b',
      enabled: false,
      context_mode: 'compact',
      redact_task_names: true,
      trace_sensitive: true,
      mcp_log: true,
    })
    assert.equal(patch.aiEnabled, false)
    assert.equal(patch.aiContextMode, 'compact')
    assert.equal(patch.aiRedactTaskNames, true)
    assert.equal(patch.aiTraceSensitive, true)
    // mcp_log is a Desktop-only MCP logfile toggle; Web has no such
    // feature, so it must be silently ignored rather than surfaced.
    assert.equal(patch.aiMcpLog, undefined)
    const skipped = parseAiSettingsJson({ preset: 'ollama', model: 'qwen3.5:9b' })
    assert.equal(skipped.aiEnabled, undefined)
  })

  it('buildAiSettingsJson exports every preset with defaults filled in and keys redacted', () => {
    const doc = buildAiSettingsJson({
      aiPreset: 'gemini',
      aiPresets: {
        gemini: { baseUrl: '', model: 'gemini-flash-lite-latest', apiKey: 'secret', authMode: 'api_key' },
        openai: { baseUrl: '', model: '', apiKey: 'sk-live', authMode: '' },
      },
      aiExtraPresets: [],
      aiResponseLanguage: 'English',
      aiEnabled: true,
      aiRedactTaskNames: true,
      aiTraceSensitive: false,
      aiContextMode: 'compact',
    })
    assert.equal(doc.preset, AI_PRESET_GEMINI)
    assert.equal(doc.response_language, 'English')
    assert.equal(doc.enabled, true)
    assert.equal(doc.redact_task_names, true)
    assert.equal(doc.trace_sensitive, false)
    assert.equal(doc.context_mode, 'compact')
    // Every builtin preset is present, not just the active one.
    assert.deepEqual(
      Object.keys(doc.presets).sort(),
      ['custom', 'gemini', 'ollama', 'openai'],
    )
    assert.equal(doc.presets.gemini.model, 'gemini-flash-lite-latest')
    assert.equal(doc.presets.gemini.auth_mode, 'api_key')
    assert.equal(doc.presets.gemini.api_key, '')
    assert.ok(!JSON.stringify(doc).includes('sk-live'), 'API key must never appear in the export')
    // Untouched presets fall back to their built-in default base URL / model.
    assert.equal(doc.presets.ollama.base_url, 'http://localhost:11434/v1')
    assert.equal(doc.presets.ollama.model, 'qwen3.5:9b')
    assert.equal(doc.presets.ollama.api_key, '')
    assert.equal(doc.presets.custom.base_url, '')
    assert.equal(doc.presets.gemini.label, undefined) // no label for a builtin preset
    // apiKeyEnv is not a secret — always emitted, falling back to each
    // builtin's default even when the user never set one explicitly.
    assert.equal(doc.presets.gemini.api_key_env, 'GEMINI_API_KEY')
    assert.equal(doc.presets.openai.api_key_env, 'OPENAI_API_KEY')
    assert.equal(doc.presets.ollama.api_key_env, 'OLLAMA_API_KEY')
    assert.equal(doc.presets.custom.api_key_env, '')
  })

  it('buildAiSettingsJson api_key_env round-trips through parseAiSettingsJson', () => {
    const doc = buildAiSettingsJson({
      aiPreset: 'openrouter',
      aiPresets: {
        openrouter: {
          baseUrl: 'https://openrouter.ai/api/v1', model: 'openai/gpt-5',
          apiKey: 'or-secret', apiKeyEnv: 'OPENROUTER_API_KEY', authMode: 'api_key',
        },
      },
      aiExtraPresets: [{ id: 'openrouter', label: 'OpenRouter' }],
    })
    assert.equal(doc.presets.openrouter.api_key_env, 'OPENROUTER_API_KEY')
    assert.equal(doc.presets.openrouter.api_key, '')
    assert.ok(!JSON.stringify(doc).includes('or-secret'))

    const patch = parseAiSettingsJson(doc)
    assert.equal(patch.presets.openrouter.apiKeyEnv, 'OPENROUTER_API_KEY')
    assert.equal(patch.presets.openrouter.apiKey, undefined)
  })

  it('buildAiSettingsJson labels extra presets and round-trips through parseAiSettingsJson', () => {
    const doc = buildAiSettingsJson({
      aiPreset: 'xai',
      aiPresets: {
        xai: { baseUrl: 'https://api.x.ai/v1', model: 'grok-2', apiKey: 'secret', authMode: 'api_key' },
      },
      aiExtraPresets: [{ id: 'xai', label: 'xAI' }],
    })
    assert.equal(doc.preset, 'xai')
    assert.equal(doc.presets.xai.label, 'xAI')
    assert.equal(doc.presets.xai.base_url, 'https://api.x.ai/v1')
    assert.equal(doc.presets.xai.model, 'grok-2')
    assert.equal(doc.presets.xai.api_key, '')

    const patch = parseAiSettingsJson(doc)
    assert.equal(patch.preset, 'xai')
    assert.equal(patch.presets.xai.baseUrl, 'https://api.x.ai/v1')
    assert.equal(patch.presets.xai.model, 'grok-2')
    // Redacted key means re-importing leaves the current key unchanged.
    assert.equal(patch.presets.xai.apiKey, undefined)
  })

  it('importing examples/ai/grok.json then exporting keeps grok in the presets object', () => {
    const text = readFileSync(
      new URL('../../examples/ai/grok.json', import.meta.url), 'utf8')
    const patch = parseAiSettingsJson(text)
    // Mirror SettingsDialog.vue's applyAiSettingsPatch merge onto the draft.
    const settings = {
      aiPreset: patch.preset,
      aiPresets: { ...patch.presets },
      aiExtraPresets: patch.extraPresets || [],
      aiResponseLanguage: patch.responseLanguage,
      aiEnabled: patch.aiEnabled,
      aiRedactTaskNames: patch.aiRedactTaskNames,
      aiTraceSensitive: patch.aiTraceSensitive,
      aiContextMode: patch.aiContextMode,
    }
    const doc = buildAiSettingsJson(settings)
    assert.equal(doc.preset, 'grok')
    assert.ok(doc.presets.grok, 'exported presets must include grok')
    assert.equal(doc.presets.grok.base_url, 'https://api.x.ai/v1')
    assert.equal(doc.presets.grok.model, 'grok-4.3')
    assert.equal(doc.presets.grok.label, 'Grok')
  })

  it('parseAiSettingsJson reports unusable files', () => {
    for (const bad of [
      'not json',
      '[]',
      '{"preset": "claude"}',
      '{"model": ""}',
      '{"preset": "custom", "model": "m"}',
      '{"base_url": "ftp://example.com"}',
    ]) {
      assert.throws(() => parseAiSettingsJson(bad), Error, `expected throw for ${bad}`)
    }
  })

  it('ships importable example files', () => {
    for (const [name, preset, auth] of [
      ['gemini', AI_PRESET_GEMINI, 'api_key'],
      ['openai', AI_PRESET_OPENAI, 'api_key'],
      ['ollama', AI_PRESET_OLLAMA, 'none'],
      ['deepseek', 'deepseek', 'api_key'],
      ['grok', 'grok', 'api_key'],
    ]) {
      const text = readFileSync(new URL(`../../examples/ai/${name}.json`, import.meta.url), 'utf8')
      const patch = parseAiSettingsJson(text)
      assert.equal(patch.preset, preset)
      assert.ok(patch.presets[preset].baseUrl)
      assert.ok(patch.presets[preset].model)
      assert.equal(patch.presets[preset].authMode, auth)
      assert.match(text, /\/\/ auth_mode:/)
      assert.equal(patch.aiEnabled, true)
      assert.equal(patch.aiRedactTaskNames, false)
      assert.equal(patch.aiTraceSensitive, false)
      // Desktop-generated examples carry mcp_log; Web must ignore it.
      assert.equal(patch.aiMcpLog, undefined)
    }
    const multiText = readFileSync(new URL('../../examples/ai/presets.json', import.meta.url), 'utf8')
    assert.match(multiText, /\/\/ auth_mode:/)
    const multi = parseAiSettingsJson(multiText)
    assert.equal(multi.preset, AI_PRESET_OLLAMA)
    assert.equal(multi.presets.ollama.authMode, 'none')
    assert.equal(multi.presets.gemini.authMode, 'api_key')
    assert.ok(multi.presets.openai.model)
    assert.ok(multi.presets.deepseek.baseUrl)
    assert.ok(multi.presets.grok.baseUrl)
    assert.equal(multi.aiEnabled, true)
    assert.deepEqual(multi.extraPresets.map((e) => e.id).sort(), ['deepseek', 'grok'])
  })

  it('aiJumpAnnotationNote keeps integer jump tokens clean', () => {
    assert.equal(aiJumpAnnotationNote(1386000), 'AI jump:1386000')
    assert.equal(aiJumpAnnotationNote(1386000.0), 'AI jump:1386000')
    assert.equal(aiJumpAnnotationNote(99.5), 'AI jump:99.5')
  })

  it('matchModelName tolerates missing :tag', () => {
    const served = ['qwen2.5:14b', 'deepseek-r1:14b', 'llama3.2:latest']
    assert.equal(matchModelName('qwen2.5:14b', served), 'qwen2.5:14b')
    assert.equal(matchModelName('qwen2.5', served), 'qwen2.5:14b')
    assert.equal(matchModelName('missing', served), null)
  })

  it('aiReachabilityTip explains blocked local calls', () => {
    const localTip = aiReachabilityTip('http://localhost:11434/v1')
    assert.match(localTip, /ollama serve/)
    assert.match(localTip, /OLLAMA_ORIGINS/)
    assert.match(localTip, /proxy/)
    assert.match(aiReachabilityTip('https://api.openai.com/v1'), /CORS/)
  })

  it('matchModelName ignores the Gemini models/ namespace', () => {
    const served = ['models/gemini-flash-lite-latest', 'models/gemini-2.5-pro']
    assert.equal(
      matchModelName('gemini-flash-lite-latest', served),
      'models/gemini-flash-lite-latest',
    )
    assert.equal(matchModelName('models/gemini-2.5-pro', served), 'models/gemini-2.5-pro')
    assert.equal(matchModelName('gemini-9.9-pro', served), null)
  })

  it('normalizeApiKey strips Bearer and quotes', async () => {
    const { normalizeApiKey, aiRequestHeaders } = await import('../src/utils/aiClient.js')
    assert.equal(normalizeApiKey('  Bearer AIzaSyAbc  '), 'AIzaSyAbc')
    assert.equal(normalizeApiKey('"AIzaSyAbc"'), 'AIzaSyAbc')
    assert.equal(normalizeApiKey('\u201cAIzaSyAbc\u201d'), 'AIzaSyAbc')
    assert.equal(normalizeApiKey('AIza\u5bc6\u94a5SyAbc'), 'AIzaSyAbc')
    const h = aiRequestHeaders(
      'AIzaSyAbc',
      'https://generativelanguage.googleapis.com/v1beta/openai',
    )
    assert.equal(h.Authorization, 'Bearer AIzaSyAbc')
    assert.equal(h['x-goog-api-key'], undefined)
  })

  it('sends no key of another provider', async () => {
    const { aiRequestHeaders } = await import('../src/utils/aiClient.js')
    const { window: before } = globalThis
    globalThis.window = { __BTF_AI_ENV__: { OPENAI_API_KEY: 'sk-openai' } }
    try {
      assert.deepEqual(
        aiRequestHeaders('', 'https://generativelanguage.googleapis.com/v1beta/openai'),
        { 'Content-Type': 'application/json' },
      )
    } finally {
      if (before === undefined) delete globalThis.window
      else globalThis.window = before
    }
  })

  it('Analysis Findings template is available for Query with AI', () => {
    const findings = AI_TEMPLATE_QUESTIONS.find(t => t.id === 'findings')
    assert.ok(findings)
    assert.match(findings.prompt, /Analysis Findings/)
    assert.match(findings.prompt, /Timeline Anomalies/)
    assert.match(findings.prompt, /Worst Events/)
    assert.match(findings.prompt, /Response Time/)
  })

  it('Migration thrash template is available for inspector Investigate with AI', () => {
    const migrations = AI_TEMPLATE_QUESTIONS.find(t => t.id === 'migrations')
    assert.ok(migrations)
    assert.match(migrations.prompt, /thrashing|ping-pong|handoff/i)
    assert.match(migrations.prompt, /cache-line transfer/)
  })

  it('More groups cover every template id; Start Investigation stays out of MRU', () => {
    const menu = AI_TEMPLATE_MENU_GROUPS.flatMap(g => g.ids)
    assert.deepEqual(
      [...menu].sort(),
      AI_TEMPLATE_QUESTIONS.map(t => t.id).sort(),
    )
    assert.equal(new Set(menu).size, menu.length)
    assert.equal(AI_TEMPLATE_MRU_MAX, 3)
    assert.equal(AI_START_INVESTIGATION_ID, 'auto_investigate')
    assert.ok(AI_DEFAULT_TEMPLATE_ORDER.includes('investigate'))
    const recorded = recordAiTemplateUse(AI_START_INVESTIGATION_ID, [], {})
    assert.deepEqual(recorded.recent, [])
    assert.deepEqual(recorded.usage, {})
    const after = recordAiTemplateUse('migrations', ['investigate'], { investigate: 2 })
    assert.deepEqual(after.recent, ['migrations', 'investigate'])
    assert.equal(after.usage.migrations, 1)
    assert.equal(after.usage.investigate, 2)
    assert.deepEqual(
      sanitizeRecentAiTemplates(['migrations', 'auto_investigate', 'bogus', 'migrations']),
      ['migrations'],
    )
    assert.deepEqual(sanitizeAiTemplateUsage({ investigate: 3, bogus: 9, migrations: 0 }), {
      investigate: 3,
    })
    assert.deepEqual(
      visibleAiTemplates({ recent: [], usage: {} }),
      AI_DEFAULT_TEMPLATE_ORDER.slice(0, AI_TEMPLATE_MRU_MAX).filter(
        id => id !== AI_START_INVESTIGATION_ID,
      ),
    )
    assert.deepEqual(
      visibleAiTemplates({
        recent: ['migrations', 'compare'],
        usage: { verify: 9 },
        isApplicable: id => id !== 'compare',
      }),
      ['migrations', 'verify', 'investigate', 'explain_finding', 'triage']
        .slice(0, AI_TEMPLATE_MRU_MAX),
    )
  })

  it('suggestPrimaryAiTemplate prefers verify / explain / investigate', () => {
    assert.equal(suggestPrimaryAiTemplate({ findingId: 'F1' }), 'verify')
    assert.equal(suggestPrimaryAiTemplate({
      findingId: 'F1', guideStage: 'investigate',
    }), 'explain_finding')
    assert.equal(suggestPrimaryAiTemplate({ cursorCount: 2 }), 'investigate')
    assert.equal(suggestPrimaryAiTemplate({}), 'investigate')
  })

  it('AI template UX order matches the panel and Findings dialog', async () => {
    const {
      EXPLAIN_LEVELS,
      INVESTIGATION_MODE_LABELS,
      INVESTIGATION_MODES,
      builtinInvestigationTemplates,
    } = await import('../src/utils/aiCase.js')
    const panel = readFileSync(
      new URL('../src/components/AiAssistantPanel.vue', import.meta.url), 'utf8')
    const dlg = readFileSync(
      new URL('../src/components/AnalysisFindingsDialog.vue', import.meta.url), 'utf8')
    const plan = panel.indexOf('class="ai-plan-status"')
    const tpls = panel.indexOf('class="ai-templates"')
    assert.ok(plan >= 0 && tpls > plan)
    assert.doesNotMatch(panel, /class="ai-modes"/)
    assert.doesNotMatch(panel, /investigationModes/)
    assert.doesNotMatch(panel, /primaryTemplateRows/)
    assert.match(panel, /visibleTemplates/)
    assert.match(panel, /recordAiTemplateUse|recordTemplateUse/)
    assert.match(panel, /\n\s*More…\n/)
    assert.match(panel, /Investigations/)
    assert.ok(panel.indexOf('Save as template…') > panel.indexOf('Investigations'))
    assert.deepEqual(
      INVESTIGATION_MODES.map(m => INVESTIGATION_MODE_LABELS[m]),
      ['Quick', 'Diagnose', 'Compare', 'Optimize', 'Report'],
    )
    assert.match(panel, /v-for="t in visibleTemplates"/)
    assert.match(panel, /v-for="group in templateMenuGroups"/)
    assert.match(panel, /class="ai-more-col"/)
    assert.match(panel, /<Teleport :to="panelDocument\.body">/)
    assert.deepEqual(
      AI_TEMPLATE_MENU_GROUPS.at(-1),
      { label: 'What-if / Optimize', ids: ['what_if', 'optimize'] },
    )
    assert.equal(AI_TEMPLATE_MENU_GROUPS[0].label, 'Start')
    assert.equal(AI_TEMPLATE_MENU_GROUPS[2].label, 'SMP')
    assert.equal(
      AI_TEMPLATE_QUESTIONS.find(t => t.id === 'what_if')?.label,
      'What-if',
    )
    assert.deepEqual(
      builtinInvestigationTemplates().map(t => t.label),
      [
        'CPU Latency Investigation',
        'Migration Thrash Investigation',
        'A/B Regression Investigation',
      ],
    )
    assert.match(panel, /min-height: 28px/)
    assert.match(panel, /flex-wrap: wrap/)
    assert.doesNotMatch(dlg, /analysis-btn primary/)
    const findings = [
      'Query findings…', 'Investigate…', 'Verify…', 'Explain',
      'Auto investigate…',
    ]
    let pos = 0
    for (const label of findings) {
      const i = dlg.indexOf(label, pos)
      assert.ok(i >= pos, label)
      pos = i
    }
    // Step 2.2: 'Root cause…' is no longer a primary shortcut — it lives only
    // under the AI panel's More templates… menu (as 'Test leading explanation').
    assert.doesNotMatch(dlg, /Root cause…/)
    assert.deepEqual([...EXPLAIN_LEVELS], ['quick', 'technical', 'deep'])
    assert.match(dlg, /EXPLAIN_LEVELS/)
    assert.match(dlg, /<Teleport to="body">/)
    assert.match(dlg, /Ask AI/)
    assert.match(dlg, /toggleAskAi/)
    // Step 1.1: 'Add to case' was removed — 'Add to investigation' is the
    // single investigation-record action.
    assert.doesNotMatch(dlg, /Add to case/)
    assert.match(dlg, /Add to investigation/)
    assert.match(dlg, /Open Statistics/)
    assert.match(dlg, /analysis-queue/)
    assert.doesNotMatch(panel, /Open at least two BTF tabs to use Trace Compare/)
    assert.match(panel, /This trace has a single core — not applicable/)
    assert.equal(AI_TEMPLATE_QUESTIONS.at(-1).id, 'auto_investigate')
  })

  it('aiChatCompletion sends tools without tool_choice and parses btftool', async () => {
    const { aiChatCompletion } = await import('../src/utils/aiClient.js')
    const { aiViewerTools } = await import('../src/utils/aiTools.js')
    const orig = globalThis.fetch
    let sent
    globalThis.fetch = async (_url, opts) => {
      sent = JSON.parse(opts.body)
      return {
        ok: true,
        status: 200,
        headers: { get: () => 'application/json' },
        json: async () => ({
          choices: [{
            message: {
              role: 'assistant',
              content: [
                'Placing cursors.',
                '```btftool',
                '{"name":"set_cursors","arguments":{"timestamps":[10,20]}}',
                '```',
              ].join('\n'),
            },
          }],
        }),
        text: async () => '',
      }
    }
    try {
      const turn = await aiChatCompletion({
        query: 'place cursors',
        tools: aiViewerTools(),
        baseUrl: 'http://127.0.0.1:11434/v1',
        model: 'phi4-mini:3.8b',
      })
      assert.ok(Array.isArray(sent.tools) && sent.tools.length)
      assert.equal(sent.tool_choice, undefined)
      assert.equal(turn.tool_calls[0].name, 'set_cursors')
      assert.deepEqual(turn.tool_calls[0].arguments.timestamps, [10, 20])
      assert.doesNotMatch(turn.content, /btftool/)
    } finally {
      globalThis.fetch = orig
    }
  })

  it('aiChatCompletion retries empty Gemini assistant replies', async () => {
    const { aiChatCompletion } = await import('../src/utils/aiClient.js')
    const orig = globalThis.fetch
    let n = 0
    globalThis.fetch = async () => {
      n += 1
      const body = n === 1
        ? {
          choices: [{ finish_reason: 'stop', message: { role: 'assistant' } }],
          model: 'models/gemini-3.1-flash-lite',
          usage: { completion_tokens: 0, prompt_tokens: 100 },
        }
        : {
          choices: [{
            finish_reason: 'stop',
            message: { role: 'assistant', content: 'Retry worked.' },
          }],
        }
      return {
        ok: true,
        status: 200,
        headers: { get: () => 'application/json' },
        json: async () => body,
        text: async () => '',
      }
    }
    try {
      const turn = await aiChatCompletion({
        query: 'hi',
        baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
        model: 'gemini-3.1-flash-lite',
        apiKey: 'test-key',
      })
      assert.equal(n, 2)
      assert.equal(turn.content, 'Retry worked.')
    } finally {
      globalThis.fetch = orig
    }
  })

  it('aiChatCompletion retries Gemini malformed function calls without tools', async () => {
    const { aiChatCompletion } = await import('../src/utils/aiClient.js')
    const { AI_MALFORMED_FUNCTION_CALL_NUDGE, aiViewerTools } = await import('../src/utils/aiTools.js')
    const orig = globalThis.fetch
    const sent = []
    globalThis.fetch = async (_url, opts) => {
      sent.push(JSON.parse(opts.body))
      const body = sent.length === 1
        ? {
          choices: [{
            finish_reason: 'functioncallfilter: malformedfunctioncall',
            message: { role: 'assistant' },
          }],
          model: 'models/gemini-3.5-flash-lite',
          usage: { completion_tokens: 47, prompt_tokens: 8000 },
        }
        : {
          choices: [{
            finish_reason: 'stop',
            message: { role: 'assistant', content: 'Mutex stall.' },
          }],
        }
      return {
        ok: true,
        status: 200,
        headers: { get: () => 'application/json' },
        json: async () => body,
        text: async () => '',
      }
    }
    try {
      const turn = await aiChatCompletion({
        query: 'investigate',
        tools: aiViewerTools(),
        baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
        model: 'gemini-3.5-flash-lite',
        apiKey: 'test-key',
      })
      assert.equal(sent.length, 2)
      assert.ok(Array.isArray(sent[0].tools) && sent[0].tools.length)
      assert.equal(sent[1].tools, undefined)
      assert.equal(sent[1].messages.at(-1).content, AI_MALFORMED_FUNCTION_CALL_NUDGE)
      assert.equal(turn.content, 'Mutex stall.')
    } finally {
      globalThis.fetch = orig
    }
  })

  it('aiChatCompletion times out like desktop (120s default)', async () => {
    const { aiChatCompletion, AI_CHAT_TIMEOUT_MS } = await import('../src/utils/aiClient.js')
    assert.equal(AI_CHAT_TIMEOUT_MS, 120000)
    const orig = globalThis.fetch
    globalThis.fetch = (_url, opts) => new Promise((_resolve, reject) => {
      opts.signal.addEventListener('abort', () => {
        const err = new Error('aborted')
        err.name = 'AbortError'
        reject(err)
      })
    })
    try {
      await assert.rejects(
        () => aiChatCompletion({
          query: 'hi',
          baseUrl: 'http://127.0.0.1:11434/v1',
          timeoutMs: 20,
        }),
        /timed out after/,
      )
    } finally {
      globalThis.fetch = orig
    }
  })

  it('aiChatCompletion does not drop tools on a generic 400', async () => {
    const { aiChatCompletion } = await import('../src/utils/aiClient.js')
    const { aiViewerTools } = await import('../src/utils/aiTools.js')
    const orig = globalThis.fetch
    let n = 0
    globalThis.fetch = async () => {
      n += 1
      return {
        ok: false,
        status: 400,
        statusText: 'Bad Request',
        headers: { get: () => 'application/json' },
        text: async () => '{"error":"unknown model foo"}',
        json: async () => ({}),
      }
    }
    try {
      await assert.rejects(
        () => aiChatCompletion({
          query: 'hi',
          tools: aiViewerTools(),
          baseUrl: 'http://127.0.0.1:11434/v1',
          model: 'missing',
        }),
        /HTTP 400/,
      )
      assert.equal(n, 1)
    } finally {
      globalThis.fetch = orig
    }
  })

  it('aiChatCompletion fills Gemini function_response.name on tool follow-ups', async () => {
    const { aiChatCompletion } = await import('../src/utils/aiClient.js')
    const orig = globalThis.fetch
    let sent
    globalThis.fetch = async (_url, opts) => {
      sent = JSON.parse(opts.body)
      return {
        ok: true,
        status: 200,
        headers: { get: () => 'application/json' },
        json: async () => ({
          choices: [{ message: { role: 'assistant', content: 'ok' } }],
        }),
        text: async () => '',
      }
    }
    try {
      await aiChatCompletion({
        query: '',
        messages: [
          { role: 'user', content: 'fix inversion' },
          {
            role: 'assistant',
            content: 'Applying.',
            tool_calls: [
              {
                id: 'c1',
                type: 'function',
                function: { name: 'set_cursors', arguments: '{"timestamps":[1,2]}' },
              },
              {
                id: 'c2',
                type: 'function',
                function: {
                  name: 'highlight_task',
                  arguments: '{"task_name_or_id":"PS[228]"}',
                },
              },
            ],
          },
          { role: 'tool', tool_call_id: 'c1', content: '{"ok":true}' },
          { role: 'tool', tool_call_id: 'c2', content: '{"ok":true}' },
        ],
        baseUrl: 'http://127.0.0.1:11434/v1',
        model: 'gemini-2.5-flash',
      })
      const names = sent.messages.filter(m => m.role === 'tool').map(m => m.name)
      assert.deepEqual(names, ['set_cursors', 'highlight_task'])
      const asst = sent.messages.find(m => m.role === 'assistant')
      assert.equal(asst.tool_calls[0].extra_content, undefined)
    } finally {
      globalThis.fetch = orig
    }
  })

  it('aiChatCompletion echoes Gemini thought signatures on follow-ups', async () => {
    const { aiChatCompletion } = await import('../src/utils/aiClient.js')
    const { GEMINI_SKIP_THOUGHT_SIGNATURE } = await import('../src/utils/aiTools.js')
    const orig = globalThis.fetch
    let sent
    globalThis.fetch = async (_url, opts) => {
      sent = JSON.parse(opts.body)
      return {
        ok: true,
        status: 200,
        headers: { get: () => 'application/json' },
        json: async () => ({
          choices: [{ message: { role: 'assistant', content: 'ok' } }],
        }),
        text: async () => '',
      }
    }
    const sig = 'CvcQAdHtimRealSignature=='
    try {
      await aiChatCompletion({
        query: '',
        messages: [
          { role: 'user', content: 'Highest latency' },
          {
            role: 'assistant',
            content: 'Applying.',
            tool_calls: [
              {
                id: 'c1',
                type: 'function',
                function: {
                  name: 'zoom_to_range',
                  arguments: '{"start_time":1,"end_time":2}',
                },
                extra_content: { google: { thought_signature: sig } },
              },
              {
                id: 'c2',
                type: 'function',
                function: {
                  name: 'highlight_task',
                  arguments: '{"task_name_or_id":"PS[228]"}',
                },
              },
            ],
          },
          { role: 'tool', tool_call_id: 'c1', name: 'zoom_to_range', content: '{"ok":true}' },
          { role: 'tool', tool_call_id: 'c2', name: 'highlight_task', content: '{"ok":true}' },
        ],
        baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
        model: 'gemini-flash-lite-latest',
        preset: 'gemini',
        apiKey: 'test-key',
      })
      const asst = sent.messages.find(m => m.role === 'assistant')
      assert.equal(
        asst.tool_calls[0].extra_content.google.thought_signature,
        sig,
      )
      assert.equal(asst.tool_calls[1].extra_content, undefined)

      await aiChatCompletion({
        query: '',
        messages: [
          { role: 'user', content: 'Highest latency' },
          {
            role: 'assistant',
            content: 'Applying.',
            tool_calls: [{
              id: 'c1',
              type: 'function',
              function: {
                name: 'highlight_task',
                arguments: '{"task_name_or_id":"PS[228]"}',
              },
            }],
          },
          { role: 'tool', tool_call_id: 'c1', name: 'highlight_task', content: '{"ok":true}' },
        ],
        baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
        model: 'gemini-flash-lite-latest',
        preset: 'gemini',
        apiKey: 'test-key',
      })
      const skipped = sent.messages.find(m => m.role === 'assistant')
      assert.equal(
        skipped.tool_calls[0].extra_content.google.thought_signature,
        GEMINI_SKIP_THOUGHT_SIGNATURE,
      )
    } finally {
      globalThis.fetch = orig
    }
  })

  it('normalizeAiContext accepts snake_case and camelCase', async () => {
    const { normalizeAiContext } = await import('../src/utils/aiClient.js')
    assert.equal(normalizeAiContext({ findings_text: 'a' }).findingsText, 'a')
    assert.equal(normalizeAiContext({ findingsText: 'b' }).findingsText, 'b')
    assert.deepEqual(normalizeAiContext({ cursors: [1, 2] }).cursors, [1, 2])
    // Step 2.3 — shared normalizer carries selected task/core, selected
    // finding, and workflow stage (either casing).
    const std = normalizeAiContext({
      selection: 'CtrlTask[7]',
      selectedFinding: 'response_time_high',
      workflow_stage: 'verify',
    })
    assert.equal(std.selection, 'CtrlTask[7]')
    assert.equal(std.selectedFinding, 'response_time_high')
    assert.equal(std.workflowStage, 'verify')
    const alias = normalizeAiContext({
      selected_task: 'T1', finding_id: 'f1', guideStage: 'scope',
    })
    assert.equal(alias.selection, 'T1')
    assert.equal(alias.selectedFinding, 'f1')
    assert.equal(alias.workflowStage, 'scope')
    const empty = normalizeAiContext({})
    assert.equal(empty.selection, null)
    assert.equal(empty.selectedFinding, '')
    assert.equal(empty.workflowStage, '')
  })

  it('buildAiUserMessage includes cursor region window', async () => {
    const {
      appendExplainRegionBounds,
      buildAiUserMessage,
      cursorRegionBounds,
    } = await import('../src/utils/aiClient.js')
    const msg = buildAiUserMessage('Explain', {
      findingsText: 'none',
      cursors: [1060000, 1120000],
    })
    assert.match(msg, /C1=jump:1060000/)
    assert.match(msg, /C2=jump:1120000/)
    assert.match(msg, /Cursor region window: jump:1060000 … jump:1120000/)
    // C1 is the cursor that was placed first, as on the timeline.
    const placed = buildAiUserMessage('Around C1?', { cursors: [1120000, 1060000, null, null] })
    assert.match(placed, /Timeline cursors: C1=jump:1120000, C2=jump:1060000\n/)
    assert.match(placed, /Cursor region window: jump:1060000 … jump:1120000/)
    assert.deepEqual(cursorRegionBounds([1120000, 1060000]), { lo: 1060000, hi: 1120000 })
    assert.match(
      appendExplainRegionBounds('Explain.', [1060000, 1120000]),
      /ONLY cite jump:TIME/,
    )
  })

  it('resolveAiApiKey falls back to runtime env bag', async () => {
    const { resolveAiApiKey } = await import('../src/utils/aiClient.js')
    globalThis.window = globalThis.window || {}
    window.__BTF_AI_ENV__ = { OPENAI_API_KEY: 'sk-from-env' }
    try {
      assert.equal(resolveAiApiKey(''), 'sk-from-env')
      assert.equal(resolveAiApiKey('sk-settings'), 'sk-settings')
      window.__BTF_AI_ENV__ = { OLLAMA_API_KEY: 'ollama-env' }
      assert.equal(resolveAiApiKey(''), 'ollama-env')
      window.__BTF_AI_ENV__ = { GEMINI_API_KEY: 'sk-gemini' }
      assert.equal(resolveAiApiKey(''), 'sk-gemini')
      window.__BTF_AI_ENV__ = { CURSOR_API_KEY: 'cursor-secret' }
      assert.equal(resolveAiApiKey(''), '')
    } finally {
      delete window.__BTF_AI_ENV__
    }
  })

  it('resolveAiApiKey is preset-specific (AI_SETTINGS_TODO.md item 4)', async () => {
    const { resolveAiApiKey } = await import('../src/utils/aiClient.js')
    globalThis.window = globalThis.window || {}
    try {
      window.__BTF_AI_ENV__ = { OPENAI_API_KEY: 'sk-openai' }
      // Gemini must never borrow OPENAI_API_KEY, even though it's set.
      assert.equal(resolveAiApiKey('', { presetId: AI_PRESET_GEMINI }), '')
      assert.equal(resolveAiApiKey('', { presetId: AI_PRESET_OPENAI }), 'sk-openai')

      window.__BTF_AI_ENV__ = { GEMINI_API_KEY: 'sk-gemini' }
      assert.equal(resolveAiApiKey('', { presetId: AI_PRESET_GEMINI }), 'sk-gemini')
      // A saved key always wins over the env var.
      assert.equal(
        resolveAiApiKey('sk-saved', { presetId: AI_PRESET_GEMINI }), 'sk-saved')

      window.__BTF_AI_ENV__ = { MY_KEY: 'sk-custom' }
      assert.equal(
        resolveAiApiKey('', { presetId: 'openrouter', apiKeyEnv: 'MY_KEY' }), 'sk-custom')
      assert.equal(resolveAiApiKey('', { presetId: 'openrouter' }), '')
    } finally {
      delete window.__BTF_AI_ENV__
    }
  })

  it('aiPresetApiKeyEnv falls back to built-in defaults', () => {
    assert.equal(aiPresetApiKeyEnv(AI_PRESET_OPENAI), 'OPENAI_API_KEY')
    assert.equal(aiPresetApiKeyEnv(AI_PRESET_GEMINI), 'GEMINI_API_KEY')
    assert.equal(aiPresetApiKeyEnv(AI_PRESET_OLLAMA), 'OLLAMA_API_KEY')
    assert.equal(aiPresetApiKeyEnv(AI_PRESET_CUSTOM), '')
    assert.equal(aiPresetApiKeyEnv('openrouter'), '')
    assert.equal(aiPresetApiKeyEnv('openrouter', 'OPENROUTER_KEY'), 'OPENROUTER_KEY')
    assert.equal(aiPresetApiKeyEnv(AI_PRESET_OPENAI, 'MY_OPENAI_KEY'), 'MY_OPENAI_KEY')
    assert.ok(!(AI_PRESET_CUSTOM in AI_PRESET_API_KEY_ENV))
  })

  it('resolveAiCredential reports source/envName/envAvailable', async () => {
    const { resolveAiCredential } = await import('../src/utils/aiClient.js')
    globalThis.window = globalThis.window || {}
    try {
      window.__BTF_AI_ENV__ = {}
      assert.deepEqual(resolveAiCredential('', AI_PRESET_GEMINI), {
        key: '', source: 'none', envName: 'GEMINI_API_KEY', envAvailable: false,
      })
      window.__BTF_AI_ENV__ = { GEMINI_API_KEY: 'sk-gemini' }
      assert.deepEqual(resolveAiCredential('', AI_PRESET_GEMINI), {
        key: 'sk-gemini', source: 'environment', envName: 'GEMINI_API_KEY', envAvailable: true,
      })
      assert.deepEqual(resolveAiCredential('sk-saved', AI_PRESET_GEMINI), {
        key: 'sk-saved', source: 'saved', envName: 'GEMINI_API_KEY', envAvailable: true,
      })
      window.__BTF_AI_ENV__ = {}
      const saved = resolveAiCredential('sk-saved', AI_PRESET_GEMINI)
      assert.equal(saved.source, 'saved')
      assert.equal(saved.envAvailable, false)
      assert.equal(resolveAiCredential('', AI_PRESET_CUSTOM).envName, '')
    } finally {
      delete window.__BTF_AI_ENV__
    }
  })
})
