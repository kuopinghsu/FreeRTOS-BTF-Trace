//! Python's `html.parser.HTMLParser(convert_charrefs=True)` and
//! `html.unescape`, as CPython 3.15 tokenises (`Lib/html/parser.py`,
//! `Lib/html/__init__.py`): the Markdown writer keeps HTML tables the model
//! wrote, and which tags and text survive depends on this tokeniser.
//!
//! Only what `feed(text); close()` on one whole text needs is here: with
//! `convert_charrefs` the two passes of `goahead` call the handlers exactly
//! as one pass at end of input does. Comments, declarations and processing
//! instructions are skipped (the Python handlers for them do nothing).
use crate::compare::pyfmt::{lower, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;

/// A Python exception that ends the parse (`ValueError` from `int()`).
#[derive(Debug, PartialEq)]
pub(crate) struct Raised;

/// The overridable `handle_*` methods.
pub(crate) trait Handler {
    fn starttag(&mut self, tag: &str, attrs: &[(String, Option<String>)]) -> Result<(), Raised>;
    fn endtag(&mut self, tag: &str);
    /// `handle_startendtag` (default: start then end).
    fn startendtag(&mut self, tag: &str, attrs: &[(String, Option<String>)]) -> Result<(), Raised> {
        self.starttag(tag, attrs)?;
        self.endtag(tag);
        Ok(())
    }
    fn data(&mut self, data: &str);
}

static HTML5: Lazy<HashMap<String, String>> = Lazy::new(|| {
    let v: Value = serde_json::from_str(include_str!("assets/html5_entities.json")).expect("html5_entities.json");
    v.as_object()
        .map(|m| m.iter().map(|(k, x)| (k.clone(), x.as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default()
});

static CHARREF_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"&(#[0-9]+;?|#[xX][0-9a-fA-F]+;?|[^\t\n\x0c <&#;]{1,32};?)").unwrap());
static ATTR_CHARREF_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"&(#[0-9]+|#[xX][0-9a-fA-F]+|[a-zA-Z][a-zA-Z0-9]*)[;=]?").unwrap());

/// `sys.get_int_max_str_digits()`: `int()` of a longer decimal text raises.
const INT_MAX_STR_DIGITS: usize = 4300;

/// `_invalid_charrefs`.
fn invalid_charref(num: u32) -> Option<char> {
    Some(match num {
        0x00 => '\u{fffd}',
        0x0d => '\r',
        0x80 => '\u{20ac}',
        0x81 => '\u{81}',
        0x82 => '\u{201a}',
        0x83 => '\u{192}',
        0x84 => '\u{201e}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{2c6}',
        0x89 => '\u{2030}',
        0x8a => '\u{160}',
        0x8b => '\u{2039}',
        0x8c => '\u{152}',
        0x8d => '\u{8d}',
        0x8e => '\u{17d}',
        0x8f => '\u{8f}',
        0x90 => '\u{90}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201c}',
        0x94 => '\u{201d}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{2dc}',
        0x99 => '\u{2122}',
        0x9a => '\u{161}',
        0x9b => '\u{203a}',
        0x9c => '\u{153}',
        0x9d => '\u{9d}',
        0x9e => '\u{17e}',
        0x9f => '\u{178}',
        _ => return None,
    })
}

/// `num in _invalid_codepoints`.
fn invalid_codepoint(n: u32) -> bool {
    matches!(n, 0x1..=0x8 | 0xb | 0xe..=0x1f | 0x7f..=0x9f | 0xfdd0..=0xfdef) || (n & 0xfffe) == 0xfffe && n <= 0x10ffff
}

