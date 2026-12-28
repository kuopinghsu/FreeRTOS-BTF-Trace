/**
 * Text that begins with one of these runs as a formula when a spreadsheet
 * opens the CSV, and names and notes come from traces and shared files. A
 * leading quote mark keeps it text (as in the desktop apps).
 */
const FORMULA_LEAD = /^[=+\-@\t\r]/

/** *v* as it goes into a CSV cell; numbers pass through. */
export function csvGuard(v) {
  return typeof v === 'string' && FORMULA_LEAD.test(v) ? `'${v}` : v
}

/** The text `csvGuard` got. */
export function csvUnguard(v) {
  return v[0] === "'" && FORMULA_LEAD.test(v.slice(1)) ? v.slice(1) : v
}
