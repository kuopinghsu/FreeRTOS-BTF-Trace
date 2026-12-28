# BTFViewer-Rust

A Rust + egui port of the PySide6 desktop **BTFViewer** (`../BTFViewer`). It
computes what the Python app does, and has a look of its own.

## Layout

| Crate | What it holds |
|---|---|
| `crates/btf-core` | BTF parser (a line-for-line port of `parser._parse_btf`), trace model, name helpers, time formatting, compressed/ZIP input |
| `crates/btf-viewer` | The egui desktop app (`btf-viewer`): main-window shell, timeline, CPU-load pane, right-panel pages, dialogs, command line |

## Build and run

```bash
make                    # release build → target/release/btf-viewer
make run TRACE=my.btf   # build, then open a trace (default: the 8-core sample)
make test               # unit tests
make -j4 parity         # compare every feature with the Python app (slow)
make help               # the other targets, and one comparison at a time
```

`make` only calls Cargo and the scripts in `tools/`, so
`cargo run --release -p btf-viewer -- my.btf` works as well.

`btf-viewer` is the only program a build makes. The small ones in
`crates/btf-core/src/bin`, which the comparisons with the Python app run, are
built by those checks (or `make tools`) into `target/tools`.

Settings are read from and written to the same INI format as the Python app
(`btf_viewer.rc`). The Rust port uses `$BTF_VIEWER_RC`, or
`~/.config/btf_viewer/btf_viewer.rc` when that is unset. The file is replaced in
one step and is left alone when it cannot be read. A new file, or one that holds
an API key, is readable only by you. An API key that the Python app encrypted
cannot be read here: enter it again in Settings ▸ AI.

## Packages

