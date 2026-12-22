//! `ai-test` for `tools/ai_test_parity.py`: the options of the command, and
//!
//!     --default-dataset PATH   the dataset when no option names one
//!     --retry-delay S          the wait between two tries of a request
use btf_core::ai::benchmark::{run_ai_test_with_delay, AiTestArgs};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut a = AiTestArgs::default();
    let (mut dataset, mut delay) = (String::new(), 10.0);
    while let Some(flag) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{flag} needs a value"));
        match flag.as_str() {
            "--dataset" => a.dataset = Some(value()),
            "--fail-under" => a.fail_under = Some(value().parse().expect("a number")),
            "-c" | "--config" => a.config = value(),
            "--models" => a.models = value(),
            "--only-cases" => a.only_cases = value(),
            "--base-url" => a.base_url = value(),
            "--insecure" => a.insecure = true,
            "-o" | "--output" => a.output = value(),
            "--replace-report" => a.replace_report = true,
            "--context-mode" => a.context_mode = value(),
            "--compare-context" => a.compare_context = true,
            "--default-dataset" => dataset = value(),
            "--retry-delay" => delay = value().parse().expect("a number"),
            _ => panic!("unknown option {flag}"),
        }
    }
    let code = run_ai_test_with_delay(&a, &dataset, delay, &mut std::io::stdout().lock(), &mut std::io::stderr().lock());
    std::process::exit(code);
}
