/**
 * Position a fixed listbox under (or above) a trigger rect.
 * Used by DomSelect so option lists stay in the page DOM for tab capture.
 *
 * @param {DOMRectReadOnly | { left: number, top: number, width: number, bottom: number }} rect
 * @param {{ maxHeight?: number, gap?: number, zIndex?: number, viewportWidth?: number, viewportHeight?: number, listWidth?: number }} [opts]
 *   listWidth: measured width of the list; one wider than the trigger moves left to stay in the window.
 * @returns {Record<string, string>}
 */
export function placeDomSelectList(rect, opts = {}) {
  const maxH = Number(opts.maxHeight) || 280
  const gap = Number(opts.gap) || 2
  const zIndex = Number(opts.zIndex) || 12050
  const vw = opts.viewportWidth ?? (typeof window !== 'undefined' ? window.innerWidth : 1024)
  const vh = opts.viewportHeight ?? (typeof window !== 'undefined' ? window.innerHeight : 768)
  const width = Math.round(rect.width)
  const listWidth = Math.max(width, Math.ceil(Number(opts.listWidth) || 0))
  const left = Math.max(8, Math.min(Math.round(rect.left), vw - 8 - listWidth))
  const maxWidth = `${Math.max(width, vw - 16)}px`
  const spaceBelow = vh - rect.bottom - 8
  const spaceAbove = rect.top - 8
  const openUp = spaceBelow < 140 && spaceAbove > spaceBelow
  const height = Math.min(maxH, Math.max(openUp ? spaceAbove : spaceBelow, 80))
  if (openUp) {
    return {
      position: 'fixed',
      left: `${left}px`,
      minWidth: `${width}px`,
      width: 'max-content',
      maxWidth,
      bottom: `${Math.round(vh - rect.top + gap)}px`,
      maxHeight: `${Math.round(height)}px`,
      zIndex: String(zIndex),
    }
  }
  return {
    position: 'fixed',
    left: `${left}px`,
    minWidth: `${width}px`,
    width: 'max-content',
    maxWidth,
    top: `${Math.round(rect.bottom + gap)}px`,
    maxHeight: `${Math.round(height)}px`,
    zIndex: String(zIndex),
  }
}

/** @param {unknown} option */
export function normalizeDomSelectOption(option) {
  if (option == null) return null
  if (typeof option === 'string' || typeof option === 'number' || typeof option === 'boolean') {
    const label = String(option)
    return { value: option, label, disabled: false, title: '' }
  }
  if (typeof option === 'object') {
    const value = option.value
    const label = option.label != null ? String(option.label) : String(value ?? '')
    return {
      value,
      label,
      disabled: !!option.disabled,
      title: option.title != null ? String(option.title) : '',
    }
  }
  return null
}

/** @param {unknown[]} options */
export function normalizeDomSelectOptions(options) {
  if (!Array.isArray(options)) return []
  return options.map(normalizeDomSelectOption).filter(Boolean)
}

/** Top left corner for a context menu at the pointer (x, y), moved so that the menu stays in the window. */
export function fitMenuPosition(x, y, { width, height, viewportWidth, viewportHeight, pad = 8 }) {
  return {
    x: Math.max(pad, Math.min(x, viewportWidth - pad - width)),
    y: Math.max(pad, Math.min(y, viewportHeight - pad - height)),
  }
}

/** @param {unknown} a @param {unknown} b */
export function domSelectValueEqual(a, b) {
  return a === b
}
