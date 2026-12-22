//! btf-core: Rust port of the BTFViewer parsing/analysis layer.
pub mod ai;
pub mod analysis;
pub mod cli;
pub mod compare;
pub mod corridor;
pub mod demo;
pub mod evidence_package;
pub mod export;
pub mod investigation_findings;
pub mod marks_csv;
pub mod io;
pub mod model;
pub mod names;
pub mod notebook;
pub mod parser;
pub mod plot;
pub mod report;
pub mod stats;
pub mod summary;
pub mod timefmt;
pub mod snapshot;
pub mod trace_health;

pub use model::*;
pub use parser::{parse_btf, parse_btf_text};