[Releases](https://github.com/kuopinghsu/FreeRTOS-BTF-Trace/releases) after
v1.0.2 have a package for every system, each for x86_64 and arm64. GitHub builds
them when a release is published (`.github/workflows/rust-packages.yml`).

To get them without a release, use Actions ▸ Rust app packages ▸ Run workflow.
They are then at the bottom of the run's page under Artifacts, for about a month
and for whoever is signed in to GitHub.

| Package | To start it |
|---|---|
| `…-macos-….zip` | Unpack it and open BTFViewer (macOS 11 or newer). It is not notarized, so macOS refuses at first: allow it with System Settings ▸ Privacy & Security ▸ Open Anyway |
| `…-windows-….zip` | Unpack it and start `btf-viewer.exe`. It is not signed, so Windows may ask: More info ▸ Run anyway |
| `…-linux-….AppImage` | Make it executable and start it |
| `…-linux-….tar.gz` | The same app as a folder: unpack it and start `btf-viewer` |

The files the app looks for are in each: the Statistics Reference, a sample
trace and the guided demo.

`make package` makes the package for your computer in `target/package`. On Linux
it starts only on systems at least as new as yours, because a program needs the
glibc it was built with. `make package-linux-docker` makes the ones that GitHub
does, in an old Linux with glibc 2.28 (`packaging/linux.Dockerfile`): it needs
Docker only and works on a Mac as well.

## Look and themes

Settings ▸ Appearance picks light, dark or the desktop's choice, the color theme
and the size of the text, one for the interface and one for the timeline: typed
or picked from the list (9 to 28 px), or set with the slider, which stops at
0.9×, 1×, 1.1×, 1.2× and 1.5×. The themes are the app's own, five of KDE Plasma's
(Breeze, Breeze Classic, Oxygen, Oxygen Cold and Zion) and, in a Plasma session,
the colors of that desktop ("This desktop").

View ▸ Theme Editor… changes the colors one by one, for light and dark, with a
preview. It lists those that are hard to read, starts from any of the themes,
opens Plasma's own `.colors` files as well as its own JSON, and saves to JSON.
The result is one more theme in Settings.

| File | What it holds |
|---|---|
| `src/theme.rs` | The colors (`Tokens`), corner radii and control heights that everything is drawn with |
| `src/themes.rs` | Which theme is in use, and the JSON of a theme |
| `src/kde.rs` | Plasma's themes, and the reader of its color files |
| `src/form.rs`, `src/win.rs` | The controls and the frame of the windows |

The choice is in `[theme]` of the settings file: `source` is `app`, `plasma`,
`custom` or the name of a Plasma theme, `custom` holds one's own. The sizes are
`interface_font_px` and `timeline_font_px` in `[view]`.

## Parser parity

`tools/parity_check.sh` parses every trace in `../tracedata` with both the
Python parser and the Rust parser and compares a JSON summary of the result
(segments hash, tasks, cores, STI, intervals, migrations, priority and sync
data, LOD summaries, utilisation). All bundled traces must match exactly.

```bash
tools/parity_check.sh
```

## Visual checks

Set `BTF_VIEWER_SCREENSHOT=out.png` to have the app save a PNG of its own
window once the trace is shown, then quit. `BTF_VIEWER_TEST_CURSORS=0.2,0.35`
places cursors at fractions of the trace span, and
`BTF_VIEWER_TEST_TAB=marks|find|legend` picks the right-panel page.
`BTF_VIEWER_TEST_SIZE=1500x900` fixes the window size (not on Wayland).

`BTF_VIEWER_TEST_DIALOG=about|shortcuts|jump|info` opens one of the plain
dialogs (`knowledge`: the AI panel's "Save to knowledge";
`reference[:SECTION[:SEARCH]]`: the Statistics Reference),
`BTF_VIEWER_TEST_SETTINGS=Display` opens Settings on a page, and `BTF_VIEWER_TEST_DRAG=x0,y0:x1,y1;…` replays mouse drags before the
screenshot, to show a window after moving or resizing it.

The tests can draw windows without showing any. This writes pictures of the
help windows, light and dark, and of a Statistics section being dragged:

```sh
mkdir -p /tmp/pics
BTF_VIEWER_PICTURES=/tmp/pics cargo test --release -p btf-viewer help_pictures -- --ignored
```

`T::picture` in `src/app_window_tests.rs` does the same for any other window.

## Help

The ⓘ of a Statistics section, Help ▸ Statistics Reference (Shift+F1) and the
banner of the Shortcuts window (F1) open the Statistics Reference. Its text is
the Python app's own help file, `BTFViewer/builds/btf_viewer.hlp`, in English
and Traditional Chinese: `src/help_doc.rs` reads and lays out the page the way
a browser does, `src/help_ref.rs` is the window. A program copied elsewhere
needs `btf_viewer.hlp` beside it.

## Windows

Dialogs are windows inside the main window. They open centred and can be moved
by the title bar and resized by any edge or corner. A dialog you moved or
resized opens again where you left it, at the size you gave it, also after a
restart: the places are in the `[dialogs]` section of the settings file. Delete
a line there while the app is closed to centre that dialog again. The wheel, presses and keys
go to the window in front only. As in the Python app, the metrics plots, the
Migration & Corridor Inspector and the Investigation Notebook leave the main
window usable beside them, and every other dialog blocks it until it is closed.

`src/win.rs` holds these rules. Code that reads `ctx.input` directly must ask
`win::pointer` or `win::over` first, or it will react through a window on top.
A new window gets its opening place from `win::client`, `win::dialog` or
`win::opening`, which also makes it remembered.
`src/app_window_tests.rs` drives every window through the whole app without a
screen.

## Timeline layouts and command palette

H and V switch between the horizontal and the vertical layout. `timeline.rs`
draws both with one piece of code in layout coordinates (x along the time, y
along the rows): `turn` swaps the axes on the way to the screen and back, and
`Ink` does it for shapes. `Doc::set_vertical` keeps a place for each layout.

Ctrl+K opens the command palette (`src/palette.rs`).
`crates/btf-viewer/testdata/palette_rank.json` holds the Python app's answers
to 78 searches. The tests `vertical_pictures` and `palette_pictures` save
pictures to compare, like `help_pictures` above.

## Overview map

After a zoom or a scroll, a small map of the whole trace shows for two seconds
in the lower right corner of the timeline (`src/navigator.rs`). Click it to
jump there, or drag its frame. `crates/btf-viewer/testdata/navigator`
holds the Python app's pictures of the map and where its clicks and drags go;
the tests `the_overview_map_…` compare with them.

## Random tests

Two tests look for crashes with random input; both take
`BTF_VIEWER_MONKEY=first seed,seeds,steps`:

```bash
BTF_VIEWER_MONKEY=1,4,300 cargo test -p btf-viewer monkey_for_long -- --ignored
```

`monkey_for_long` clicks, types, drags and resizes; `damaged_saves_for_long`
opens damaged views, notebooks and AI talks. `BTF_VIEWER_MONKEY_LOG=1` prints the
steps, to find the one that failed.

## Undo in the AI Assistant

When an answer did something to the window (zoomed, placed cursors, added
notes, …), its Tool Usage card has an "Undo" link that puts the window back as
it was before the answer (`src/ai_undo.rs`). Cursors and marks you added, moved
or deleted yourself since then stay as you left them. Edit ▸ Undo after that
brings the answer's cursors and marks back. An answer that was stopped has no
card; an "Undo last actions" button above the text field does the same. The
test `undo_pictures` saves pictures of both.

The Python and web apps work the same way.

## Guided demo

Help ▸ Open Guided Demo… plays the tour in `../BTFViewer/demos/demo_8cores`. Open
or drop any demo package to play it: a `.btfw` with a `demo/` folder, that
folder unpacked, or its `script.xml`. (The welcome page's "Load bundled demo"
only opens a sample trace, as in the Python app.) The bar under the toolbar goes
back, pauses, goes on and picks the voice; Esc twice stops the demo. Narration
uses the first of `afplay` (part of macOS), `ffplay`, `mpv` and `paplay` that is
installed; without one the demo plays silently.

`BTFVIEWER_DEMO_API=1` (port: `BTFVIEWER_DEMO_API_PORT`) serves the same demo
actions as the Python app on `127.0.0.1`. `tools/demo_api_parity.py` sends 117
of them to both apps and compares the answers and the resulting views. It opens
the Rust window on screen. `BTF_VIEWER_TEST_STATE=1` adds `_state`, `_jump` and
`_shot` (save a picture) to that API, and `tools/demo_render.py` draws the
Python overlay for side-by-side comparison.

## Analysis Findings

The flask on the activity rail opens it. `tools/analysis_parity.sh` compares
sorting, filters, incident groups, scopes, evidence and exports with the Python
modules, and `tools/analysis_render.py` draws the Python window.
`BTF_VIEWER_TEST_DIALOG=analysis` opens the Rust one, and
`BTF_VIEWER_TEST_ANALYSIS="row=4,done,severity=warning"` replays clicks in it.

Settings ▸ Display ▸ "Incident markers" draws dashed lines at the
findings' times and at the rows of Statistics ▸ Timeline Anomalies, for the
range Statistics shows. A finding without a time of its own is marked at the
longest slice or off-CPU gap of the task it names first; one about a share or
rate over the whole range has no single moment and gets no line.
`tools/analysis_parity.sh` compares the times with the Python app's.

Settings ▸ Display ▸ "Analysis thresholds" holds the CPU budget and the task
deadlines, one `TaskName=nanoseconds` per line. `Runner=…` is for every task of
that name; `Runner[1]=…` is for that task only and goes first. They apply on OK
to Statistics, the findings, the timeline markers, Trace Compare, the AI context
and the HTML report. The deadlines are one value over several lines in
`btf_viewer.rc`, in the form Python's `configparser` writes and reads.

"Save current finding…" (AI ▸ More… ▸ Knowledge) stores entries that either app
can read. When a finding is investigated again, the evidence names the saved entry
that fits it best. Anonymized workspaces leave saved entries out.

## AI tools

The model can call every tool the Python app offers. Answers about the trace come
from `btf_core::ai::investigation` (`host.rs` hands each call to its group:
findings, causal, planner, advice, timeline, compare); the viewer applies what a
tool does to the window. `export_report` and `export_investigation` save the
conversation as HTML, CSV or JSON (`btf_core::ai::report`) after a save dialog.

| Check | What it compares |
|---|---|
| `tools/ai_query_tools_parity.sh` | Every answer, what each call does to the window, and what it stores, against the Python app's own dispatcher |
| `tools/ai_report_parity.sh` | The saved reports and their parts (Markdown, Mermaid diagrams, tool cards), byte for byte |

`ONLY=planner,causal` picks groups of the first check, `ONLY=md/` cases of the
second, and `VERBOSE=1` shows what differs. The cases are in
`tools/ai_query_tool_cases/` and `tools/ai_report_cases*.py`.

A few inputs differ on purpose or cannot be kept: JSON here has no `NaN` or
`Infinity` and no whole numbers beyond 64 bits, and a report still comes out in
the three rare cases where the Python app stops with an error.

## Command line

With a command, the program does its work without opening a window. The commands,
options, messages, exit codes and files are those of the Python app: `info`,
`report`, `compare`, `analyze`, `ai-test`, `migrations`, `snapshot`, `perfetto`,
`slice`, `workspace` and `verify`.

```bash
target/release/btf-viewer --help
target/release/btf-viewer report my.btf -o report.html
target/release/btf-viewer compare before.btf after.btf -o diff.html
target/release/btf-viewer snapshot my.btf -o view.png --view timeline
```

| Check | What it compares |
|---|---|
| `tools/cli_parity.sh` | About 390 command lines with each app: exit code, messages and the files written |
| `tools/ai_test_parity.sh` | `ai-test` with stand-in models on `127.0.0.1` |

Files with data are the same byte for byte. Pictures from `snapshot` show the
same things at the same size, but the letters are drawn by another library, so
their pixels differ a little.

## Exports

File ▸ Save as SVG… and File ▸ Export… (workspace `.btfw`, Perfetto JSON,
cursor-range BTF), plus Export HTML at the bottom of the Statistics page.
`.btfw` files open like traces and restore their view, notebook and AI chat;
they can be exchanged with the Python app in both directions.

| Check | What it compares |
|---|---|
| `tools/export_parity.sh` | Perfetto, BTF range and anonymized output, byte for byte |
| `tools/html_report_parity.sh` | The Statistics HTML report, byte for byte |
| `tools/workspace_diff.py PY.btfw RS.btfw` | Two workspaces, member by member |

`tools/export_gui_dump.py` writes the Python app's own exports and Export
dialog renders. On the Rust side,
`BTF_VIEWER_TEST_EXPORT="svg=a.svg;workspace=a.btfw;perfetto=a.json;slice=a.btf;html=a.html"`
runs the same exports without their save dialogs (see `export_test_hooks` for
all kinds), `BTF_VIEWER_TEST_VIEW=view.json` applies a workspace's view state
first, and `BTF_VIEWER_TEST_EXPORT_DIALOG=workspace|perfetto|slice` opens the
dialog. `cargo run --release -p btf-viewer --example svg2png -- a.svg a.png`
rasterises an SVG.

## Status

Implemented: parser (exact parity), main window (menus, toolbar, activity rail,
right icon rail, tabs, welcome page, loading skeleton, status bar, shortcuts,
drag-and-drop, command palette, settings and session restore), horizontal and
vertical timeline (task and core views, ruler, TICK band, STI rows and tag
waveforms, intervals, priority bands, cursors, marks, zoom/pan/measure, context
menu, tooltips, overview map, tag settings), CPU-load pane, the Marks (with CSV
and session export and import), Find and Legend pages, the Statistics report and
its plot dialogs, Analysis Findings, Trace Health, Migration & Corridor
Inspector, Trace Compare with baselines, AI Assistant with saved investigations
and diagrams, guided demos, Investigation Notebook with evidence packages,
Snapshot Editor, Copy Image to Clipboard, the SVG, Perfetto, BTF range, HTML
report and workspace exports, and the command line. Nothing of the Python app is
known to be missing. Each has a `tools/*_parity.sh` check against the Python app
where its output can be compared.

It is used and tested on macOS. On Windows 11 and on Linux (KDE Plasma, Wayland),
both ARM64, it has been built and its windows looked through.

The Snapshot Editor has the layout and the behaviour of the ones in the Python
and web apps. `tools/snapshot_parity.sh` replays the same edits here and in the
Python one, and compares every step and the pictures. To look at both,
`BTF_VIEWER_TEST_SNAPSHOT=img.png` (plus `_SIZE`, `_FIT`, `_OPS`, `_SHORTCUTS`,
`_TOAST`) opens this one on an image and replays edits, and
`tools/snapshot_render.py` draws the Python one.
`BTF_VIEWER_SPEED_TRACE=/path/my.btf cargo test --release -p btf-viewer
snapshot_editor_speed -- --ignored --nocapture` measures its frames.

Marks, zoom, cursors and Legend filters of a trace are kept in the settings file
(`[trace_state]` for the last 8 traces with marks, `[tab_view]` for the last 16
views), with the keys and the JSON of the Python app.

It does not try to look like the Python app. What may surprise a user of both:
the menu bar is inside the window on the Mac, too, and a narrow window leaves out
parts of the status bar before it cuts the others.
