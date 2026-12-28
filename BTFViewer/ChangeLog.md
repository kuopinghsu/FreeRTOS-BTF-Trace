# BTFViewer Change Log

Add one bullet per user-facing change under **Unreleased**. Lead with what
changed for the user and mention the affected viewer when it matters.

When preparing a release, rename `## Unreleased` to the exact tag (for example,
`## v1.0.3`) and add a fresh `## Unreleased` above it. CI copies the matching
section into the GitHub release notes. Use `###` for any headings inside that
section.

## Unreleased

- Distribution charts, all viewers: zoom in and out along the horizontal axis with Ctrl+wheel, a pinch, or the new magnifier icons. This works for both charts of the plot window, the samples over time and the histogram, and in **Statistics ▸ Distribution Explorer**. Drag to move along the axis, and double-click or use the frame icon to show all again. The histogram counts its bars anew for the range you see, so close values come apart.
- Distribution charts, web: the charts fill their window, and their text has the size of the text around them. All viewers: the logarithmic axis has labels along all of its length; before, they ended after the seventh.
- Distribution charts, desktop and web: the names **avg**, **p5**, **p50**, and **p95** no longer cover each other when their values are close.
- AI, all viewers: the API key of one provider is no longer sent to another. With only `OPENAI_API_KEY` set, **Refresh model list** for Gemini used to send the OpenAI key to Google.
- Web: reloading the page no longer loses open traces. Tabs that were not back yet used to be deleted, and very large traces were never stored.
- Web: two cursors on a trace with more than about 125,000 slices no longer empty the whole page. Worst Events, Timeline Anomalies, Core Utilization over time, and the Perfetto export of such traces work too.
- Web: two traces with the same file name now open in two tabs, each with its own marks. The second one used to replace the first.
- Web: **Save workspace** works in time zones west of UTC, and after a reload it still contains the trace.
- All viewers: two open windows no longer erase each other's marks and settings.
- Desktop: marks of a trace in regular use are no longer deleted after eight other traces were opened.
- Desktop: a mistake in `btf_viewer.rc` no longer stops the viewer from starting. The old file is kept as `btf_viewer.rc.bad`.
- Desktop: the settings file can be set with the environment variable `BTF_VIEWER_RC`.
- Opened packages, desktop: the copy of the trace in the temporary folder is deleted when its tab closes. **Open Recent** lists the package instead of that copy.
- Workspaces of more than 512 MB, which no viewer can open again, are no longer saved. A message says so.
- **Save selection as BTF**, all viewers: tasks that were already running at the start of the range, or still running at its end, are now in the file.
- Anonymized workspaces and reports, all viewers: a task named like a word of the file format, such as `mutex` or `display`, no longer damages the trace or the layout of the report.
- Statistics, all viewers: Preemption Chain, Switch Reason, Ready-Gap, and the preemption totals of Trace Compare now count every preemption. They used to look only at the last slice before a task ran again, so expect higher numbers than in earlier reports.
- Statistics, all viewers: with a cursor range, the inversion time of the priority table now counts only the time in the range.
- Desktop: intervals that follow each other without a gap now have the right durations, and one damaged timestamp no longer ruins a whole trace.
- Statistics, all viewers: a mutex taken and given within one tick is no longer reported as a sync error.
- Trace Compare, all viewers: rates per second were 1000 times too high for traces in microseconds, and two traces with different time units now compare correctly.
- Traces timed in `ps` or `µs` are now read in that unit, not as nanoseconds. An unknown unit gives a warning.
- AI, all viewers: the Duration column of the evidence table and of the saved report now shows the right unit. 500 µs used to read "500 s".
- CSV files, all viewers: names and notes that start with `=`, `+`, `-`, or `@` can no longer run as formulas in a spreadsheet. Importing marks takes the added quote mark off again.
- Perfetto export, all viewers: `gap_ns` of a migration is now in nanoseconds.
- Desktop: fixed **Export… → Perfetto → Current timeline viewport only**, which failed with an error instead of saving a file.
- Desktop: anonymized Statistics reports and workspaces no longer show real task names in shortened chart labels, interval labels, or rows for tasks that never ran. Check any anonymized report you shared earlier.
- Web: anonymized Statistics reports and workspaces no longer show real task names in charts, KPI cards, findings, or Notebook text. Tasks that never ran are now aliased too, in the report, the embedded trace, and Perfetto files. Check any anonymized file you shared earlier.
- Command line: `report --anonymize --save-workspace` now replaces task names in the whole workspace. The embedded trace, findings, health, and Notebook used to keep the real names.
- Desktop and command line: Notebook text in an anonymized report no longer shows a task name written without its ID.
- Desktop: opening a guided demo now starts it when its trace is already open. The tour's Notebook step fills the Notebook from the findings, and the demo bar is readable in the light theme.
- Desktop: when the demo narration plays through an external player, pausing it now works on macOS, and stopping or skipping no longer leaves the voice running.
- Desktop: the first jump to timeline evidence shows its Back/Forward bar, and going back to it keeps the bar.
- AI, desktop and web: findings kept with **Save current finding…** are now recognised when you investigate them again. They used to be stored but never shown, and the AI panel said "No historical match". The entry that fits best is named, and one shared word such as "core" no longer counts as a match. Saved entries stay out of anonymized workspaces.
- **Timeline incident markers** (Settings ▸ Display), desktop and web: they now mark the incidents Statistics ▸ Timeline Anomalies lists, and the longest slice or off-CPU gap of the task a finding names first. They used to mark the first 120 events of the trace. On the desktop they also appear as soon as a trace is open and follow the cursor range and task deadlines.
- Analysis Findings ▸ **Show on timeline**, desktop and web: it now goes to the slice or off-CPU gap the finding quotes. It used to read durations and counts in the text ("Max 30.741 ms", "132 slice…") as times and jump to the end or start of the trace. A finding about the whole range, such as load balance, now says it has no evidence to show instead of jumping to an unrelated event. The desktop status message shows the time in the right unit.
- Statistics ▸ **Timeline Anomalies** and **Trace Compare**, desktop and web: task deadlines now work on traces recorded in microseconds. They were compared as if the trace were in nanoseconds, so a 20 ms deadline only counted as missed after 20 seconds. Bursts of preemptions, wakeups and ISRs are now found within 1 ms instead of 1 s, and a migration burst says "within 1 ms" instead of "within 1 µs". Missed deadlines show their times with units.
- Task deadlines, desktop and web: a plain name such as `Runner=50000` now counts everywhere. Trace Compare, Timeline Anomalies, and the timeline markers used to need the ID, as in `Runner[1]=50000`, and otherwise reported no misses. When both are set, the line with the ID now wins in Statistics ▸ Deadlines too.
- Desktop: Statistics tables now open in the same order as the reports and the web viewer, with the worst or largest first where they are ranked. They used to open sorted by the first column, Z to A.
- Web: AI tools now read the whole trace when fewer than two cursors are placed, and only the range between the cursors otherwise. Before, empty cursor slots counted as time 0, so with no cursors the tools for dependencies, distributions, and periodicity saw nothing of the trace.
- AI, desktop and web: the dependency graph now knows every preemption. For a rarely preempted task it could show unrelated tasks instead, because the desktop kept only the 40 largest preemption pairs of the trace and the web the first 2,000. The connections of the task asked about now come first, before heavier ones between its neighbours.
- Web: Trace Compare ▸ Sync now lists Lock-bounce migrations, like the desktop.
- Desktop: Trace Compare tables now open in ranked order, like the web and the reports, not by their first column from Z to A. The Core Migrations sort menu now also orders the rows it shows.
- Web: Trace Compare ▸ Preemption now ranks tasks by the higher count of the two traces, so its short list no longer leaves out the most preempted ones, and it counts every preemption in large traces. The HTML report and the comparison given to the AI are corrected too.
- Web: with several traces open, Statistics ▸ Execution Time Per Slice, Off-CPU Gap, and Inter-Arrival Time no longer show another trace's numbers, nor does Top Tasks by CPU in a cursor range. Top Tasks is now also right in a cursor range while those three sections are collapsed. HTML reports were not affected.
- Web: Statistics ▸ Execution Time Per Slice now opens with the task that used the most CPU first, as on the desktop, not the one with the most runs.
- Statistics ▸ Core Migrations, desktop and web: **Ping** now counts every quick move to another core and straight back, as the Migration & Corridor Inspector does. It only counted loops through three cores, so a task bouncing between two cores showed 0. The Ping numbers in the "Excessive core migration" finding, reports, and Trace Compare change with it, so do not compare them with reports saved by earlier versions.
- Desktop: the **Ping** and **STI±** column tips in Statistics ▸ Core Migrations now give the time windows really used. On traces recorded in microseconds those are 1 ms and ±500 µs, not 1 µs and ±500 ns.
- Web: **Esc** now closes the Migration & Corridor Inspector while its task filter has the focus.
- Web: **Esc** in the Investigation Notebook now closes an open menu, list, or confirmation first, and the Notebook on the next press. It used to close both at once.
- AI, desktop and web: recording an experiment result after a restart now adds it to the saved ones. The first result recorded used to replace the whole history.
- Desktop: changing AI settings no longer deletes the recorded experiments and the AI's investigation memory. **Reset to Defaults** still clears them.
- AI HTML reports, desktop and web: the Appendix now holds the whole chat. It used to end after the first message, with the rest of the chat below it.
- AI HTML reports, desktop and web: "Ranked findings" keeps task names and words such as "Low[266]" or "slow" as they are, and takes the severity only from the finding's own label. It used to cut "low", "high", and similar words out of the text, and to rate a line by a task name such as "High[268]".
- AI HTML reports, desktop and web: "Ranked findings" now has one row for each finding, most severe first, with all of its text. It used to list the heading of the findings text as findings too, split each finding over several rows, and stop after 12 rows. The executive summary now names the most severe finding instead of that heading.
- AI, desktop and web: the search for similar past investigations no longer lists each saved experiment twice.
- Web: **Reset to Defaults** now also clears the recorded experiments and the AI's investigation memory, like the desktop.
- Desktop: fixed a rare crash while a trace was loading, mostly when BTFViewer was started with a trace.
- Desktop: the Trace Health window no longer draws a line above every text, and its severity dots are round.
- AI, desktop and web: **Undo** in an answer's Tool Usage card now takes back everything the answer did to the viewer, in the trace it worked on, and keeps the cursors and marks you added since. On the desktop it was never shown. On the web it took back the last step only, and your own last change instead when that step did nothing to the viewer. After you stop an answer, **Undo last actions** does the same.
- Fixed Eclipse panel theme updates, automatic docking when returning to a trace that loaded in the background, and SVG exports that omitted the docked CPU Load chart.

