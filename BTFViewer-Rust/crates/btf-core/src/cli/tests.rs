//! The command line without a window. `tools/cli_parity.sh` compares it with
//! the Python app; these are its rules in short.
use super::snapshot::{Shot, View};
use super::{run, Host, Io, Request};
use crate::ai::settings::AiSettingsMap;
use crate::BtfTrace;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Fake {
    shots: Mutex<Vec<String>>,
}

impl Host for Fake {
    fn ai_settings(&self) -> AiSettingsMap {
        Default::default()
    }

    fn fonts(&self) -> (String, String) {
        ("Sans".into(), "Mono".into())
    }

    fn snapshot(&self, _: Arc<BtfTrace>, s: &Shot) -> Result<(), String> {
        let view = match &s.view {
            View::Plot { req, .. } => format!("plot {} {:?}", req.kind, req.mk),
            v => format!("{v:?}"),
        };
        self.shots.lock().unwrap().push(format!("{view} {:?} {:?} dark={} svg={} {}", s.range, s.size, s.dark, s.svg, s.path));
        Ok(())
    }
}

/// Exit code, output and messages.
fn cli(host: &Fake, args: &[&str]) -> (i32, String, String) {
    let argv: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (vec![], vec![]);
    match run(&argv, host, &mut Io { out: &mut out, err: &mut err }) {
        Request::Done(code) => (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap()),
        w => panic!("{w:?}"),
    }
}

/// A folder with `t.btf`, two cores and a task that moves between them.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("btf-cli-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = String::from("#version 2.2.0\n#timeScale us\n");
    for i in 0..20 {
        let (t, core) = (1000 + i * 100, i % 2);
        text += &format!("{t},Core_{core},0,T,[{core}/7]Move,0,resume,\n{},Core_{core},0,T,[{core}/7]Move,0,preempt,\n", t + 60);
    }
    std::fs::write(dir.join("t.btf"), text).unwrap();
    dir
}

#[test]
fn an_ai_package_names_the_tasks_or_none_of_them() {
    let dir = folder("ai-package");
    let path = |n: &str| dir.join(n).to_string_lossy().into_owned();
    let (trace, html, pkg) = (path("t.btf"), path("r.html"), path("p.json"));
    let mut args = vec!["report", &trace, "-o", &html, "--ai-package", &pkg, "--question", "Is Move late?"];
    assert_eq!(cli(&Fake::default(), &args).0, 0);
    let plain = std::fs::read_to_string(&pkg).unwrap();
    args.push("--redact-names");
    assert_eq!(cli(&Fake::default(), &args).0, 0);
    let redacted = std::fs::read_to_string(&pkg).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let plain: serde_json::Value = serde_json::from_str(&plain).unwrap();
    assert_eq!(plain["entities"], serde_json::json!(["Move[7]"]));
    assert!(plain["findings"].to_string().contains("Move[7]"), "{plain}");
    assert!(!redacted.contains("Move"), "{redacted}");
}