/// `_replace_charref(match)` on group 1.
fn replace_charref(s: &str) -> Result<String, Raised> {
    if let Some(body) = s.strip_prefix('#') {
        let body = body.trim_end_matches(';');
        let num: u128 = if let Some(hex) = body.strip_prefix(['x', 'X']) {
            hex.chars().fold(0u128, |n, c| n.saturating_mul(16).saturating_add(c.to_digit(16).unwrap_or(0) as u128))
        } else {
            if body.len() > INT_MAX_STR_DIGITS {
                return Err(Raised);
            }
            body.chars().fold(0u128, |n, c| n.saturating_mul(10).saturating_add(c.to_digit(10).unwrap_or(0) as u128))
        };
        if num > 0x10ffff {
            return Ok("\u{fffd}".into());
        }
        let num = num as u32;
        if let Some(c) = invalid_charref(num) {
            return Ok(c.to_string());
        }
        if (0xd800..=0xdfff).contains(&num) {
            return Ok("\u{fffd}".into());
        }
        if invalid_codepoint(num) {
            return Ok(String::new());
        }
        return Ok(char::from_u32(num).map(String::from).unwrap_or_default());
    }
    if let Some(v) = HTML5.get(s) {
        return Ok(v.clone());
    }
    // The longest name that is a prefix (as the standard says).
    let ends: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
    for x in (2..ends.len()).rev() {
        if let Some(v) = HTML5.get(&s[..ends[x]]) {
            return Ok(format!("{v}{}", &s[ends[x]..]));
        }
    }
    Ok(format!("&{s}"))
}

/// `html.unescape(s)`.
pub(crate) fn unescape(s: &str) -> Result<String, Raised> {
    if !s.contains('&') {
        return Ok(s.to_string());
    }
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    for m in CHARREF_RE.captures_iter(s) {
        let all = m.get(0).unwrap();
        out.push_str(&s[last..all.start()]);
        out.push_str(&replace_charref(m.get(1).map_or("", |g| g.as_str()))?);
        last = all.end();
    }
    out.push_str(&s[last..]);
    Ok(out)
}

/// `_unescape_attrvalue(s)`.
fn unescape_attrvalue(s: &str) -> Result<String, Raised> {
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    for m in ATTR_CHARREF_RE.find_iter(s) {
        out.push_str(&s[last..m.start()]);
        let r = m.as_str();
        if r.starts_with("&#") || (!r.ends_with('=') && HTML5.contains_key(&r[1..])) {
            out.push_str(&unescape(r)?);
        } else {
            out.push_str(r);
        }
        last = m.end();
    }
    out.push_str(&s[last..]);
    Ok(out)
}

/// `[\t\n\r\f ]`.
fn sp(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\x0c' | ' ')
}

const CDATA_CONTENT_ELEMENTS: [&str; 6] = ["script", "style", "xmp", "iframe", "noembed", "noframes"];
const RCDATA_CONTENT_ELEMENTS: [&str; 2] = ["textarea", "title"];

struct Parser<'h, H: Handler> {
    raw: Vec<char>,
    cdata_elem: Option<Vec<char>>,
    escapable: bool,
    h: &'h mut H,
}

/// `p = Parser(); p.feed(text); p.close()`.
pub(crate) fn parse<H: Handler>(text: &str, handler: &mut H) -> Result<(), Raised> {
    let mut p = Parser { raw: text.chars().collect(), cdata_elem: None, escapable: true, h: handler };
    p.goahead()
}

