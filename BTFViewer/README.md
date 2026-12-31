# BTF Trace Viewer

**Version 1.0.2 — Desktop and Web**

![BTFViewer AI-assisted analysis](../images/btfviewer-ai.png)

**BTFViewer turns BTF traces into verifiable evidence about multicore scheduling. It provides trace-based statistics, before-and-after comparison, reports for continuous integration (CI), and optional AI-assisted investigation.**

BTFViewer analyzes context-switch events recorded by a real-time operating system (RTOS) in **Best Trace Format** (`.btf`). You can use the Desktop or Web application after a trace has been captured. BTFViewer complements low-level debuggers and target-side trace recorders. It does not read source code or ELF files, and it does not simulate the scheduler. All results come from events in the trace.

![BTFViewer](../images/btfviewer.png)

[Try the live demo](https://apps.kuoping.com/btf_viewer.html?demo)

<a id="why-btfviewer" name="why-btfviewer">&#x200B;</a>

## Why BTFViewer?

BTFViewer helps you move from a timing symptom to evidence that others can review and reproduce.

- **Evidence you can verify:** Statistics and Analysis Findings are calculated from recorded BTF/STI events. Metric definitions, limitations, and timeline locations help you check each result against the trace.
- **Multicore behavior made explicit:** Dedicated diagnostics reveal load imbalance, concurrent core activity, task affinity, migration frequency, ping-pong movement, and hot core-to-core migration paths—not just which task ran when.
- **Comparison built into the workflow:** Open multiple traces, measure before-and-after deltas and distribution changes, save baselines, and use the Desktop CLI as a regression gate in automated tests or CI.
- **AI based on measured data:** The optional AI Assistant can explain findings, investigate possible causes, verify evidence, and summarize trace comparisons. Statistics and the timeline remain the source of truth. A local OpenAI-compatible service can keep the extracted evidence on your machine.
- **Easy to run and share:** Desktop and Web use the same analysis workflow. The standalone Web build and bilingual guided demo make it easy to review or demonstrate a trace without a specialized analysis installation.

<a id="features" name="features">&#x200B;</a>

## Features

| Area | Capabilities |
|---|---|
| **Timeline and measurement** | Task or CPU-core views, horizontal or vertical layouts, zoom, pan, search, cursors, bookmarks, annotations, and time measurements |
| **Statistics and diagnostics** | Utilisation, execution, blocking, dispatch latency, interrupt latency, jitter, preemption, migration, mutex, semaphore, queue, deadline, and anomaly analysis |
| **Trace comparison** | Multi-tab sessions, before-and-after deltas, distribution comparisons, saved baselines, and experiment validation |
| **AI Assistant** | Finding triage, focused investigation, evidence verification, what-if analysis, and comparison explanations |
| **Export and automation** | PNG, SVG, HTML reports, Perfetto, selected BTF ranges, and Desktop CLI support for scripts and CI |
| **Learning and sharing** | Standalone Web application and an 8-core guided demo with English or Traditional Chinese narration |

<a id="documentation" name="documentation">&#x200B;</a>

## Documentation

| Document | Purpose |
|---|---|
| `README.md` | Install BTFViewer and learn its main features |
| [WORKFLOWS.md](WORKFLOWS.md) | Follow step-by-step investigation procedures |
| [STATISTICS.md](STATISTICS.md) | Understand metric definitions, formulas, and interpretation |
| [AI.md](AI.md) | Configure and use AI-assisted investigation |
| [demos/README.md](demos/README.md) | Create and maintain guided demos |

If you are new to BTFViewer, begin with [Quick start](#quick-start), then follow the [Basic analysis workflow](#basic-analysis-workflow). Refer to the other documents for detailed procedures and metric definitions.

<a id="quick-start" name="quick-start">&#x200B;</a>

## Quick start

### Desktop application

Requirements:

- Python 3.8 or later. Python 3.9 or later is recommended.
- PySide6 6.4 or later. The command below installs it with the other dependencies.

```bash
cd BTFViewer
pip install -r requirements.txt
python builds/btf_viewer.py trace.btf
```

Replace `trace.btf` with the path to the trace file. If no file is specified, BTFViewer restores the previous session. With no session to restore, the welcome page offers **Open…** and **Load bundled demo**. Files can also be opened through **File → Open**, **File → Open Recent**, or drag and drop.

### Web application

Open the standalone file in a modern browser:

```bash
open BTFViewer/builds/btf_viewer.html
```

You can also double-click the file or use the [hosted demo](https://apps.kuoping.com/btf_viewer.html). A local server is usually not required.

To rebuild the Web application:

```bash
cd BTFViewer
make web
```

### Eclipse plug-in

1. Extract `com.btfviewer.eclipse_0.1.2-p2.zip` from the
   [BTFViewer release package](https://github.com/kuopinghsu/FreeRTOS-BTF-Trace/releases).
   Keep the extracted p2 ZIP intact.
2. In Eclipse, choose **Help → Install New Software → Add → Archive**.
   Select the p2 ZIP and choose **Add**.
3. Select **BTFViewer** under the **BTFViewer** category, complete the
   wizard, and restart Eclipse when prompted.

In the workspace, double-click a BTF trace or choose **Open With →
BTFViewer Editor**. On Windows, the plug-in requires the Microsoft Edge
WebView2 Runtime. See the [Eclipse plug-in guide](https://github.com/kuopinghsu/FreeRTOS-BTF-Trace/blob/main/BTFViewer/ECLIPSE_PLUGIN.md)
for requirements and troubleshooting.

### Supported files

| Format | Description |
|---|---|
| `.btf` | Best Trace Format |
| `.btf.gz`, `.gz` | Gzip-compressed trace |
| `.btf.bz2`, `.bz2` | Bzip2-compressed trace |
| `.btf.zip`, `.zip` | Archive containing one or more BTF traces; each trace opens in a separate tab |
| `.xml` | Demo script used by the Web application |
| `.btfw` | Portable package: either a saved investigation workspace, or a shareable demo tour (script, trace, and optional narration). Distinguished by its manifest `kind`. |

Sample traces are available in `tracedata/`, including `example-2cores.btf.gz`.

<a id="guided-demo" name="guided-demo">&#x200B;</a>

## Guided demo

The `demo_8cores` package presents the main workflow with an 8-core trace and spoken instructions. Run it before opening an application trace to become familiar with the interface and analysis sequence.

### Run the demo

Desktop:

```bash
cd BTFViewer
make demo
make demo DEMO_LANG=zh-tw
```

You can also open either package directly:

```bash
python builds/btf_viewer.py demos/demo_8cores
python builds/btf_viewer.py builds/demo_8cores.btfw
```

Web:

- Select **Demo** on the toolbar to load the bundled tour.
- Open or drag `demo_8cores.btfw` into the viewer.
- Open the demo XML file and select its package folder when requested.

English is the default narration language. Select another language from the demo bar **Voice** menu. Press **Space** to pause or resume. Press **Esc** twice within 2.5 seconds to stop. The demo also stops when you switch to another trace or close its tab.

### Build a portable demo package

```bash
make demo-pack
make demo-pack DEMO_LANGS=en,zh-tw
```

The generated `builds/demo_8cores.btfw` contains the script, trace, and selected voice files. Open it in either application. See [demos/README.md](demos/README.md) for instructions on creating, recording, and maintaining demos.

<a id="viewer-controls" name="viewer-controls">&#x200B;</a>

## Basic analysis workflow

For an initial review, use the following sequence:

1. Open the trace and select **Fit Trace** to view its complete duration.
2. Select **Load** and check whether all cores carry a reasonable share of the work.
3. Open **Analysis** and review the highest-severity findings (Triage).
4. Select **Open Statistics** on a finding to open the relevant Statistics section. This does not change the Scope, Filters, or **Limit to C1–Cn**; use **Apply cursors** if you want to place the finding’s recommended window (C1–C2).
5. Select **Show on timeline** to center the timeline on the relevant event. This action does not change the Scope or Filters.
6. Use **Back** / **Forward** in the evidence inspector to revisit prior timeline jumps without changing Scope or Filters.
7. Select a high value or outlier to jump to the corresponding timeline event.
8. Place cursors around the affected period, confirm **Scope: C1–Cn** in the status bar, and enable **Limit to C1–Cn**.
9. Inspect the task, core, preemption, blocking, synchronization, or migration details.
10. If needed, ask the AI Assistant to explain or verify the measured evidence.

Start with measured evidence instead of an assumed cause. Confirm the behavior in the timeline and Statistics before drawing a conclusion. See [WORKFLOWS.md](WORKFLOWS.md) for detailed procedures.

<a id="analysis-and-statistics" name="analysis-and-statistics">&#x200B;</a>

## Viewer controls

The viewer uses one interface, one set of controls, and one analysis workflow. During an investigation, check the active trace, **Scope**, **Filters**, View Mode, **Selection**, and **Highlight** before interpreting a result.

### The main window

The Desktop and Web builds share one layout.

![BTFViewer main window](../images/btfviewer-web-main.png)

| # | Region | What it does |
|---|---|---|
| 1 | **Activity rail** | Opens the tools that work alongside the timeline — **Migration heatmap**, **Analysis Findings**, the [**Investigation notebook**](#investigation-notebook), **Compare traces**, and the **Snapshot editor** — with **Help** and **Settings** at the bottom. |
| 2 | **Toolbar** | Grouped controls — Open, layout, zoom, View Mode, **Load**, theme, demo, record. Hover an icon for its name and shortcut; a narrow window folds groups into **More (⋯)**. See [Main controls](#main-controls). |
| 3 | **Trace tabs** | One tab per open trace. Each tab keeps its own Scope, Filters, View Mode, zoom, cursors, and marks. |
| 4 | **Legend / task list** | Colour key for the rows. Hover an entry for **Highlight**, click it for **Selection**; in Core View the **Cores** checkboxes act as the Core Filter. |
| 5 | **Timeline and time ruler** | The scaled event view. `Ctrl`+scroll zooms toward the pointer, drag to pan, click to place a cursor, and hover a segment for task, core, start/end, and duration. The small framed box at the lower right is a whole-capture overview. |
| 6 | **CPU load graph** | Utilisation below the timeline; toggle it with **Load** and drag the divider to resize. With a task selected, Task View can show that task's per-core utilisation here. |
| 7 | **Right panel** | The icon rail switches between **Statistics**, **Marks**, **Find**, **Legend**, and the **AI Assistant**. Statistics (shown) holds the **Limit to C1–Cn** toggle, the investigation-category filter, the summary, the collapsible metric sections, and **Anonymize** + **Export HTML** in its footer. On Statistics or AI, **Expand report** gives the report most of the workspace; **Restore layout** returns the previous width. Jumping to evidence while expanded drops back to the normal layout so the timeline is visible; **Back to report** re-expands it. The timeline always keeps at least 240 px. Status lines pair color with a glyph (✖ error, ⚠ warning). |
| 8 | **Status bar** | Active-trace summary, current **Selection**, **Scope**, **Filtered:** state, zoom (µs/px and visible span), and Find `k of N` results. |

### Investigation terminology

| Term | Meaning |
|---|---|
| **Full Trace** | No cursor-defined time window; analysis uses the whole capture |
| **Scope** | The time range used for analysis (**Full Trace** or **C1–Cn · duration**) |
| **Filter** | A data subset inside the Scope (Task, Core, or Migration). Clears with **×** or **Clear All** |
| **Selection** | The task or object kept active for inspection. It does not change the analyzed data by itself |
| **Highlight** | Temporary visual emphasis, such as hovering over a Legend item. It does not change the analyzed data |
| **Fit Trace** | Zoom the viewport to the complete capture (`Ctrl+0` / `F`) |
| **Fit Cursors** | Zoom the viewport to the earliest–latest cursor span (`Ctrl+R`) |
| **Baseline / Candidate** | Trace A and Trace B in Trace Compare |
| **Regressed / Improved** | Compare verdicts when a metric moves against or toward the baseline |

Selection and Highlight never silently become a Filter. View Mode (**Task** / **Core**) is independent of Selection, Highlight, and Filter.

The status bar shows the current Scope, active Filters, and Zoom. Statistics also shows **Filtered:** when a Filter limits the analyzed data. Filters are stored separately for each analysis tab.

### Main controls

The toolbar groups related controls. Hover over an icon to see its name and shortcut.

| Group | Controls | Purpose |
|---|---|---|
| Open | **Open** | Open one or more BTF traces, a demo XML file, or a `.btfw` demo package |
| Capture and export | **Snapshot editor**, **Save SVG**, **Export Perfetto**, **Save cursor range as BTF** | Capture the current view or export trace data. Saving a BTF range requires at least two cursors |
| Layout | **Horizontal / Vertical** | Run the time axis from left to right or from top to bottom |
| Zoom | **Zoom in / Zoom out**, **1:1**, **Fit Trace**, **Fit Cursors**, zoom preset | Change the visible time range or select a fixed time-per-pixel scale |
| View | **Task / Core**, expand or collapse all cores, **Load** | Choose the timeline grouping and show or hide the CPU-load graph |
| Investigation | **Find**, **Migration & Corridor Inspector**, **Analysis**, **Compare** | Locate evidence, inspect multicore movement, open findings, or compare a Baseline and Candidate |
| Conditional controls | **All tasks** | Clear an active Migration Filter and return the timeline to every task |
| Display | Light/dark theme | Switch the viewer theme without opening Settings |
| Support | **C1–Cn**, **Demo**, **Record**, **Settings**, **Help** | Show whether Statistics is limited to C1–Cn (colour on vs off), load the bundled demo, record the current tab as WebM, configure the viewer, or open shortcuts and help |

Select the application icon to open **About**. When the window is too narrow for every group, the toolbar moves groups into **More (⋯)** without changing their functions.

### Task and core views

| View | Use |
|---|---|
| **Task View** | Follow each task across all cores |
| **Core View** | See which task ran on each core; cores can be expanded or collapsed |

Task View is useful for checking execution and migration. Core View is useful for checking utilization, idle periods, and load distribution. Switching View Mode preserves Timeline position, Zoom, Cursors, and Scope.

In **Core View**, the Legend **Cores** checklist is the **Core Filter**: unchecked cores are removed from Timeline Core View rows, the CPU Load graph, the status-bar chip, Statistics **Filtered:** state, and AI context.

### Zoom, Selection, and Highlight

- Use the mouse wheel to pan. Hold **Ctrl** while scrolling to zoom.
- Hold **Shift** while scrolling to change the pan axis.
- Use a trackpad pinch gesture to zoom on macOS.
- Middle-drag across the timeline to zoom into a selected time range.
- Select **Fit Trace** or press `Ctrl+0` / `F` to show the complete capture. **Fit Cursors** / `Ctrl+R` fits the time between the earliest and latest cursor (C1–Cn).
- Select **1:1** to return to the configured zoom density.
- **Hover** a Legend entry or timeline segment for **Highlight** (transient). **Click** a task label or Legend entry for **Selection** (persistent). These do not apply a Filter.
- Hover over a timeline segment to view task, core, start/end time, and duration.

### CPU load

Select **Load** to display the utilization chart below the timeline. Drag the divider to resize it.

When a task is the current **Selection**, Task View can show its utilization on each core. Use this display to check whether the work is distributed as expected or moves between cores too often.

### Cursors and Scope

Cursors mark timestamps and can define a measurement Scope. BTFViewer supports four cursors by default; you can change the limit in **Settings**.

| Action | Method |
|---|---|
| Place a cursor | Click the timeline, or press `C` to place one at the viewport center |
| Move a cursor | Drag its line |
| Remove a cursor | Click near the line, or right-click and choose **Remove nearest cursor** |
| Clear all cursors | Press `Shift+C` or Shift-right-click |
| Snap to an event boundary | Shift-click |

Place at least two cursors around the period you want to inspect. Enable **Limit to C1–Cn** in Statistics, from the toolbar **C1–Cn** chip, or from the command palette so calculations use the earliest–latest span. The chip uses the Scope colour when Limit is on and a muted colour when it is off. The status-bar Scope line updates immediately. **Fit Cursors** (`Ctrl+R`) displays only this period. **Save cursor range as BTF** exports it as a smaller trace, which keeps the chosen range as its time range, also where nothing was recorded.

### Marks, bookmarks, annotations, measurements, and Find

| Tool | Purpose |
|---|---|
| **Cursor** | Temporary measurement / investigation point |
| **Bookmark** | Saved location for later return |
| **Annotation** | Human-written note tied to a Trace timestamp |
| **Measurement** | Time between two points, drawn on the timeline as an arrow with its duration |
| **Find** | Locate tasks, migrations, STI events, intervals, lifecycle events, and synchronization objects |

The Marks panel lists cursors, the cursor range, bookmarks, annotations, and measurements. Use **Export Marks** / **Import Marks** or **Export Session** / **Import Session** to share them. Bookmarks, annotations, and measurements are also saved in workspaces.

To measure, hold `Ctrl` and drag with the left mouse button from one point to the other, then release the mouse button. The measurement stays on the row where you started. To discard it while dragging, release `Ctrl` before the mouse button.

To move a measurement, drag its line or its badge along the time or to another row. To change where it starts or ends, drag that end of the line. Hold `Shift` while dragging to snap to an event boundary.

In the Marks panel, measurements have an **M** badge: click one to show it on the timeline, type a label for it, or select **×** to delete it. **Clear M** deletes all measurements. Undo brings deleted ones back.

Use `Ctrl+F` to open Find. Status shows **`k of N matches`**. Use Previous/Next, `F3`, and `Shift+F3` to move between results without changing Scope or Filters. Match Mode details live in tooltips. Right-click the timeline for cursor and mark actions.

### Multiple traces

Each trace opens in a separate tab and keeps its own zoom, cursors, marks, and Filters.

- `Ctrl+Tab`: next tab
- `Ctrl+Shift+Tab`: previous tab
- `Ctrl+W`: close the current tab

**Link A/B timeline zoom** (optional, off by default) is under **Settings → Display**. When enabled and two or more traces are open, switching tabs remaps the leaving tab’s visible window as a **fraction of that trace’s full span** onto the same relative window of the tab you switch to. Example: looking at roughly the middle 20% of Baseline A shows roughly the middle 20% of Candidate B after the switch, even when the traces have different lengths or absolute timestamps.

It remaps zoom only on tab switch. It does not keep both timelines scrolling live in sync, and it does not copy cursors, marks, Filters, or absolute nanosecond times. With the setting off, each tab restores its own saved zoom as usual.

Desktop can reopen files from their original paths. Web restoration depends on browser storage and may be unavailable in private browsing mode or after site data is cleared.

<a id="basic-analysis-workflow" name="basic-analysis-workflow">&#x200B;</a>

## Analysis and Statistics

BTFViewer calculates all results from recorded BTF events. It does not inspect source code or ELF files, simulate an RTOS scheduler, or estimate data that is not present in the trace.

### Choose the first check

| Symptom | Start here | Check next |
|---|---|---|
| Unknown issue | **Analysis Findings** | Statistics section named by the finding |
| Tick jitter or tickless behavior | **Trace Health (TICK)** | Execution-time outliers |
| Uneven SMP load | **Core Utilization** | Concurrent active cores, then migrations |
| High scheduler cost | **Kernel Switch Overhead** | Core time breakdown |
| Slow task execution | **Execution Time** | Preemption and mutex activity |
| Long wait time | **Off-CPU Gap** | Mutex owner and preemption activity |
| Ready-to-run delay | **Dispatch Latency** | Blocking and preemption |
| Priority inversion | **Priority Inheritance** | Mutex pairing and blocking |
| Frequent core movement | **Core Migrations** | Load balance, Migration & Corridor Inspector, and synchronization handoff suspects |
| Lock or queue issue | **Mutex / Semaphore / Queue** | Blocking and migrations |

Detailed metric definitions and formulas are in [STATISTICS.md](STATISTICS.md).

<a id="btf-analysis-pages" name="btf-analysis-pages">&#x200B;</a>

The Statistics panel is organized as **OVERVIEW → TRIAGE → TIMING → SCHED → SYNC → DETAIL**. Use the table above for a first check; full definitions and formulas are in [STATISTICS.md](STATISTICS.md).

### Analysis Findings

Select **Analysis** to open findings for the current **Scope** (**Full Trace** or **C1–Cn**). The timeline remains available while the Findings window is open. Findings may include load imbalance, long execution or blocking time, priority inversion, frequent core migration, missed deadlines, tick problems, and synchronization objects that move between cores.

Each finding includes:

- A clear **Severity** and problem-oriented title.
- The most relevant supporting metric.
- An **Evidence** line that separates the measured observation from its interpretation.
- **Open Statistics** — open the relevant Statistics section without using AI. The Scope, Filters, and **Limit to C1–Cn** are left unchanged.
- **Show on timeline** — move the timeline to the supporting event without changing the Scope or Filters.
- **Apply cursors** — optionally place the finding’s recommended cursor window; treat it as a proposal and verify it before enabling **Limit to C1–Cn**.
- Optional AI actions when the AI Assistant is configured.

Treat findings as leads, not confirmed root causes. Apply cursors when a finding recommends a useful window, then recheck Statistics inside that Scope.

For multi-core traces with measurable utilization, the core-balance finding reports a **Load Balance Score** with supporting distribution values. A high score means work is distributed more evenly. Review the timeline and migration data before deciding whether the distribution is suitable for your workload.

Open the Findings window from the toolbar **Investigation** group or the activity rail's **Analysis findings** button.

![Analysis Findings](../images/btfviewer-web-findings.png)

| # | Region | What it does |
|---|---|---|
| 1 | **Context and triage state** | The active trace, current **Scope**, and sample count, plus the **Open / Done / Dismissed** tabs that follow each finding through triage. |
| 2 | **Filters and sort** | Narrow by **Severity**, **Evidence** strength, or **Category**, change the **Sort**, and toggle **Group incidents** to fold repeats of one issue together. |
| 3 | **Findings list** | Severity-ranked and grouped by the affected object; each entry shows its category and whether the evidence is `Estimated / heuristic` or measured. |
| 4 | **Detail pane** | The selected finding in full — observation vs interpretation, evidence strength, the exact evidence, a **Check next** pointer, and the recommended Scope. |
| 5 | **Finding actions** | **Apply cursors** / **Show on timeline** / **Open Statistics** move to the evidence; **Done** / **Dismiss…** record the triage outcome; **Add to investigation** saves the finding to the [Investigation Notebook](#investigation-notebook). |
| 6 | **Footer** | **Ask AI** about the selected finding, plus **More** for **Save recipe…**, **Story…**, **Save as text…**, and **Export Evidence Pack…** — a zip of the current findings and portable session/context, for sharing as reproducible evidence. |

### Reading Max, p95, and p99

- **Max** is the largest measured value. Use it to locate the worst observed event.
- **p95** is the value that 95% of samples do not exceed. It shows behavior during the slower part of normal operation without being dominated by one rare event.
- **p99** is the value that 99% of samples do not exceed. Use it to identify severe but recurring latency that an average may hide.

p95 is important because an average alone does not describe real-time performance. A good average can still hide repeated slow events. Compare p95 with p99 and Max to distinguish typical tail latency from less frequent extremes.

### Core migration checks

Check load balance before interpreting migration counts. An SMP scheduler may move tasks to idle cores to distribute the workload, so some migration is expected.

After confirming load balance, check whether a task moves between cores more often than needed. Frequent migration can increase L1 cache misses because a task may not find its recent data in the new core's cache. On Xtensa processors, migration can also reduce the benefit of lazy context switching. The system may need to save coprocessor registers when a task moves to another core, which increases context-switch overhead.

Review Task View, per-core load, **Core Migrations**, and the **Migration & Corridor Inspector** together. The Inspector shows **Core path**, **migration heatmap**, and **Topology** side by side. Click the heatmap to open **Path info** in the right column. **Analysis Scope** defaults to **Follow zoom** (Fit is Full Trace; a zoomed-in window is Viewport). You can lock Full Trace or Viewport, or choose Cursor C1–Cn. A high migration count is significant when it coincides with poor cache behavior, greater context-switch overhead, higher latency, or unstable load distribution. Handoff correlation is a heuristic, not a measured cache-line transfer.

Open the Inspector from the toolbar **Investigation** group or the activity rail's **Migration heatmap** button.

![Migration & Corridor Inspector](../images/btfviewer-web-migration.png)

| # | Region | What it does |
|---|---|---|
| 1 | **Verdict strip** | A one-line read plus the supporting facts: Scope, Most affected task, Load balance, Hottest path, total Migrations (with rate), and the Main concern. |
| 2 | **Toolbar** | **Analysis Scope** (Follow zoom / Full Trace / Viewport / Cursor C1–Cn), **Show** path depth, a toggle between **All Migrations** and bounce (ping-pong) paths only, **Direction**, and a **Task filter**. |
| 3 | **Scope banner** | The exact window and time unit the numbers cover, so a zoomed or cursor-limited view is never mistaken for the whole trace. |
| 4 | **Core-path tree** | Source → destination corridors ranked by rate, with Count, Ping (bounce share), Dwell, Handoff, Net, and Share. Expand a row (▶) for its per-task breakdown. |
| 5 | **Migration heatmap** | Migrations per time bin for each corridor — cell colour is the count, hatching marks intervals where synchronization-handoff suspects exceed the threshold, and empty bins are labelled. Click a cell to focus that corridor and interval. |
| 6 | **Topology / Path info** | A chord view of core-to-core flow; the **Path info** tab shows the selected corridor's detail. The buttons at the top right switch the layout. |
| 7 | **AI actions** | **Investigate with AI**, plus one-click prompts — Investigate this path, Explain this migration burst, Verify possible ping-pong, and Compare with another trace. |

## Investigation Notebook

The Notebook is a written, four-step record of one investigation — **Question → Evidence → Verify → Conclusion** — kept alongside the trace. It works with or without AI: every AI action is optional, scoped to the current step, and never changes the Notebook by itself (see **Cowork with AI** below). The Notebook is the user-facing investigation record. The AI Assistant keeps its own internal **Investigation Case** ([AI.md → Investigation Case](AI.md#investigation-case)) for context, but users do not need to manage it.

Open it from the activity rail's **Investigation notebook** button, or select **Add to investigation** on an Analysis Finding.

![Investigation Notebook — Evidence step](../images/btfviewer-web-notebook.png)

| # | Region | What it does |
|---|---|---|
| 1 | **Header** | Title (the recorded question) and status pill (**Open** / **Needs evidence** / **Ready to conclude** / **Closed**), plus the **⋯ More** menu — **Add from Findings**, **History…**, **Import / Export JSON**, **Evidence package…**, **New investigation…**, **Close investigation**. Drag anywhere on the header to move the window. |
| 2 | **Step nav** | **Question → Evidence → Verify → Conclusion**; a check mark shows a completed step. A narrow window collapses this to a **Step N of 4** selector. |
| 3 | **Context strip** | The trace, the recorded **Scope**, and the **Filters** that are active now. **Context details** shows exactly what would be sent to the AI. |
| 4 | **Working area** | The current step's content — question form, evidence cards, explanations, or conclusion editor. See **Investigation steps** below. |
| 5 | **AI assistance** | One focused AI action for the current step; once a request returns, its reply is shown inline on this card — no need to switch to the AI Assistant panel to read it. |
| 6 | **Footer** | **Undo** / **Redo** for every Notebook edit, a save-state note, and **Back** / **Next** to move between steps. |

**Investigation steps**

1. **Question** — record what you want to understand; it becomes the entry's title. Optionally start from one of the current Analysis Findings, or select **Help refine question** to have the AI suggest a clearer wording — nothing changes until you select **Use this question**. **Start investigation** records the question in one undoable step.
2. **Evidence** — build the evidence set. The card's own **Add evidence → From Findings** attaches one finding at a time; the header's **⋯ → Add from Findings** seeds up to 8 severity-ranked findings at once. Each card can also start from the current measurement or a free-text note. Every card has its own always-editable **Explanation (your words)** field — write your interpretation there, or copy in the relevant part of an AI reply (see **Cowork with AI** below). Select cards with their checkbox, then **View source** / **Ask AI about this** / **Details** (read-only provenance: trace, task/core, recorded scope, timestamp, source, and who added it).
3. **Verify** — draft possible explanations (**Add explanation**, or **Suggest explanations** to have the AI propose candidates for the open question — its reply appears on this step's AI assistance card; write the explanation you want to keep, in your own words, into a card's **Reasoning** field), link evidence to each as supporting or contradicting, and track open work with **Add a check** / **Link evidence**. An explanation's status (**Open** / **Supported** / **Contradicted**) follows only from the links you make — it is never assumed.
4. **Conclusion** — write what the evidence supports; even an incomplete conclusion can be exported. **Cited evidence**, **Unresolved checks**, **Stale references** (a citation a later edit invalidated), and **Limitations** are all derived from the recorded data, never invented. **Limitations** also says when the investigation was recorded against a different trace.

![Investigation Notebook — Question step](../images/btfviewer-web-notebook-question.png)
![Investigation Notebook — Verify step](../images/btfviewer-web-notebook-verify.png)
![Investigation Notebook — Conclusion step](../images/btfviewer-web-notebook-conclusion.png)

**Clear the investigation**: **⋯ → New investigation…** replaces the current investigation with a blank one in a single undo step, so a stray click is one **Undo** away. This is different from **Close investigation**, which keeps everything and only marks the case closed.

**Cowork with AI**: each step's AI assistance card runs one focused, opt-in action — **Help refine question**, **Suggest explanations**, **Check evidence with AI** (from Evidence's next-action card), or **Review conclusion** / **Discuss in AI Assistant**. The AI never edits the Notebook directly: a structured suggestion opens the existing proposal-review dialog for you to accept, adjust, or reject line by line; a plain-text reply (e.g. from **Suggest explanations** or **Check evidence with AI**) is shown inline on the card that asked for it, and it is up to you to copy what you want to keep into the Notebook yourself — an evidence card's **Explanation**, an explanation's own reasoning field (**Verify**), or the **Conclusion** text.

The Investigation Notebook (question, evidence, links, and conclusion) is included in the Statistics **Export HTML** report whenever it has content — see [Export](#export).

<a id="ai-assistant" name="ai-assistant">&#x200B;</a>

## AI Assistant

The optional AI Assistant explains Analysis Findings and Statistics measured by BTFViewer. It does not replace timeline verification or create measurements that are missing from the trace.

Open it from the right panel's icon rail (**AI Assistant**). **Language…**, **Settings…**, and **Clear** are labeled buttons on the toolbar under the header, so they stay visible. **Language…** also shows the current reply language. The conversation context menu still offers **Language…** and **Clear**. **Start Investigation** stays the primary action.

![AI Assistant panel](../images/btfviewer-web-ai.png)

| # | Region | What it does |
|---|---|---|
| 1 | **Header** | The panel title, the provider / privacy chip (**Local** vs **Cloud**), and the active context level. |
| 2 | **Toolbar** | **Clear** the conversation, switch reply **Language…**, or open **Settings…** (model, endpoint, authentication, privacy). |
| 3 | **Guided investigation** | The **Triage → Scope → Investigate → Verify → Experiment → Compare** stepper and **Start Investigation**, which walks a structured workflow. |
| 4 | **Conversation and starter prompts** | The reply thread. Before the first message it shows the current Trace / Scope / Filters and grouped one-click prompts (Start, Investigate, SMP, Verify, Compare). |
| 5 | **Quick-action templates** | Ready-made prompts for the current selection — **Investigate**, **Verify finding**, **Explain evidence**, and **More…**. |
| 6 | **Composer and context meter** | Type a question (Enter sends, Shift+Enter for a new line); the meter below shows the context level used for the request. |

Recommended use:

1. Select a finding or define a time range with cursors.
2. Ask the AI Assistant to investigate or explain it.
3. Review the cited Statistics and timeline evidence.
4. Use **Verify finding** to challenge the proposed cause.
5. If you make a change, capture a new trace and repeat the same scoped measurements.

Select text in a reply and right-click **Ask AI (preview…)** to send that snippet as a follow-up (enabled for two or more words). Replies can include `nextstep:{action}` on its own line (`nextstep:` in English; the action in the reply language); conversation **[Run]** sends that follow-up.

Available context levels are **Compact**, **Balanced**, and **Full Evidence**. Compact is fast triage; Balanced is the default investigation depth; Full Evidence adds relevant findings and investigation history. Confidence comes from evidence, not from the mode. Configure the model, service endpoint, authentication, context, privacy, and reply language in **Settings → AI**.

On an Apple M5 Max with 64 GiB of unified memory, Ollama's `qwen3.6:35b-a3b` passed 13 of 17 BTFViewer cases in **Balanced** mode, scoring **82/100** with a mean latency of **15.3 seconds per case**. [Benchmark results for all models and context modes](AI_BENCHMARK.md#comparison)

Import `examples/ai/presets.json` for example Ollama, OpenAI, Gemini, DeepSeek, and Grok configurations. Local Ollama does not require an API key. Cloud services may send trace evidence to an external provider; use the anonymization and sensitive-trace settings when appropriate.

<a id="ai-api-keys" name="ai-api-keys">&#x200B;</a>

API keys: enter a key per preset in **Settings → AI**, or rely on `OPENAI_API_KEY` / `GEMINI_API_KEY` / `OLLAMA_API_KEY` when the host exposes them. Live `ai-test` XML may use `<api-key env="VAR">`. Complete examples are in [examples/ai](examples/ai/README.md) and [AI.md](AI.md).

<a id="investigation-case" name="investigation-case">&#x200B;</a>
<a id="investigation-planner" name="investigation-planner">&#x200B;</a>

**Investigation Case** holds the question, Scope, hypotheses, evidence, and conclusion for the current investigation. **Start Investigation** runs the host-side **Investigation planner** (cheapest evidence first) and the Case advances through its stages internally as tools run — it is not a separate workflow you step through. Details: [AI.md → Investigation Case](AI.md#investigation-case) and [Investigation planner](AI.md#investigation-planner).

See [AI.md](AI.md) for setup, privacy, model options, tools, troubleshooting, CLI testing, and evaluation details.

<a id="export" name="export">&#x200B;</a>

## Trace comparison

**Compare** is available when two or more traces are open. It summarizes differences in utilization, migrations, execution, blocking, response time, synchronization activity, and deadline misses.

The **Summary** tab identifies the **Baseline** (reference trace) and **Candidate** (new trace), counts regressions and improvements, and explains the overall result. Small changes without practical engineering significance are omitted. Click a column header to sort any compare table; click again to reverse the order.

![Trace Compare](../images/btfviewer-web-compare.png)

| # | Region | What it does |
|---|---|---|
| 1 | **Trace A / Trace B selectors** | Choose which open trace is the **Baseline (A)** and which is the **Candidate (B)**. |
| 2 | **Scope and Δ convention** | Optionally limit the comparison to each tab's cursor range; the note states that **Δ = Baseline A − Candidate B** (`—` means unavailable, `pp` = percentage points). |
| 3 | **Section rail** | Jump between compared areas — Summary, Top Tasks, Core Utilization, Migrations, Execution, Blocking, Inter-Arrival, Response, Preemption, Sync, Mutex, and cross-trace Trends. |
| 4 | **Comparability check** | Warns when the traces are not directly comparable — different core counts, or task sets that barely overlap — so per-core and load-balance deltas are read with care. |
| 5 | **Verdict banner** | The overall call (Improved / Regressed / Mixed / Unchanged) with the regression and improvement counts behind it. |
| 6 | **Summary cards** | Regressions, Improvements, Warnings, and the single **Biggest mover**. |
| 7 | **Change chart and metrics table** | Engineering-significant deltas as a diverging bar chart (improved ↔ regressed), with the full **All summary metrics** table (Metric / Baseline A / Candidate B / Change) below it. |
| 8 | **Footer** | **Export HTML**, **Save baseline** / **Score vs baseline**, **Validate experiment…**, or **Ask AI about this**. |

This is an optional comparison tool. It is not required by the basic investigation workflow. When you use it, compare equivalent workload phases and measurement ranges. To keep the same relative phase in view while flipping between Baseline and Candidate timeline tabs, enable **Settings → Display → Link A/B timeline zoom when switching compare tabs** (see [Multiple traces](#multiple-traces)).

<a id="investigation-notebook" name="investigation-notebook">&#x200B;</a>

## Export

BTFViewer provides the following export actions.

| Output | Action |
|---|---|
| Annotated PNG or clipboard image | Open the **Snapshot editor**, add annotations if needed, then select **Save PNG…** or **Copy to Clipboard** |
| Timeline SVG | **Save SVG** |
| Perfetto JSON | **Export Perfetto** |
| Selected BTF range | Place at least two cursors, then select **Save cursor range as BTF** |
| Statistics report | Open Statistics and select **Export HTML** |
| Trace comparison report | Open Compare and select **Export HTML** |
| Demonstration recording | Select **Record**, share the current tab, and stop recording to download a WebM file |

Statistics and Trace Compare use a single **Export HTML** action. In the saved report, every table has a **CSV** button that downloads all of its rows matching the current **Search** and **Problems only** filters, in the current sort order (pagination is ignored). Clear those filters first to export the complete table. The **Anonymize** check box next to **Export HTML** replaces task names with stable `Task-N` aliases throughout the exported report. When the [Investigation Notebook](#investigation-notebook) has content, its question, evidence, links, and conclusion are included in the Statistics **Export HTML** report automatically — no separate export step.

### Snapshot editor

Press `Ctrl+S` (or the activity-rail camera) to capture the current timeline view and open the annotation editor. It is the same design on Desktop and Web: the tools on the left, the settings on the right, and slim bars for history, zoom, and saving, so that nothing covers the picture.

![Snapshot editor](../images/btfviewer-web-snapshot.png)

| # | Area | What it does |
|---|---|---|
| 1 | **Tool rail** | **Select** first, then the annotation tools: arrow, double arrow, line, rectangle, ellipse, text, highlighter, number, blur, and crop. Each has a single-key shortcut, shown in its tooltip. **Number** and **Text** also move what they placed: drag an existing number or text to move it, or click beside it to add another. |
| 2 | **Settings** | Those of the selected shape, or of the next one when nothing is selected: color (20 swatches, **Custom…**, or **Pick** to take one from the picture), thickness, solid or dashed line, opacity, label, text size, the size of a number, and the strength of a blur. Below them are the drawing order, **Duplicate**, and **Delete**. Keys `1`–`9` and `0` (10) set the thickness. |
| 3 | **History** | Undo and redo for every step: draw, move, resize, restyle, delete, and crop (`Ctrl+Z`, `Ctrl+Shift+Z`). **Clear All** removes all annotations, and can be undone too. |
| 4 | **Zoom & pan** | Zoom out, zoom in, a percentage readout, and **Fit**. Pinch with two fingers, or hold `Ctrl` and turn the mouse wheel, to zoom toward the pointer. When zoomed in, drag the picture with the **Select** tool to pan, or hold `Space` and drag with any tool. The view opens fitted. |
| 5 | **Footer** | The size of the saved picture, **Close**, **Save PNG…**, and **Copy to Clipboard**. When a crop is set, only the cropped region is exported. |

`?` opens the list of keyboard shortcuts. `Esc` goes back one step at a time: it closes a panel, deselects the shape, returns to the Select tool, and then closes the editor. Before annotations that are neither saved nor copied are lost, the editor asks.

<a id="desktop-command-line" name="desktop-command-line">&#x200B;</a>
<a id="headless-cli-desktop-only" name="headless-cli-desktop-only">&#x200B;</a>

## Desktop command line

The Desktop CLI uses the same analysis engine as the graphical application. Set `QT_QPA_PLATFORM=offscreen` when running without a display.

| Command | Purpose |
|---|---|
| `info` | Print a trace summary |
| `report` | Generate a Statistics report |
| `compare` | Compare two traces |
| `analyze` | Check a trace against a baseline for CI |
| `ai-test` | Run AI evidence and validation tests |
| `migrations` | Export the migration table as CSV |
| `snapshot` | Save a timeline, migration, or metric image |
| `perfetto` | Export Chrome Trace JSON |
| `slice` | Save a selected timestamp range as a smaller BTF file |
| `workspace` | Inspect or extract a portable `.btfw` workspace |
| `verify` | Check a trace against JSON rules for CI |

```bash
python builds/btf_viewer.py info trace.btf
python builds/btf_viewer.py report trace.btf -o report.html --format html
python builds/btf_viewer.py compare before.btf after.btf -o diff.html
python builds/btf_viewer.py analyze candidate.btf --baseline baseline.btf --fail-on-regression
python builds/btf_viewer.py snapshot trace.btf -o view.png --view timeline
python builds/btf_viewer.py perfetto trace.btf -o trace.json
python builds/btf_viewer.py slice trace.btf -o window.btf --lo 100000 --hi 500000
```

`report` can write HTML, CSV, or JSON, and can generate multiple formats in one run. Run `python builds/btf_viewer.py <command> -h` for all options.

<a id="settings" name="settings">&#x200B;</a>

## Settings

Open **Settings** from the toolbar or press `Ctrl+,`.

| Area | Options |
|---|---|
| **Appearance** | Light or dark theme, text sizes, and colorblind-safe palette. On the desktop the theme can follow the system, and the text of the interface and of the timeline each has its own size: type it or pick it from the list (9 to 28 px), or move the slider, which stops at 0.9×, 1×, 1.1×, 1.2×, and 1.5×. The arrow button brings the usual size back |
| **Display** | Panels, timeline overlays (including optional incident markers), **Link A/B timeline zoom** when switching compare tabs, CPU budget, and task deadlines |
| **Layout** | Label width, row height, zoom density, cursor limit, time precision, and chart sizes |
| **AI** | Enablement, context level, privacy, provider, model, authentication, and reply language |

Desktop stores settings in `btf_viewer.rc` next to the viewer, or in the file named by the environment variable `BTF_VIEWER_RC`. A file that cannot be read is kept as `btf_viewer.rc.bad`, and the viewer says so. Web stores them in browser `localStorage`. Changes are previewed immediately; select **OK** to save or **Cancel** to restore the previous values. On the desktop, the search field above the list of pages finds an option on any of them.

<a id="keyboard-and-mouse" name="keyboard-and-mouse">&#x200B;</a>

## Keyboard and mouse

### Common shortcuts

| Key | Action |
|---|---|
| `Ctrl+O` | Open a file |
| `Ctrl+W` | Close the current tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Move between tabs |
| `Ctrl++` / `Ctrl+-` | Zoom in, or zoom out until Fit Trace |
| `Ctrl+0` / `F` | Fit Trace (complete capture) |
| `Ctrl+R` | Fit Cursors (earliest–latest cursor span) |
| `Ctrl+F` / `F3` / `Shift+F3` | Find, next result, or previous result |
| `Ctrl+G` | Jump to a time, typed with a unit such as `1.5 ms`, `200 us`, or `2 s`. A number without a unit is a timestamp in the trace's own time unit |
| `Ctrl+K` | Open the command palette (shortcuts, synonyms, recent/frequent; disabled actions show why) |
| `C` / `Shift+C` | Place a cursor or clear all cursors |
| `Ctrl+B` | Add a bookmark |
| `A` | Add an annotation |
| `Ctrl+S` | Open the Snapshot editor |
| `Ctrl+Shift+S` | Save SVG |
| `Ctrl+Shift+E` | Export Perfetto JSON |
| `Shift+F` | Turn Focus Mode (timeline only) on or off. It stays on when a trace is opened and ends when you ask for a panel, for example with `Ctrl+F` |
| `?` / `F1` | Show the keyboard and mouse shortcuts reference |

### Mouse controls

| Action | Result |
|---|---|
| Mouse wheel | Pan the timeline (vertical or horizontal depending on orientation) |
| Ctrl+wheel / pinch | Zoom the timeline |
| Left-drag the background | Pan |
| Middle-drag | Zoom to a selected range |
| Ctrl+left-drag | Measure the time between two points and keep it as a measurement (release `Ctrl` first to discard it) |
| Click the timeline | Place a cursor |
| Drag a cursor, bookmark, annotation, or measurement | Move it. Drag an end of a measurement to move only that end |
| Right-click | Open the context menu |

<a id="build-and-test" name="build-and-test">&#x200B;</a>

## Build and test

Most users can ignore this section.

| Task | Command |
|---|---|
| Build Desktop and Web | `make -C BTFViewer` |
| Build the Desktop package | `make -C BTFViewer bundle` |
| Build the Web application | `make -C BTFViewer web` |
| Run the guided demo | `make -C BTFViewer demo` |
| Run Desktop tests | `make -C BTFViewer test` |
| Run Web tests | `make -C BTFViewer test-web` |
| Run all tests | `make -C BTFViewer test-all` |
| Lightweight CI gate (tests + builds + docs) | `make -C BTFViewer ci-gate` |
| Build documentation PDFs | `make -C BTFViewer doc` |
| Build documentation PDFs with Docker (no pandoc or TeX needed) | `make -C BTFViewer user-guide-pdf` |
| Run from source | `python -m btf_viewer_pkg trace.btf` from `BTFViewer/` |

On Windows, `make` runs its recipes with Git for Windows' `sh.exe` (`C:/Program Files/Git/bin/sh.exe`), so it works from PowerShell or cmd. If Git is installed elsewhere, pass `GIT_SH=D:/path/to/Git/bin/sh.exe`.

See `TRACE_FORMAT.md` in the parent directory for the BTF field reference.

<a id="contributors" name="contributors">&#x200B;</a>

## Contributors

Thanks to everyone who has contributed to this project.

| Contributor | Contribution |
|---|---|
| [DiogoRoseira](https://github.com/DiogoRoseira) | CPU Load Graph and metric-distribution charts |



### Tag format and chart scale

Each tag channel has a format chip in its timeline label, statistics row, and value-chart header. All three controls share the same settings:

- **Data format:** UInt32 (unsigned integer), Int32 (signed integer), or Float32 (IEEE 754 reinterpretation of the original 32-bit word). The menu previews the first sample as hexadecimal bits and its interpreted value. Non-finite Float32 samples are omitted from numeric charts and statistics.
- **Chart scale:** Linear or Log₂. Log₂ uses the signed transform `sign(value) × log₂(1 + |value|)`, so zero and negative values remain valid. Scaling changes positions only; statistics, tooltips, and axis labels retain interpreted values.
- **Fit range:** all formats fit their minimum and maximum values by default. A constant value gets 5% padding (±0.5 for zero). **Include zero** expands the range to include zero.
- **Apply these settings to all tag channels** copies the current channel's format, scale, and zero-baseline choice. **Reset to default** restores UInt32, Linear, and Fit range for the current channel.

Settings are saved per trace in desktop `btf_viewer.rc` (trace path) and web local storage (trace name and content), and restored when reopening the trace. Older `log₂ uint32` settings migrate to UInt32 with Log₂ scale. Exported HTML reports preserve the selected interpretation and chart settings and include labeled value/time axes.


#### Tag name aliases

Choose **Rename tag…** from any tag format chip to set a display name such as `memory usage`. Names are saved per trace alongside format settings in desktop `.rc` and web local storage. The original channel identifier (for example, `tag0_event`) remains unchanged and is still shown in the statistics Channel column and tooltips. Timeline labels, chart titles, and exported reports use the alias.

Choose **Reset tag name**, or save a blank name, to restore the original display name. Renaming does not change data interpretation. Applying format settings to all channels preserves their individual names, and resetting format/scale also preserves the alias. Names are limited to 80 characters.


Tag aliases are also searchable in Find and the AI Assistant's `search_timeline` tool (Contains, Exact, Regex, and STI/Tags modes). For example, after renaming Tag 0 to `memory usage`, ask `check "memory usage" tag`. Search results retain canonical channel IDs for follow-up queries; if multiple channels share an alias, all matching channels are returned.
