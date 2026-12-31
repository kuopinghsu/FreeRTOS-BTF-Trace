//! `markdown_to_safe_html` (ai_assistant.py): the subset of Markdown an AI
//! reply uses, as safe HTML — inline code / bold / italic / links /
//! `jump:TIME` / `range:LO/HI`, headings, lists, quotes, code fences,
//! Markdown and HTML tables, `<details>` folds and Mermaid diagrams.
use super::htmlparse::{self, Handler, Raised};
use super::mermaid::mermaid_block_html;
use super::pyx::{
    btf_highlight_href, btf_jump_href, btf_range_href, dec_add, decimal_value, int_text, is_digit, url_quote, url_unquote,
    word_boundary, CI_I, WS,
};
use crate::ai::evidence::{evidence_fold_id, EVIDENCE_SUBFOLDS_ALL};
use crate::compare::pyfmt::{html_escape, lower, py_isspace, strip};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashSet;

fn re(p: String) -> Regex {
    Regex::new(&p).expect("markdown regex")
}

static JUMP_RE: Lazy<Regex> = Lazy::new(|| re(r"jump:([0-9]+(?:\.[0-9]+)?)".into()));
static JUMP_FULL_RE: Lazy<Regex> = Lazy::new(|| re(r"^jump:([0-9]+(?:\.[0-9]+)?)$".into()));
static RANGE_RE: Lazy<Regex> = Lazy::new(|| re(r"range:([0-9]+(?:\.[0-9]+)?)/([0-9]+(?:\.[0-9]+)?)".into()));
static RANGE_FULL_RE: Lazy<Regex> = Lazy::new(|| re(r"^range:([0-9]+(?:\.[0-9]+)?)/([0-9]+(?:\.[0-9]+)?)$".into()));
static INLINE_CODE_RE: Lazy<Regex> = Lazy::new(|| re(r"`([^`\n]+)`".into()));
/// The text of a link may hold a task's [id].
static LINK_RE: Lazy<Regex> = Lazy::new(|| re(r"\[((?:[^\[\]]|\[[^\[\]]*\])+)\]\(([^)]+)\)".into()));
static STASH_RE: Lazy<Regex> = Lazy::new(|| re("\x00MD([0-9]+)\x00".into()));
static HIGHLIGHT_HREF_RE: Lazy<Regex> =
    Lazy::new(|| re(format!(r"(?i)btfh{CI_I}ghl{CI_I}ght:(?://)?(?:task/)?(.+)$")));
static TABLE_ALIGN_RE: Lazy<Regex> = Lazy::new(|| re(r"^:?-{1,}:?$".into()));
static HTML_TABLE_START_RE: Lazy<Regex> = Lazy::new(|| re(r"(?i)^<table".into()));
static HTML_TABLE_END_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)</table{WS}*>")));
static WS_RUN_RE: Lazy<Regex> = Lazy::new(|| re(format!("{WS}+")));
static MERMAID_BARE_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)^(?:graph|flowchart){WS}+(?:TB|TD|BT|RL|LR)")));
static SEQUENCE_BARE_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)^sequenced{CI_I}agram$")));
static BLOCK_START_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"^(?:#{{1,4}}{WS}+|[-*+]{WS}+|\d+\.{WS}+)")));
static DETAILS_TAG_RE: Lazy<Regex> =
    Lazy::new(|| re(format!(r"(?i)`[^`]*`|(<deta{CI_I}ls\b[^>]*>|</deta{CI_I}ls>|<summary>.*?</summary>)")));
static DETAILS_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)^<deta{CI_I}ls")));
static DETAILS_END_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)^</deta{CI_I}ls>{WS}*$")));
static SUMMARY_RE: Lazy<Regex> = Lazy::new(|| re(r"(?i)^<summary>".into()));
static SUMMARY_END_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)</summary>{WS}*$")));
static OPEN_RE: Lazy<Regex> = Lazy::new(|| re(r"(?i)open".into()));
static FOLD_L2_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)a{CI_I}-ev-fold-l2")));
static FOLD_L1_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"(?i)a{CI_I}-ev-fold-l1")));
static HR_RE: Lazy<Regex> = Lazy::new(|| re(r"^(?:-{3,}|\*{3,}|_{3,})$".into()));
static HEADING_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"^(#{{1,4}}){WS}+(.+)$")));
static HEADING_START_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"^#{{1,4}}{WS}+")));
static QUOTE_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"^>{WS}?")));
static UL_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"^[-*+]{WS}+(.*)$")));
static OL_RE: Lazy<Regex> = Lazy::new(|| re(format!(r"^(\d+)\.{WS}+(.*)$")));

/// How [`markdown_to_safe_html`] writes: Python's keyword arguments.
#[derive(Clone, Copy, Debug)]
pub struct MdOptions<'a> {
    /// `as_img`: the chat pane (Mermaid as an image, folds as `btffold:`
    /// toggles). `false` is the HTML export: inline SVG and `<details>`.
    pub as_img: bool,
    pub is_dark: bool,
    /// `open_folds` / `closed_folds`: fold ids the user expanded / closed.
    pub open_folds: Option<&'a HashSet<String>>,
    pub closed_folds: Option<&'a HashSet<String>>,
    /// `ai_mermaid._svg_sans_family()`: the font family named in diagrams.
    pub font_family: &'a str,
    /// For [`answer_tree`]: diagrams as their source, folds with their id.
    tree: bool,
}

impl<'a> MdOptions<'a> {
    /// What the HTML report uses: `as_img=False, is_dark=False`.
    pub fn export(font_family: &'a str) -> Self {
        MdOptions::new(false, false, None, None, font_family)
    }