- The BTFViewer perspective in Eclipse docks Analysis (including Statistics and AI) with Outline and Task List on the right, and CPU Load with Console and Properties at the bottom. Both views follow the active trace editor and can float independently. **Reset Perspective** restores the default layout. Available in Eclipse plug-in 0.1.2.
- Histograms and other Statistics plot dialogs open over the timeline in Eclipse, including when the Analysis view is floating.
- Desktop: jumps, range zooms and the overview map now use the middle of the time area. They used the whole canvas including the task names, so the first cursor of a zoomed range could sit behind the names, and the map stopped 80 px before the start of the trace.
- Desktop: **Jump to Trace End** now reaches the end when you come from far away. While zoomed in, it could stop in the middle of the trace.
- Desktop: the vertical timeline now ends above the CPU Load graph. The graph used to cover the last part of the trace.
- Desktop: after a restart, a zoomed trace opens at the place where you left it, not at its start.
- Desktop: the status bar no longer cuts cursor times in the middle. In a narrow window the longer texts end in "…", then the cursors show only their names. Messages stay readable with cursors placed.
- Desktop: the frequency between two cursors (status bar and Marks) is now right on traces recorded in microseconds. It was 1000 times too high.
- Desktop: **Import Marks** now uses the time unit stored in the file. It was ignored, so marks from a trace with another unit landed at the wrong time.
- Desktop: in Statistics ▸ Task × Core, a clicked percentage stays selected, so its buttons work. The selection used to be lost at once.
- Statistics ▸ Mutex Blocking and Waiter × Owner, Timeline Anomalies, and Trace Compare, desktop and web: the 1 ms limit for a mutex handoff now holds in every time unit. On traces recorded in microseconds it was 1 second, so unrelated uses of a mutex counted as waits.
- AI answers and reports, desktop and web: names with underscores, such as `Sensor_Task_A`, are no longer shown in italics with the underscores missing.
- Investigation Notebook, desktop and web: with several traces open, the Notebook now shows the trace in front. On the desktop, an open Notebook stayed on the first trace and its next edit replaced the Notebook of the other one. An AI answer or proposal that is still on its way is no longer added to another trace.
- Desktop: a region added with **Add region to investigation** while the Notebook is open is no longer lost at the next edit there.
- Desktop: a Statistics report now contains the Notebook of the trace in front. After switching tabs it could contain the other trace's.
- **Import Session**, desktop and web: the message now says when the session belongs to another trace. The hint was replaced at once by "Session imported".
- Desktop: the icons in the timeline's right-click menu are now visible in the light theme.
- AI diagrams, desktop and web: more of what models write is now drawn, such as quoted names like `A["SM[46]"]`, chains like `A --> B --> C`, decision nodes, dotted and thick arrows, and arrows without spaces. These used to be drawn wrong or not at all.
- AI answers, desktop and web: a sentence that starts with "Graph" or "Flowchart" is no longer taken for a diagram.
- Desktop: a diagram wider than the AI chat is now made smaller in proportion. It used to be squeezed sideways, and clicks on its nodes missed.
- Desktop: the links below an enlarged diagram are now readable in the dark theme.
- Desktop: in the light theme, the Tool Usage card in the AI chat can now be opened and closed. It was always open.
- Desktop: in the AI chat, your prompt now stands on the right, space instead of a bright line parts the messages, and the title of an outer fold is no longer smaller than the ones inside it.
- **1:1 zoom level** in Settings ▸ Layout, desktop and web: the value now means nanoseconds per pixel in every trace. Traces recorded in microseconds took it as microseconds. On the desktop, opening a trace also threw the value away.
- Desktop: with a large UI font or in a small window, the pages of the Settings window now scroll. They used to cut off their text.
- Desktop: closing a tab in the background no longer switches to another tab.
- Command line `verify`: time limits such as `gap_max_us` now hold for traces in every time unit. On traces recorded in microseconds the values were 1000 times too small, so a limit could pass that should fail. A limit may now also use another unit than the metric, such as `gap_max_ns` with `maximum_us`.
- Command line `verify`: `--list-metrics` now works on its own. It used to ask for a trace and a rule file. A limit that is not a number is now reported with its rule instead of a program error.
- Command line `analyze --ai`: the answer now comes in the language set in Settings, and the setting that turns off certificate checks for a private AI server is used.
- Command line `report --format json`: `dwell` in `migrations_top` is now the task's average dwell time. It used to be the list of its cores.
- Command line `snapshot`: the picture now has the size asked for with `--width` and `--height`. A timeline was smaller by its frame and scroll bars, and a wide plot was cut to 800 pixels. `--lo` and `--hi` now also set the scope shown in the inspector picture, `--drill-row` opens the chosen path in its table, and a light timeline has a light background between its rows.
- Command line `snapshot`, and **Save as SVG…**: a file that cannot be written is now reported. The command used to say it was saved. A negative size is an error too.
- Command line `slice`: a damaged `.gz`, `.bz2` or `.zip` trace now gives a message instead of a program error.
- Command line `ai-test`: running only some cases again now keeps the other cases of a live model's results, a fail limit of 0 is no longer read as 70, an unknown name in the list of context modes is an error instead of Balanced, and a failed request to a model makes the command fail.
- Command line: the examples in `analyze -h` and `ai-test -h` no longer name the command twice, and `compare -h` no longer shows "CPU%%".
- **Snapshot editor**, desktop and web: a new layout. All settings now stand in a panel on the right instead of a box over the picture, with 20 colors, **Custom…**, and **Pick** to take a color from the picture. Every tool shows a hint, and `?` opens the list of shortcuts.
- **Snapshot editor**, desktop and web: an existing number or text can now be dragged with the **Number** or **Text** tool. A click on it used to add another one on top.
- **Snapshot editor**, desktop and web: numbers now have a **Size** setting.
- **Snapshot editor**, desktop and web: dashes stay visible on thick lines. From a thickness of about 10 the line used to look solid.
- **Snapshot editor**, desktop and web: closing it now asks before annotations are lost that are neither saved nor copied. On the web, a drag that ended outside the editor no longer closes it.
- **Snapshot editor**, desktop: the handles and the frames of the selection and the crop keep their size on the screen when zoomed in.
- **Snapshot editor**, desktop: drawing, moving, and scrolling on a large picture are now several times faster.
- **Snapshot editor**, desktop and web: pinch with two fingers, or turn the wheel with **Ctrl** (**⌘** or Ctrl on a Mac), to zoom in and out. What is under the pointer stays there, also at the edges of the picture and when the wheel is turned beside it.
- **Snapshot editor**, all viewers: when zoomed in, drag the picture with the **Select** tool to move it. A click on an empty part still deselects, and **Space** + drag still moves the picture with any tool.
- Desktop: **Ctrl**+wheel now zooms the timeline on a Mac too, like ⌘+wheel.
- Desktop: the drop-down lists of the Migration & Corridor Inspector and Analysis Findings now have an arrow.
- Desktop: Migration & Corridor Inspector: the arrows that open a path are now visible in the light theme on a Mac in dark mode. With a large UI font the **Path info** page scrolls and its buttons wrap, "All paths" is no longer cut, and there is room around the scope label.
- Desktop: icons and the colours in the Legend are now sharp on high-resolution screens, and the arrows of the Statistics sections have their full size there.
- Desktop: the status bar now counts what is visible in the time area only, without the part behind the task names.
- Desktop: the heights you gave the Statistics tables are kept after a restart.
- Desktop: with a large UI font, the summary lines in Statistics and the prompt line of the AI page now wrap. Their end used to be cut off.
- Desktop: the buttons of the AI page are now readable in the light theme, its input field has a whole rounded frame, and the labels in the Notebook banner no longer run into each other.
- Web: fixed a drawing error in the timeline when its rows changed while it was being drawn.
- **Measurements**, desktop and web: the time you measure with Ctrl+drag now stays on the timeline after you release the mouse button. The Marks panel lists it with an **M** badge, where you can label it, jump to it, or delete it, and **Clear M** deletes all of them. Drag its line or badge to move it, also to another row, or drag one end to adjust it; Shift snaps to event boundaries. Measurements are saved with Export Marks, Export Session, workspaces, and the marks remembered for each trace. Release Ctrl before the mouse button to discard one.
- Export Marks, desktop and web: the CSV file has three more columns, `end`, `duration`, and `row`, which only measurements fill. Files exported earlier can still be imported.
- Desktop: marks later than about 2.1 seconds in a trace recorded in nanoseconds now work.
- Desktop: importing a session or opening a workspace now shows the saved part of the timeline.
- Desktop: a new look, the one of the Rust version (`btf-viewer`): calmer colors in the dark and the light theme, round corners, even spacing, larger controls, and one style for every window, menu, list, and table.
- Desktop: a new **Settings** window. Its options are grouped in sections that fold, and a search field finds an option on any page.
- Desktop: **Settings ▸ Appearance** can now follow the light or dark setting of the system.
- Desktop: the interface and the timeline each have their own text size. Type a size, pick one from the list, or move a slider that stops at **0.9×**, **1×**, **1.1×**, **1.2×**, and **1.5×**. A button brings the usual size back. Buttons, icons, columns, and windows grow with the text, and the change shows much sooner than before.
- Desktop: opening or closing a part of an AI answer no longer scrolls the chat up.
- Desktop: the Statistics panel keeps its place when an update takes long, such as after you change how a tag's values are read.
- Desktop: it starts again with Python versions before 3.12.
- Desktop: number fields in Settings now take digits while a Chinese, Japanese, or Korean input method is on. In Windows with the input method for Traditional Chinese, a typed text size could leave the field empty.
- Desktop, Windows: title bars follow the app's dark or light theme, and the taskbar shows the app's own icon instead of Python's.
- Desktop, Windows and Linux: window titles no longer end in an extra "- BTFViewer".
- Desktop, Windows: pictures and reports made from the command line show their text. Without a window, no font was found.
- Desktop: the trace tabs have their final look from the start. They used to change size at the first switch of theme or text size.
- Desktop: while a trace loads, the status bar no longer shows two texts on top of each other.
- Desktop: **Undo** and Ctrl+Z work in a trace you have just opened. They did nothing until you changed to another tab.
- Desktop: at large text sizes, the time per pixel in the status bar is no longer cut off.
- Desktop: the numbers at the top of **Statistics** go below their names when large text in a wide font leaves no room beside them; they were cut off.
- Desktop: **Settings ▸ AI** no longer jumps for a moment when **Test connection** reports something.
- Desktop: while you drag a cursor, bookmark, or annotation, the pointer's own time line no longer stays behind.
- Web: numbers in Settings can be typed again. Each digit was corrected to the allowed range at once, so typing 16 for the text size gave 18. A number now counts as soon as it is in the range, and an emptied field gets its last number back.
- Web: buttons and text fields use the same font as the rest of the page. Many of them were in Arial.
- Web: at large text sizes, the fields of **Settings ▸ AI** no longer run past the right edge.
- Web: the CPU load row shows its whole name. In a narrow label column it was cut to "CP", although there was room.
- Rust version (`btf-viewer`): the release now has ready-to-run packages for macOS, Windows, and Linux, each for x86_64 and arm64. For Linux there is also an AppImage.

