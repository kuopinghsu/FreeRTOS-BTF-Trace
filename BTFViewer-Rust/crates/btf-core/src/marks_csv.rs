//! The Marks CSV: `MainWindow._export_marks_csv` / `_import_marks_csv`.
use crate::ai::investigation::py::py_float_str;
use crate::compare::pyfmt::strip;
use crate::stats::csv::sanitize;
use crate::timefmt::format_time_web;

/// `_MAX_CSV_ROWS`, the header included.
const MAX_ROWS: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub bookmark: bool,
    /// In the trace's own time unit.
    pub ns: i64,
    pub label: String,
}

/// The file's text. The rows go by time, bookmarks before annotations.
pub fn export(rows: &[Row], time_scale: &str, decimals: usize) -> String {
    let mut rows: Vec<&Row> = rows.iter().collect();
    rows.sort_by_key(|r| (r.ns, !r.bookmark));
    // The BOM makes Excel read the file as UTF-8 (`utf-8-sig`).
    let mut out = String::from("\u{feff}");
    // `csv.QUOTE_ALL`
    let mut write = |cells: [String; 4]| {
        out.push_str(&cells.map(|c| format!("\"{}\"", c.replace('"', "\"\""))).join(","));
        out.push_str("\r\n");
    };
    write(["type", "time", time_scale, "label"].map(sanitize));
    for r in rows {
        let time = format_time_web(r.ns as f64, time_scale, decimals).replace("µs", "us");
        let kind = if r.bookmark { "bookmark" } else { "annotation" };
        write([kind.into(), sanitize(&time), r.ns.to_string(), sanitize(&r.label)]);
    }
    out
}

/// The marks in a file, in the unit of a trace with `time_scale`. Rows that
/// are not a mark with a time are left out.
pub fn import(text: &str, time_scale: &str) -> Vec<Row> {
    let mult = |unit: &str| match unit {
        "ns" => Some(1.0),
        "us" => Some(1e3),
        "ms" => Some(1e6),
        "s" => Some(1e9),
        _ => None,
    };
    let rows = parse(text.strip_prefix('\u{feff}').unwrap_or(text), MAX_ROWS);
    // `"type","time",<unit>,"label"`
    let header = rows.first().filter(|r| r.first().is_some_and(|c| strip(c).to_lowercase() == "type"));
    let unit = header.and_then(|h| h.get(2)).map(|u| strip(u).to_lowercase()).filter(|u| mult(u).is_some());
    let unit = unit.as_deref().unwrap_or(time_scale);
    let mut out = vec![];
    for cols in &rows[header.is_some() as usize..] {
        let (Some(kind), Some(raw)) = (cols.first(), cols.get(2)) else { continue };
        let bookmark = match strip(kind).to_lowercase().as_str() {
            "bookmark" => true,
            "annotation" => false,
            _ => continue,
        };
        let Some(raw) = py_float_str(raw) else { continue };
        let at = if unit == time_scale { raw } else { raw * mult(unit).unwrap_or(1.0) / mult(time_scale).unwrap_or(1.0) };
        if !at.is_finite() {
            continue;
        }
        out.push(Row { bookmark, ns: crate::names::time_from(at), label: cols.get(3).map(|c| strip(c).to_string()).unwrap_or_default() });
    }
    out
}

/// `csv.reader`: up to `max` rows.
fn parse(text: &str, max: usize) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let mut it = text.chars().peekable();
    while rows.len() < max && it.peek().is_some() {
        let mut row = vec![];
        let mut cell = String::new();
        let mut quoted = false;
        let mut start = true;
        loop {
            match it.next() {
                Some('"') if quoted => {
                    if it.peek() == Some(&'"') {
                        it.next();
                        cell.push('"');
                    } else {
                        quoted = false;
                    }
                }
                Some(c) if quoted => cell.push(c),
                Some('"') if start => (quoted, start) = (true, false),
                Some(',') => {
                    row.push(std::mem::take(&mut cell));
                    start = true;
                }
                c @ (None | Some('\n') | Some('\r')) => {
                    if c == Some('\r') && it.peek() == Some(&'\n') {
                        it.next();
                    }
                    break;
                }
                Some(c) => {
                    cell.push(c);
                    start = false;
                }
            }
        }
        // An empty line is a row without cells.
        if !(row.is_empty() && cell.is_empty() && start) {
            row.push(cell);
        }
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(bookmark: bool, ns: i64, label: &str) -> Row {
        Row { bookmark, ns, label: label.into() }
    }

    /// Times far outside of any trace still leave room to count with.
    #[test]
    fn times_have_a_limit() {
        let rows = import("bookmark,,9e18,a
annotation,,-1e300,b
bookmark,,nan,c
", "ns");
        assert_eq!(rows.iter().map(|r| r.ns).collect::<Vec<_>>(), [crate::names::MAX_TIME, -crate::names::MAX_TIME]);
    }

    #[test]
    fn the_file_reads_back() {
        let marks = [row(false, 1_500, "a \"quoted\", note"), row(true, 1_500, "b"), row(true, 20, "two\nlines"), row(false, 7, "")];
        let text = export(&marks, "ns", 3);
        assert_eq!(
            text,
            "\u{feff}\"type\",\"time\",\"ns\",\"label\"\r\n\
             \"annotation\",\"7.000 ns\",\"7\",\"\"\r\n\
             \"bookmark\",\"20.000 ns\",\"20\",\"two\nlines\"\r\n\
             \"bookmark\",\"1.500 us\",\"1500\",\"b\"\r\n\
             \"annotation\",\"1.500 us\",\"1500\",\"a \"\"quoted\"\", note\"\r\n"
        );
        let mut sorted = marks.to_vec();
        sorted.sort_by_key(|r| (r.ns, !r.bookmark));
        assert_eq!(import(&text, "ns"), sorted);
    }

    #[test]
    fn formulas_are_written_as_text() {
        assert!(export(&[row(true, 1, "=1+1")], "ns", 3).contains("\"'=1+1\""));
    }

    #[test]
    fn the_header_names_the_unit() {
        let text = "type,time,us,label\nbookmark,,2.5,x\n Annotation ,,1e3, y \n";
        assert_eq!(import(text, "ns"), [row(true, 2_500, "x"), row(false, 1_000_000, "y")]);
        assert_eq!(import(text, "ms"), [row(true, 0, "x"), row(false, 1, "y")]);
        assert_eq!(import(&format!("\u{feff}{text}"), "ns").len(), 2, "with a BOM too");
        assert_eq!(import("type,time,h,label\nbookmark,,5,", "us"), [row(true, 5, "")], "an unknown unit is the trace's");
        assert_eq!(import("bookmark,,5", "us"), [row(true, 5, "")], "without a header too");
    }

    #[test]
    fn other_rows_are_left_out() {
        let text = "type,time,ns,label\n\nbookmark,1\nbookmark,,x,l\nbookmark,,inf,l\nbookmark,,nan,l\nflag,,3,l\nbookmark,,4,l";
        assert_eq!(import(text, "ns"), [row(true, 4, "l")]);
        assert!(import("", "ns").is_empty());
    }
}
