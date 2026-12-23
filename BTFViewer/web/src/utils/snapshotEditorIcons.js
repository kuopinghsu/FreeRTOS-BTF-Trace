/**
 * Icons of the Snapshot Editor, by tool and command.
 *
 * Keep in sync with _SNAP_ICONS (btf_viewer_pkg/config.py);
 * tests/test_snapshot_editor_parity.py compares them.
 */

const filled = d => `<path fill="currentColor" fill-rule="evenodd" d="${d}"/>`

const line = (d, more = '') =>
  '<path fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" '
  + `stroke-linejoin="round" d="${d}"/>${more}`

export const SNAP_ICONS = {
  select: filled('M3 2.2l8.4 4.9-3.5.9 2.1 4.6-1.7.8-2.1-4.6-2.5 2.6z'),
  arrow: line('M2.8 13.2 13 3M6.8 2.8h6.4v6.4'),
  dblarrow: line('M3 13 13 3M8.4 2.8h4.8v4.8M7.6 13.2H2.8V8.4'),
  line: line('M2.8 13.2 13.2 2.8'),
  rect: line('M3.6 3h8.8a1.6 1.6 0 0 1 1.6 1.6v6.8a1.6 1.6 0 0 1-1.6 1.6H3.6A1.6 1.6 0 0 1 2 11.4V4.6A1.6 1.6 0 0 1 3.6 3z'),
  circle: line('M14 8a6 5 0 0 1-12 0 6 5 0 0 1 12 0z'),
  text: filled('M3 2h10v1.5H9.25V13h-2.5V3.5H3V2z'),
  highlight: filled('M11.2 1.3a1 1 0 0 0-1.4 0L4.5 6.6 3 8.1V11h2.9l1.5-1.5 5.3-5.3a1 1 0 0 0 0-1.4l-1.5-1.5zM3 12h6v1H3z'),
  badge: filled('M8 0a8 8 0 1 0 0 16A8 8 0 0 0 8 0zm0 1.6a6.4 6.4 0 1 1 0 12.8A6.4 6.4 0 0 1 8 1.6zM8.9 4.2v7.3H7.6V6.1l-1.2.7-.5-1.1 2-1.5z'),
  blur: line('M3.6 2h8.8A1.6 1.6 0 0 1 14 3.6v8.8a1.6 1.6 0 0 1-1.6 1.6H3.6A1.6 1.6 0 0 1 2 12.4V3.6A1.6 1.6 0 0 1 3.6 2z',
    '<path fill="currentColor" d="M4.4 4.4h2.4v2.4H4.4zM9.2 4.4h2.4v2.4H9.2zM6.8 6.8h2.4v2.4H6.8zM4.4 9.2h2.4v2.4H4.4zM9.2 9.2h2.4v2.4H9.2z"/>'),
  crop: filled('M4 1v3H1v1h3v6a1 1 0 0 0 1 1h6v3h1v-3h3v-1h-3V5a1 1 0 0 0-1-1H5V1H4zM5 5h6v6H5V5z'),
  undo: line('M5.6 3 2.6 6l3 3M2.8 6h6.6a3.7 3.7 0 0 1 0 7.4H6'),
  redo: line('M10.4 3l3 3-3 3M13.2 6H6.6a3.7 3.7 0 0 0 0 7.4H10'),
  trash: line('M2.8 4.2h10.4M6.2 4V2.6h3.6V4M4.2 4.4l.6 9h6.4l.6-9M6.8 7v3.8M9.2 7v3.8'),
  help: line('M14.2 8A6.2 6.2 0 1 1 1.8 8a6.2 6.2 0 0 1 12.4 0zM6.2 6.4a1.8 1.8 0 1 1 2.6 1.6c-.6.3-.8.6-.8 1.2M8 11.4v.1'),
  duplicate: line('M6.9 5.5h5.2a1.4 1.4 0 0 1 1.4 1.4v5.2a1.4 1.4 0 0 1-1.4 1.4H6.9a1.4 1.4 0 0 1-1.4-1.4V6.9a1.4 1.4 0 0 1 1.4-1.4zM3.4 10.4a1.3 1.3 0 0 1-.9-1.2V3.9a1.4 1.4 0 0 1 1.4-1.4h5.3c.6 0 1 .4 1.2.9'),
  pipette: line('M10.4 2.6a2.1 2.1 0 0 1 3 3L6.6 12.4l-3.4.9.8-3.4zM8.6 4.2l3.2 3.2'),
  back: line('M8 2.2v7.6M4.8 6.8 8 10l3.2-3.2M3 13.4h10'),
  backward: line('M8 2.8v10M4.2 9.2 8 13l3.8-3.8'),
  forward: line('M8 13.2v-10M4.2 6.8 8 3l3.8 3.8'),
  front: line('M8 13.8V6.2M4.8 9.2 8 6l3.2 3.2M3 2.6h10'),
  zoomin: filled('M6.5 1a5.5 5.5 0 1 0 3.89 9.4l3.4 3.4.7-.7-3.4-3.4A5.5 5.5 0 0 0 6.5 1zm0 1a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9zM6 5v1.5H4.5v1H6V9h1V7.5h1.5v-1H7V5H6z'),
  zoomout: filled('M6.5 1a5.5 5.5 0 1 0 3.89 9.4l3.4 3.4.7-.7-3.4-3.4A5.5 5.5 0 0 0 6.5 1zm0 1a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9zM4 6h5v1H4V6z'),
  copy: filled('M4 1.5H3a2 2 0 0 0-2 2V14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V3.5a2 2 0 0 0-2-2h-1v1h1a1 1 0 0 1 1 1V14a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1h1v-1zM5 0h6a1 1 0 0 1 1 1v3H4V1a1 1 0 0 1 1-1z'),
  save: filled('M2 1a1 1 0 0 0-1 1v12a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V4.5L11.5 1H2zm2 1h5v3H4V2zm4 8a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3zM3 10h10v4H3v-4z'),
}

/** An icon as SVG text, for v-html. */
export function snapIcon(name, size = 16) {
  return `<svg viewBox="0 0 16 16" width="${size}" height="${size}" aria-hidden="true">${SNAP_ICONS[name]}</svg>`
}