## v1.0.2

### 2026-11-22

- Large traces open faster. The web viewer reads, decompresses, and parses a single trace in one cancellable worker. The desktop viewer builds detailed analysis data on first use.
- Fixed: cancelling a web trace load could block later opens. Workspace archives now also open in a cancellable worker.
- Fixed: desktop compressed traces enforce the expanded-size limit, and oversized lines report which line exceeded the limit.
- Fixed: desktop workspaces reopen referenced traces, embed the selected member of a multi-trace ZIP, and apply task aliases to anonymized view state.
- Fixed: the first Statistics help click could recreate the main window on Windows.
- The Eclipse plug-in opens `.btf`, `.btf.zip`, `.btf.bz2`, and `.btf.gz` files. Compressed BTF traces open in BTFViewer even when Eclipse recognizes them as generic archives. It uses WebView2 on Windows, and the bundled demo works without browser-native gzip decompression. The release package includes the Eclipse p2 ZIP for **Help > Install New Software…**. See the [Eclipse installation guide](https://github.com/kuopinghsu/FreeRTOS-BTF-Trace/blob/main/BTFViewer/ECLIPSE_PLUGIN.md).
- Build: improved Windows Eclipse and JDK discovery and made desktop bundles use consistent LF line endings.

### 2026-11-19
- Fixed: plain right-click on the timeline removed the nearest cursor before opening the context menu; it now only opens the menu (Shift+right-click still clears all cursors) (desktop)
- Fixed: context menu "Remove nearest cursor" did nothing unless a cursor was within 5 px of the click; it now removes the closest cursor (web)
- Fixed: `btf_viewer.py` CLI crashed with UnicodeEncodeError (e.g. `µs`) when output was piped on Windows legacy code pages such as cp950 (desktop)
- Build: `make -C BTFViewer` works on Windows from PowerShell/cmd — Makefiles use Git for Windows' `sh.exe` (override with `GIT_SH=...`), and the bundler reads `git show` output as UTF-8

### 2026-10-02
- Fixed: Trace Health tick period now follows the trace time scale (and a tick-rate metadata key when present) instead of assuming 1 ms in ns (desktop/web)
- Fixed: core-affinity masks above 32 bits; bare `resume`/`resume/isr` notes no longer create a phantom task (web/desktop)
- Statistics: a slice or priority episode still open at trace end is marked as truncated and left out of slice-duration samples, max/min/percentile jumps, and priority plots; CPU% still counts it (desktop/web)
- Mutex / Semaphore: a mutex given back by a different task is no longer a hold-time sample; the table notes how many were excluded (desktop/web)
- Interval and Mutex / Semaphore statistics in a cursor range now require both endpoints inside the range; spans crossing the edge are counted in a note (desktop/web)
- Trace Health: `interval_stop` events with no open start are counted; zero-length intervals and zero migration gaps are kept (desktop/web)
- Renamed for accuracy (section IDs and saved pins unchanged): Blocking Time → Off-CPU Gap, Activation Latency → Fitted Periodic Deviation, Post-Migration Gap → Migration Gap, Migrations "Gap other" → "Gap (all)"; Min/Max jump notes say "observed slice" instead of BCET/WCET (desktop/web)
- Priority Inheritance: mutex inheritance alone is no longer drawn as a red inversion; red needs a medium-priority task between base and peak (desktop/web)
- Mutex / Semaphore / Queue: the Kind column shows what each span measures (mutex hold, sem take→give / give→take, queue send→recv); a re-created handle gets its own `(gen N)` row; kernel gives right after create are counted in the exclusion note; "Waiters" is now "Overlap" and no longer implies contention; the Queue table notes that FIFO pairing ignores overwrite/send-to-front/reset (desktop/web)
- Statistics: new captions from existing trace data — dispatch latency split into create→first run vs resume→run (repeated resumes merged), same-core gap baseline for migrations, priority boost→run and on/off-CPU split, affinity change → first allowed run, suspended time, and interval on-CPU share of the starting task; HTML export adds the per-episode and per-instance columns (desktop/web)
- Trace Health: each metric family is listed as available / limited / unavailable with the reason, in the health dialog, HTML report, and AI evidence package (desktop/web)
- Statistics: p50/p95/p99 headers state the nearest-rank method; tables warn when rows have too few samples for p95/p99 to differ from Max (desktop/web)
- Priority Inheritance and Mutex / Semaphore hold outliers now zoom to the whole span and mark both start and end (desktop/web)
- HTML export adds a Metric definitions card; the AI evidence package attaches the definitions for the statistics it carries (desktop/web)

### 2026-10-01
- Modern UI refresh: unified light/dark theme colors with improved text and focus contrast (desktop/web)
- AI Assistant: status messages show error/warning icons, not color alone (desktop/web)
- Expand report: "Back to report" after jumping to evidence; layout restores when the last trace closes; no longer shrinks the report in narrow windows (desktop/web)
- Statistics: clearer empty-state guidance and tooltips for long labels (desktop/web)
- Icon rails: accessible names for screen readers (desktop/web)
- HTML report: follows the shared theme colors

## v1.0.1

Released 2026-09-19.

### 2026-09-19
- Accessibility: colorblind-safe palette setting renamed to "Colorblind-safe palette (Okabe-Ito)" with a clearer tooltip describing its task/core-color scope (desktop/web)
- Fixed: take_mutex/give_mutex STI markers relied on red/green alone; they now also use distinct triangle shapes so mutex direction is never color-only (desktop/web)
- Fixed: packed worker trace reconstruction built `coreTaskSegStarts` from the LOD segment array instead of the raw one, which could desync core-task row lookup/hit-testing once LOD reduction was active (web)

### 2026-09-16
- Evidence Pack export moved from Marks panel to Analysis Findings (new on desktop)
- Keyboard shortcuts: fixed Ctrl/Cmd and Alt modifiers leaking into bare-key shortcuts (web)
- Desktop: added bare `S` and `+`/`-`/`=`/`_` shortcuts, matching web
- Desktop/web: unified portable workspace (.btfw) state with Session export/import
- Fixed: long tag alias could overlap the data-format control
- Fixed: data-format control covered the tag label when a row was expanded (web)

### 2026-09-15
- AI: tag queries now return value stats (min/avg/max/etc.), not just occurrences
- Tag rename (alias), saved per trace
- Fixed: tag alias sometimes not visible (web)
- Fixed: changing tag format could scroll the Statistics view away

### 2026-09-14
- Tag data format: UInt32 / Int32 / Float32
- Tag chart scale: Linear / Log2
- Tag chart: "Include zero" axis option
- Fixed: Float32 tag charts (scatter/histogram) rendered incorrectly
- Fixed: Log2 scale had no visible effect for Float32 tags
- HTML report: animated KPI numbers and entrance effects
- HTML report: sections expand by default

## v1.0.0

Initial release on 2026-09-13.
