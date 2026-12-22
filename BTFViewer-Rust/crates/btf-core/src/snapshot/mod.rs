//! Snapshot Editor core (port of `stats.py` `SnapshotEditorDialog` /
//! `_AnnotationCanvas`): the annotation model and editing state machine
//! (`editor`), shape geometry (`model`) and a QPainter-equivalent renderer
//! (`render`). The egui dialog in btf-viewer drives it.

pub mod editor;
pub mod model;
pub mod ops;
pub mod pymath;
pub mod render;

pub use editor::{Crop, Cursor, Editor, Eyedrop, Image, InspSnap, Key, KeyOutcome, Press, Prop, TextEdit};
pub use model::{Handle, Kind, Rgba, Shape, Tool};
