//! The suite file as `xml.etree.ElementTree` reads it. A small reader of its
//! own instead of `roxmltree`, because the command prints expat's message and
//! position for a broken file. A DOCTYPE is skipped unchecked, with the
//! entities it may declare, and the file is UTF-8 whatever it says it is.

/// An element; `text` is what comes before its first child.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Elem {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<Elem>,
}

impl Elem {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }

    /// `el.get(a) or el.get(b) or ""`
    pub fn attr_or(&self, names: &[&str]) -> &str {
        names.iter().filter_map(|n| self.get(n)).find(|v| !v.is_empty()).unwrap_or("")
    }

    /// `_xml_child(el, *names)`: the first name that is there wins.
    pub fn child(&self, names: &[&str]) -> Option<&Elem> {
        names.iter().find_map(|n| self.children.iter().find(|c| c.tag == *n))
    }
}

/// `ET.parse(...).getroot()`, or `str(ParseError)`.
pub(super) fn parse(bytes: &[u8]) -> Result<Elem, String> {
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t.to_string(),
        // A character that is never allowed marks the first bad byte.
        Err(e) => String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned() + "\u{ffff}",
    };
    let mut r = Reader { s: text.chars().collect(), i: 0 };
    if r.s.first() == Some(&'\u{feff}') {
        r.i = 1;
    }
    r.document().map_err(|(msg, pos)| {
        let (mut line, mut col) = (1, 0);
        for (k, c) in r.s[..pos].iter().enumerate() {
            match c {
                '\r' | '\n' => {
                    line += usize::from(*c == '\r' || k == 0 || r.s[k - 1] != '\r');
                    col = 0;
                }
                _ => col += 1,
            }
        }
        format!("{msg}: line {line}, column {col}")
    })
}

const INVALID: &str = "not well-formed (invalid token)";
const UNCLOSED: &str = "unclosed token";
const JUNK: &str = "junk after document element";

