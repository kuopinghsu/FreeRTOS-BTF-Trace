//! Python's words for input it cannot read: `json.loads` and
//! `bytes.decode("utf-8")` errors. The command prints them as they are.
use serde_json::Value;
use std::path::Path;

/// `with open(path, encoding="utf-8") as fh: fh.read()`, or `str(exc)`.
pub(crate) fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| crate::ai::report::os_error_text(&e, Some(&path.to_string_lossy())))?;
    decode(bytes)
}

/// UTF-8 text with universal newlines.
pub(crate) fn decode(bytes: Vec<u8>) -> Result<String, String> {
    let text = String::from_utf8(bytes).map_err(|e| utf8_error(e.as_bytes(), e.utf8_error()))?;
    Ok(if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n") } else { text })
}

/// `json.loads(text)`, or `str(JSONDecodeError)`.
pub(crate) fn json_loads(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| json_error(text).unwrap_or_else(|| e.to_string()))
}

/// `str(UnicodeDecodeError)`.
fn utf8_error(bytes: &[u8], e: std::str::Utf8Error) -> String {
    let pos = e.valid_up_to();
    let len = e.error_len().unwrap_or(bytes.len() - pos);
    let reason = match (e.error_len(), bytes[pos]) {
        (None, _) => "unexpected end of data",
        (_, 0x80..=0xc1 | 0xf5..) => "invalid start byte",
        _ => "invalid continuation byte",
    };
    match len {
        1 => format!("'utf-8' codec can't decode byte 0x{:02x} in position {pos}: {reason}", bytes[pos]),
        n => format!("'utf-8' codec can't decode bytes in position {pos}-{}: {reason}", pos + n - 1),
    }
}

/// `str(JSONDecodeError)` for `json.loads(text)`; `None` when Python reads it
/// (it also takes `NaN` and `Infinity`).
pub(crate) fn json_error(text: &str) -> Option<String> {
    let s: Vec<char> = text.chars().collect();
    let scan = Scan { s: &s };
    let (msg, pos) = if s.first() == Some(&'\u{feff}') {
        ("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0)
    } else {
        match scan.value(scan.ws(0)).map(|end| scan.ws(end)) {
            Err(e) => e,
            Ok(end) if end < s.len() => ("Extra data", end),
            Ok(_) => return None,
        }
    };
    let line = s[..pos].iter().filter(|c| **c == '\n').count() + 1;
    let col = s[..pos].iter().rev().take_while(|c| **c != '\n').count() + 1;
    Some(format!("{msg}: line {line} column {col} (char {pos})"))
}

type Scanned = Result<usize, (&'static str, usize)>;

/// The scanner of Python's `json` module: every step gives the index after
/// what it read, or the message and its index.
struct Scan<'a> {
    s: &'a [char],
}

impl Scan<'_> {
    fn is(&self, i: usize, c: char) -> bool {
        self.s.get(i) == Some(&c)
    }

    fn ws(&self, mut i: usize) -> usize {
        while matches!(self.s.get(i), Some(' ' | '\t' | '\n' | '\r')) {
            i += 1;
        }
        i
    }

    fn digits(&self, mut i: usize) -> usize {
        while self.s.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
        }
        i
    }

    fn value(&self, i: usize) -> Scanned {
        match self.s.get(i) {
            Some('"') => return self.string(i),
            Some('{') => return self.items(i, '}'),
            Some('[') => return self.items(i, ']'),
            _ => {}
        }
        for word in ["null", "true", "false", "NaN", "Infinity", "-Infinity"] {
            if word.chars().enumerate().all(|(k, c)| self.is(i + k, c)) {
                return Ok(i + word.len());
            }
        }
        let first = if self.is(i, '-') { i + 1 } else { i };
        let mut end = if self.is(first, '0') { first + 1 } else { self.digits(first) };
        if end == first {
            return Err(("Expecting value", i));
        }
        if self.is(end, '.') && self.digits(end + 1) > end + 1 {
            end = self.digits(end + 1);
        }
        if self.is(end, 'e') || self.is(end, 'E') {
            let exp = end + 1 + usize::from(self.is(end + 1, '+') || self.is(end + 1, '-'));
            if self.digits(exp) > exp {
                end = self.digits(exp);
            }
        }
        Ok(end)
    }

    /// An object or a list, from its opening bracket at `i`.
    fn items(&self, i: usize, close: char) -> Scanned {
        let object = close == '}';
        let mut i = self.ws(i + 1);
        if self.is(i, close) {
            return Ok(i + 1);
        }
        loop {
            if object {
                if !self.is(i, '"') {
                    return Err(("Expecting property name enclosed in double quotes", i));
                }
                i = self.ws(self.string(i)?);
                if !self.is(i, ':') {
                    return Err(("Expecting ':' delimiter", i));
                }
                i = self.ws(i + 1);
            }
            i = self.ws(self.value(i)?);
            if self.is(i, close) {
                return Ok(i + 1);
            }
            if !self.is(i, ',') {
                return Err(("Expecting ',' delimiter", i));
            }
            let comma = i;
            i = self.ws(i + 1);
            if self.is(i, close) {
                let msg = if object { "Illegal trailing comma before end of object" } else { "Illegal trailing comma before end of array" };
                return Err((msg, comma));
            }
        }
    }

    /// A string, from its opening quote at `start`.
    fn string(&self, start: usize) -> Scanned {
        let open = Err(("Unterminated string starting at", start));
        let mut i = start + 1;
        loop {
            match self.s.get(i) {
                None => return open,
                Some('"') => return Ok(i + 1),
                Some('\\') => match self.s.get(i + 1) {
                    None => return open,
                    Some('u') => {
                        if i + 6 > self.s.len() || !self.s[i + 2..i + 6].iter().all(char::is_ascii_hexdigit) {
                            return Err(("Invalid \\uXXXX escape", i + 1));
                        }
                        i += 6;
                    }
                    Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => i += 2,
                    Some(_) => return Err(("Invalid \\escape", i)),
                },
                Some(c) if *c <= '\u{1f}' => return Err(("Invalid control character at", i)),
                Some(_) => i += 1,
            }
        }
    }
}
