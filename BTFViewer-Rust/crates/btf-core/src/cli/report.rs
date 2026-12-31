//! `report` and `workspace`.
use super::*;
use crate::ai::context::finding_value;
use crate::ai::pyjson::py_str;
use crate::ai::task_alias::trace_task_names;
use crate::ai::truthy;
use crate::compare::export::APP_VERSION;
use crate::compare::pyfmt::int_commas;
use crate::evidence_package::{
    build_evidence_package, estimate_tokens, file_json, format_evidence_package_preview, package_entities, PackageInput,
};
use crate::export::anonymize::AliasMap;
use crate::export::workspace::{self as ws, WorkspaceInput};
use crate::export::basename;
use crate::investigation_findings::{build_investigation_findings, investigation_finding_export};
use crate::report::{statistics_csv, statistics_html, statistics_json, ReportInput};
use crate::stats::findings::analysis_findings;
use crate::stats::StatsCtx;
use crate::trace_health::build_trace_health_result;

pub(super) fn report(a: &Args, host: &dyn Host, io: &mut Io) -> Run {
    let path = abspath(a.str("trace"));
    if !Path::new(&path).is_file() {
        return Err(Fail(1, format!("error: trace file not found: {path}")));
    }
    let range = lo_hi(a)?;
    let out = output_paths(a.str("output"), a.get("format"));
    let t = crate::parse_btf(&path, None).map_err(|e| format!("error: failed to parse trace: {e}"))?;
    let investigation = match a.get("investigation") {
        Some(p) if !p.is_empty() => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("error: cannot read investigation: {}", os_error(&e, p)))?;
            Some(crate::notebook::load_investigation_str(&text))
        }
        _ => None,
    };
    let now = chrono::Local::now();
    let (sans, mono) = host.fonts();
    let mut input = ReportInput {
        stats_range: range.map(|(lo, hi)| (lo, hi, 2)),
        investigation: investigation.as_ref(),
        anonymize: a.flag("anonymize"),
        sans_font_family: sans,
        mono_font_family: mono,
        ..ReportInput::new(&t, basename(&path), now.format("%Y-%m-%d %H:%M:%S").to_string())
    };

    let mut written = vec![];
    let mut html = None;
    if let Some(p) = out.html {
        let text = statistics_html(&input);
        write_file(&p, &text)?;
        html = Some(text);
        written.push(p);
    }
    if let Some(p) = out.csv {
        write_file(&p, statistics_csv(&input))?;
        written.push(p);
    }
    if let Some(p) = out.json {
        let stamp = now.with_timezone(&chrono::Utc).format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
        write_file(&p, statistics_json(&input, &stamp))?;
        written.push(p);
    }

    let cx = StatsCtx::new(&t, range, 2);
    let findings = || -> Vec<Value> {
        let raw: Vec<Value> = analysis_findings(&cx).iter().map(finding_value).collect();
        build_investigation_findings(&raw, None, true).iter().map(investigation_finding_export).collect()
    };
    if let Some(p) = a.get("save_workspace").filter(|p| !p.is_empty()) {
        // One map for every member, so each Task-N in the package lines up.
        let names = if input.anonymize { AliasMap::for_trace(&t) } else { AliasMap::default() };
        if html.is_some() && !names.is_empty() {
            // The report above numbers its aliases on `Name[id]`.
            input.anonymize = false;
            input.full_labels = true;
            html = Some(names.html(&statistics_html(&input)));
        }
        let unreadable = |e: String| format!("error: cannot read trace for workspace: {e}");
        let embed = a.flag("embed_trace");
        let hidden = embed && !names.is_empty();
        let trace = if hidden {
            names.btf(&crate::io::read_trace_text(&path).map_err(unreadable)?).into_bytes()
        } else {
            std::fs::read(&path).map_err(|e| unreadable(os_error(&e, &path)))?
        };
        let package = WorkspaceInput {
            trace_ref: if embed { String::new() } else { path.clone() },
            trace_name: if hidden { "trace.btf".into() } else { basename(&path).into() },
            trace_size: trace.len() as u64,
            trace_bytes: embed.then_some(&trace[..]),
            health: Some(names.json(&build_trace_health_result(Some(&t), None, None, None))),
            findings: Some(findings().iter().map(|f| names.json(f)).collect()),
            investigation: investigation.as_ref().map(|v| names.json(v)),
            report_html: html,
            anonymized: !names.is_empty(),
            btfviewer_version: APP_VERSION.into(),
            stamp: ws::now_iso(),
            ..Default::default()
        };
        ws::save(Path::new(p), &package).map_err(|e| format!("error: cannot write workspace: {e}"))?;
        written.push(p.into());
    }

    if let Some(p) = a.get("ai_package").filter(|p| !p.is_empty()) {
        let (lo, hi) = range.unzip();
        let package = build_evidence_package(&PackageInput {
            question: a.str("question"),
            scope: cx.scope_suffix.trim(),
            analysis_range: range,
            trace_name: basename(&path),
            trace_summary: Some(&trace_summary_json(&t, lo, hi)),
            health: Some(&build_trace_health_result(Some(&t), lo, hi, None)),
            findings: &findings(),
            investigation: investigation.as_ref(),
            entities: &package_entities(&t),
            cores: &t.core_names,
            redact_names: a.flag("redact_names"),
            task_names: &trace_task_names(&t),
            statistics: &[],
            event_context: &[],
        });
        std::fs::write(p, file_json(&package)).map_err(|e| format!("error: cannot write AI package: {}", os_error(&e, p)))?;
        written.push(p.into());
        io.warn(format!("AI evidence package: ~{} tokens", estimate_tokens(&package)));
        let _ = io.err.write_all(format_evidence_package_preview(&package).as_bytes());
    }
    for p in written {
        io.say(p);
    }
    Ok(0)
}

