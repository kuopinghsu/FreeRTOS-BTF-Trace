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
 */

import { isIdleTaskName, parseTaskName } from './colors.js'
import { parseTaskLifecycleNote } from './lifecycleAnalysis.js'

export const ANON_PREFIX = 'Task-'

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

function escapeRe(s) {
  return String(s).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

/** Matches a name with no `inWord` character on either side. */
function aliasRegex(aliasMap, inWord, flags) {
  const ordered = [...(aliasMap?.keys?.() || [])]
    .filter((n) => String(n))
    .sort((a, b) => b.length - a.length)
    .map(escapeRe)
  if (!ordered.length) return null
  return new RegExp(`[^${inWord}](${ordered.join('|')})(?![${inWord}])`, flags)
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
  const rx = aliasRegex(aliasMap, '\\w.\\-', 'g')
  return rx ? replaceNames(text, rx, aliasMap) : text
}

// Raw BTF text and Perfetto/JSON strings use the same whole-token substitution.
export const anonymizeBtfText = anonymizeWithMap

/**
 * `text => text` replacer for the many short texts of an HTML report. Unlike
 * `anonymizeWithMap` it also replaces a name joined to other words by `_`, `-`
 * or `.` (an interval called `Runner_loop`); only letters and digits next to a
 * name keep it (`CS` stays in `CSV`).
 */
export function reportTextAnonymizer(aliasMap) {
  const rx = aliasRegex(aliasMap, '\\p{L}\\p{N}', 'gu')
  return (text) => (rx && text ? replaceNames(text, rx, aliasMap) : text)
}

/** Recursively rewrite every string value in a JSON-able structure. */
export function anonymizeJsonStrings(obj, aliasMap) {
  if (typeof obj === 'string') return anonymizeWithMap(obj, aliasMap)
  if (Array.isArray(obj)) return obj.map((v) => anonymizeJsonStrings(v, aliasMap))
  if (obj && typeof obj === 'object') {
    const out = {}
    for (const k of Object.keys(obj)) out[k] = anonymizeJsonStrings(obj[k], aliasMap)
    return out
  }
  return obj
}