    pub fn new(as_img: bool, is_dark: bool, open_folds: Option<&'a HashSet<String>>, closed_folds: Option<&'a HashSet<String>>, font_family: &'a str) -> Self {
        MdOptions { as_img, is_dark, open_folds, closed_folds, font_family, tree: false }
    }
}

// ---- inline -------------------------------------------------------------------------

/// An underscore next to one of these is part of a name (`Sensor_Task_A`), not a mark.
fn in_word(x: char) -> bool {
    x == '_' || x.is_ascii_alphanumeric()
}

/// Where the `**…**` that opens at `i` closes. Two stars are no mark with a
/// space inside of them (`char **argv, int **p`).
fn star_bold_end(c: &[char], i: usize) -> Option<usize> {
    let stars = |k: usize| c.get(k) == Some(&'*') && c.get(k + 1) == Some(&'*');
    if c.get(i + 2).map_or(true, |x| py_isspace(*x)) {
        return None;
    }
    let e = (i + 2..c.len()).find(|&k| c[k] == '\n' || stars(k))?;
    (e > i + 2 && stars(e) && !py_isspace(c[e - 1])).then_some(e)
}

/// `_MD_BOLD_RE.sub(…)`: `**…**`, or `__…__` at word boundaries → `<strong>…</strong>`.
fn sub_bold(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < n {
        let open = c[i] == '*' || (c[i] == '_' && (i == 0 || !in_word(c[i - 1])));
        if i + 1 < n && open && c[i + 1] == c[i] {
            let star = c[i] == '*';
            let mut k = i + 2;
            let mut close = if star { star_bold_end(&c, i) } else { None };
            while !star && k < n && c[k] != '\n' {
                if k + 2 < n && c[k + 1] == '_' && c[k + 2] == '_' && !c.get(k + 3).is_some_and(|x| in_word(*x)) {
                    close = Some(k + 1);
                    break;
                }
                k += 1;
            }
            if let Some(e) = close {
                out.push_str("<strong>");
                out.extend(&c[i + 2..e]);
                out.push_str("</strong>");
                i = e + 2;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// `_MD_ITALIC_RE.sub(…)`: a lone `*…*` or `_…_` at word boundaries →
/// `<em>…</em>`. A star with a space inside (`3 * 4`) or a word outside
/// (`vTask*`, `3*4*5`) is no mark.
fn sub_italic(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < n {
        let d = c[i];
        let mark = |x: char| x == d || in_word(x);
        let inside = |x: char| x != d && !(d == '*' && py_isspace(x));
        if (d == '*' || d == '_') && (i == 0 || !mark(c[i - 1])) && c.get(i + 1).is_some_and(|x| inside(*x)) {
            let mut k = i + 1;
            let mut close = None;
            while k < n && c[k] != '\n' {
                let e = k + 1;
                if e < n && c[e] == d && inside(c[k]) && !c.get(e + 1).is_some_and(|x| mark(*x)) {
                    close = Some(e);
                    break;
                }
                k += 1;
            }
            if let Some(e) = close {
                out.push_str("<em>");
                out.extend(&c[i + 1..e]);
                out.push_str("</em>");
                i = e + 1;
                continue;
            }
        }
        out.push(d);
        i += 1;
    }
    out
}

/// `parse_btf_highlight_href(href)`.
fn parse_btf_highlight_href(href: &str) -> String {
    match HIGHLIGHT_HREF_RE.captures(strip(href)) {
        Some(m) => url_unquote(strip(m.get(1).map_or("", |g| g.as_str())).trim_start_matches('/')),
        None => String::new(),
    }
}

const LINK_SCHEMES: [&str; 12] = [
    "http://",
    "https://",
    "btfjump:",
    "btfrange:",
    "btfhighlight:",
    "btfhyp:",
    "btfscope:",
    "btfexp:",
    "btfnext:",
    "btftool:",
    "btfstats:",
    "mailto:",
];

fn jump_link(time: &str) -> String {
    format!("<a href=\"{}\" class=\"ai-jump\">jump:{time}</a>", btf_jump_href(time))
}

fn range_link(lo: &str, hi: &str) -> String {
    format!("<a href=\"{}\" class=\"ai-jump\">range:{lo}/{hi}</a>", btf_range_href(lo, hi))
}

/// `_md_inline_to_html_escaped(text)`: escape, then inline code, links,
/// bold, italic, `range:` and `jump:` links.
pub fn md_inline_to_html_escaped(text: &str) -> String {
    let mut placeholders: Vec<String> = Vec::new();
    let mut stash = |frag: String| -> String {
        placeholders.push(frag);
        format!("\x00MD{}\x00", placeholders.len() - 1)
    };
    // Code first, for the whole line: bold may begin before a name in
    // backticks and end after it. A NUL would look like a placeholder.
    let text = text.replace('\0', "");
    let mut codes: Vec<String> = Vec::new();
    let seg = INLINE_CODE_RE.replace_all(&text, |m: &regex::Captures| {
        let val = &m[1];
        codes.push(val.to_string());
        // Models often wrap jump:TIME in backticks; those stay links.
        let v = strip(val);
        if let Some(rm) = RANGE_FULL_RE.captures(v) {
            stash(range_link(&rm[1], &rm[2]))
        } else if let Some(jm) = JUMP_FULL_RE.captures(v) {
            stash(jump_link(&jm[1]))
        } else {
            stash(format!("<code>{}</code>", html_escape(val)))
        }
    });

    let mut result = String::with_capacity(seg.len() + 16);
    let mut seglast = 0;
    for lm in LINK_RE.captures_iter(&seg) {
        let all = lm.get(0).unwrap();
        result.push_str(&html_escape(&seg[seglast..all.start()]));
        // Code in a link's text stays code: `jump:5` must not be a link in it.
        let label = html_escape(&lm[1]);
        let label = STASH_RE.replace_all(&label, |m: &regex::Captures| {
            let code = m[1].parse::<usize>().ok().and_then(|i| codes.get(i));
            format!("<code>{}</code>", html_escape(code.map_or("", |c| c.as_str())))
        });
        let mut href = strip(&lm[2]).to_string();
        if !href.contains('\0') && lower(&href).starts_with("btfhighlight:") {
            let name = parse_btf_highlight_href(&href);
            if !name.is_empty() {
                href = btf_highlight_href(&name);
            }
        }
        let low = lower(&href);
        if !href.contains('\0') && LINK_SCHEMES.iter().any(|p| low.starts_with(p)) {
            result.push_str(&stash(format!("<a href=\"{}\">{label}</a>", html_escape(&href))));
        } else {
            result.push_str(&html_escape(all.as_str()));
        }
        seglast = all.end();
    }
    result.push_str(&html_escape(&seg[seglast..]));
    let result = sub_italic(&sub_bold(&result));
    let result = RANGE_RE.replace_all(&result, |m: &regex::Captures| stash(range_link(&m[1], &m[2])));
    let mut result = JUMP_RE.replace_all(&result, |m: &regex::Captures| stash(jump_link(&m[1]))).into_owned();
    for (i, frag) in placeholders.iter().enumerate() {
        let key = format!("\x00MD{i}\x00");
        if result.contains(&key) {
            result = result.replace(&key, frag);
        }
    }
    result
}

// ---- Markdown tables ----------------------------------------------------------------

/// `_ai_md_th_style(is_dark)`.
fn th_style(is_dark: bool) -> &'static str {
    if is_dark {
        "border:1px solid #3a4658;padding:4px 8px;background:#243044;color:#e8eef6;font-weight:600;word-wrap:break-word;"
    } else {
        "border:1px solid #DDDDDD;padding:4px 8px;background:#E8EEF4;color:#1E1E1E;font-weight:600;word-wrap:break-word;"
    }
}

/// `_ai_md_td_style(is_dark)`.
fn td_style(is_dark: bool) -> &'static str {
    if is_dark {
        "border:1px solid #3a4658;padding:4px 8px;background:#1a2230;color:#dbe2ea;word-wrap:break-word;"
    } else {
        "border:1px solid #DDDDDD;padding:4px 8px;background:#FFFFFF;color:#1E1E1E;word-wrap:break-word;"
    }
}

const TABLE_OPEN: &str =
    "<table class=\"ai-md-table\" width=\"100%\" cellspacing=\"0\" cellpadding=\"4\" style=\"table-layout:fixed;\">";

/// `_split_md_table_row(line)`: cells between `|` (`\|` is a literal bar).
fn split_md_table_row(line: &str) -> Vec<String> {
    let mut s = strip(line);
    if let Some(rest) = s.strip_prefix('|') {
        s = rest;
    }
    if s.ends_with('|') && !s.ends_with("\\|") {
        s = &s[..s.len() - 1];
    }
    let mut cells = Vec::new();
    let mut start = 0;
    let mut prev = '\0';
    for (i, ch) in s.char_indices() {
        if ch == '|' && prev != '\\' {
            cells.push(&s[start..i]);
            start = i + 1;
        }
        prev = ch;
    }
    cells.push(&s[start..]);
    cells.into_iter().map(|p| strip(p).replace("\\|", "|")).collect()
}

/// `_is_md_table_separator(line)`.
fn is_md_table_separator(line: &str) -> bool {
    if !line.contains('|') {
        return false;
    }
    split_md_table_row(line).iter().all(|cell| {
        let compact = WS_RUN_RE.replace_all(cell, "");
        !compact.is_empty() && TABLE_ALIGN_RE.is_match(&compact)
    })
}

/// `_md_table_aligns(sep_line, ncols)`.
fn md_table_aligns(sep_line: &str, ncols: usize) -> Vec<&'static str> {
    let cells = split_md_table_row(sep_line);
    (0..ncols)
        .map(|i| {
            let compact = cells.get(i).map(|c| WS_RUN_RE.replace_all(c, "").into_owned()).unwrap_or_default();
            match (compact.starts_with(':'), compact.ends_with(':')) {
                (true, true) => "center",
                (false, true) => "right",
                _ => "left",
            }
        })
        .collect()
}

/// `_md_table_html(header, aligns, rows, is_dark=)`.
fn md_table_html(header: &[String], aligns: &[&str], rows: &[Vec<String>], is_dark: bool) -> String {
    let ncols = header.len().max(1);
    let row_html = |tag: &str, cells: &[String]| -> String {
        let style = if tag == "th" { th_style(is_dark) } else { td_style(is_dark) };
        let mut out = String::from("<tr>");
        for i in 0..ncols {
            let text = cells.get(i).map_or("", |s| s.as_str());
            let al = aligns.get(i).copied().unwrap_or("left");
            out.push_str(&format!("<{tag} align=\"{al}\" style=\"{style}\">{}</{tag}>", md_inline_to_html_escaped(text)));
        }
        out.push_str("</tr>");
        out
    };
    let body: String = rows.iter().map(|r| row_html("td", r)).collect();
    format!("{TABLE_OPEN}<thead>{}</thead><tbody>{body}</tbody></table>", row_html("th", header))
}

// ---- HTML tables --------------------------------------------------------------------

/// `_SafeAiTableHtmlParser`: table markup only; scripts and event-handler
/// attributes are dropped.
struct SafeTable {
    parts: Vec<String>,
    skip: usize,
    saw_table: bool,
    is_dark: bool,
}

const KEEP: [&str; 9] = ["table", "thead", "tbody", "tfoot", "tr", "th", "td", "caption", "br"];
const SKIP_INNER: [&str; 8] = ["script", "style", "iframe", "object", "embed", "link", "meta", "svg"];

/// `int(val)` after `str(val).isdigit()`: `None` when not all digits,
/// `Err` where Python's `int()` raises.
fn digits_value(val: &str) -> Option<Result<String, Raised>> {
    if val.is_empty() || !val.chars().all(is_digit) {
        return None;
    }
    if val.chars().count() > 4300 || !val.chars().all(|c| decimal_value(c).is_some()) {
        return Some(Err(Raised));
    }
    Some(int_text(val).ok_or(Raised))
}

impl Handler for SafeTable {
    fn starttag(&mut self, tag: &str, attrs: &[(String, Option<String>)]) -> Result<(), Raised> {
        let tag = lower(tag);
        if SKIP_INNER.contains(&tag.as_str()) {
            self.skip += 1;
            return Ok(());
        }
        if self.skip > 0 || !KEEP.contains(&tag.as_str()) {
            return Ok(());
        }
        if tag == "table" {
            self.saw_table = true;
            self.parts.push(TABLE_OPEN.into());
            return Ok(());
        }
        if tag == "br" {
            self.parts.push("<br>".into());
            return Ok(());
        }
        let mut extra: Vec<String> = Vec::new();
        let mut align = String::new();
        for (key, val) in attrs {
            let key = lower(key);
            let val = val.as_deref().unwrap_or("");
            let low = lower(val);
            if key == "align" && matches!(low.as_str(), "left" | "right" | "center") {
                align = low;
            } else if key == "colspan" || key == "rowspan" {
                if let Some(n) = digits_value(val) {
                    let n = n?;
                    if n.len() <= 2 && (1..=32).contains(&n.parse::<u32>().unwrap_or(0)) {
                        extra.push(format!("{key}=\"{n}\""));
                    }
                }
            }
        }
        if tag == "th" || tag == "td" {
            if !align.is_empty() {
                extra.push(format!("align=\"{align}\""));
            }
            let style = if tag == "th" { th_style(self.is_dark) } else { td_style(self.is_dark) };
            extra.push(format!("style=\"{style}\""));
        }
        let attr = if extra.is_empty() { String::new() } else { format!(" {}", extra.join(" ")) };
        self.parts.push(format!("<{tag}{attr}>"));
        Ok(())
    }

    fn endtag(&mut self, tag: &str) {
        let tag = lower(tag);
        if SKIP_INNER.contains(&tag.as_str()) {
            self.skip = self.skip.saturating_sub(1);
            return;
        }
        if self.skip > 0 || !KEEP.contains(&tag.as_str()) || tag == "br" {
            return;
        }
        self.parts.push(format!("</{tag}>"));
    }

    fn startendtag(&mut self, tag: &str, attrs: &[(String, Option<String>)]) -> Result<(), Raised> {
        if lower(tag) == "br" && self.skip == 0 {
            self.parts.push("<br>".into());
            return Ok(());
        }
        self.starttag(tag, attrs)?;
        self.endtag(tag);
        Ok(())
    }

    fn data(&mut self, data: &str) {
        if self.skip > 0 || data.is_empty() {
            return;
        }
        self.parts.push(md_inline_to_html_escaped(data));
    }
}

/// `_sanitize_html_table_block(block, is_dark=)`: `""` when the block is
/// not a table (or Python's parser raises).
pub fn sanitize_html_table_block(block: &str, is_dark: bool) -> String {
    let mut h = SafeTable { parts: Vec::new(), skip: 0, saw_table: false, is_dark };
    if htmlparse::parse(block, &mut h).is_err() {
        return String::new();
    }
    let joined = h.parts.concat();
    let out = strip(&joined);
    if !h.saw_table || !lower(out).contains("<table") {
        return String::new();
    }
    out.to_string()
}

// ---- folds --------------------------------------------------------------------------

/// `_btf_fold_href(action, fold_id)`.
pub(crate) fn btf_fold_href(open: bool, fold_id: &str) -> String {
    format!("btffold:{}/{}", if open { "open" } else { "close" }, url_quote(fold_id))
}

/// `_ai_fold_box_wrap(inner_html, depth=, is_dark=)`.
fn fold_box_wrap(inner_html: &str, depth: usize, is_dark: bool) -> String {
    let level = if depth >= 2 { 2 } else { 1 };
    let (border, bg) = match (is_dark, level) {
        (true, 1) => ("#3a4658", "#1a2230"),
        (true, _) => ("#2f3848", "#161c28"),
        (false, 1) => ("#c5ced9", "#ffffff"),
        (false, _) => ("#d9e0ea", "#f4f6f9"),
    };
    let margin = if level == 1 { "6px 0 4px 0" } else { "4px 0 4px 10px" };
    format!(
        "<table class=\"ai-ev-fold-box ai-ev-fold-box-l{level}\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" style=\"margin:{margin};table-layout:fixed;\"><tr><td bgcolor=\"{bg}\" style=\"border:1px solid {border};padding:4px 8px;\">{inner_html}</td></tr></table>"
    )
}

/// `_ai_fold_toggle_html(title_html, fold_id, expanded=, is_dark=, depth=)`:
/// the ▸/▾ header of a chat fold.
pub(crate) fn fold_toggle_html(title_html: &str, fold_id: &str, expanded: bool, is_dark: bool, depth: usize) -> String {
    let mark = if expanded { "▾" } else { "▸" };
    let level = if depth >= 2 { 2 } else { 1 };
    let color = match (level, is_dark) {
        (1, true) => "#c5d0dc",
        (1, false) => "#333333",
        (_, true) => "#a8b4c4",
        (_, false) => "#555555",
    };
    format!(
        "<p style=\"margin:2px 0;\"><a class=\"ai-fold-toggle ai-fold-toggle-l{level}\" href=\"{}\" style=\"color:{color};text-decoration:none;font-weight:600;\">{mark} {title_html}</a></p>",
        btf_fold_href(!expanded, fold_id)
    )
}

/// `re.search(r"\b<word>\b", s, re.I)` for a word matched by `re`.
fn has_word(re: &Regex, s: &str) -> bool {
    re.find_iter(s).any(|m| word_boundary(s, m.start()) && word_boundary(s, m.end()))
}

/// `re.match(r"^<prefix>\b", s, re.I)` for a prefix matched by `re`.
fn starts_word(re: &Regex, s: &str) -> bool {
    re.find(s).is_some_and(|m| word_boundary(s, m.end()))
}

/// Is this the first line of a diagram that has no ```mermaid fence? (Prose
/// may begin with "Graph …" as well.)
fn starts_diagram(stripped: &str) -> bool {
    starts_word(&MERMAID_BARE_RE, stripped) || SEQUENCE_BARE_RE.is_match(stripped)
}

/// `_split_details_line(line)`: the tags of a fold on lines of their own;
/// models also write `<details><summary>Title</summary>text</details>` on one line.
fn split_details_line(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut last = 0;
    for m in DETAILS_TAG_RE.captures_iter(line).filter_map(|c| c.get(1)) {
        parts.extend([&line[last..m.start()], m.as_str()]);
        last = m.end();
    }
    parts.push(&line[last..]);
    parts.retain(|p| !strip(p).is_empty());
    if parts.is_empty() {
        parts.push(line);
    }
    parts
}

// ---- blocks -------------------------------------------------------------------------

/// `markdown_to_safe_html(text, as_img=, is_dark=, open_folds=, closed_folds=)`.
pub fn markdown_to_safe_html(text: &str, o: &MdOptions) -> String {
    to_html(text, o, 0)
}

fn to_html(text: &str, o: &MdOptions, fold_depth: usize) -> String {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let raw = strip(&norm);
    if raw.is_empty() {
        return String::new();
    }
    let mut lines: Vec<&str> = raw.split('\n').collect();
    let mut n = lines.len();
    let mut out = String::new();
    let mut para: Vec<&str> = Vec::new();
    let empty = HashSet::new();
    let opened = o.open_folds.unwrap_or(&empty);
    let closed = o.closed_folds.unwrap_or(&empty);

    fn flush(para: &mut Vec<&str>, out: &mut String) {
        if para.is_empty() {
            return;
        }
        let body: Vec<String> = para.iter().map(|s| md_inline_to_html_escaped(strip(s))).collect();
        out.push_str(&format!("<p>{}</p>", body.join("<br>")));
        para.clear();
    }
    let mermaid = |code: &[&str]| {
        let source = code.join("\n");
        if o.tree {
            return format!("<pre class=\"mermaid\">{}</pre>", html_escape(&source));
        }
        mermaid_block_html(&source, o.as_img, o.as_img, o.is_dark, o.font_family)
    };

    let mut i = 0;
    while i < n {
        let line = lines[i];
        let stripped = strip(line);

        if stripped.starts_with("```") {
            flush(&mut para, &mut out);
            let lang = strip(&stripped[3..]);
            i += 1;
            let mut code: Vec<&str> = Vec::new();
            while i < n && !strip(lines[i]).starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            if i < n {
                i += 1;
            }
            if lower(lang) == "mermaid" {
                out.push_str(&mermaid(&code));
                continue;
            }
            let cls = if lang.is_empty() { String::new() } else { format!(" class=\"language-{}\"", html_escape(lang)) };
            out.push_str(&format!("<pre><code{cls}>{}</code></pre>", html_escape(&code.join("\n"))));
            continue;
        }

        // Models often leave the ```mermaid fence out.
        if starts_diagram(stripped) {
            flush(&mut para, &mut out);
            let mut code: Vec<&str> = Vec::new();
            while i < n {
                let s = strip(lines[i]);
                if s.is_empty() || s.starts_with("```") {
                    break;
                }
                if !code.is_empty() && BLOCK_START_RE.is_match(s) {
                    break;
                }
                code.push(lines[i]);
                i += 1;
            }
            out.push_str(&mermaid(&code));
            continue;
        }

        if stripped.is_empty() {
            flush(&mut para, &mut out);
            i += 1;
            continue;
        }

        // Collapsible Evidence folds: <details class="ai-ev-fold">…</details>
        if starts_word(&DETAILS_RE, stripped) {
            flush(&mut para, &mut out);
            lines.splice(i..i + 1, split_details_line(line));
            n = lines.len();
            let stripped = strip(lines[i]);
            let is_open_attr = has_word(&OPEN_RE, stripped);
            i += 1;
            let mut summary = String::new();
            let mut body: Vec<&str> = Vec::new();
            let mut depth = 1;
            let mut in_code = false;
            while i < n && depth > 0 {
                if !in_code {
                    let pieces = split_details_line(lines[i]);
                    if pieces.len() > 1 {
                        lines.splice(i..i + 1, pieces);
                        n = lines.len();
                    }
                }
                let s = strip(lines[i]);
                if s.starts_with("```") {
                    in_code = !in_code;
                }
                if starts_word(&DETAILS_RE, s) {
                    depth += 1;
                    body.push(lines[i]);
                    i += 1;
                    continue;
                }
                if DETAILS_END_RE.is_match(s) {
                    depth -= 1;
                    if depth > 0 {
                        body.push(lines[i]);
                    }
                    i += 1;
                    continue;
                }
                if summary.is_empty() && SUMMARY_RE.is_match(s) {
                    let a = SUMMARY_RE.replace(s, "");
                    summary = strip(&SUMMARY_END_RE.replace(&a, "")).to_string();
                    i += 1;
                    continue;
                }
                body.push(lines[i]);
                i += 1;
            }
            let title = if summary.is_empty() { "Details" } else { summary.as_str() };
            let joined = body.join("\n");
            let body_text = strip(&joined);
            let fold_id = evidence_fold_id(title, body_text);
            let expanded = if opened.contains(EVIDENCE_SUBFOLDS_ALL) {
                true
            } else if closed.contains(&fold_id) {
                false
            } else if opened.contains(&fold_id) {
                true
            } else {
                is_open_attr
            };
            let level2 = if has_word(&FOLD_L2_RE, stripped) {
                true
            } else if has_word(&FOLD_L1_RE, stripped) {
                false
            } else {
                fold_depth >= 1
            };
            let toggle_depth = if level2 { 2 } else { 1 };
            let title_html = md_inline_to_html_escaped(title);
            if o.tree {
                let open = if expanded { " open" } else { "" };
                let inner = if expanded { to_html(body_text, o, fold_depth + 1) } else { String::new() };
                out.push_str(&format!("<details id=\"{}\" class=\"l{toggle_depth}\"{open}><summary>{title_html}</summary>{inner}</details>", html_escape(&fold_id)));
            } else if o.as_img {
                // The chat pane: a clickable ▸/▾ header in a bordered box.
                let mut chunk = fold_toggle_html(&title_html, &fold_id, expanded, o.is_dark, toggle_depth);
                if expanded {
                    chunk.push_str(&to_html(body_text, o, fold_depth + 1));
                }
                out.push_str(&fold_box_wrap(&chunk, toggle_depth, o.is_dark));
            } else {
                let inner = to_html(body_text, o, fold_depth + 1);
                out.push_str(&format!(
                    "<details class=\"ai-ev-fold ai-ev-fold-l{toggle_depth}\"{}><summary>{title_html}</summary><div class=\"ai-ev-fold-body\">{inner}</div></details>",
                    if expanded { " open" } else { "" }
                ));
            }
            continue;
        }

        if HR_RE.is_match(stripped) {
            flush(&mut para, &mut out);
            out.push_str("<hr>");
            i += 1;
            continue;
        }

        if let Some(hm) = HEADING_RE.captures(stripped) {
            flush(&mut para, &mut out);
            let level = hm[1].len();
            out.push_str(&format!("<h{level}>{}</h{level}>", md_inline_to_html_escaped(strip(&hm[2]))));
            i += 1;
            continue;
        }

        if stripped.starts_with('>') {
            flush(&mut para, &mut out);
            let mut qlines: Vec<String> = Vec::new();
            while i < n && strip(lines[i]).starts_with('>') {
                qlines.push(QUOTE_RE.replace(strip(lines[i]), "").into_owned());
                i += 1;
            }
            out.push_str(&format!("<blockquote>{}</blockquote>", md_inline_to_html_escaped(&qlines.join(" "))));
            continue;
        }

        let ordered = OL_RE.is_match(stripped);
        if ordered || UL_RE.is_match(stripped) {
            flush(&mut para, &mut out);
            let mut items = String::new();
            let mut count = 0usize;
            // `start_num`: the first non-zero number (Python: `if not start_num`).
            let mut start_num = "0".to_string();
            while i < n {
                let s = strip(lines[i]);
                if ordered {
                    // Models interrupt 1./2./3. with paragraphs and nested
                    // bullets; each run is its own <ol>, so the source
                    // number is kept through start= / value=.
                    let Some(m) = OL_RE.captures(s) else { break };
                    let num = int_text(&m[1]).unwrap_or_else(|| "0".into());
                    if start_num == "0" {
                        start_num = num.clone();
                    }
                    let val = if num == dec_add(&start_num, count) { String::new() } else { format!(" value=\"{num}\"") };
                    items.push_str(&format!("<li{val}>{}</li>", md_inline_to_html_escaped(&m[2])));
                } else {
                    let Some(m) = UL_RE.captures(s) else { break };
                    items.push_str(&format!("<li>{}</li>", md_inline_to_html_escaped(&m[1])));
                }
                count += 1;
                i += 1;
            }
            let tag = if ordered { "ol" } else { "ul" };
            let start_attr =
                if ordered && start_num != "0" && start_num != "1" { format!(" start=\"{start_num}\"") } else { String::new() };
            out.push_str(&format!("<{tag}{start_attr}>{items}</{tag}>"));
            continue;
        }

        if starts_word(&HTML_TABLE_START_RE, stripped) {
            flush(&mut para, &mut out);
            let mut buf: Vec<&str> = vec![stripped];
            let mut found_end = HTML_TABLE_END_RE.is_match(stripped);
            i += 1;
            while i < n && !found_end {
                buf.push(lines[i]);
                if HTML_TABLE_END_RE.is_match(lines[i]) {
                    found_end = true;
                }
                i += 1;
            }
            let block = buf.join("\n");
            let safe = sanitize_html_table_block(&block, o.is_dark);
            if safe.is_empty() {
                out.push_str(&format!("<p>{}</p>", md_inline_to_html_escaped(&block)));
            } else {
                out.push_str(&safe);
            }
            continue;
        }

        if stripped.contains('|') && i + 1 < n && is_md_table_separator(strip(lines[i + 1])) {
            flush(&mut para, &mut out);
            let header = split_md_table_row(stripped);
            let aligns = md_table_aligns(strip(lines[i + 1]), header.len().max(1));
            i += 2;
            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < n {
                let s = strip(lines[i]);
                if s.is_empty() || !s.contains('|') || s.starts_with("```") {
                    break;
                }
                if HEADING_START_RE.is_match(s) || starts_word(&HTML_TABLE_START_RE, s) {
                    break;
                }
                if is_md_table_separator(s) {
                    i += 1;
                    continue;
                }
                rows.push(split_md_table_row(s));
                i += 1;
            }
            out.push_str(&md_table_html(&header, &aligns, &rows, o.is_dark));
            continue;
        }

        para.push(stripped);
        i += 1;
    }
    flush(&mut para, &mut out);
    out
}

/// `_ai_message_body_html(role, text, as_img=, is_dark=, …)`: the body of
/// one turn; assistant and evidence turns are Markdown.
/// An element of an answer, or (without a tag) text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub kids: Vec<Node>,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == name).map(|a| a.1.as_str())
    }

    /// The text in it.
    pub fn all_text(&self) -> String {
        if self.tag.is_empty() { self.text.clone() } else { self.kids.iter().map(Node::all_text).collect() }
    }
}

