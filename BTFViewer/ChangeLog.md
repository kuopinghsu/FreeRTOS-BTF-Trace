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
- Rust: all menus of the menu bar have the same width. **Edit** used to be very narrow, and **Cursors** very wide.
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
- Timeline, all viewers: long runs no longer disappear when you zoom out, and two measurements side by side in the vertical layout no longer freeze the viewer. A task that is preempted and resumed, or moved to another core, within the same time unit no longer loses its next run. A mutex taken in the same tick as a task switch now belongs to the task that took it, so it no longer causes a false "give by B, held by A" warning.
- Statistics with **Limit to C1–Cn**, all viewers: Scheduling Load and Core Utilization Over Time, Task × Core, Task Health, and the CPU% of Execution Time Per Slice now count the slices that the range cuts, and the slice still running at the end of the trace. Mutex Blocking, Waiter × Owner, and the mutex rows of Trace Compare count only the part of a wait inside the range. The level in Queue Backlog / Semaphore Level starts at what the queue held at C1, so there are no false Starved counts. Desktop and Rust version: a send and its receive with the same timestamp no longer count as starved either.
- Statistics, all viewers: the Preemption Matrix now looks for preemptors on the core the task left, so it agrees with Preemption Chain Analysis, and a click on a cell selects the whole longest overlap. The preemption statistics also need far less memory for large traces with many tasks. Priority Inheritance counts the whole boost when a priority is lowered in steps, and Unified Jitter shows the name of a task with a single sample in the range. Rust version: Switch Reason Breakdown also counts a preemption when the idle task or another slice ran last before the task returned.
- Statistics report and Analysis Findings, desktop and web: a `CRITICAL` tick health is now shown as an error if the trace has a regular tick. In a tickless trace, where long gaps are normal, it stays a warning, and the text says so. The percentiles of the histogram follow the same rule as the tables, thousands of `vTaskResume` events no longer freeze the panel, and **Investigate…** in Timeline Anomalies no longer asks about an anomaly of another trace or outside the range. Web: with cursors set, Period / Jitter, Fitted Periodic Deviation, and Recurring Patterns count the same intervals as the desktop.
- Statistics, all viewers: **Find section**, the command palette, and links now open a section even if its category is switched off, and a section dragged to one of the last places stays there. Desktop: **Expand all** no longer shows categories that are switched off. Web: a jump to a section leaves the others open.
- Clicks in Statistics: on the desktop, points in the Idle, Ready-Gap, and Fitted Periodic Deviation charts jump to their place, jumps also work later than 2.1 s in nanosecond traces, a cell without samples no longer breaks the open chart, and **Open histogram** works for the preemptions of every task. On the web, p95 and similar cells of Off-CPU Gap, Inter-Arrival Time, and Dispatch Latency lead to the right evidence. In the Rust version, Min, Max, and percentile links show the slice they stand for. Desktop and Rust version: the Task Lifecycle columns sort by time and count, not as text.
- Trace Compare, all viewers: every mutex wait is now counted; waits were missing when a task waited on several mutexes or a trace had many of them. **Shape Δ** is no longer too high when many samples have the same value, raw timing values name their real time unit, and the largest regression is named even when the largest changes are improvements.
- Trace Compare, desktop and web: the bar charts show times with the right unit. Desktop: the tables show all tasks; they were cut off after about five rows. Web: the verdict and the Regressions and Improvements cards now look at every task instead of 15 per table, **Link A/B timeline zoom** works, task names that contain `|` are handled, and opening the window no longer changes the stored baseline.
- **Jump to Time**, desktop and web: it now goes to the typed time in traces that are not in nanoseconds. "1.5 s" used to go to the end of the trace.
- Desktop: dragging a trace tab no longer mixes up the traces, so title, Statistics, marks, and closing follow the tab that is shown. Statistics, title, and status bar also follow a tab switch while another trace is loading, dropping several files opens all of them, one unreadable trace no longer keeps the other tabs of the last session from opening, and closing a tab frees its memory. After a restart, the trace-quality warning belongs to the trace in front.
- Web: opening another trace or reloading the page no longer overwrites the filters, tag names, and tag formats of the traces already open. A deep zoom is kept when you switch tabs or reopen a session, CPU Load that was switched off stays off, and a saved workspace holds the Statistics report whatever page is open.
- Core View, web: rows no longer go blank when a task ran 4096 times or more on one core, and the vertical layout shows the real tasks of a core instead of one solid bar. All viewers: **Tab** and jumps to a task also work while the Core Filter is on.
- Web: Backspace or Delete while you edit the label of a mark no longer deletes the mark. The Enter that accepts a Chinese, Japanese, or Korean word no longer closes the field or sends the question, a Base URL can be typed again, Esc closes only the open list or menu, and selecting text past the edge of a dialog no longer closes it.
- Desktop: a double-click on a segment and **Zoom to this segment** work again, and a second double-click goes back to the previous view. The zoom box keeps the middle of the view in place, and Shift+wheel moves along time on Windows and Linux too. Desktop and web: when zoomed in, the wheel and trackpad move in the same direction as the scroll bar.
- Cursors, all viewers: a click on a cursor line removes the cursor, as the manual says, a lower cursor limit in Settings counts only after **OK**, and **Undo** brings back cursors that a click on a Statistics row, a finding, or an AI range link replaced. Desktop and Rust version: a double-click on a task name no longer removes or places a cursor. Desktop: **Import Marks** can be undone as a step of its own.
- Filters, desktop and web: clearing a task filter that was set from Statistics no longer removes the cursors, and **All tasks** gives a trace its own cursors, zoom, and position back. In **Find** with Regex, `^` and `$` now mean the start and the end of a task name. Web and Rust version: **Highlight Task** no longer switches the highlight off by chance.
- Timeline, web: it no longer moves past the start or end of the trace, zooming in to a few time units no longer freezes the page on very large timestamps, and a pinch zooms as far as the fingers move. A slice that begins before the visible range shows its whole details box. Desktop and web: pointing at an STI marker shows that marker, not its neighbour. Desktop: the CPU load graph follows the Core Filter and the timeline font size at once, the curve of an expanded tag stays at the right time in the vertical layout, and clicks on a large trace no longer get slower one after the other.
- Pictures: on the web, **Save SVG** shows the vertical layout and the filtered, scrolled rows as they are on screen, and tag lines up to the edges. In the Snapshot editor of the web, a label being typed stays with its shape when you reorder or duplicate it. In the one of the desktop, a crop dragged past the edge of the picture ends there.
- Migration & Corridor Inspector, all viewers: the selected time stays the same after a zoom or a change of scope, and with a task filter the ping-pong, dwell, and handoff values are those of that task. Desktop and Rust version: **Path info** follows zoom, scope, and filters, and the scope **Cursor C1–Cn** is available as soon as two cursors are placed. "Explain this migration burst" tells the AI which cell is selected. Desktop: **Clear Inspector filters** brings all migrations back.
- Analysis Findings, desktop and web: **Apply cursors** and **Show on timeline** go to the task of the selected finding. Desktop: the window closes together with its trace, and when another trace is opened, so its numbers and Done/Dismissed marks can no longer reach the wrong trace. Web: **Show Evidence** on several findings no longer limits Statistics and Findings to the span between them.
- Guided demo, all viewers: it no longer changes cursors, bookmarks, and notes of another trace. It waits for its own trace and stops when another one comes to the front. Desktop: its bar disappears at the end. Web: it goes on without narration when the browser blocks the sound, a `>` in a caption no longer drops the steps after it, AAC narration in folders such as `voice/zh-CN` is found, and a demo opened beside another trace shows its AI investigation.
- Files, all viewers: a trace saved with **Save cursor range as BTF** keeps its full length, so CPU% and core utilization are right even if nothing runs at its edges, and ZIP files made with the macOS Finder no longer open an extra empty trace. Web: traces compressed with `pbzip2` or `lbzip2` open completely.
- Time units, desktop and web: fields ending in `_ns` in `report --format json`, `info`, and the AI evidence package were 1000 times too small for traces in microseconds. Web: rates per second and the frequency between two cursors are right for traces in picoseconds.
- HTML reports, desktop and web: printing or saving as PDF now includes every section; those not yet scrolled into view came out blank. Tables sort differences, rates, and negative values by number. All viewers: heat matrices show full core names such as `Core_10`, and the time axis of the tag charts is right for traces in µs or ms.
- Anonymized files, all viewers: task names at the end of a sentence or before an arrow are now replaced too, and the AI evidence package no longer contains real names in its findings, notes, conclusion, or question. Desktop: reports no longer show names that contain `&`, `<`, `>`, or quotes, or that are part of an interval name, and the Perfetto export never writes the real names first and no longer freezes the window. Check any anonymized report you shared earlier. Desktop and web: a task named like a word of the page, such as `table`, no longer damages the report.
- Investigation Notebook, desktop and web: a conclusion you type is no longer lost when you click another step, nor overwritten after an import, Undo, or History. A button clicked right after typing works at the first click, and clicking into a field without changing it keeps the steps you can redo. Desktop: a question being typed is kept too, **Undo** takes back only the last addition, and a second click on **Add** no longer records the same evidence twice. All viewers: importing a damaged or wrong file shows an error and leaves the notebook as it is. Desktop and web: it warns when an investigation was recorded against a different trace, a finding chosen under "Start from a finding" is added as evidence, and adding a check no longer marks an explanation as supported. Desktop: an open notebook follows the cursors, so **Current measurement** attaches the range on the timeline now.
- Investigation Notebook with AI, all viewers: the drafted conclusion and suggestions that link or cite evidence can now be accepted; they were listed as "Not applicable". Desktop and web: **Help refine question** sends the question you typed, and a proposal no longer opens in the notebook of another trace. Desktop and Rust version: a proposal is also offered for review when the model writes text around it. Web: a cancelled request no longer shows the answer to an earlier question.
- AI, all viewers: if you switch to another trace while the AI is still answering, its tools no longer read or mark that other trace. The AI asks you to go back and ask again. Comparing two builds no longer risks the reversed verdict, as the AI was told the wrong order of baseline and candidate. The regression explanation lists the findings of the candidate. Desktop and web: the AI gets the same counts of regressions and improvements as the Trace Compare window shows. Desktop and Rust version: the right traces are compared when one name contains the other. Web and Rust version: after Trace Compare, the AI uses the two traces just compared.
- AI with **Anonymize task names for cloud**, all viewers: results of tools and the earlier conversation used to go to the cloud provider with the real names. They are now covered too, and the AI can use its tools on such a task. Desktop and web: a task keeps its alias for the whole chat, and names without an ID, with spaces, or with non-Latin letters are replaced as well. Desktop: the task names of a trace closed during the chat stay covered.
- AI answers about a point in time, all viewers: the critical path and event correlation work anywhere in the trace, not only near its start, show a long wait or slice you ask about, run forward in time, and keep to the cursor range. Rust version: a blocked interval covers the wait itself, not the time after it.
- AI ▸ What-if and Optimize, all viewers: the starting values now come from all slices, migrations, and waits of the task, not the first 40. Blocking times are right for traces in microseconds, and task names or percentages are no longer mistaken for pinning to a core. An expected change in migrations is compared with the measured migrations, not with the number of migrated tasks.
- AI measurements, all viewers: root-cause ranking and response-time shares use the times in the findings, no longer task IDs. The budget check measures the longest slice and wait itself, the period is that of the task and not of the system tick, priority inheritance comes from the task waiting for the mutex, and time windows are right in every time unit. The baseline score finds a task by its name, its ID, or in other letter case, and flags a changed value even if all baseline samples were equal. A measured time of 0 is no longer ignored, and marking one hypothesis keeps the marks of the others. Desktop and web: cursors are numbered as on the timeline, a task is found by its name without the ID, only its own events and findings count, and a priority inversion is also found from the medium-priority task that causes it.
- AI ▸ Evidence & Validation, desktop and web: a claim that was rejected or could not be confirmed is now shown as such, not as "Confirmed" or as a comparison. Real tasks are no longer reported as unknown, Evidence Coverage no longer falls when much evidence is found, and off-CPU gaps stand at the right time. All viewers: a claim is no longer rejected only because it is not in English or not mentioned in the findings, and Tool Usage lists only tools that really ran.
- AI chat, all viewers: when a request fails, the conversation shows the error, not a reply made from an earlier question. The context mode shortens the history in every reply language, and saving a template with a Chinese or Japanese name no longer deletes another one. Desktop: **Stop** and **Clear** take effect at once and no longer freeze the window, and the request also ends on the server. Desktop and web: **Run** in an older answer sends that step, "Analysis completed" shows the time of that answer, links and bold text with task names work, a long saved chat keeps its newest messages, and an opened workspace replaces the whole conversation. Templates saved from an investigation now store its tools; save earlier ones again.
- AI connection, desktop and web: OpenAI reasoning models work in **Test connection**, Compact mode, and the Notebook, and Ollama on another computer works without an API key when **Authentication** is **None**. Web: the assistant also works when the page is served by a simple local web server, and the presets use the server set in **Base URL**. Desktop: **Reset to Defaults** really clears the saved API key.
- Command line: `verify` now checks `expect` on numbers, where such a rule always passed, accepts the tick health in upper or lower case, and refuses a rule for a single task. `analyze --ai` sends nothing when AI is switched off, or to a cloud service when the trace is marked as sensitive.
- Desktop: a damaged `btf_viewer.rc` next to the program, or one saved with a byte order mark, no longer stops the start. In the single-file version, several AI tools gave wrong or empty answers; they now answer correctly.
- Rust version: Chinese and Japanese text no longer shows as empty boxes on Windows, a label typed in the Marks list no longer lands on another trace's mark, a click close to a cursor line no longer shifts it, and a click on a time range in an AI answer limits Statistics to that range.
- Eclipse plug-in: settings, marks, and notebooks are kept when a trace editor is closed and opened again, and the viewer follows the Dark appearance of Eclipse.
- Smaller fixes, timeline and window: on the desktop and the web, Focus Mode keeps the right panel hidden when a trace is opened and after a restart, and ends when you ask for a panel, for example with Ctrl+F. Desktop hover boxes are no longer cut off, the window no longer opens out of sight after a monitor was removed, and Ctrl+Tab works on macOS. On the web, Shift+wheel works on a Mac and long lists stay inside the window. All viewers: STI markers stay visible when zoomed in on files that are not in time order.
- Smaller fixes, Statistics and Trace Compare, all viewers: chart axes show the exact value of their grid lines, reports show large numbers in full, and Recurring Patterns counts every anomaly, not only the 12 longest. The core matrix of the Inspector shows all cores of a 128-core trace. The regression baseline discards durations stored by earlier versions, so save it again.
- Smaller fixes, AI: all viewers show flowcharts with circles, classes, or `&` completely, and task names with a space, such as `Tmr Svc`, stay whole in findings. Desktop and web: `3 * 4 * 5` and `vTask*` keep their stars, long error messages of providers are shown, servers such as Open WebUI can be used, and the critical path takes preempting tasks from the core that the task left. Desktop and Rust version: the AI evidence package names tasks as the viewer does, such as `Runner[1]`. Desktop: the CSV of the AI report has cursor times in full, and correct times of the other trace in a Trace Compare are no longer flagged. Web: saved chats keep "Analysis completed" and Tool Usage, the baseline score looks at the whole trace also with **Limit to C1–Cn**, and response-time shares are right for task names with a space.

