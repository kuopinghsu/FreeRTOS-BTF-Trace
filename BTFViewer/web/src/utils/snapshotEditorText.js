/**
 * Names, hints and colours of the Snapshot Editor.
 *
 * Keep in sync with SnapshotEditorDialog (btf_viewer_pkg/stats.py);
 * tests/test_snapshot_editor_parity.py compares them.
 */

/** The tools from top to bottom: id, key, name, what to do with it. */
export const TOOLS = [
  { id: 'select', key: 'V', name: 'Select', hint: 'Click a shape to change it, or pick a tool to add one. When zoomed in, drag the picture to move it.' },
  { id: 'arrow', key: 'A', name: 'Arrow', hint: 'Drag from the tail to the tip. Shift snaps the angle.' },
  { id: 'dblarrow', key: 'D', name: 'Double arrow', hint: 'Drag from end to end. Shift snaps the angle.' },
  { id: 'line', key: 'L', name: 'Line', hint: 'Drag from end to end. Shift snaps the angle.' },
  { id: 'rect', key: 'R', name: 'Rectangle', hint: 'Drag to draw one. Shift makes it a square.' },
  { id: 'circle', key: 'O', name: 'Ellipse', hint: 'Drag to draw one. Shift makes it a circle.' },
  { id: 'text', key: 'T', name: 'Text', hint: 'Click where the text is to be, type, then press Enter.' },
  { id: 'highlight', key: 'H', name: 'Highlighter', hint: 'Drag along what is to stand out.' },
  { id: 'badge', key: 'S', name: 'Number', hint: 'Click to place number {n}.' },
  { id: 'blur', key: 'B', name: 'Blur', hint: 'Drag over what nobody is to read.' },
  { id: 'crop', key: 'C', name: 'Crop', hint: 'Drag over the part to keep.' },
]
/** Before these there is a line. */
export const TOOL_GROUPS = [1, 6, 9]

const DRAG_ENDS = 'Drag its ends to change it, double-click to label it.'
const DRAG_HANDLES = 'Drag its handles to change the size, double-click to label it.'

export const SHAPE_HINTS = {
  text: 'Drag to move it, double-click to edit it.',
  badge: 'Drag to move it.',
  blur: 'Drag its handles to change the size.',
  highlight: 'Drag its ends to change it.',
  arrow: DRAG_ENDS,
  dblarrow: DRAG_ENDS,
  line: DRAG_ENDS,
  dash: DRAG_ENDS,
  rect: DRAG_HANDLES,
  circle: DRAG_HANDLES,
}

/** The groups of the "?" window: two at the left, two at the right. */
export const SHORTCUTS = [
  ['Tools', [
    ['V', 'Select'],
    ['A / D', 'Arrow, double arrow'],
    ['L', 'Line'],
    ['R / O', 'Rectangle, ellipse'],
    ['T', 'Text'],
    ['H', 'Highlighter'],
    ['S', 'Number'],
    ['B', 'Blur'],
    ['C', 'Crop'],
    ['0 … 9', 'Thickness, 0 is 10'],
    ['Esc', 'Deselect, then back to Select'],
  ]],
  ['View', [
    ['Ctrl++ / Ctrl+-', 'Zoom in, out'],
    ['Ctrl+0', 'Show all of the picture'],
    ['Ctrl+wheel or pinch', 'Zoom at the pointer'],
    ['Space + drag', 'Move the picture, with any tool'],
  ]],
  ['Edit', [
    ['Ctrl+C', 'Copy the picture'],
    ['Ctrl+S', 'Save the picture'],
    ['Ctrl+Z', 'Undo'],
    ['Ctrl+Shift+Z', 'Redo'],
    ['Ctrl+D', 'Duplicate the shape'],
    ['Delete', 'Delete the shape, or the crop'],
    ['← / → / ↑ / ↓', 'Move the shape by 1 pixel'],
    ['Shift+arrow key', 'Move it by 10 pixels'],
    ['[ / ]', 'Send backward, bring forward'],
  ]],
  ['Mouse', [
    ['Shift + drag', 'Square, circle, line at 45°'],
    ['Ctrl + drag', 'Drag a copy of the shape'],
    ['Double-click', 'Edit a text, or label a shape'],
    ['Right-click', 'Menu of the shape'],
  ]],
]

/** A row of bright ones, a row of dark ones, the grays. */
export const COLORS = [
  ['#ff4444', 'Red'], ['#ff8800', 'Orange'], ['#ffdd00', 'Yellow'], ['#44cc44', 'Green'],
  ['#00bbff', 'Sky blue'], ['#4466ff', 'Blue'], ['#9944ff', 'Purple'], ['#ff44aa', 'Pink'],
  ['#cc0000', 'Dark red'], ['#cc5500', 'Brown'], ['#aa9900', 'Olive'], ['#007700', 'Dark green'],
  ['#005588', 'Petrol'], ['#002299', 'Navy'], ['#550099', 'Violet'], ['#000000', 'Black'],
  ['#ffffff', 'White'], ['#cccccc', 'Light gray'], ['#888888', 'Gray'], ['#444444', 'Dark gray'],
]