/// `_cli_workspace_run`
pub(super) fn workspace(a: &Args, io: &mut Io) -> Run {
    let path = abspath(a.str("workspace"));
    let file = Path::new(&path);
    if !file.is_file() {
        return Err(Fail(1, format!("error: workspace not found: {path}")));
    }
    let opt = |k: &str| a.get(k).filter(|s| !s.is_empty());
    let (extract, report) = (opt("extract"), opt("report"));
    let bad = |e: String| Fail(2, format!("error: {e}"));
    if a.flag("json") && extract.is_none() && report.is_none() {
        io.say(json_text(&ws::read_manifest(file).map_err(bad)?));
        return Ok(0);
    }
    let w = ws::open(file).map_err(bad)?;
    let mut written = vec![];
    if let Some(dir) = extract {
        written = ws::extract(file, Path::new(dir)).map_err(|e| format!("error: {e}"))?;
    }
    if let Some(p) = report {
        let Some(html) = w.report_html.as_ref().filter(|h| !h.is_empty()) else {
            return Err(bad("workspace has no embedded report".into()));
        };
        std::fs::write(p, html).map_err(|e| format!("error: cannot write {p}: {}", os_error(&e, p)))?;
        written.push(p.to_string());
    }
    if !written.is_empty() {
        for p in written {
            io.say(p);
        }
        return Ok(0);
    }

    let empty = json!({});
    let man = &w.manifest;
    let trace = man.get("trace").filter(|v| truthy(v)).unwrap_or(&empty);
    // `x or fallback`
    let or = |v: &Value, k: &str, fallback: &str| v.get(k).filter(|v| truthy(v)).map_or_else(|| fallback.to_string(), py_str);
    let plain = |k: &str| py_str(man.get(k).unwrap_or(&Value::Null));
    let names = |k: &str, name: &dyn Fn(&Value) -> String| -> String {
        man.get(k).and_then(Value::as_array).into_iter().flatten().map(name).collect::<Vec<_>>().join(", ")
    };
    io.say(format!("Workspace: {path}"));
    io.say(format!("  schema        {}{}{}",
    plain("schema"),
    if w.read_only { "  (read-only: newer format)" } else { "" },
    if w.migrated { "  (migrated)" } else { "" }));
    io.say(format!("  BTFViewer     {}", or(man, "btfviewer_version", "—")));
    io.say(format!("  created       {}", plain("created")));
    io.say(format!("  modified      {}", plain("modified")));
    io.say(format!("  locale        {}", or(man, "locale", "—")));
    let kept = if w.trace_embedded { "embedded".into() } else { format!("referenced: {}", or(trace, "ref", "?")) };
    let size = trace.get("size").and_then(Value::as_i64).unwrap_or(0);
    io.say(format!("  trace         {}  ({} bytes, {kept})", or(trace, "name", "—"), int_commas(size)));
    // The package names its own hash, so an embedded trace always matches it
    // here; `open` warns when the bytes do not.
    let status = if w.trace_embedded && trace.get("sha256").is_some_and(truthy) { "trace hash matches" } else { "no current trace to compare" };
    io.say(format!("  trace hash    {}  [{status}]", or(trace, "sha256", "—")));
    let contents = names("contents", &py_str);
    io.say(format!("  contents      {}", if contents.is_empty() { "—" } else { &contents }));
    let attached = names("attachments", &|v| v.get("name").map_or("?".into(), py_str));
    if !attached.is_empty() {
        io.say(format!("  attachments   {attached}"));
    }
    if let Some(inv) = &w.investigation {
        let n = inv.get("bookmarks").and_then(Value::as_array).map_or(0, Vec::len);
        let conclusion = if inv.get("conclusion").is_some_and(truthy) { "conclusion set" } else { "no conclusion" };
        io.say(format!("  investigation {n} bookmark(s), {conclusion}"));
    }
    for text in &w.warnings {
        io.warn(format!("  ! {text}"));
    }
    Ok(0)
}