### Trace recorder and tools

- `gentrace` converts dumps of firmware built with any `configMAX_TRACE_TASKS`, `configMAX_TRACE_TASK_NAME_LEN`, and `configMAX_TRACE_EVENTS`. It marks a trace as truncated only when the dump really is too short, and then converts the events that are left. Tasks whose ID is beyond the recorder's name table appear without a name, such as `[1024]`, instead of with random characters, and no longer crash `gentrace`. A task with a comma in its name no longer disappears; the comma becomes an underscore. VCD files name their time unit correctly, so GTKWave no longer shows times 1000 times too small.
- Simulator: debugging with `--gdb` works, with continue, step, breakpoints, watchpoints, Ctrl-C, and large blocks of memory. A look at a NULL pointer gives an error instead of ending the simulator. `--gdb PORT` now accepts connections from the same computer only; use `--gdb ADDRESS:PORT` to allow others.
- Simulator: locks and counters built on `lr`/`sc` no longer lose updates with two or more cores, a program that sleeps with `WFI` while interrupts are off wakes up when its timer is due, console output in a terminal is no longer lost, and a 32-bit write to `tohost` ends the program. `divw` and `remw` no longer end the simulator on x86 computers.
- Smaller fixes: with `TICKLESS=1` the RTOS clock no longer falls behind at every sleep. Traces made with `gen_trace.py` no longer show thousands of false mutex warnings. `demo_voice.py normalize` no longer deletes a narration file, and the token measuring script for Start Investigation runs again.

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