impl<H: Handler> Parser<'_, H> {
    fn text(&self, a: usize, b: usize) -> String {
        self.raw[a..b.max(a)].iter().collect()
    }

    fn starts(&self, at: usize, lit: &str) -> bool {
        let mut i = at;
        for c in lit.chars() {
            if self.raw.get(i) != Some(&c) {
                return false;
            }
            i += 1;
        }
        true
    }

    fn find(&self, c: char, from: usize) -> Option<usize> {
        (from..self.raw.len()).find(|&i| self.raw[i] == c)
    }

    fn letter_at(&self, i: usize) -> bool {
        self.raw.get(i).is_some_and(|c| c.is_ascii_alphabetic())
    }

    fn emit(&mut self, a: usize, b: usize) -> Result<(), Raised> {
        let s = self.text(a, b);
        if self.escapable {
            let u = unescape(&s)?;
            self.h.data(&u);
        } else {
            self.h.data(&s);
        }
        Ok(())
    }

    /// `self.interesting.search(rawdata, i)` in CDATA / RCDATA mode:
    /// `</elem(?=[\t\n\r\f />])` (ASCII case-insensitive), or `\z`.
    fn cdata_close(&self, elem: &[char], from: usize) -> Option<usize> {
        let n = self.raw.len();
        if elem.iter().collect::<String>() == "plaintext" {
            return Some(n);
        }
        let m = elem.len();
        (from..n).find(|&i| {
            self.raw[i] == '<'
                && self.raw.get(i + 1) == Some(&'/')
                && i + 2 + m < n
                && (0..m).all(|k| self.raw[i + 2 + k].to_ascii_lowercase() == elem[k])
                && (sp(self.raw[i + 2 + m]) || matches!(self.raw[i + 2 + m], '/' | '>'))
        })
    }

    /// `goahead(end=True)` after `goahead(False)`.
    fn goahead(&mut self) -> Result<(), Raised> {
        let n = self.raw.len();
        let mut i = 0;
        while i < n {
            let j = match self.cdata_elem.clone() {
                None => match self.find('<', i) {
                    Some(j) => j,
                    None => {
                        // A character reference cut in half at the end waits
                        // for more text; at the end it is data all the same.
                        let lo = i.max(n.saturating_sub(34));
                        let amp = (lo..n).rev().find(|&k| self.raw[k] == '&');
                        if let Some(a) = amp {
                            if !self.raw[a..].iter().any(|&c| sp(c) || c == ';') {
                                break;
                            }
                        }
                        n
                    }
                },
                Some(elem) => match self.cdata_close(&elem, i) {
                    Some(j) => j,
                    None => break,
                },
            };
            if i < j {
                self.emit(i, j)?;
            }
            i = j;
            if i == n {
                break;
            }
            // rawdata[i] == '<'
            let k: Option<usize> = if self.letter_at(i + 1) {
                self.parse_starttag(i)?
            } else if self.starts(i, "</") {
                self.parse_endtag(i)
            } else if self.starts(i, "<!--") {
                self.parse_comment(i)
            } else if self.starts(i, "<?") {
                self.find('>', i + 2).map(|p| p + 1)
            } else if self.starts(i, "<!") {
                self.parse_html_declaration(i)
            } else {
                self.h.data("<");
                Some(i + 1)
            };
            i = match k {
                Some(k) => k,
                None => {
                    // Unterminated at end of input: only "</" alone is data.
                    if !self.letter_at(i + 1) && self.starts(i, "</") && i + 2 == n {
                        self.h.data("</");
                    }
                    n
                }
            };
        }
        if i < n {
            self.emit(i, n)?;
        }
        Ok(())
    }

    /// `parse_html_declaration(i)`: where it ends (`None`: not terminated).
    fn parse_html_declaration(&self, i: usize) -> Option<usize> {
        if self.starts(i, "<![CDATA[") {
            let n = self.raw.len();
            return (i + 9..n).find(|&j| self.starts(j, "]]>")).map(|j| j + 3);
        }
        // `<!doctype …>` and a bogus comment both end at the first ">".
        let from = if lower(&self.text(i, (i + 9).min(self.raw.len()))) == "<!doctype" { i + 9 } else { i + 2 };
        self.find('>', from).map(|p| p + 1)
    }

    /// `parse_comment(i)`.
    fn parse_comment(&self, i: usize) -> Option<usize> {
        let n = self.raw.len();
        let at = i + 4;
        // An empty comment is closed by the first ">" or "->".
        if self.raw.get(at) == Some(&'>') {
            return Some(at + 1);
        }
        if self.starts(at, "->") {
            return Some(at + 2);
        }
        // `--!?>`
        (at..n).find_map(|j| {
            if self.starts(j, "-->") {
                Some(j + 3)
            } else if self.starts(j, "--!>") {
                Some(j + 4)
            } else {
                None
            }
        })
    }

    /// The optional attribute value after a name ending at `pos`:
    /// `[\t\n\r\f ]*=[\t\n\r\f ]*('…'|"…"|(?!['"])[^>\t\n\r\f ]*)` as a
    /// backtracking engine matches it. `(value start, value end)`.
    fn attr_value(&self, pos: usize) -> Option<(usize, usize)> {
        let n = self.raw.len();
        let mut j = pos;
        while j < n && sp(self.raw[j]) {
            j += 1;
        }
        if self.raw.get(j) != Some(&'=') {
            return None;
        }
        let after_eq = j + 1;
        let mut v = after_eq;
        while v < n && sp(self.raw[v]) {
            v += 1;
        }
        match self.raw.get(v) {
            Some(&q) if q == '\'' || q == '"' => match self.find(q, v + 1) {
                Some(close) => Some((v, close + 1)),
                // No closing quote: with white space after "=" the engine
                // gives one back and takes an empty bare value there.
                None if v > after_eq => Some((v - 1, v - 1)),
                None => None,
            },
            _ => {
                let mut e = v;
                while e < n && self.raw[e] != '>' && !sp(self.raw[e]) {
                    e += 1;
                }
                Some((v, e))
            }
        }
    }

    /// `(?<=['"\t\n\r\f /])` at `j`.
    fn after_sep(&self, j: usize) -> bool {
        j > 0 && (sp(self.raw[j - 1]) || matches!(self.raw[j - 1], '\'' | '"' | '/'))
    }

    /// The end of an attribute name starting at `j` (`None`: no name here).
    fn attr_name_end(&self, j: usize) -> Option<usize> {
        let n = self.raw.len();
        if !self.after_sep(j) || j >= n || sp(self.raw[j]) || matches!(self.raw[j], '/' | '>') {
            return None;
        }
        let mut e = j + 1;
        while e < n && !sp(self.raw[e]) && !matches!(self.raw[e], '/' | '=' | '>') {
            e += 1;
        }
        Some(e)
    }

    /// `locatetagend.match(rawdata, pos).end()`.
    fn locatetagend(&self, pos: usize) -> usize {
        let n = self.raw.len();
        let mut j = pos + 1;
        while j < n && !sp(self.raw[j]) && !matches!(self.raw[j], '/' | '>') {
            j += 1;
        }
        while j < n && (sp(self.raw[j]) || self.raw[j] == '/') {
            j += 1;
        }
        while let Some(e) = self.attr_name_end(j) {
            j = self.attr_value(e).map_or(e, |(_, end)| end);
            while j < n && (sp(self.raw[j]) || self.raw[j] == '/') {
                j += 1;
            }
        }
        if self.raw.get(j) == Some(&'>') {
            j += 1;
        }
        j
    }

    /// `(?:[\t\n\r\f ]|/(?!>))*` from `j`.
    fn skip_tag_space(&self, mut j: usize) -> usize {
        let n = self.raw.len();
        while j < n && (sp(self.raw[j]) || (self.raw[j] == '/' && self.raw.get(j + 1) != Some(&'>'))) {
            j += 1;
        }
        j
    }

    /// `tagfind_tolerant.match(rawdata, pos)`: `(tag, end)`.
    fn tagfind(&self, pos: usize) -> (String, usize) {
        let n = self.raw.len();
        let mut j = pos + 1;
        while j < n && !sp(self.raw[j]) && !matches!(self.raw[j], '/' | '>') {
            j += 1;
        }
        (lower(&self.text(pos, j)), self.skip_tag_space(j))
    }

    /// `parse_starttag(i)`.
    fn parse_starttag(&mut self, i: usize) -> Result<Option<usize>, Raised> {
        let endpos = self.locatetagend(i + 1);
        if self.raw[endpos - 1] != '>' {
            return Ok(None);
        }
        let (tag, mut k) = self.tagfind(i + 1);
        let mut attrs: Vec<(String, Option<String>)> = Vec::new();
        while k < endpos {
            let Some(name_end) = self.attr_name_end(k) else { break };
            let name = lower(&self.text(k, name_end));
            let (value, end) = match self.attr_value(name_end) {
                None => (None, name_end),
                Some((a, b)) => {
                    let quoted = b >= a + 2 && self.raw[a] == self.raw[b - 1] && matches!(self.raw[a], '\'' | '"');
                    let v = if quoted { self.text(a + 1, b - 1) } else { self.text(a, b) };
                    (Some(if v.is_empty() { v } else { unescape_attrvalue(&v)? }), b)
                }
            };
            attrs.push((name, value));
            k = self.skip_tag_space(end);
        }
        let tail = self.text(k.min(endpos), endpos);
        let tail = strip(&tail);
        if tail != ">" && tail != "/>" {
            let junk = self.text(i, endpos);
            self.h.data(&junk);
            return Ok(Some(endpos));
        }
        if tail == "/>" {
            // XHTML-style empty tag: <span attr="value" />
            self.h.startendtag(&tag, &attrs)?;
        } else {
            self.h.starttag(&tag, &attrs)?;
            if CDATA_CONTENT_ELEMENTS.contains(&tag.as_str()) || tag == "plaintext" {
                self.cdata_elem = Some(tag.chars().collect());
                self.escapable = false;
            } else if RCDATA_CONTENT_ELEMENTS.contains(&tag.as_str()) {
                self.cdata_elem = Some(tag.chars().collect());
                self.escapable = true;
            }
        }
        Ok(Some(endpos))
    }

    /// `parse_endtag(i)`.
    fn parse_endtag(&mut self, i: usize) -> Option<usize> {
        self.find('>', i + 2)?;
        if !self.letter_at(i + 2) {
            // "</>" is ignored; anything else is a bogus comment.
            return if self.raw.get(i + 2) == Some(&'>') { Some(i + 3) } else { self.find('>', i + 2).map(|p| p + 1) };
        }
        let j = self.locatetagend(i + 2);
        if self.raw[j - 1] != '>' {
            return None;
        }
        let (tag, _) = self.tagfind(i + 2);
        self.h.endtag(&tag);
        self.cdata_elem = None;
        self.escapable = true;
        Some(j)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Log(Vec<String>);

    impl Handler for Log {
        fn starttag(&mut self, tag: &str, attrs: &[(String, Option<String>)]) -> Result<(), Raised> {
            self.0.push(format!("S:{tag}:{attrs:?}"));
            Ok(())
        }
        fn endtag(&mut self, tag: &str) {
            self.0.push(format!("E:{tag}"));
        }
        fn data(&mut self, data: &str) {
            self.0.push(format!("D:{data}"));
        }
    }

    fn events(text: &str) -> Vec<String> {
        let mut log = Log::default();
        parse(text, &mut log).unwrap();
        log.0
    }

    #[test]
    fn unescape_follows_html5() {
        assert_eq!(unescape("a &amp; b &lt;c&gt; &#65;&#x42; &notit; &unknown; &#0; &#x110000; &#128;").unwrap(),
                   "a & b <c> AB ¬it; &unknown; \u{fffd} \u{fffd} €");
        // `&#1;` is dropped, a surrogate becomes U+FFFD, a bare `&` stays.
        assert_eq!(unescape("&amp &#1; &#xD800; x&y").unwrap(), "&  \u{fffd} x&y");
        assert_eq!(unescape(&format!("&#{};", "1".repeat(4301))), Err(Raised));
    }

    #[test]
    fn tokens() {
        assert_eq!(events("<table><tr><td align='left' colspan=2>a &amp; b</td></tr></table>"), vec![
            "S:table:[]",
            "S:tr:[]",
            "S:td:[(\"align\", Some(\"left\")), (\"colspan\", Some(\"2\"))]",
            "D:a & b",
            "E:td",
            "E:tr",
            "E:table",
        ]);
        assert_eq!(events("a < b <br/> c </> <!-- x --> d <"), vec!["D:a ", "D:<", "D: b ", "S:br:[]", "E:br", "D: c ", "D: ", "D: d ", "D:<"]);
        // An unclosed quote does not swallow the rest: the tag ends at `>`.
        assert_eq!(events("<script>if (a<b) {}</script>x<td x = 'open>y"), vec![
            "S:script:[]",
            "D:if (a<b) {}",
            "E:script",
            "D:x",
            "S:td:[(\"x\", Some(\"\")), (\"'open\", None)]",
            "D:y",
        ]);
        assert_eq!(events("x<style>p{} &amp; rest"), vec!["D:x", "S:style:[]", "D:p{} &amp; rest"]);
        assert_eq!(events("tail &am"), vec!["D:tail &am"]);
    }
}
