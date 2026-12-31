/**
 * Stable `Task-N` aliasing for the Export dialog's Anonymize option.
 * Keep in sync with btf_viewer_pkg/anonymize_export.py.
 *
 * One alias map is built per export from the trace's task set (sorted, so web
 * and desktop agree on the numbering), then applied to every artifact the
 * export writes: the embedded / sliced raw BTF text, Perfetto thread + slice
 * names, and the bundled Trace Health / Findings / notebook JSON.
 *
 * Only whole-token task-name occurrences are replaced (`ControlTask` does not
 * match inside `ControlTaskHelper`), so the alias is reversible by eye.
 *
 * A task may have the name of a word that these formats use themselves
 * (`mutex`, `resume`): only the places that can hold a task name are changed.
 */

import { isIdleTaskName, parseTaskName, taskDisplayName, taskMergeKey } from './colors.js'
import { parseTaskLifecycleNote } from './lifecycleAnalysis.js'

export const ANON_PREFIX = 'Task-'

// Words of the BTF format, which a task of the same name does not change.
const FIXED_META = new Set(['version', 'creator', 'creationdate', 'timescale', 'sliced', 'tickrate',
  'tick_rate', 'tickratehz', 'tick_rate_hz', 'configtick_rate_hz'])
const FIXED_CHANNEL_RE = /^(mutex|sem|queue|task|tick|interval_start|interval_stop|interrupt_latency|tag[0-7]?_event)$/i
const NOTE_VERB_RE = /^\s*(?:create|task_create|take|give|delete|send|recv|suspend|resume|set_priority|priority_inherit|priority_disinherit|affinity_set)(?![\w.-])/i
const NOTE_NUMBER_RE = /(?<![\w.-])(?:pri|tid|irq|ticks|hz):(?:0[xX][0-9a-fA-F]+|\d+)/gi
// Fields that hold a code or a time unit, not a name (most are Perfetto's).
const FIXED_JSON_KEYS = new Set(['ph', 'cat', 's', 'displayTimeUnit', 'timeScale', 'time_scale'])

/**
 * `Map<real_name, "Task-N">` for the unique, sorted, non-empty names.
 *
 * `unscheduled` names (tasks that never ran) are numbered after them, so they
 * do not shift the aliases of the tasks on the timeline.
 */
export function buildTaskAliasMap(names, unscheduled = []) {
  const clean = (items) => new Set(
    [...(items || [])].map((n) => String(n ?? '').trim()).filter(Boolean),
  )
  const uniq = clean(names)
  const extra = [...clean(unscheduled)].filter((n) => !uniq.has(n))
  return new Map([...[...uniq].sort(), ...extra.sort()]
    .map((n, i) => [n, `${ANON_PREFIX}${i + 1}`]))
}

/**
 * The alias map of a loaded trace, keyed on the bare task names (`Runner`, not
 * `Runner[1]`), without IDLE / TICK. `taskRepr` only lists tasks seen in a
 * context switch; a task that was just created, or is only named by an STI
 * `task` note, still shows up in the lifecycle table and the raw trace.
 */
export function traceTaskAliasMap(trace) {
  const bare = (raws) => raws
    .map((raw) => parseTaskName(String(raw)).name)
    .filter((n) => n && n !== 'TICK' && !isIdleTaskName(n))
  // A merge key is the raw name itself, or \0taskId\0name.
  const created = [...(trace?.taskCreateTimes?.keys?.() || [])]
    .map((mk) => (mk.startsWith('\0') ? mk.slice(mk.indexOf('\0', 1) + 1) : mk))
  const noted = (trace?.stiEvents || [])
    .filter((ev) => ev.target === 'task')
    .map((ev) => parseTaskLifecycleNote(ev.note)?.label)
    .filter(Boolean)
  return buildTaskAliasMap(
    bare([...(trace?.taskRepr?.values?.() || [])]),
    bare([...created, ...noted]),
  )
}

const taskNamesOf = new WeakMap()

/** Display names of all tasks in `traces`, also of those that never ran. */
export function traceTaskNames(...traces) {
  const all = new Set()
  for (const trace of traces) {
    if (!trace) continue
    // Kept: the AI page asks often, and this reads all events.
    let names = taskNamesOf.get(trace)
    if (!names) {
      const ran = trace.taskRepr || new Map()
      const others = new Map([...(trace.taskCreateTimes?.keys?.() || [])]
        .filter((mk) => !ran.has(mk)).map((mk) => [mk, mk]))
      for (const ev of trace.stiEvents || []) {
        const label = ev.target === 'task' && parseTaskLifecycleNote(ev.note)?.label
        const mk = label ? taskMergeKey(label) : ''
        if (mk && !ran.has(mk) && !others.has(mk)) others.set(mk, label)
      }
      names = [...ran.values(), ...others.values()]
        .map((raw) => taskDisplayName(String(raw))).filter(Boolean)
      taskNamesOf.set(trace, names)
    }
    for (const n of names) all.add(n)
  }
  return [...all]
}