/// The open elements, the outermost first.
struct Tree(Vec<Node>);

impl htmlparse::Handler for Tree {
    fn starttag(&mut self, tag: &str, attrs: &[(String, Option<String>)]) -> Result<(), Raised> {
        let attrs = attrs.iter().map(|(k, v)| (k.clone(), v.clone().unwrap_or_default())).collect();
        self.0.push(Node { tag: tag.into(), attrs, ..Default::default() });
        if matches!(tag, "br" | "hr" | "img") {
            self.endtag(tag);
        }
        Ok(())
    }

    fn endtag(&mut self, tag: &str) {
        let Some(at) = self.0.iter().skip(1).rposition(|n| n.tag == tag) else { return };
        // What was left open in it ends too.
        while self.0.len() > at + 1 {
            let n = self.0.pop().unwrap_or_default();
            if let Some(up) = self.0.last_mut() {
                up.kids.push(n);
            }
        }
    }

    fn data(&mut self, data: &str) {
        if let Some(up) = self.0.last_mut() {
            up.kids.push(Node { text: data.into(), ..Default::default() });
        }
    }
}

/// An answer by the rules of [`markdown_to_safe_html`], for a program that
/// draws it itself: `<pre class="mermaid">` with the source of a diagram,
/// `<details id="…" class="l1" open>` with nothing but its title while closed.
pub fn answer_tree(text: &str, open_folds: &HashSet<String>, closed_folds: &HashSet<String>) -> Vec<Node> {
    let o = MdOptions { tree: true, ..MdOptions::new(true, true, Some(open_folds), Some(closed_folds), "") };
    let mut t = Tree(vec![Node::default()]);
    let _ = htmlparse::parse(&to_html(text, &o, 0), &mut t);
    while t.0.len() > 1 {
        let tag = t.0.last().map(|n| n.tag.clone()).unwrap_or_default();
        htmlparse::Handler::endtag(&mut t, &tag);
    }
    t.0.pop().map(|n| n.kids).unwrap_or_default()
}

