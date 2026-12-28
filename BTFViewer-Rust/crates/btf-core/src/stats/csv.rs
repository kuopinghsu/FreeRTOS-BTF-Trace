//! A writer that reproduces Python's `csv.writer(quoting=QUOTE_MINIMAL)`
//! wrapped in `_SafeCsvWriter` (formula-injection sanitising), line
//! terminator `\r\n`, as used by `write_statistics_csv_report`.

use std::fmt::Write as _;

/// One CSV cell. Python's `_csv_sanitize_cell` only touches `str` values, so
/// strings and numbers must stay distinguishable.
#[derive(Clone, Debug)]
pub enum Cell {
    /// A Python `str` (sanitised: a leading `= + - @ \t \r` gets a `'`).
    S(String),
    /// A Python `int` / pre-rendered number (never sanitised).
    N(String),
    /// Python `None` → empty field.
    None,
}

impl From<&str> for Cell {
    fn from(s: &str) -> Self {
        Cell::S(s.to_string())
    }
}
impl From<String> for Cell {
    fn from(s: String) -> Self {
        Cell::S(s)
    }
}
impl From<&String> for Cell {
    fn from(s: &String) -> Self {
        Cell::S(s.clone())
    }
}
impl From<i64> for Cell {
    fn from(v: i64) -> Self {
        Cell::N(v.to_string())
    }
}
impl From<i32> for Cell {
    fn from(v: i32) -> Self {
        Cell::N(v.to_string())
    }
}
impl From<u32> for Cell {
    fn from(v: u32) -> Self {
        Cell::N(v.to_string())
    }
}
impl From<u64> for Cell {
    fn from(v: u64) -> Self {
        Cell::N(v.to_string())
    }
}
impl From<usize> for Cell {
    fn from(v: usize) -> Self {
        Cell::N(v.to_string())
    }
}
/// A raw Python `float` cell → `repr(float)`.
impl From<f64> for Cell {
    fn from(v: f64) -> Self {
        Cell::N(py_float_repr(v))
    }
}
impl<T: Into<Cell>> From<Option<T>> for Cell {
    fn from(v: Option<T>) -> Self {
        v.map(Into::into).unwrap_or(Cell::None)
    }
}

/// Python `repr(float)` (shortest round-trip; scientific when exp < -4 or >= 16).
pub fn py_float_repr(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let a = v.abs();
    if v == 0.0 || (1e-4..1e16).contains(&a) {
        let s = format!("{v:?}");
        // Rust Debug can still use exponent near the edges; normalise.
        if !s.contains('e') {
            return s;
        }
    }
    let s = format!("{v:e}"); // e.g. "1e16", "-1.5e-5"
    let (m, e) = s.split_once('e').unwrap();
    let e: i32 = e.parse().unwrap();
    let sign = if e < 0 { '-' } else { '+' };
    format!("{m}e{sign}{:02}", e.abs())
}

pub const FORMULA_LEAD: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

pub fn sanitize(s: &str) -> String {
    if s.starts_with(FORMULA_LEAD) {
        format!("'{s}")
    } else {
        s.to_string()
    }
}

/// The text `sanitize` got.
pub fn restore(s: &str) -> &str {
    s.strip_prefix('\'').filter(|t| t.starts_with(FORMULA_LEAD)).unwrap_or(s)
}

#[derive(Default)]
pub struct Csv {
    pub out: String,
    /// `cell_transform`: applied to every text cell.
    rename: Option<Box<dyn Fn(&str) -> String>>,
}

impl Csv {
    pub fn new() -> Self {
        Self::default()
    }

    /// A report whose task names are replaced.
    pub fn renaming(f: impl Fn(&str) -> String + 'static) -> Self {
        Self { rename: Some(Box::new(f)), ..Self::default() }
    }

    pub fn renames(&self) -> bool {
        self.rename.is_some()
    }

    pub fn row<I, C>(&mut self, cells: I)
    where
        I: IntoIterator<Item = C>,
        C: Into<Cell>,
    {
        let cells: Vec<String> = cells
            .into_iter()
            .map(|c| match c.into() {
                Cell::S(s) => sanitize(&self.rename.as_ref().map_or(s.clone(), |f| f(&s))),
                Cell::N(s) => s,
                Cell::None => String::new(),
            })
            .collect();
        let n = cells.len();
        for (i, f) in cells.iter().enumerate() {
            if i > 0 {
                self.out.push(',');
            }
            let needs = f.contains([',', '"', '\r', '\n']) || (n == 1 && f.is_empty());
            if needs {
                let _ = write!(self.out, "\"{}\"", f.replace('"', "\"\""));
            } else {
                self.out.push_str(f);
            }
        }
        self.out.push_str("\r\n");
    }

    /// `writer.writerow([])`
    pub fn blank(&mut self) {
        self.out.push_str("\r\n");
    }

    /// Single-cell title row, e.g. `writer.writerow(["Core Migrations"])`.
    pub fn title(&mut self, t: impl Into<String>) {
        self.row([Cell::S(t.into())]);
    }
}

/// Build a heterogenous row: `row![w; "a", 3i64, x]`.
#[macro_export]
macro_rules! csv_row {
    ($w:expr; $($c:expr),* $(,)?) => {
        $w.row(vec![$($crate::stats::csv::Cell::from($c)),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoting_matches_python() {
        let mut w = Csv::new();
        w.row(["a", "b,c", "d\"e", ""]);
        w.row([""]);
        w.blank();
        w.row(["-5"]);
        w.row([Cell::N("-5".into())]);
        assert_eq!(w.out, "a,\"b,c\",\"d\"\"e\",\r\n\"\"\r\n\r\n'-5\r\n-5\r\n");
        assert_eq!(py_float_repr(1e16), "1e+16");
        assert_eq!(py_float_repr(1e-5), "1e-05");
        assert_eq!(py_float_repr(0.0683), "0.0683");
        assert_eq!(py_float_repr(3.0), "3.0");
    }
}
