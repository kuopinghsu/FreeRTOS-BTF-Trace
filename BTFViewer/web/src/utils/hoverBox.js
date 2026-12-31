/** Space between the anchor and the box, in px. */
export const HOVER_BOX_GAP = 10

/**
 * Where a hover box goes that belongs to the point (x, y) of an area: right of
 * it, or left of it when there is no room, and never cut off by the edges.
 */
export function placeHoverBox(x, y, boxW, boxH, areaW, areaH) {
  let left = x + HOVER_BOX_GAP
  if (left + boxW > areaW) left = x - HOVER_BOX_GAP - boxW
  if (left < 0) left = Math.max(0, Math.min(x + HOVER_BOX_GAP, areaW - boxW))
  return {
    left,
    top: Math.max(0, Math.min(y - boxH / 2, areaH - boxH)),
  }
}
