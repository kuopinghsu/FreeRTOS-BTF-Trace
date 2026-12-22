//! `stats_html.html_investigation_section`: the Investigation Notebook as
//! the report shows it (Question … Conclusion, with evidence provenance).

use super::html::title_case;
use crate::ai::evidence::pyv::pystr;
use crate::ai::truthy;
use crate::compare::pyfmt::{html_escape as esc, strip};
use crate::notebook::{investigation_sections, label, load_investigation, BOOKMARK_TYPE_LABELS, EVIDENCE_KIND_LABELS};
use serde_json::Value;

type Fmt<'a> = &'a dyn Fn(i64) -> String;

/// `str(d.get(key) or "")`.
fn s(d: &Value, key: &str) -> String {
    match d.get(key) {
        Some(v) if truthy(v) => pystr(v),
        _ => String::new(),
    }
}

/// `_esc(d[key])` (`None` prints as `None`).
fn text(d: &Value, key: &str) -> String {
    esc(&d.get(key).map(pystr).unwrap_or_else(|| "None".into()))
}

/// `_esc(d.get(a) or d.get(b) or default)`.
fn first(d: &Value, keys: &[&str], default: &str) -> String {
    let v = keys.iter().map(|k| s(d, k)).find(|v| !v.is_empty());
    esc(v.as_deref().unwrap_or(default))
}

fn arr<'a>(d: &'a Value, key: &str) -> &'a [Value] {
    d.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// `_fmt_ref(ref, format_ns)`.
fn fmt_ref(r: &Value, format_ns: Fmt) -> String {
    let kind = s(r, "kind");
    let time = |v: Option<&Value>| match v {
        Some(v) => esc(&v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).map(format_ns).unwrap_or_else(|| pystr(v))),
        None => "None".into(),
    };
    match kind.as_str() {
        "finding" => return format!("finding <code>{}</code>", first(r, &["rule_id", "label"], "?")),
        "metric" => return format!("metric “{}”", first(r, &["metric", "label"], "?")),
        "entity" => return format!("entity <code>{}</code>", first(r, &["entity", "label"], "?")),
        "range" | "evidence" => {
            if let Some(rng) = r.get("range").filter(|x| x.get("start").is_some_and(|v| !v.is_null())) {
                return format!("range {} – {}", time(rng.get("start")), time(rng.get("end")));
            }
            if let Some(t) = r.get("time").filter(|v| !v.is_null()) {
                return format!("time {}", time(Some(t)));
            }
        }
        _ => {}
    }
    first(r, &["label", "kind"], "ref")
}

/// `_nb_item_refs_html(refs, format_ns)`.
fn refs_html(item: &Value, format_ns: Fmt) -> String {
    let refs = arr(item, "refs");
    if refs.is_empty() {
        return String::new();
    }
    let lis: String = refs.iter().map(|r| format!("<li>{}</li>", fmt_ref(r, format_ns))).collect();
    format!("<div class=\"finding-meta\"><strong>References:</strong><ul>{lis}</ul></div>")
}

/// `<p>note</p>` for a non-blank note.
fn note_html(item: &Value) -> String {
    let note = s(item, "note");
    match strip(&note) {
        "" => String::new(),
        n => format!("<p>{}</p>", esc(n)),
    }
}

fn cards(rows: String) -> String {
    if rows.is_empty() {
        rows
    } else {
        format!("<div class=\"finding-cards\">{rows}</div>")
    }
}