pub fn ai_message_body_html(role: &str, text: &str, o: &MdOptions) -> String {
    let body_text = strip(text);
    if role == "assistant" || role == "evidence" {
        // A Notebook proposal reply is machine JSON: show its summary.
        let body_text = crate::notebook::ai::summarize_notebook_proposal_for_chat(body_text);
        let html = markdown_to_safe_html(&body_text, o);
        return if html.is_empty() { "<p></p>".into() } else { html };
    }
    let esc = html_escape(body_text);
    JUMP_RE.replace_all(&esc, |m: &regex::Captures| jump_link(&m[1])).replace('\n', "<br>")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(text: &str) -> String {
        markdown_to_safe_html(text, &MdOptions::export("Arial"))
    }

    #[test]
    fn inline_rules() {
        assert_eq!(md_inline_to_html_escaped("**b** *i* __B__ _I_ `c<d`"), "<strong>b</strong> <em>i</em> <strong>B</strong> <em>I</em> <code>c&lt;d</code>");
        // Python's two passes (bold, then italic) cross the tags.
        assert_eq!(md_inline_to_html_escaped("***a***"), "<strong><em>a</strong></em>");
        assert_eq!(md_inline_to_html_escaped("a*b c**d"), "a*b c**d");
        // An underscore inside a name is no mark.
        assert_eq!(md_inline_to_html_escaped("Sensor_Task_A, foo__bar__baz _x_ (_y_)"), "Sensor_Task_A, foo__bar__baz <em>x</em> (<em>y</em>)");
        assert_eq!(md_inline_to_html_escaped("*a*_b_*c* ___d___"), "<em>a*_b_*c</em> <strong><em>d</em></strong>");
        assert_eq!(
            md_inline_to_html_escaped("at jump:12.50 and `jump:7` [x](javascript:1) [T](btfhighlight:Low%5B1%5D)"),
            "at <a href=\"btfjump:time/12.5\" class=\"ai-jump\">jump:12.50</a> and <a href=\"btfjump:time/7\" class=\"ai-jump\">jump:7</a> [x](javascript:1) <a href=\"btfhighlight:task/Low%5B1%5D\">T</a>"
        );
        assert_eq!(md_inline_to_html_escaped("range:1/2.5"), "<a href=\"btfrange:1/2.5\" class=\"ai-jump\">range:1/2.5</a>");
    }

    #[test]
    fn marks_around_code_and_task_names() {
        let line = md_inline_to_html_escaped;
        // Bold that begins before a name in backticks and ends after it.
        assert_eq!(
            line("**`Low[1]`** waits for **`High[2]`** here"),
            "<strong><code>Low[1]</code></strong> waits for <strong><code>High[2]</code></strong> here"
        );
        assert_eq!(line("**Task `Low[1]` blocked**"), "<strong>Task <code>Low[1]</code> blocked</strong>");
        assert_eq!(line("`a ** b` and `c ** d`"), "<code>a ** b</code> and <code>c ** d</code>");
        // A star is a mark only at the edge of a word.
        for plain in [
            "Load = 3 * 4 * 5 us", "3*4*5", "vTask* and xQueue* calls", "vTask*, xQueue*",
            "char **argv and int **p here", "a ** b ** c", "**Cause: **x",
        ] {
            assert_eq!(line(plain), plain);
        }
        assert_eq!(line("f(char **a) and **bold** text"), "f(char **a) and <strong>bold</strong> text");
        assert_eq!(line("****x** y**"), "*<strong>*x</strong> y**");
        assert_eq!(line("an *important* one, *two words*"), "an <em>important</em> one, <em>two words</em>");
        assert_eq!(line("這是*重要*的"), "這是<em>重要</em>的");
        // A link's text may hold a task's [id], or code.
        assert_eq!(
            line("[Open Core Migrations → CS[7]](btfstats:section/migrations)"),
            "<a href=\"btfstats:section/migrations\">Open Core Migrations → CS[7]</a>"
        );
        assert!(line("[Low[266]](btfhighlight:Low%5B266%5D)").contains(">Low[266]</a>"));
        assert_eq!(line("CS[7]: see [`jump:5`](btfjump:time/5)"), "CS[7]: see <a href=\"btfjump:time/5\"><code>jump:5</code></a>");
        assert!(!line("[x](http://h/`a`)").contains("<a "));
        assert_eq!(line("a\0MD0\0 `b`"), "aMD0 <code>b</code>");
    }

    #[test]
    fn details_on_one_line() {
        let folds = |text: &str| md(text).replace(" class=\"ai-ev-fold ai-ev-fold-l1\"", "").replace(" class=\"ai-ev-fold-body\"", "");
        assert_eq!(
            folds("<details><summary>Why</summary>The key fact</details>\n\nEnd"),
            "<details><summary>Why</summary><div><p>The key fact</p></div></details><p>End</p>"
        );
        assert_eq!(
            folds("<details><summary>open it</summary>\n\nBody\nlast</details> End"),
            "<details><summary>open it</summary><div><p>Body<br>last</p></div></details><p>End</p>"
        );
        // Tags that are quoted do not count.
        assert!(folds("<details open><summary>S</summary>\nThe `</details>` tag\n</details>").contains("<code>&lt;/details&gt;</code> tag"));
    }

    #[test]
    fn table_rows() {
        assert_eq!(split_md_table_row("| a | b \\| c |"), vec!["a", "b | c"]);
        assert_eq!(split_md_table_row("a|b|"), vec!["a", "b"]);
        assert!(is_md_table_separator("|:--|--:|:-:|") && !is_md_table_separator("|a|b|") && !is_md_table_separator("---"));
        assert_eq!(md_table_aligns("|:--|--:|:-:|", 4), vec!["left", "right", "center", "left"]);
    }

    #[test]
    fn blocks() {
        assert_eq!(md(""), "");
        assert_eq!(md("# T\n\npara one\nline two\n\n- a\n- b\n\n3. c\n5. d"),
                   "<h1>T</h1><p>para one<br>line two</p><ul><li>a</li><li>b</li></ul><ol start=\"3\"><li>c</li><li value=\"5\">d</li></ol>");
        assert_eq!(md("```rust\nlet a = 1 < 2;\n```"), "<pre><code class=\"language-rust\">let a = 1 &lt; 2;</code></pre>");
        assert_eq!(md("> q1\n>q2\n\n---"), "<blockquote>q1 q2</blockquote><hr>");
        assert_eq!(md("<details open>\n<summary>More</summary>\nbody\n</details>"),
                   "<details class=\"ai-ev-fold ai-ev-fold-l1\" open><summary>More</summary><div class=\"ai-ev-fold-body\"><p>body</p></div></details>");
    }

    #[test]
    fn html_tables_are_sanitised() {
        let safe = sanitize_html_table_block("<table onclick=x><tr><td colspan=\"2\" onmouseover=y>a<script>bad()</script>b</td></tr></table>", false);
        assert_eq!(safe, format!("{TABLE_OPEN}<tr><td colspan=\"2\" style=\"{}\">ab</td></tr></table>", td_style(false)));
        assert_eq!(sanitize_html_table_block("<tablet>x</tablet>", false), "");
        // int("²") raises in Python: the block is not kept.
        assert_eq!(sanitize_html_table_block("<table><tr><td colspan=\"²\">a</td></tr></table>", false), "");
    }

    #[test]
    fn message_bodies() {
        let o = MdOptions::export("Arial");
        assert_eq!(ai_message_body_html("user", " a <b>\nat jump:5 ", &o), "a &lt;b&gt;<br>at <a href=\"btfjump:time/5\" class=\"ai-jump\">jump:5</a>");
        assert_eq!(ai_message_body_html("assistant", "  ", &o), "<p></p>");
    }
}