function escapeRe(s) {
  return String(s).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

/** Matches a name with no `inWord` character before it and not followed by `goesOn`. */
function aliasRegex(aliasMap, inWord, goesOn, flags) {
  const ordered = [...(aliasMap?.keys?.() || [])]
    .filter((n) => String(n))
    .sort((a, b) => b.length - a.length)
    .map(escapeRe)
  if (!ordered.length) return null
  return new RegExp(`[^${inWord}](${ordered.join('|')})(?!${goesOn})`, flags)
}

function replaceNames(text, rx, aliasMap) {
  const input = ' ' + text
  let result = ''
  let end = 1
  rx.lastIndex = 0
  for (let match; (match = rx.exec(input));) {
    const name = match[1]
    result += input.slice(end, rx.lastIndex - name.length) + (aliasMap.get(name) ?? name)
    end = rx.lastIndex
    // The last character of a name can be the next name's left boundary.
    rx.lastIndex = end - 1
  }
  return result + input.slice(end)
}

/** Replace every whole-token task name in `text` with its `Task-N` alias. */
export function anonymizeWithMap(text, aliasMap) {
  if (text == null || text === '') return text == null ? '' : text
  if (!aliasMap || !aliasMap.size) return text
  // No word char / hyphen / dot on either side → whole-identifier match only.
  // A dot or hyphen after the name belongs to it only if a word char follows
  // ("net.rx", but not "net." at the end of a sentence).
  const rx = aliasRegex(aliasMap, '\\w.\\-', '\\w|[.\\-]\\w', 'g')
  return rx ? replaceNames(text, rx, aliasMap) : text
}

/** `text => text` that keeps its answers: most cells of a trace repeat. */
function cachedAnswers(fn) {
  const seen = new Map()
  return (text) => {
    let out = seen.get(text)
    if (out === undefined) {
      out = fn(text)
      if (seen.size < 100_000) seen.set(text, out)
    }
    return out
  }
}

/**
 * Rename the tasks of a BTF text: in the source and target columns of task
 * events, in notes, and in free header lines.
 */
export function anonymizeBtfText(text, aliasMap) {
  if (text == null || text === '') return text == null ? '' : text
  if (!aliasMap || !aliasMap.size) return text
  const swap = cachedAnswers((s) => anonymizeWithMap(s, aliasMap))
  const swapNote = cachedAnswers((note) => {
    const head = NOTE_VERB_RE.exec(note)?.[0] || ''
    let out = head
    let at = head.length
    NOTE_NUMBER_RE.lastIndex = at
    for (let m; (m = NOTE_NUMBER_RE.exec(note));) {
      out += swap(note.slice(at, m.index)) + m[0]
      at = NOTE_NUMBER_RE.lastIndex
    }
    return out + swap(note.slice(at))
  })
  return String(text).split('\n').map((line) => {
    const header = /^\s*#\s*(\S*)/.exec(line)
    if (header) return FIXED_META.has(header[1].toLowerCase()) ? line : swap(line)
    const cells = line.split(',')
    const kind = cells.length > 4 ? cells[3].trim() : ''
    if (kind === 'C') return line
    // No event, so no field of it can be damaged.
    if (cells.length < 7) return swap(line)
    if (kind !== 'STI') {
      cells[1] = swap(cells[1])
      cells[4] = swap(cells[4])
    } else if (!FIXED_CHANNEL_RE.test(cells[4].trim())) {
      cells[4] = swap(cells[4])
    }
    const note = cells.length > 7 ? [swapNote(cells.slice(7).join(','))] : []
    return [...cells.slice(0, 7), ...note].join(',')
  }).join('\n')
}

/**
 * `text => text` replacer for the many short texts of an HTML report. Unlike
 * `anonymizeWithMap` it also replaces a name joined to other words by `_`, `-`
 * or `.` (an interval called `Runner_loop`); only letters and digits next to a
 * name keep it (`CS` stays in `CSV`).
 */
export function reportTextAnonymizer(aliasMap) {
  const rx = aliasRegex(aliasMap, '\\p{L}\\p{N}', '[\\p{L}\\p{N}]', 'gu')
  return (text) => (rx && text ? replaceNames(text, rx, aliasMap) : text)
}

/** Recursively rewrite every string value in a JSON-able structure. */
export function anonymizeJsonStrings(obj, aliasMap) {
  if (typeof obj === 'string') return anonymizeWithMap(obj, aliasMap)
  if (Array.isArray(obj)) return obj.map((v) => anonymizeJsonStrings(v, aliasMap))
  if (obj && typeof obj === 'object') {
    const out = {}
    for (const k of Object.keys(obj)) {
      out[k] = FIXED_JSON_KEYS.has(k) ? obj[k] : anonymizeJsonStrings(obj[k], aliasMap)
    }
    return out
  }
  return obj
}