#[test]
fn usage_errors_end_with_2_and_name_what_was_meant() {
    let h = Fake::default();
    let (code, out, err) = cli(&h, &["snapshot", "a.btf", "--view", "chrod", "-o", "x"]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("invalid choice: 'chrod', maybe you meant 'chord'? (choose from 'timeline', 'heatmap', 'chord', 'plot')"), "{err}");
    let (_, _, err) = cli(&h, &["snapshot", "a.btf", "--view", "zzz", "-o", "x"]);
    assert!(err.contains("invalid choice: 'zzz' (choose from"), "{err}");
    let (code, _, err) = cli(&h, &["info"]);
    assert_eq!(code, 2);
    assert!(err.ends_with("the following arguments are required: trace.btf\n"), "{err}");
    let (code, out, err) = cli(&h, &["--nope"]);
    assert_eq!(code, 2);
    assert!(out.starts_with("usage:") && err.contains("unrecognized arguments: --nope"), "{err}");
    let (code, out, err) = cli(&h, &["info", "-h"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.starts_with("usage: btf-viewer info"), "{out}");
}

#[test]
fn half_a_range_names_the_options() {
    let h = Fake::default();
    let two = ["compare", "a.btf", "b.btf", "-o", "c.html"];
    let gate = ["analyze", "a.btf", "--baseline", "b.btf"];
    for (args, more, text) in [
        (&["info", "a.btf"][..], ["--lo", "5"], "range requires both endpoints (--lo and --hi)"),
        (&two, ["--hi", "5"], "range requires both endpoints (--lo and --hi)"),
        (&two, ["--lo-a", "5"], "lo-a/hi-a requires both endpoints (--lo-a and --hi-a)"),
        (&two, ["--hi-b", "5"], "lo-b/hi-b requires both endpoints (--lo-b and --hi-b)"),
        (&gate, ["--lo-b", "5"], "baseline range requires both endpoints (--lo-b and --hi-b)"),
    ] {
        assert_eq!(cli(&h, &[args, &more].concat()), (1, String::new(), format!("error: {text}\n")));
    }
}

#[test]
fn a_command_without_a_name_opens_the_window() {
    let (mut out, mut err) = (vec![], vec![]);
    assert_eq!(run(&[], &Fake::default(), &mut Io { out: &mut out, err: &mut err }), Request::Window(vec![]));
}

#[test]
fn damaged_files_give_a_message() {
    let dir = folder("damaged");
    let at = |f: &str| dir.join(f).to_string_lossy().into_owned();
    std::fs::write(at("text.btf.gz"), "not gzip").unwrap();
    std::fs::write(at("cut.zip"), "PK nothing").unwrap();
    let gz = {
        use std::io::Write;
        let mut w = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        w.write_all(&std::fs::read(at("t.btf")).unwrap()).unwrap();
        w.finish().unwrap()
    };
    std::fs::write(at("cut.btf.gz"), &gz[..gz.len() / 2]).unwrap();
    let h = Fake::default();
    for (file, text) in [
        ("text.btf.gz", "Not a gzipped file (b'no')"),
        ("cut.zip", "File is not a zip file"),
        ("cut.btf.gz", "Compressed file ended before the end-of-stream marker was reached"),
    ] {
        for args in [&["info", &at(file)][..], &["slice", &at(file), "--lo", "1", "--hi", "2", "-o", &at("x.btf")]] {
            let (code, out, err) = cli(&h, args);
            assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
            assert!(err.starts_with("error: ") && err.ends_with(&format!("{text}\n")), "{err}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn analyze_names_the_tested_trace_a_and_the_baseline_b() {
    let dir = folder("analyze");
    let at = |f: &str| dir.join(f).to_string_lossy().into_owned();
    let h = Fake::default();
    let (code, out, _) = cli(&h, &["analyze", &at("t.btf"), "--save-baseline", &at("base.json")]);
    assert_eq!((code, out.trim_end()), (0, at("base.json").as_str()));
    let short = ["analyze", &at("t.btf"), "--lo", "1000", "--hi", "1500", "--baseline", &at("base.json")].map(String::from);
    let (code, out, err) = cli(&h, &short.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    assert_eq!((code, err.as_str()), (0, ""));
    let line = out.lines().find(|l| l.contains("Migrations (total)")).unwrap();
    let side = |s: &str| line.split(s).nth(1).unwrap().split([',', ')']).next().unwrap().parse::<i64>().unwrap();
    assert!(side("(A=") < side("B=") && side("B=") == 19, "{line}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn snapshot_picks_the_view_the_size_and_the_file_name() {
    let dir = folder("snapshot");
    let t = dir.join("t.btf").to_string_lossy().into_owned();
    let h = Fake::default();
    let shoot = |more: &[&str]| cli(&h, &[&["snapshot", t.as_str()], more].concat());
    let (code, out, err) = shoot(&["--view", "timeline", "-o", "a"]);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "a.png\n", ""));
    shoot(&["--view", "timeline", "--view-mode", "core", "-o", "b.SVG", "--width", "1", "--height", "50", "--theme", "light", "--lo", "1100", "--hi", "1300"]);
    let (_, _, err) = shoot(&["--view", "chord", "--cpu-load", "-o", "c.png", "--format", "svg", "--width", "10"]);
    assert_eq!(err, "warning: --cpu-load is ignored for --view chord\n");
    shoot(&["--view", "plot", "--metric", "pair_gap", "--from-core", "0", "--to-core", "Core_1", "-o", "d.png", "--height", "10"]);
    let shots = h.shots.lock().unwrap().join("\n");
    assert_eq!(
        shots.lines().collect::<Vec<_>>()[..3],
        [
            "Timeline { task: None, cores: false, cpu_load: false } None (1600, 900) dark=true svg=false a.png",
            "Timeline { task: None, cores: true, cpu_load: false } Some((1100, 1300)) (1, 50) dark=false svg=true b.SVG",
            "Inspector { chord: true, drill: None } None (960, 680) dark=true svg=true c.png.svg",
        ]
    );
    let plot = shots.lines().nth(3).unwrap();
    assert!(plot.starts_with("plot pair_gap ") && plot.ends_with(" None (820, 400) dark=true svg=false d.png"), "{plot}");
    for (more, text) in [
        (&["--view", "timeline", "--width", "-5"][..], "error: --width and --height must be positive\n"),
        (&["--view", "timeline", "--lo", "5"], "error: range requires both endpoints (--lo and --hi)\n"),
        (&["--view", "plot"], "error: --metric is required for --view plot\n"),
    ] {
        assert_eq!(shoot(&[more, &["-o", "x"]].concat()), (1, String::new(), text.to_string()));
    }
    std::fs::remove_dir_all(dir).unwrap();
}