/// `html_investigation_section(investigation, …)`; `""` for an empty notebook.
pub(super) fn investigation_section(
    investigation: &Value,
    format_ns: Fmt,
    broken: &Value,
    chains: &Value,
    scope_title: &str,
) -> String {
    let inv = load_investigation(investigation);
    if !inv.get("bookmarks").is_some_and(truthy)
        && strip(&s(&inv, "conclusion")).is_empty()
        && strip(&s(&inv, "title")).is_empty()
    {
        return String::new();
    }
    let sections = investigation_sections(&inv, Some(broken));
    let items = |id: &str| -> &[Value] {
        sections
            .as_array()
            .and_then(|a| a.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(id)))
            .map(|s| arr(s, "items"))
            .unwrap_or(&[])
    };

    let question =
        items("question").first().map(|q| format!("<p class=\"detail-note\"><strong>{}</strong></p>", text(q, "text"))).unwrap_or_default();
    let bits: Vec<String> = items("scope").iter().filter(|i| i.get("text").is_some_and(truthy)).map(|i| text(i, "text")).collect();
    let scope = if bits.is_empty() { String::new() } else { format!("<p class=\"detail-note\">{}</p>", bits.join(" · ")) };

    let hypotheses: String = items("hypotheses")
        .iter()
        .map(|it| {
            format!(
                "<article class=\"finding-card\"><h3>Hypothesis · {} <span class=\"finding-meta\">[{}]</span></h3>{}{}</article>",
                text(it, "text"),
                first(it, &["status"], "open"),
                note_html(it),
                refs_html(it, format_ns)
            )
        })
        .collect();

    let null = Value::Null;
    let evidence: String = items("evidence")
        .iter()
        .map(|it| {
            let card = it.get("card").filter(|c| truthy(c)).unwrap_or(&null);
            let source = esc(&s(card, "source"));
            let author = match s(card, "author").as_str() {
                "ai" => " · AI",
                "btfviewer" => " · BTFViewer",
                _ => "",
            };
            let stale = if it.get("stale").is_some_and(truthy) {
                "<div class=\"finding-meta sev-warning\"><strong>Stale:</strong> \
reference no longer resolves against the current trace.</div>"
            } else {
                ""
            };
            format!(
                "<article class=\"finding-card\"><h3>{} · {} <span class=\"finding-meta\">[{}{}{author}]</span></h3>{}{}{stale}</article>",
                title_case(&first(it, &["role"], "evidence")),
                text(it, "text"),
                esc(label(EVIDENCE_KIND_LABELS, &s(it, "kind")).unwrap_or("User note")),
                if source.is_empty() { String::new() } else { format!(" · {source}") },
                note_html(it),
                refs_html(it, format_ns)
            )
        })
        .collect();

    let checks: String = items("open_checks")
        .iter()
        .map(|it| {
            let prefix = if s(it, "source") == "verification" { "Verify: " } else { "" };
            format!("<li>{}</li>", esc(&format!("{prefix}{}", s(it, "text"))))
        })
        .collect();

    let conclusion: String = items("conclusion")
        .iter()
        .map(|it| {
            if it.get("kind").and_then(Value::as_str) == Some("verification_state") {
                return format!("<div class=\"finding-meta\">{}</div>", esc(&s(it, "text")));
            }
            let bid = s(it, "bookmark_id");
            // `{str(c["conclusion_id"]): c}`: the last chain of an id wins.
            let chain = chains
                .as_array()
                .filter(|_| !bid.is_empty())
                .and_then(|a| a.iter().rev().find(|c| c.get("conclusion_id").map(pystr).as_deref() == Some(bid.as_str())));
            let chain_html = match chain {
                Some(c) if !arr(c, "evidence").is_empty() => {
                    let lis: String = arr(c, "evidence")
                        .iter()
                        .map(|e| {
                            let kind = e.get("type").and_then(Value::as_str).and_then(|t| label(BOOKMARK_TYPE_LABELS, t));
                            format!("<li>{}: {}</li>", esc(kind.unwrap_or("Bookmark")), first(e, &["title", "id"], "None"))
                        })
                        .collect();
                    format!("<div class=\"finding-meta\"><strong>Backed by:</strong><ul>{lis}</ul></div>")
                }
                Some(_) => "<div class=\"finding-meta sev-warning\"><strong>Not grounded:</strong> no linked evidence.</div>".into(),
                None => String::new(),
            };
            let (head, body) = if bid.is_empty() {
                (String::new(), format!("<p>{}</p>", text(it, "text")))
            } else {
                (format!(" · {}", text(it, "text")), String::new())
            };
            format!("<article class=\"finding-card finding-ok\"><h3>Conclusion{head}</h3>{body}{chain_html}</article>")
        })
        .collect();

    let stale_banner = if broken.get("stale_trace").is_some_and(truthy) {
        "<p class=\"detail-note sev-warning\">The source trace changed since \
these notes were written — references may not line up.</p>"
    } else {
        ""
    };
    let blocks: String = [
        ("Question", question),
        ("Scope", scope),
        ("Hypotheses", cards(hypotheses)),
        ("Evidence", cards(evidence)),
        ("Open checks", if checks.is_empty() { checks } else { format!("<ul>{checks}</ul>") }),
        ("Conclusion", cards(conclusion)),
    ]
    .iter()
    .filter(|(_, body)| !body.is_empty())
    .map(|(name, body)| format!("<h3 class=\"sub\">{name}</h3>{body}"))
    .collect();
    format!(
        "<section class=\"report-card notes investigation\"><h2>Investigation{}</h2>\
<p class=\"detail-note\">The Notebook, in the same six sections as the \
app. Evidence keeps its provenance; notes never change measured \
values.</p>{stale_banner}{blocks}</section>",
        esc(scope_title)
    )
}