/// Message and character index.
type Res<T> = Result<T, (&'static str, usize)>;

/// An attribute as written: name, where it starts, and its raw value.
type RawAttr = (String, usize, (usize, usize));

struct Reader {
    s: Vec<char>,
    i: usize,
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

fn is_name_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_name_char(c: char) -> bool {
    matches!(c, '_' | '-' | '.' | '\u{b7}') || c.is_alphanumeric()
}

fn is_xml_char(c: char) -> bool {
    c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}') || is_space(c)
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    /// The next character of the token that began at `start`.
    fn need(&self, start: usize) -> Res<char> {
        self.peek().ok_or((UNCLOSED, start))
    }

    fn invalid<T>(&self) -> Res<T> {
        Err((INVALID, self.i))
    }

    fn expect(&mut self, c: char, start: usize) -> Res<()> {
        if self.need(start)? != c {
            return self.invalid();
        }
        self.i += 1;
        Ok(())
    }

    fn skip_space(&mut self) -> bool {
        let from = self.i;
        while self.peek().is_some_and(is_space) {
            self.i += 1;
        }
        self.i > from
    }

    /// A name; with `colon`, one `prefix:` may lead it.
    fn name(&mut self, start: usize, mut colon: bool) -> Res<String> {
        let from = self.i;
        if !is_name_start(self.need(start)?) {
            return self.invalid();
        }
        while let Some(c) = self.peek() {
            if c == ':' && colon {
                colon = false;
                self.i += 1;
                if !is_name_start(self.need(start)?) {
                    return self.invalid();
                }
            } else if !is_name_char(c) {
                break;
            }
            self.i += 1;
        }
        self.need(start)?;
        Ok(self.s[from..self.i].iter().collect())
    }

    /// Prolog, root element, and what may follow it.
    fn document(&mut self) -> Res<Elem> {
        let first = self.i;
        let mut root = None;
        loop {
            self.skip_space();
            let start = self.i;
            let Some(c) = self.peek() else { return root.ok_or(("no element found", start)) };
            self.i += 1;
            let stray = if root.is_some() { JUNK } else { "syntax error" };
            if c != '<' {
                self.loose(c, start)?;
                return Err((stray, start));
            }
            match self.need(start)? {
                '?' => self.instruction(start, start == first)?,
                '!' => {
                    self.i += 1;
                    match self.need(start)? {
                        '-' => self.comment(start)?,
                        '[' => return Err((stray, start)),
                        c if c.is_ascii_alphabetic() || c == '_' => {
                            let from = self.i;
                            while self.need(start)?.is_ascii_alphabetic() || self.need(start)? == '_' {
                                self.i += 1;
                            }
                            if !matches!(self.need(start)?, ' ' | '\t' | '\n' | '\r' | '%') {
                                return self.invalid();
                            }
                            if root.is_some() || !self.s[from..self.i].iter().eq("DOCTYPE".chars().collect::<Vec<_>>().iter()) {
                                return Err((stray, start));
                            }
                            self.doctype(start)?;
                        }
                        _ => return self.invalid(),
                    }
                }
                c if !is_name_start(c) => return self.invalid(),
                _ if root.is_some() => return Err((JUNK, start)),
                _ => {
                    self.i = start;
                    root = Some(self.element()?);
                }
            }
        }
    }

    /// Text outside the root element, from behind its first character `c`: an
    /// error here goes before the one that nothing may be there.
    fn loose(&mut self, c: char, start: usize) -> Res<()> {
        match c {
            '>' | '[' | ']' | '(' | ')' | '|' | ',' => return Ok(()),
            '"' | '\'' => {
                while self.need(start)? != c {
                    if !is_xml_char(self.need(start)?) {
                        return self.invalid();
                    }
                    self.i += 1;
                }
                self.i += 1;
            }
            '#' => {
                self.name(start, false)?;
            }
            c if is_name_char(c) || c == ':' => {
                while self.peek().is_some_and(|c| is_name_char(c) || c == ':') {
                    self.i += 1;
                }
            }
            _ => return Err((INVALID, start)),
        }
        match self.peek() {
            Some(c) if !is_space(c) && !matches!(c, '>' | '%' | '[' | ')' | ',' | '|') => self.invalid(),
            _ => Ok(()),
        }
    }

    /// `parsePseudoAttribute`: ` name="value"` of the XML declaration up to
    /// `end`, as the ranges of both; `None` when there is no more.
    fn pseudo_attr(&mut self, end: usize) -> Result<Option<[usize; 4]>, usize> {
        let s = &self.s[..end];
        let skip = |mut i: usize| {
            while s.get(i).copied().is_some_and(is_space) {
                i += 1;
            }
            i
        };
        let from = skip(self.i);
        if from == end {
            return Ok(None);
        }
        let mut i = from;
        while s.get(i).is_some_and(|c| *c != '=' && !is_space(*c)) {
            if !s[i].is_ascii() {
                return Err(i);
            }
            i += 1;
        }
        let name_end = i;
        i = skip(i);
        if from == self.i || i == from || s.get(i) != Some(&'=') {
            return Err(if from == self.i { from } else { i });
        }
        i = skip(i + 1);
        let Some(quote) = s.get(i).copied().filter(|c| matches!(c, '"' | '\'')) else { return Err(i) };
        let value = i + 1;
        i = value;
        while s.get(i) != Some(&quote) {
            if !s.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
                return Err(i);
            }
            i += 1;
        }
        self.i = i + 1;
        Ok(Some([from, name_end, value, i]))
    }

    /// `<?xml version="1.0" encoding="UTF-8" standalone="yes"` up to `end`, or
    /// where it goes wrong.
    fn declaration(&mut self, end: usize) -> Result<(), usize> {
        let mut wanted = ["version", "encoding", "standalone"].iter();
        while let Some([a, b, c, d]) = self.pseudo_attr(end)? {
            let word = |a: usize, b: usize| self.s[a..b].iter().collect::<String>();
            let (name, value) = (word(a, b), word(c, d));
            if wanted.len() == 3 && name != "version" || !wanted.any(|w| *w == name) {
                return Err(a);
            }
            let ok = match name.as_str() {
                "encoding" => value.starts_with(|c: char| c.is_ascii_alphabetic()),
                "standalone" => value == "yes" || value == "no",
                _ => true,
            };
            if !ok {
                return Err(c);
            }
        }
        if wanted.len() == 3 { Err(end) } else { Ok(()) }
    }

    /// The rest of `<!DOCTYPE ...>`, which is skipped.
    fn doctype(&mut self, start: usize) -> Res<()> {
        let mut depth = 0;
        loop {
            let c = self.need(start)?;
            self.i += 1;
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                '"' | '\'' => {
                    while self.need(start)? != c {
                        self.i += 1;
                    }
                    self.i += 1;
                }
                '>' if depth <= 0 => return Ok(()),
                _ => {}
            }
        }
    }

    /// `<!-- ... -->` from its first `-`.
    fn comment(&mut self, start: usize) -> Res<()> {
        self.i += 1;
        self.expect('-', start)?;
        loop {
            let c = self.need(start)?;
            if !is_xml_char(c) {
                return self.invalid();
            }
            self.i += 1;
            if c == '-' && self.need(start)? == '-' {
                self.i += 1;
                return self.expect('>', start);
            }
        }
    }

    /// `<?target ...?>` from its `?`; `first`: an XML declaration may be here.
    fn instruction(&mut self, start: usize, first: bool) -> Res<()> {
        self.i += 1;
        let target = self.name(start, false)?;
        let from = self.i;
        if target != "xml" && target.eq_ignore_ascii_case("xml") {
            return self.invalid();
        }
        if !is_space(self.need(start)?) {
            self.expect('?', start)?;
            self.expect('>', start)?;
        } else {
            loop {
                let c = self.need(start)?;
                if !is_xml_char(c) {
                    return self.invalid();
                }
                self.i += 1;
                if c == '?' && self.need(start)? == '>' {
                    self.i += 1;
                    break;
                }
            }
        }
        if target == "xml" {
            if !first {
                return Err(("XML or text declaration not at start of entity", start));
            }
            let after = std::mem::replace(&mut self.i, from);
            self.declaration(after - 2).map_err(|pos| ("XML declaration not well-formed", pos))?;
            self.i = after;
        }
        Ok(())
    }

    /// The root element and everything in it, from its `<`.
    fn element(&mut self) -> Res<Elem> {
        // Open elements: the element, its name as written, its namespaces.
        let mut open: Vec<(Elem, String, Vec<(String, String)>)> = vec![];
        loop {
            let start = self.i;
            let Some(c) = self.peek() else { return Err(("no element found", start)) };
            self.i += 1;
            let mut text = String::new();
            match c {
                '<' => match self.need(start)? {
                    '/' => {
                        self.i += 1;
                        let at = self.i;
                        self.name(start, false)?;
                        while matches!(self.need(start)?, c if is_name_char(c) || c == ':') {
                            self.i += 1;
                        }
                        let name: String = self.s[at..self.i].iter().collect();
                        self.skip_space();
                        self.expect('>', start)?;
                        if open.last().is_none_or(|o| o.1 != name) {
                            return Err(("mismatched tag", at));
                        }
                        let done = open.pop().unwrap().0;
                        match open.last_mut() {
                            Some(parent) => parent.0.children.push(done),
                            None => return Ok(done),
                        }
                    }
                    '!' => {
                        self.i += 1;
                        match self.need(start)? {
                            '-' => self.comment(start)?,
                            '[' => text = self.cdata(start)?,
                            _ => return self.invalid(),
                        }
                    }
                    '?' => self.instruction(start, false)?,
                    _ => {
                        let (name, raw, closed) = self.start_tag(start)?;
                        let mut spaces = open.last().map(|o| o.2.clone()).unwrap_or_default();
                        let el = self.make(start, &name, &raw, &mut spaces)?;
                        if !closed {
                            open.push((el, name, spaces));
                        } else if let Some(parent) = open.last_mut() {
                            parent.0.children.push(el);
                        } else {
                            return Ok(el);
                        }
                    }
                },
                '&' => text.push(self.reference(start)?.map_err(|msg| (msg, start))?),
                ']' if self.s[self.i..].starts_with(&[']', '>']) => return Err((INVALID, start + 2)),
                c if !is_xml_char(c) => return Err((INVALID, start)),
                '\r' if self.peek() == Some('\n') => {}
                c => text.push(if c == '\r' { '\n' } else { c }),
            }
            if let Some(o) = open.last_mut().filter(|o| o.0.children.is_empty()) {
                o.0.text.push_str(&text);
            }
        }
    }

    /// `<![CDATA[ ... ]]>` from its first `[`.
    fn cdata(&mut self, start: usize) -> Res<String> {
        if self.s.len() < self.i + 7 {
            return Err((UNCLOSED, start));
        }
        for c in "[CDATA[".chars() {
            self.expect(c, start)?;
        }
        let from = self.i;
        while !self.s[self.i..].starts_with(&[']', ']', '>']) {
            match self.peek() {
                None => {
                    let brackets = self.s[from..].iter().rev().take(2).take_while(|c| **c == ']').count();
                    return Err(("unclosed CDATA section", self.i - brackets));
                }
                Some(c) if !is_xml_char(c) => return self.invalid(),
                Some(_) => self.i += 1,
            }
        }
        self.i += 3;
        Ok(self.s[from..self.i - 3].iter().collect::<String>().replace("\r\n", "\n").replace('\r', "\n"))
    }

    /// `<name a="b" ...>` from its name: name, attributes, and whether `/>` ends it.
    fn start_tag(&mut self, start: usize) -> Res<(String, Vec<RawAttr>, bool)> {
        let name = self.name(start, true)?;
        let mut attrs = vec![];
        loop {
            let spaced = self.skip_space();
            match self.need(start)? {
                '>' => {
                    self.i += 1;
                    return Ok((name, attrs, false));
                }
                '/' => {
                    self.i += 1;
                    self.expect('>', start)?;
                    return Ok((name, attrs, true));
                }
                _ if !spaced => return self.invalid(),
                _ => {}
            }
            let at = self.i;
            let attr = self.name(start, true)?;
            self.skip_space();
            self.expect('=', start)?;
            self.skip_space();
            let quote = self.need(start)?;
            if !matches!(quote, '"' | '\'') {
                return self.invalid();
            }
            self.i += 1;
            let from = self.i;
            loop {
                match self.need(start)? {
                    c if c == quote => break,
                    '<' => return self.invalid(),
                    '&' => {
                        self.i += 1;
                        let _ = self.reference(start)?;
                    }
                    c if !is_xml_char(c) => return self.invalid(),
                    _ => self.i += 1,
                }
            }
            attrs.push((attr, at, (from, self.i)));
            self.i += 1;
        }
    }

    /// `&name;` or `&#N;` from behind its `&`: the character, or expat's word for a bad one.
    fn reference(&mut self, start: usize) -> Res<Result<char, &'static str>> {
        if self.need(start)? != '#' {
            let name = self.name(start, false)?;
            self.expect(';', start)?;
            return Ok(match name.as_str() {
                "lt" => Ok('<'),
                "gt" => Ok('>'),
                "amp" => Ok('&'),
                "quot" => Ok('"'),
                "apos" => Ok('\''),
                _ => Err("undefined entity"),
            });
        }
        self.i += 1;
        let radix = if self.need(start)? == 'x' { 16 } else { 10 };
        self.i += usize::from(radix == 16);
        let from = self.i;
        let mut n = 0u32;
        while let Some(d) = self.need(start)?.to_digit(radix) {
            n = (n * radix + d).min(0x11_0000);
            self.i += 1;
        }
        if self.i == from {
            return self.invalid();
        }
        self.expect(';', start)?;
        Ok(char::from_u32(n).filter(|c| is_xml_char(*c)).ok_or("reference to invalid character number"))
    }

    /// The element of a start tag, with `{uri}` names (`spaces`: prefix → uri in scope).
    fn make(&mut self, start: usize, name: &str, raw: &[RawAttr], spaces: &mut Vec<(String, String)>) -> Res<Elem> {
        let after = self.i;
        let mut attrs: Vec<(String, String)> = vec![];
        for (k, (attr, at, (from, to))) in raw.iter().enumerate() {
            if raw[..k].iter().any(|r| r.0 == *attr) {
                return Err(("duplicate attribute", *at));
            }
            let mut value = String::new();
            self.i = *from;
            while self.i < *to {
                let c = self.s[self.i];
                self.i += 1;
                match c {
                    '&' => {
                        let amp = self.i - 1;
                        let at = |msg| (msg, if msg == "undefined entity" { start } else { amp });
                        value.push(self.reference(start)?.map_err(at)?);
                    }
                    '\r' if self.peek() == Some('\n') => {}
                    c => value.push(if is_space(c) { ' ' } else { c }),
                }
            }
            match attr.strip_prefix("xmlns") {
                Some("") => spaces.push((String::new(), value)),
                Some(p) if p.starts_with(':') && value.is_empty() => return Err(("must not undeclare prefix", start)),
                Some(p) if p.starts_with(':') => spaces.push((p[1..].to_string(), value)),
                _ => attrs.push((attr.clone(), value)),
            }
        }
        self.i = after;
        let full = |name: &str, default: bool| -> Res<String> {
            let (prefix, local) = name.split_once(':').unwrap_or(("", name));
            if prefix.is_empty() && !default {
                return Ok(local.to_string());
            }
            match spaces.iter().rev().find(|s| s.0 == prefix) {
                Some((_, uri)) if uri.is_empty() => Ok(local.to_string()),
                Some((_, uri)) => Ok(format!("{{{uri}}}{local}")),
                None if prefix == "xml" => Ok(format!("{{http://www.w3.org/XML/1998/namespace}}{local}")),
                None if prefix.is_empty() => Ok(local.to_string()),
                None => Err(("unbound prefix", start)),
            }
        };
        let tag = full(name, true)?;
        for a in &mut attrs {
            a.0 = full(&a.0, false)?;
        }
        Ok(Elem { tag, attrs, ..Default::default() })
    }
}
