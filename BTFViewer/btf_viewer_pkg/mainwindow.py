"""BTF Viewer — mainwindow module (source). Do not edit btf_viewer.py; run make bundle."""
from __future__ import annotations

import re

from ._imports import *  # noqa: F403,F401
from .config import *  # noqa: F403,F401
from .config import _application_ui_font, _ui_font_stylesheet_size  # underscore names skip `import *`
from .config import UI_TEXT_MIN_PX, _clamp_ui_font_px, _ctrl_h, _glyph_icon, _icon_px, _qss_image, _qss_pad, _row_h, _saved_font_px, _tool_icon, _ui_font_px, _ui_px
from .parser import *  # noqa: F403,F401
from .parser import _task_display_name
from .timeline_util import *  # noqa: F403,F401
from .timeline_util import _cursor_delta_frequency, _to_ns  # star-import skips leading _
from .graphics_items import *  # noqa: F403,F401
from .scene import *  # noqa: F403,F401
from .view import *  # noqa: F403,F401
from .stats import *  # noqa: F403,F401
from .stats import (
    _RcSettings, _parse_task_deadlines_text, _AnalysisFindingsDialog,
    _format_analysis_findings_text, _CoreFilterChips, _StatsFlowHost,
)
from .trace_quality import collect_trace_quality_warnings, trace_quality_report
from .evidence_history import (
    empty_evidence_history,
    evidence_nav_state,
    format_evidence_inspector,
    push_evidence_entry,
    step_evidence_history,
    SHOW_ON_TIMELINE_LABEL,
)
from .error_format import format_parse_error
from .empty_state import empty_state_message
from .ui_theme import (
    button_qss,
    expanded_report_width,
    mix_hex,
    readable_on,
    report_expand_allowed,
    report_expand_button,
    skin_tokens,
    status_cue_text,
    timeline_tokens,
    ui_theme_tokens,
    wash,
    wash_border,
)
from .ai_assistant import (
    create_ai_assistant_panel,
    AI_PRESET_FIELDS,
    AI_PRESETS,
    DEFAULT_AI_PRESET,
    DEFAULT_AI_RESPONSE_LANGUAGE,
    ai_jump_annotation_note,
    dump_extra_ai_presets,
    extra_ai_preset_ids_from_settings,
    migrate_ai_settings,
    normalize_ai_preset,
    parse_ai_mcp_log,
    parse_extra_ai_presets,
    set_ai_mcp_log_enabled,
)
from .demo_api import demo_api_enabled, demo_api_port, start_demo_api
from .demo_inapp import (
    DemoMessageOverlay, DemoPointerOverlay, DemoStatusBanner, InAppDemoRunner,
    discover_demo_ai_case, discover_demo_pack, preferred_voice_lang,
)
from .ai_response_flow import take_back
from .ai_tools import (
    AI_TOOL_ADD_ANNOTATION,
    AI_TOOL_ANALYZE_TRACES,
    AI_TOOL_BASELINE_SCORE,
    AI_TOOL_BOOKMARK_FINDING,
    AI_TOOL_CHECK_BUDGET,
    AI_TOOL_CLEAR_MARKS,
    AI_TOOL_COMPARE_PERFORMANCE,
    AI_TOOL_COMPARE_TASKS,
    AI_TOOL_CORRELATE_EVENTS,
    AI_TOOL_DETECT_PRIORITY_INVERSION,
    AI_TOOL_FIND_CRITICAL_PATH,
    AI_TOOL_DETECT_ANOMALIES,
    AI_TOOL_EXPLAIN_FINDING,
    AI_TOOL_FIND_RELATED_FINDINGS,
    AI_TOOL_GENERATE_REPORT,
    AI_TOOL_HIGHLIGHT_TASK,
    AI_TOOL_INVESTIGATE,
    AI_TOOL_INVESTIGATION_REPLAY,
    AI_TOOL_INTERPRET_QUERY,
    AI_TOOL_MANAGE_HYPOTHESES,
    AI_TOOL_PLAN_INVESTIGATION,
    AI_TOOL_SUGGEST_SCOPE,
    AI_TOOL_DETECT_CONTRADICTIONS,
    AI_TOOL_ASSESS_EVIDENCE_SUFFICIENCY,
    AI_TOOL_CLUSTER_FINDINGS,
    AI_TOOL_GENERATE_FINGERPRINT,
    AI_TOOL_FIND_SIMILAR_INVESTIGATIONS,
    AI_TOOL_REGRESSION_LOCALIZE,
    AI_TOOL_BUILD_CAUSAL_CHAIN,
    AI_TOOL_GENERATE_EXPERIMENT_PLAN,
    AI_TOOL_RECORD_EXPERIMENT_OUTCOME,
    AI_TOOL_SCORE_INVESTIGATION,
    AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY,
    AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH,
    AI_TOOL_DECOMPOSE_RESPONSE_TIME,
    AI_TOOL_RANK_ROOT_CAUSES,
    AI_TOOL_VERIFY_CLAIM,
    AI_TOOL_CHALLENGE_CONCLUSION,
    AI_TOOL_INVESTIGATION_MEMORY,
    AI_TOOL_CLUSTER_INCIDENTS,
    AI_TOOL_CLOSE_INVESTIGATION,
    AI_TOOL_ANALYZE_DISTRIBUTION,
    AI_TOOL_ANALYZE_PERIODICITY,
    AI_TOOL_SUMMARIZE_INVESTIGATION_CONTEXT,
    AI_TOOL_OPEN_CORRIDOR,
    AI_TOOL_OPEN_STATS_SECTION,
    AI_TOOL_OPTIMIZE,
    AI_TOOL_OPTIMIZE_EXPERIMENT,
    AI_TOOL_QUERY_RAW_METRIC,
    AI_TOOL_RECOMMEND_EXPERIMENTS,
    AI_TOOL_REGRESSION_EXPLAIN,
    AI_TOOL_RESET_VIEW,
    AI_TOOL_SEARCH_TIMELINE,
    AI_TOOL_SET_CURSORS,
    AI_TOOL_SET_VIEW_MODE,
    AI_TOOL_TRIGGER_COMPARE,
    AI_TOOL_VALIDATE_EXPERIMENT,
    AI_TOOL_WHAT_IF,
    AI_TOOL_ZOOM_TO_RANGE,
    analyze_traces_snapshots,
    baseline_score_finding,
    budget_task_rows_from_findings,
    check_budget_finding,
    compare_performance_tabs,
    compare_tasks_host,
    correlate_task_events,
    detect_anomalies_finding,
    detect_priority_inversion_host,
    explain_finding_tool,
    find_critical_path_task,
    find_related_findings_finding,
    generate_report_finding,
    investigate_finding,
    investigation_replay_finding,
    interpret_query_tool,
    manage_hypotheses_tool,
    plan_investigation_tool,
    suggest_scope_tool,
    detect_contradictions_tool,
    assess_evidence_sufficiency_tool,
    cluster_findings_tool,
    generate_fingerprint_tool,
    find_similar_investigations_tool,
    regression_localize_tool,
    build_causal_chain_tool,
    generate_experiment_plan_tool,
    record_experiment_outcome_tool,
    score_investigation_metrics_tool,
    analyze_temporal_causality_tool,
    build_task_dependency_graph_tool,
    decompose_response_time_tool,
    rank_root_causes_tool,
    verify_claim_tool,
    challenge_conclusion_tool,
    investigation_memory_tool,
    cluster_incidents_tool,
    close_investigation_tool,
    analyze_distribution_tool,
    analyze_periodicity_tool,
    distribution_trace_context,
    periodicity_trace_context,
    dependency_trace_context,
    summarize_investigation_context_tool,
    gather_simulation_inputs,
    optimize_experiment_finding,
    optimize_finding,
    query_raw_metric,
    recommend_experiments_finding,
    regression_explain_from_compare,
    resolve_core_key,
    resolve_task_key,
    search_timeline_hits,
    tool_mutates_gui,
    tool_result_payload,
    validate_experiment_tool,
    validate_tool_call,
    what_if_estimate,
)
from .ai_case import experiment_percents_from_compare
from .ai_investigation import (
    format_bookmark_label,
    normalize_compare_payload,
    snapshot_from_summary,
    update_baseline_profile,
    upgrade_baseline_profile,
)
from .btf_slice import (
    filter_btf_file_to_range,
    reconstruct_btf_slice,
    write_btf_text,
)
from .mvvm import (
    FIND_MODE_CHOICES,
    MainViewModel,
    MvvmSettingsMixin,
    TraceTabViewModel,
    find_mode_help,
    normalize_find_mode,
)
from .mvvm.tab_viewport import apply_viewport, viewport_from_json, viewport_to_json
from .trace_quality import trace_quality_summary
from .trace_health import (
    build_trace_health_result,
    metric_availability_lines,
    trace_health_status_label,
    trace_health_summary,
)
from .workspace import (
    WORKSPACE_EXT,
    open_workspace,
    save_workspace,
)
from .staged_traces import leave_all_stages, leave_stage, new_stage, stage_package, use_stage
from .investigation_findings import (
    build_investigation_findings,
    investigation_finding_export,
)
from .ai_evidence_package import build_evidence_package, estimate_tokens
from .verify_rules import snapshot_in_ns
from .anonymize_export import (
    anonymize_btf_text,
    anonymize_json_strings,
    anonymize_report_html,
    trace_task_alias_map,
)
from .investigation_notebook import (
    BM_HYPOTHESIS,
    BM_VERIFICATION,
    BOOKMARK_TYPES,
    BOOKMARK_TYPE_LABELS,
    EVIDENCE_BOOKMARK_TYPES,
    EVIDENCE_KIND_LABELS,
    NB_STATUS_CLOSED,
    NOTEBOOK_STATUS_LABELS,
    add_bookmark,
    add_evidence,
    add_unresolved_question,
    conclusion_evidence_chains,
    detect_broken_references,
    dump_investigation,
    empty_notebook_history,
    evidence_scope_restore_plan,
    investigation_header,
    investigation_sections,
    link_bookmarks,
    load_investigation,
    new_investigation,
    notebook_goto,
    notebook_history_state,
    notebook_redo,
    notebook_undo,
    parse_investigation_file,
    push_notebook_state,
    remove_bookmark,
    remove_unresolved_question,
    renamed_trace_identity,
    scaffold_investigation_from_findings,
    set_status,
    set_conclusion,
    top_findings_for_start,
    trace_identity,
    unlink_bookmarks,
    update_bookmark,
    update_evidence_explanation,
)
from .investigation_ai import (
    NB_AI_ACTIONS,
    NB_AI_DISABLED_REASON,
    NB_PROPOSAL_TRUNCATED_HINT,
    apply_proposal,
    collaborate_context,
    collaborate_digest,
    collaborate_header,
    looks_like_truncated_proposal,
    nb_ai_action_reason,
    parse_question_suggestion,
    parse_reply_blocks,
    proposal_diff,
    proposal_with_bookmark_ids,
    validate_proposal,
)
from .perfetto_export import export_perfetto
from .ux_explore import best_finding_scope, harvest_ux_events, task_inspector_line
from .evidence_nav import resolve_finding_evidence

# Web cpuLoadPaneMaxH(): the pane grows to at most this many expanded rows at
# the *current* row height (UI scale aware), then scrolls inside.
CPU_LOAD_MAX_VISIBLE_ROWS = 8


def _cpu_load_pane_max_h(row_h: int) -> int:
    """Max CPU-load pane height: title + 8 rows (+gaps) + frame — web parity."""
    return CPU_LOAD_TITLE_H + CPU_LOAD_MAX_VISIBLE_ROWS * (int(row_h) + CPU_LOAD_ROW_GAP) + 6


def _cpu_load_cap_for(widget) -> int:
    fn = getattr(widget, "pane_max_height", None)
    try:
        return int(fn()) if callable(fn) else CPU_LOAD_PANE_MAX_H
    except Exception:
        return CPU_LOAD_PANE_MAX_H


class _CpuLoadScrollArea(QScrollArea):
    """Scroll host for the CPU load graph — pane height comes from the splitter, not row count."""

    _MIN_PANE_H = 40

    def minimumSize(self) -> "QSize":  # noqa: N802
        return QSize(200, self._MIN_PANE_H)

    def minimumSizeHint(self) -> "QSize":  # noqa: N802
        return QSize(200, self._MIN_PANE_H)

    def sizeHint(self) -> "QSize":  # noqa: N802
        return QSize(200, self._MIN_PANE_H)

class _CpuLoadGraph(QWidget):
    """Synchronised CPU load chart below the main timeline.

    View modes
    ----------
    Task view + no selection  -> 1 row: total CPU usage across all cores
    Task view + task selected -> 1 row: selected task's CPU usage
    Core view + no selection  -> 1 row per core at full row height
    Core view + task selected -> 1 row per core showing that task's usage on each core

    Rows can be collapsed (core view only): collapsed height = CPU_LOAD_COLLAPSED_H px,
    label still visible. Click label to toggle. The title-bar icon expands/collapses
    all CPU load core rows independently of the task timeline.
    """

    expand_all_toggled = Signal(bool)
    _NUM_BINS = 1024
    _TITLE = "CPU load"

    def __init__(self, view: "TimelineView", parent: QWidget = None) -> None:
        super().__init__(parent)
        self._view                                          = view
        self._trace                                         = None
        self._is_dark: bool                                 = True
        self._view_mode: str                                = "task"
        self._selected_task: Optional[str]                  = None
        self._collapsed_cores: set                          = set()
        self._row_h: int                                    = CPU_LOAD_ROW_H
        self._core_bins:      Dict[str, List[float]]        = {}
        self._task_bins:      Dict[str, List[float]]        = {}
        self._task_core_bins: Dict[str, Dict[str, List[float]]] = {}
        self._total_bins:     List[float]                   = []
        self._bin_w_ns: float                               = 1.0
        self._font_size: int                                = 8
        self._time_decimals: int                             = 3
        self._hover_y: int                                  = -1
        self._title_icon_rect: Optional[QRect]               = None
        self.setMinimumHeight(40)
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Ignored)
        self.setMouseTracking(True)
        self._scroll_area: Optional["QScrollArea"] = None
        self._sync_scroll_size_guard: bool = False
        self._sync_scroll_size_timer = QTimer(self)
        self._sync_scroll_size_timer.setSingleShot(True)
        self._sync_scroll_size_timer.timeout.connect(self._sync_scroll_size)
        # QPixmap cache for the static bars/labels/grid/overlay content.
        # Only the hover overlay is drawn outside the cache.
        self._bars_pm: Optional["QPixmap"] = None
        self._bars_pm_key: object = None
        self.setToolTip(
            "CPU load over time - synchronised with timeline\n"
            "Core view: title icon expands/collapses all cores; "
            "click a label to toggle one core row"
        )

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def set_trace(self, trace) -> None:
        # Same object: tab switch / chrome re-sync. Keep the lock-highlight
        # filter and skip bin rebuild (bins are derived from this trace).
        if trace is self._trace:
            self._bars_pm_key = None
            self.updateGeometry()
            self.update()
            return
        self._trace           = trace
        self._selected_task   = None
        self._collapsed_cores = set()
        self._core_bins       = {}
        self._task_bins       = {}
        self._task_core_bins  = {}
        self._total_bins      = []
        self._bars_pm_key     = None      # invalidate paint cache
        if trace is not None:
            self._compute_bins(trace)
        self.updateGeometry()
        self.update()

    def set_task(self, task_name, locked: bool) -> None:
        self._selected_task = task_name if (locked and task_name) else None
        self._bars_pm_key   = None        # invalidate paint cache
        self.updateGeometry()
        self.update()

    def set_dark(self, is_dark: bool) -> None:
        self._is_dark     = is_dark
        self._bars_pm_key = None          # invalidate paint cache
        self.update()

    def invalidate_color_cache(self) -> None:
        """Force bars to redraw with fresh colours (e.g. colorblind-safe toggle)."""
        self._bars_pm_key = None
        self.update()

    def set_view_mode(self, mode: str) -> None:
        self._view_mode   = mode
        self._bars_pm_key = None          # invalidate paint cache
        self.updateGeometry()
        self.update()

    def set_row_h(self, h: int) -> None:
        self._row_h       = max(12, h)
        self._bars_pm_key = None          # invalidate paint cache
        self.updateGeometry()
        self.update()

    def set_font_size(self, size: int) -> None:
        self._font_size = max(6, size)
        self._bars_pm_key = None          # invalidate paint cache
        self.update()

    def set_time_decimals(self, n: int) -> None:
        self._time_decimals = max(0, min(int(n), 9))
        self.update()

    def set_core_expanded(self, core: str, expanded: bool) -> None:
        if expanded:
            self._collapsed_cores.discard(core)
        else:
            self._collapsed_cores.add(core)
        self._schedule_sync_scroll_size()
        self.update()

    def set_all_expanded(self, expanded: bool) -> None:
        if expanded:
            self._collapsed_cores.clear()
        else:
            if self._trace:
                self._collapsed_cores = set(self._trace.core_names or [])
        self._schedule_sync_scroll_size()
        self.update()

    def _all_cores_expanded(self) -> bool:
        cores = (self._trace.core_names or []) if self._trace else []
        if len(cores) <= 1:
            return True
        return all(c not in self._collapsed_cores for c in cores)

    def _title_expand_icon_rect(self, fm_title: QFontMetrics) -> QRect:
        text_w = fm_title.horizontalAdvance(self._TITLE)
        icon_x = 10 + text_w + 8
        return QRect(icon_x, 5, 14, 14)

    def _toggle_title_expand_all(self) -> None:
        new_expanded = not self._all_cores_expanded()
        self.set_all_expanded(new_expanded)
        self.expand_all_toggled.emit(new_expanded)

    # ------------------------------------------------------------------
    # Size hint - drives QScrollArea scrollbar
    # ------------------------------------------------------------------

    def preferred_pane_height(self) -> int:
        """Height for autofit / splitter sizing — not the inner widget geometry."""
        content = max(40, self._content_height())
        return min(content + 6, self.pane_max_height())

    def pane_max_height(self) -> int:
        return _cpu_load_pane_max_h(self._row_h)

    def sizeHint(self) -> "QSize":
        # Viewport-sized — preferred_pane_height() is for autofit / splitter only.
        h = self.height() if self.height() >= 40 else 40
        return QSize(max(200, self.width() if self.width() > 0 else 200), h)

    def minimumSize(self) -> "QSize":
        return QSize(200, 40)

    def minimumSizeHint(self) -> "QSize":
        return QSize(200, 40)

    def _content_height(self) -> int:
        _TITLE_H = CPU_LOAD_TITLE_H
        rows = self._get_rows()
        return _TITLE_H + sum(
            self._row_effective_h(k, key) + CPU_LOAD_ROW_GAP for k, key, _, _ in rows
        )

    def _splitter_drag_active(self) -> bool:
        win = self.window()
        return bool(getattr(win, "_cpu_splitter_resizing", False))

    def _schedule_sync_scroll_size(self) -> None:
        """Coalesce scroll-area resize/layout updates (avoids splitter-drag loops)."""
        if self._splitter_drag_active():
            return
        self._sync_scroll_size_timer.start(0)

    def _sync_scroll_size(self) -> None:
        """Size the graph to full row content so QScrollArea shows a vertical bar."""
        if self._sync_scroll_size_guard or self._splitter_drag_active():
            return
        scroll = self._scroll_area
        if scroll is None:
            return
        vp = scroll.viewport()
        if vp is None or vp.width() <= 0:
            return
        w = max(1, vp.width())
        h = max(40, self._content_height())
        if self.width() == w and self.height() == h:
            return
        self._sync_scroll_size_guard = True
        try:
            self.resize(w, h)
        finally:
            self._sync_scroll_size_guard = False

    def updateGeometry(self) -> None:  # noqa: N802
        super().updateGeometry()
        self._schedule_sync_scroll_size()

    # ------------------------------------------------------------------
    # Pre-computation  (difference-array trick - O(n_segs + n_bins))
    # ------------------------------------------------------------------

    def _compute_bins(self, trace) -> None:
        n     = self._NUM_BINS
        t_min = trace.time_min
        t_max = trace.time_max
        span  = max(t_max - t_min, 1)
        bin_w = span / n
        self._bin_w_ns = bin_w

        cores = trace.core_names or []
        core_busy: Dict[str, List[float]]                        = {c: [0.0] * n for c in cores}
        core_diff: Dict[str, List[float]]                        = {c: [0.0] * (n + 2) for c in cores}
        task_busy: Dict[str, List[float]]                        = {}
        task_diff: Dict[str, List[float]]                        = {}
        task_core_busy: Dict[str, Dict[str, List[float]]]        = {}
        task_core_diff: Dict[str, Dict[str, List[float]]]        = {}

        for seg in trace.segments:
            mk   = _task_merge_key(seg.task)
            name = _parse_task_name(seg.task)[2]
            skip = _is_idle_task_name(name) or name.upper() == "TICK"

            b0 = max(0, min(n - 1, int((seg.start - t_min) / bin_w)))
            b1 = max(0, min(n - 1, int((seg.end   - t_min) / bin_w)))

            first_end = t_min + (b0 + 1) * bin_w
            first_c   = min(seg.end, first_end) - seg.start

            # Per-core accumulation (skip IDLE / TICK for core load)
            if not skip and seg.core in core_busy:
                cb = core_busy[seg.core]; cd = core_diff[seg.core]
                cb[b0] += first_c
                if b1 > b0:
                    cb[b1] += max(0.0, seg.end - (t_min + b1 * bin_w))
                    if b1 > b0 + 1:
                        cd[b0 + 1] += bin_w; cd[b1] -= bin_w

            # Per-task total accumulation
            if mk not in task_busy:
                task_busy[mk] = [0.0] * n
                task_diff[mk] = [0.0] * (n + 2)
            tb = task_busy[mk]; td = task_diff[mk]
            tb[b0] += first_c
            if b1 > b0:
                tb[b1] += max(0.0, seg.end - (t_min + b1 * bin_w))
                if b1 > b0 + 1:
                    td[b0 + 1] += bin_w; td[b1] -= bin_w

            # Per-task per-core accumulation
            if mk not in task_core_busy:
                task_core_busy[mk] = {}
                task_core_diff[mk] = {}
            if seg.core not in task_core_busy[mk]:
                task_core_busy[mk][seg.core] = [0.0] * n
                task_core_diff[mk][seg.core] = [0.0] * (n + 2)
            tc  = task_core_busy[mk][seg.core]
            tcd = task_core_diff[mk][seg.core]
            tc[b0] += first_c
            if b1 > b0:
                tc[b1] += max(0.0, seg.end - (t_min + b1 * bin_w))
                if b1 > b0 + 1:
                    tcd[b0 + 1] += bin_w; tcd[b1] -= bin_w

        inv = 1.0 / bin_w

        # Materialise core bins
        for core in cores:
            run = 0.0; bb, bd = core_busy[core], core_diff[core]
            for i in range(n):
                run += bd[i]; bb[i] += run
            self._core_bins[core] = [min(1.0, max(0.0, v * inv)) for v in bb]

        # Materialise task bins
        for mk in task_busy:
            run = 0.0; tb2, td2 = task_busy[mk], task_diff[mk]
            for i in range(n):
                run += td2[i]; tb2[i] += run
            self._task_bins[mk] = [min(1.0, max(0.0, v * inv)) for v in tb2]

        # Materialise task-core bins
        for mk in task_core_busy:
            self._task_core_bins[mk] = {}
            for core in task_core_busy[mk]:
                run = 0.0; tc2 = task_core_busy[mk][core]; tcd2 = task_core_diff[mk][core]
                for i in range(n):
                    run += tcd2[i]; tc2[i] += run
                self._task_core_bins[mk][core] = [min(1.0, max(0.0, v * inv)) for v in tc2]

        # Total bins - average non-IDLE load across all cores
        nc = max(1, len(cores))
        self._total_bins = [
            min(1.0, sum(self._core_bins[c][i] for c in cores) / nc)
            for i in range(n)
        ] if cores else []

    # ------------------------------------------------------------------
    # Row helpers
    # ------------------------------------------------------------------

    def _scene(self):
        return self._view._scene if self._view else None

    def _filtered_task_merge_keys(self) -> List[str]:
        sc = self._scene()
        if sc is None or self._trace is None or not sc._core_view_task_filter_active():
            return []
        return [t for t in self._trace.tasks if sc._task_merge_key_matches_filter(t)]

    def _aggregate_filtered_task_bins(self, merge_keys: List[str]) -> Optional[List[float]]:
        if not merge_keys or self._trace is None:
            return None
        n = self._NUM_BINS
        n_cores = max(1, len(self._trace.core_names or []))
        out = [0.0] * n
        any_bins = False
        for mk in merge_keys:
            bins = self._task_bins.get(mk)
            if not bins:
                continue
            any_bins = True
            for i in range(n):
                out[i] += bins[i]
        if not any_bins:
            return None
        for i in range(n):
            out[i] = min(1.0, out[i] / n_cores)
        return out

    def _aggregate_filtered_task_core_bins(self, merge_keys: List[str],
                                          core: str) -> Optional[List[float]]:
        if not merge_keys or not core:
            return None
        n = self._NUM_BINS
        out = [0.0] * n
        any_bins = False
        for mk in merge_keys:
            bins = self._task_core_bins.get(mk, {}).get(core)
            if not bins:
                continue
            any_bins = True
            for i in range(n):
                out[i] += bins[i]
        if not any_bins:
            return None
        for i in range(n):
            out[i] = min(1.0, out[i])
        return out

    def _get_rows(self) -> List[tuple]:
        """Return [(kind, key, label, QColor), ...] for currently displayed rows."""
        if not self._trace:
            return []
        task  = self._selected_task
        sc = self._scene()
        cores = self._trace.core_names or []
        if sc is not None and sc._core_filter_keys:
            cores = [c for c in cores if c in sc._core_filter_keys]
        filter_keys = self._filtered_task_merge_keys()
        filter_active = bool(filter_keys)

        if task:
            # Locked/selected task → always show that task's usage per core.
            return [("core", c, c, QColor(_core_color(c))) for c in cores]

        if filter_active:
            if self._view_mode == "task":
                return [("filtered", "filtered", "CPU Load", QColor("#4CAF50"))]
            core_names = sc._filtered_core_view_tasks()[0] if sc else cores
            return [("core", c, c, QColor(_core_color(c))) for c in core_names]

        if self._view_mode == "task":
            return [("total", "total", "CPU Load", QColor("#4CAF50"))]

        # Core view - one row per core (all tasks on core)
        return [("core", c, c, QColor(_core_color(c))) for c in cores]

    def _row_effective_h(self, kind: str, key: str) -> int:
        if kind == "core" and key in self._collapsed_cores:
            return CPU_LOAD_COLLAPSED_H
        return self._row_h

    def _bins_for_row(self, kind: str, key: str):
        task = self._selected_task
        if kind == "filtered":
            return self._aggregate_filtered_task_bins(self._filtered_task_merge_keys())
        if kind == "total":
            return self._total_bins or None
        if kind == "task":
            return self._task_bins.get(key)
        # "core" - selected task on core, or filtered tasks on core, or all tasks
        if task:
            return self._task_core_bins.get(task, {}).get(key)
        filter_keys = self._filtered_task_merge_keys()
        if kind == "core" and filter_keys:
            return self._aggregate_filtered_task_core_bins(filter_keys, key)
        return self._core_bins.get(key)

    def _bin_indices_for_ns_range(self, ns_lo: int, ns_hi: int) -> Tuple[int, int]:
        n = self._NUM_BINS
        t_min = self._trace.time_min
        b0 = max(0, min(n - 1, int((ns_lo - t_min) / self._bin_w_ns)))
        b1 = max(0, min(n - 1, int((ns_hi - t_min) / self._bin_w_ns)))
        if b1 < b0:
            b0, b1 = b1, b0
        return b0, b1

    def _avg_bins_in_ns_range(self, bins: Optional[List[float]],
                              ns_lo: int, ns_hi: int) -> float:
        if not bins:
            return 0.0
        b0, b1 = self._bin_indices_for_ns_range(ns_lo, ns_hi)
        sl = bins[b0:b1 + 1]
        return sum(sl) / len(sl) if sl else 0.0

    def _load_at_ns(self, bins: Optional[List[float]], ns: int) -> float:
        if not bins:
            return 0.0
        b0, _ = self._bin_indices_for_ns_range(ns, ns)
        return bins[b0]

    def _cursor_range_ns(self, scene) -> Optional[Tuple[int, int]]:
        times = getattr(scene, '_cursor_times', None) or []
        if len(times) < 2:
            return None
        s = sorted(times)
        lo, hi = s[0], s[-1]
        if hi <= lo:
            return None
        return lo, hi

    def _plot_right_x(self) -> int:
        """Right edge of the timeline plot area (excludes timeline v-scrollbar)."""
        return max(1, self._view.viewport().width())

    def _plot_axis_span(self, lw: int) -> int:
        return max(1, self._plot_right_x() - lw - 1)

    def _row_at_y(self, y: int) -> Optional[Tuple[str, str, int, int]]:
        """Return (kind, key, row_y, row_h) for plot row at widget *y*, or None."""
        _TITLE_H = CPU_LOAD_TITLE_H
        ry = _TITLE_H
        for kind, key, _, _ in self._get_rows():
            rh = self._row_effective_h(kind, key)
            if ry <= y < ry + rh:
                return kind, key, ry, rh
            ry += rh + CPU_LOAD_ROW_GAP
        return None

    def _draw_load_badge(self, painter: QPainter, x: int, row_y: int,
                         text: str, dark: bool, *, full: bool = False) -> None:
        """Draw a small load/time badge anchored near *x* on a CPU load row."""
        fm = painter.fontMetrics()
        tw = fm.horizontalAdvance(text) + 8
        bx = max(self._view._scene._label_width + 2,
                 min(self._plot_right_x() - tw - 2, x - tw // 2))
        by = row_y + 2
        ui = ui_theme_tokens(dark)
        hints = painter.renderHints()
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        painter.setPen(QColor(ui["divider"]))
        painter.setBrush(QColor(ui["surface"]))
        painter.drawRoundedRect(QRectF(bx + 0.5, by + 0.5, tw - 1, fm.height()), 4, 4)
        painter.setRenderHints(hints, True)
        painter.setPen(QColor(ui["fg"]))
        sf = _timeline_font(max(5, self._font_size - (1 if full else 2)))
        painter.setFont(sf)
        painter.drawText(QRect(bx + 4, by, tw - 8, fm.height() + 1), Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignLeft, text)

    def _visible_time_ns_range(self, scene) -> Tuple[int, int]:
        if self._trace is None:
            return 0, 1
        vp = self._view.viewport().rect()
        if scene._horizontal:
            c_lo = self._view.mapToScene(QPoint(scene._label_width, 0)).x()
            c_hi = self._view.mapToScene(QPoint(vp.right(), 0)).x()
        else:
            c_lo = self._view.mapToScene(QPoint(0, scene._label_width)).y()
            c_hi = self._view.mapToScene(QPoint(0, vp.bottom())).y()
        ns_a = scene.scene_to_ns(c_lo)
        ns_b = scene.scene_to_ns(c_hi)
        ns_lo = max(self._trace.time_min, min(ns_a, ns_b))
        ns_hi = min(self._trace.time_max, max(ns_a, ns_b))
        if ns_hi <= ns_lo:
            ns_hi = min(self._trace.time_max, ns_lo + 1)
        return ns_lo, ns_hi

    def _time_ns_at_pos(self, pos) -> Optional[int]:
        scene = self._view._scene
        if self._trace is None or scene is None:
            return None
        if not (hasattr(scene, '_timescale_per_px') and hasattr(scene, '_label_width')):
            return None
        axis_px = pos.x()
        axis_start = scene._label_width
        if scene._timescale_per_px <= 0 or axis_px < axis_start:
            return None
        if axis_px >= self._plot_right_x():
            return None
        ns_lo, ns_hi = self._visible_time_ns_range(scene)
        span_px = self._plot_axis_span(axis_start)
        frac = (axis_px - axis_start) / span_px
        ns = int(ns_lo + frac * (ns_hi - ns_lo))
        return max(self._trace.time_min, min(self._trace.time_max, ns))

    def _time_overlay_x(self, ns: int, scene, ns_lo: int, ns_hi: int) -> int:
        lw = scene._label_width
        span = max(1, ns_hi - ns_lo)
        frac = (ns - ns_lo) / span
        return int(lw + frac * self._plot_axis_span(lw))

    def _draw_time_overlay_line(self, painter: QPainter, scene, x: int,
                                title_h: int, width_limit: int, color: QColor,
                                dashed: bool = False, width: float = 1.0) -> None:
        pen = QPen(color, width, Qt.PenStyle.DashLine if dashed else Qt.PenStyle.SolidLine)
        if dashed and pen.style() == Qt.PenStyle.DashLine:
            pen.setDashPattern([3, 3])
        painter.setPen(pen)
        if scene._label_width <= x < width_limit:
            painter.drawLine(x, title_h, x, self.height())

    # ------------------------------------------------------------------
    # Mouse - click label strip (core view) to collapse / expand
    # ------------------------------------------------------------------

    def mousePressEvent(self, event) -> None:  # noqa: N802
        scene = self._view._scene
        if not scene or not hasattr(scene, '_label_width'):
            super().mousePressEvent(event)
            return
        if event.button() == Qt.MouseButton.LeftButton and self._trace:
            pt = event.position().toPoint()
            if (self._view_mode == "core" and self._title_icon_rect is not None
                    and self._title_icon_rect.contains(pt)):
                self._toggle_title_expand_all()
                event.accept()
                return
            if event.position().x() < scene._label_width:
                _TITLE_H = CPU_LOAD_TITLE_H
                ry = _TITLE_H
                for kind, key, _, _ in self._get_rows():
                    rh = self._row_effective_h(kind, key)
                    # Task View has rows of cores too, for the selected task.
                    if kind == "core" and ry <= event.position().y() < ry + rh:
                        self.set_core_expanded(key, key in self._collapsed_cores)
                        event.accept()
                        return
                    ry += rh + CPU_LOAD_ROW_GAP
        super().mousePressEvent(event)

    def mouseMoveEvent(self, event) -> None:  # noqa: N802
        scene = self._view._scene
        if self._trace is None or scene is None:
            super().mouseMoveEvent(event)
            return
        hover_ns = self._time_ns_at_pos(event.position().toPoint())
        if hover_ns is None:
            self._hover_y = -1
            scene.clear_hover_line()
        else:
            self._hover_y = event.position().y()
            scene._hover_ns = hover_ns
            scene._draw_hover_line()
            self.update()
        pt = event.position().toPoint()
        if (self._title_icon_rect is not None
                and self._title_icon_rect.contains(pt)):
            self.setCursor(Qt.CursorShape.PointingHandCursor)
        elif self.cursor().shape() == Qt.CursorShape.PointingHandCursor:
            self.unsetCursor()
        super().mouseMoveEvent(event)

    def leaveEvent(self, event) -> None:  # noqa: N802
        scene = self._view._scene
        if scene is not None:
            self._hover_y = -1
            scene.clear_hover_line()
        super().leaveEvent(event)

    def wheelEvent(self, event) -> None:  # noqa: N802
        self._handle_wheel(event)

    def _graph_pos_from(self, pos: QPoint, source: QWidget) -> QPoint:
        scroll = self._scroll_area
        if scroll is not None and source is scroll.viewport():
            return self.mapFrom(scroll.viewport(), pos)
        if scroll is not None and source is scroll:
            return self.mapFrom(scroll, pos)
        return pos

    def _handle_wheel(self, event, graph_pos: Optional[QPoint] = None,
                      source: Optional[QWidget] = None) -> None:
        scene = self._view._scene
        if self._trace is None or scene is None:
            if source is None:
                super().wheelEvent(event)
            return

        pos = graph_pos
        if pos is None:
            pos = (event.position().toPoint()
                   if hasattr(event, "position") else event.position().toPoint())
        if source is not None:
            pos = self._graph_pos_from(pos, source)

        mods = event.modifiers()
        zoom_mod = Qt.KeyboardModifier.ControlModifier | Qt.KeyboardModifier.MetaModifier
        if mods & zoom_mod:
            angle = event.angleDelta().y()
            if angle == 0:
                event.accept()
                return
            factor = 1.15 if angle > 0 else 1 / 1.15
            global_pos = self.mapToGlobal(pos)
            anchor = self._view.mapFromGlobal(global_pos)
            self._view._fit_mode = False
            self._view._zoom_accum *= factor
            if self._view._zoom_anchor_pos is None:
                self._view._zoom_anchor_pos = anchor
            self._view._zoom_timer.start()
            event.accept()
            return

        dy = event.angleDelta().y()
        dx = event.angleDelta().x()
        scroll = self._scroll_area
        if (scroll is not None and dy != 0
                and not (mods & Qt.KeyboardModifier.ShiftModifier)
                and abs(dy) >= abs(dx)):
            vp = scroll.viewport()
            if self.height() > vp.height():
                vsb = scroll.verticalScrollBar()
                vsb.setValue(vsb.value() - dy)
                event.accept()
                return

        hsb = self._view.horizontalScrollBar()
        vsb = self._view.verticalScrollBar()
        if mods & Qt.KeyboardModifier.ShiftModifier:
            if dy != 0:
                hsb.setValue(hsb.value() - dy)
        else:
            if dx != 0:
                hsb.setValue(hsb.value() - dx)
            if dy != 0:
                vsb.setValue(vsb.value() - dy)
        event.accept()

    # ------------------------------------------------------------------
    # Paint
    # ------------------------------------------------------------------

    def _draw_static_content(self, p: "QPainter", w: int, h: int, dark: bool,
                              bg: "QColor", scene, tpp: float, lw: int,
                              vis_ns_lo: int, vis_ns_hi: int) -> None:
        """Render bars, labels, grid and overlays (marks/cursors) into *p*.
        Called on cache miss; the hover overlay is painted separately on top."""
        t_min  = self._trace.time_min
        t_max  = self._trace.time_max
        n      = self._NUM_BINS
        bin_w  = self._bin_w_ns

        rows       = self._get_rows()
        plot_right = self._plot_right_x()

        tl, ui = timeline_tokens(dark), ui_theme_tokens(dark)
        sepc = QColor(ui["divider"])
        txtc = QColor(tl["header_txt"])
        grdc = QColor(tl["load_grid"])

        vis_span   = max(1, vis_ns_hi - vis_ns_lo)
        cursor_rng = self._cursor_range_ns(scene)

        # Pre-compute pixel→bin runs, shared across all rows.
        # Adjacent pixels that map to the same bin are merged into one run so
        # bar rendering makes one drawRect per run instead of one per pixel.
        # At 1:1 zoom (few bins visible) this reduces ~1760 calls to ~24;
        # at fit zoom the saving is smaller but the loop cost is the same.
        # Each run: (start_sx, run_width, bin_index)
        axis_span = self._plot_axis_span(lw)
        px_runs: List[Tuple[int, int, int]] = []
        if axis_span > 0:
            bi_per_px  = vis_span / axis_span / bin_w
            bi_float   = max(0.0, (vis_ns_lo - t_min) / bin_w)
            run_start  = lw
            run_bi     = -1
            sx_limit   = min(w, plot_right)
            for sx in range(lw, sx_limit):
                bi = int(bi_float)
                bi = bi if 0 <= bi < n else (0 if bi < 0 else n - 1)
                if bi != run_bi:
                    if run_bi >= 0:
                        px_runs.append((run_start, sx - run_start, run_bi))
                    run_start = sx
                    run_bi    = bi
                bi_float += bi_per_px
            if run_bi >= 0:
                px_runs.append((run_start, sx_limit - run_start, run_bi))

        _TITLE_H  = CPU_LOAD_TITLE_H
        sf_title  = _timeline_font(self._font_size)
        sf_norm   = _timeline_font(self._font_size)
        sf_small  = _timeline_font(max(6, self._font_size - 1))
        sf_pct    = _timeline_font(max(8, self._font_size - 2))
        fm_pct    = QFontMetrics(sf_pct)   # computed once outside the row loop
        pct_muted = QColor(ui["disabled"])
        white_col = QColor(tl["label_txt"])
        green_col = QColor(tl["load_pct"])
        fold_col  = QColor(ui["fg_dim"])

        # -- Title bar -------------------------------------------------------
        p.fillRect(0, 0, lw, h, QColor(tl["label_bg"]))
        p.fillRect(0, 0, w, _TITLE_H, QColor(tl["ruler_bg"]))
        p.setFont(sf_title)
        p.setPen(txtc)
        p.drawText(QRect(10, 0, lw - 12, _TITLE_H),
                   Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignLeft, self._TITLE)
        cores = (self._trace.core_names or []) if self._trace else []
        if self._view_mode == "core" and len(cores) > 1:
            fm_title = QFontMetrics(sf_title)
            all_exp  = self._all_cores_expanded()
            path     = _IC_SECTIONS_EXPAND if not all_exp else _IC_SECTIONS_COLLAPSE
            ico      = _svg_icon(path, str(ui["fg_dim"]), 12)
            self._title_icon_rect = self._title_expand_icon_rect(fm_title)
            ico.paint(p, self._title_icon_rect)
        else:
            self._title_icon_rect = None
        p.setPen(QPen(sepc, 1))
        p.drawLine(0, _TITLE_H, w, _TITLE_H)

        ry = _TITLE_H
        for kind, key, lbl_text, color in rows:
            rh = self._row_effective_h(kind, key)
            if ry >= h:
                break
            effective_h = min(rh, h - ry)
            collapsed   = (kind == "core" and key in self._collapsed_cores)
            bins     = self._bins_for_row(kind, key)   # called once; reused below
            vis_avg  = self._avg_bins_in_ns_range(bins, vis_ns_lo, vis_ns_hi)
            pct_text = f"{vis_avg * 100:.0f}%"
            if cursor_rng is not None:
                cr_avg = self._avg_bins_in_ns_range(
                    bins, cursor_rng[0], cursor_rng[1])
                pct_text = f"{pct_text} · C:{cr_avg * 100:.0f}%"
            dot_r  = min(5, effective_h // 4)
            dot_cy = ry + effective_h // 2

            # 1. Fold mark: only the rows of the cores fold.
            p.setRenderHint(QPainter.Antialiasing, True)
            if kind == "core":
                _paint_chevron(p, QPointF(13, dot_cy), "right" if collapsed else "down", fold_col)

            # 2. Coloured dot
            dot_cx = (22 if kind == "core" else 10) + dot_r
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(QBrush(color))
            p.drawEllipse(dot_cx - dot_r, dot_cy - dot_r, dot_r * 2, dot_r * 2)
            p.setRenderHint(QPainter.Antialiasing, False)

            # 3. Row label
            name_x = dot_cx + dot_r + 6
            p.setFont(sf_pct)
            pct_col_w = min(
                fm_pct.horizontalAdvance(pct_text) + CPU_LOAD_PCT_COL_PAD,
                max(0, lw - name_x - 8),
            )
            p.setFont(sf_small if collapsed else sf_norm)
            p.setPen(white_col)
            name_w = max(0, lw - name_x - pct_col_w - 6)
            p.drawText(QRect(name_x, ry, name_w, effective_h),
                       Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignLeft,
                       p.fontMetrics().elidedText(lbl_text, Qt.TextElideMode.ElideRight, name_w))

            # 4. Percentage label
            p.setFont(sf_pct)
            p.setPen(green_col)
            p.drawText(QRect(lw - pct_col_w - 8, ry, pct_col_w, effective_h),
                       Qt.AlignmentFlag.AlignVCenter | Qt.AlignmentFlag.AlignRight, pct_text)

            if not collapsed:
                # Grid lines at 25/50/75/100%
                p.setFont(sf_pct)
                p.setPen(pct_muted)
                p.drawText(QRect(lw + 3, ry + effective_h - 12, 28, 12),
                           Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignBottom, "0")
                for pct in (0.25, 0.5, 0.75, 1.0):
                    gy = ry + effective_h - 1 - int(pct * effective_h)
                    p.setPen(QPen(grdc, 1, Qt.PenStyle.DotLine))
                    p.drawLine(lw + 1, gy, plot_right, gy)
                    # The labels of a low row are fewer.
                    room = (0.5 if pct == 0.5 else 0.25) * effective_h
                    if pct < 1.0 and room >= sf_pct.pixelSize() + 2:
                        p.setPen(pct_muted)
                        p.drawText(QRect(lw + 3, gy - 12, 28, 12),
                                   Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignBottom,
                                   str(int(pct * 100)))

                # Load bars — one drawRect per run of same-bin pixels.
                if bins:  # reuse bins fetched above for pct_text
                    p.setPen(Qt.PenStyle.NoPen)
                    p.setBrush(QColor(mix_hex(tl["row_even"], QColor(color).name(), 0.82)))
                    bottom = ry + effective_h
                    for run_sx, run_w, bi in px_runs:
                        load = bins[bi]
                        if load <= 0.001:
                            continue
                        bh = max(1, int(load * effective_h))
                        p.drawRect(run_sx, bottom - bh, run_w, bh)

                # Cursor-range shading
                if cursor_rng is not None:
                    cr_lo, cr_hi = cursor_rng
                    shade_lo = max(vis_ns_lo, cr_lo)
                    shade_hi = min(vis_ns_hi, cr_hi)
                    if shade_hi > shade_lo:
                        sx0 = self._time_overlay_x(shade_lo, scene, vis_ns_lo, vis_ns_hi)
                        sx1 = self._time_overlay_x(shade_hi, scene, vis_ns_lo, vis_ns_hi)
                        if sx1 > sx0:
                            shade = QColor(ui["accent"])
                            shade.setAlpha(60)
                            p.fillRect(sx0, ry + 1, sx1 - sx0, effective_h - 2, shade)

            # Row separator
            p.setPen(QPen(sepc, 1))
            p.drawLine(0, ry + effective_h, w, ry + effective_h)
            ry += rh + CPU_LOAD_ROW_GAP

        # -- Overlay: bookmarks & annotations --------------------------------
        if hasattr(scene, '_mark_data') and tpp > 0:
            for m_ns, _m_lbl, m_color_hex, m_kind, _m_id in scene._mark_data:
                sx  = self._time_overlay_x(m_ns, scene, vis_ns_lo, vis_ns_hi)
                col = QColor(m_color_hex)
                self._draw_time_overlay_line(
                    p, scene, sx, _TITLE_H, plot_right, col,
                    dashed=(m_kind != "bookmark"),
                    width=1.2 if m_kind == "bookmark" else 1.0,
                )

        # -- Overlay: placed cursors -----------------------------------------
        if hasattr(scene, '_cursor_times') and tpp > 0:
            cursor_palette = _cursor_colors(dark)
            for c_idx, c_ns in enumerate(scene._cursor_times):
                sx      = self._time_overlay_x(c_ns, scene, vis_ns_lo, vis_ns_hi)
                cur_col = QColor(cursor_palette[c_idx % len(cursor_palette)])
                self._draw_time_overlay_line(
                    p, scene, sx, _TITLE_H, plot_right, cur_col,
                    dashed=True, width=1.2,
                )

        # Label column separator (full height)
        p.setPen(QPen(sepc, 1))
        p.drawLine(lw, 0, lw, h)
        if w > plot_right:
            p.fillRect(plot_right, 0, w - plot_right, h, bg)

    def paintEvent(self, event) -> None:  # noqa: N802
        dark = self._is_dark
        bg   = QColor(ui_theme_tokens(dark)["tl_row"])
        w    = self.width()
        h    = self.height()

        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing, False)

        scene = self._view._scene
        if self._trace is None or scene is None:
            p.fillRect(0, 0, w, h, bg)
            p.end()
            return
        if not (hasattr(scene, '_timescale_per_px') and hasattr(scene, '_label_width')):
            p.fillRect(0, 0, w, h, bg)
            p.end()
            return

        tpp = scene._timescale_per_px
        lw  = int(scene._label_width)
        if tpp <= 0:
            p.fillRect(0, 0, w, h, bg)
            p.end()
            return

        vis_ns_lo, vis_ns_hi = self._visible_time_ns_range(scene)

        # Build the cache key for all static content.
        # Hover overlay is excluded — it is always rendered fresh on top.
        filter_keys  = tuple(self._filtered_task_merge_keys())
        cursor_times = tuple(getattr(scene, '_cursor_times', ()) or ())
        mark_data    = tuple(getattr(scene, '_mark_data',    ()) or ())

        pm_key = (
            vis_ns_lo, vis_ns_hi, w, h, lw,
            self._row_h, self._is_dark, self._view_mode,
            self._selected_task, id(self._trace),
            tuple(sorted(self._collapsed_cores)),
            filter_keys,
            # The Core Filter may show another core at the same height.
            tuple((kind, key) for kind, key, _, _ in self._get_rows()),
            cursor_times,
            mark_data,
        )

        # Render static content into the pixmap only on cache miss.
        # Reuse the existing buffer when dimensions are unchanged to avoid
        # a per-frame QPixmap allocation during scrolling.
        if pm_key != self._bars_pm_key:
            if (self._bars_pm is None
                    or self._bars_pm.width() != w
                    or self._bars_pm.height() != h):
                self._bars_pm = QPixmap(max(1, w), max(1, h))
            pm_p = QPainter(self._bars_pm)
            pm_p.setRenderHint(QPainter.Antialiasing, False)
            pm_p.fillRect(0, 0, w, h, bg)
            self._draw_static_content(pm_p, w, h, dark, bg, scene, tpp, lw,
                                      vis_ns_lo, vis_ns_hi)
            pm_p.end()
            self._bars_pm_key = pm_key

        # Blit the cached static pixmap.
        p.drawPixmap(0, 0, self._bars_pm)

        # Hover overlay — rendered fresh every repaint so cursor movement is instant.
        hover_ns  = getattr(scene, '_hover_ns', None)
        if hover_ns is not None and tpp > 0:
            rows       = self._get_rows()
            plot_right = self._plot_right_x()
            _TITLE_H   = CPU_LOAD_TITLE_H
            hover_row  = self._row_at_y(self._hover_y) if self._hover_y >= 0 else None
            sx         = self._time_overlay_x(hover_ns, scene, vis_ns_lo, vis_ns_hi)
            hov_col    = (QColor(255, 255, 255, 80) if dark
                          else QColor(0, 102, 204, 200))
            self._draw_time_overlay_line(
                p, scene, sx, _TITLE_H, plot_right, hov_col,
                dashed=True, width=1.0,
            )
            ry_h  = _TITLE_H
            scale = self._trace.time_scale
            for kind, key, _lbl_text, _color in rows:
                rh        = self._row_effective_h(kind, key)
                collapsed = (kind == "core" and key in self._collapsed_cores)
                if not collapsed and lw <= sx < plot_right:
                    bins_h   = self._bins_for_row(kind, key)
                    load     = self._load_at_ns(bins_h, hover_ns)
                    load_pct = f"{load * 100:.0f}%"
                    is_primary = (hover_row is not None
                                  and hover_row[0] == kind and hover_row[1] == key)
                    badge = (f"{load_pct} · {_format_time(hover_ns, scale, decimals=self._time_decimals)}"
                             if is_primary else load_pct)
                    self._draw_load_badge(p, sx, ry_h, badge, dark, full=is_primary)
                ry_h += rh + CPU_LOAD_ROW_GAP

        p.end()

def _normalize_settings_page(page: str) -> str:
    """Map a demo/API settings page name to a sidebar label.

    Matches web ``demoSettingsTab``: substring match, AI before Display/Layout.
    """
    raw = str(page or "").strip()
    low = raw.lower()
    if "ai" in low:
        return "AI"
    if "display" in low:
        return "Display"
    if "layout" in low:
        return "Layout"
    return "Appearance"


def _critical_with_detail(parent, title: str, message: str, detail: str) -> None:
    """Step-1 item 13: show *message* as the primary text and the raw
    exception/technical detail behind a native "Show Details..." disclosure,
    instead of concatenating the exception into the primary Error text."""
    box = QMessageBox(QMessageBox.Icon.Critical, title, message,
                      QMessageBox.StandardButton.Ok, parent)
    if detail:
        box.setDetailedText(detail)
    box.exec()


class _MarksWrappedHint(QLabel):
    """Reserve the height of wrapped help text at the dock's current width."""

    def __init__(self, text: str) -> None:
        super().__init__(text)
        self.setObjectName("marks_empty_hint")
        self.setWordWrap(True)

    def event(self, event) -> bool:
        handled = super().event(event)
        if event.type() in (QEvent.Type.Resize, QEvent.Type.FontChange, QEvent.Type.Show):
            # Without the height of now, below which Qt would not go.
            self.setMinimumHeight(0)
            self.setMinimumHeight(max(0, self.heightForWidth(self.width())))
        return handled


class _CollapsibleCard(QWidget):
    """Right-panel collapsible section card — mirrors the web app's Marks-tab
    ``.rp-card`` (App.vue): a header button (chevron + title + optional count
    badge) that toggles a body container.  Callers add section content to
    ``card.body_layout``.  Collapse state is in-memory only, like the web
    ``marksSectionOpen`` ref.
    """

    toggled = Signal(bool)

    def __init__(self, title: str, *, expanding: bool = False, parent=None):
        super().__init__(parent)
        self.setObjectName("rp_card")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        self._open = True
        self._expanding = bool(expanding)
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.setSpacing(0)

        self._head = QToolButton()
        self._head.setObjectName("rp_card_head")
        self._head.setText(title)
        self._head.setCheckable(True)
        self._head.setChecked(True)
        self._head.setToolButtonStyle(
            Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        self._head.setCursor(Qt.CursorShape.PointingHandCursor)
        self._head.setSizePolicy(
            QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)
        self._head.toggled.connect(self._on_toggled)

        self._count = QLabel("")
        self._count.setObjectName("rp_card_count")
        self._count.setAlignment(
            Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        self._count.setVisible(False)

        head_row = QWidget()
        head_row.setObjectName("rp_card_head_row")
        hr = QHBoxLayout(head_row)
        hr.setContentsMargins(0, 0, 10, 0)
        hr.setSpacing(0)
        hr.addWidget(self._head, 1)
        # Only as tall as its text (web pill), not as the whole header.
        hr.addWidget(self._count, 0, Qt.AlignmentFlag.AlignVCenter)
        outer.addWidget(head_row)

        self._body = QWidget()
        self._body.setObjectName("rp_card_body")
        self._body_layout = QVBoxLayout(self._body)
        self._body_layout.setContentsMargins(12, 2, 12, 12)
        self._body_layout.setSpacing(6)
        outer.addWidget(self._body, 1 if self._expanding else 0)

        self._apply_size_policy()
        self._refresh_chevron()

    @property
    def body_layout(self) -> QVBoxLayout:
        return self._body_layout

    def set_count(self, text) -> None:
        s = "" if text is None else str(text)
        self._count.setText(s)
        self._count.setVisible(bool(s))

    def set_open(self, is_open: bool) -> None:
        if bool(is_open) != self._open:
            self._head.setChecked(bool(is_open))   # fires _on_toggled

    def is_open(self) -> bool:
        return self._open

    def _apply_size_policy(self) -> None:
        vert = (
            QSizePolicy.Policy.Expanding
            if (self._expanding and self._open)
            else QSizePolicy.Policy.Maximum
        )
        self.setSizePolicy(QSizePolicy.Policy.Preferred, vert)

    def _on_toggled(self, checked: bool) -> None:
        self._open = bool(checked)
        self._body.setVisible(self._open)
        self._apply_size_policy()
        self._refresh_chevron()
        self.toggled.emit(self._open)

    def _refresh_chevron(self) -> None:
        is_dark = self.palette().color(QPalette.ColorRole.Window).lightness() < 128
        color = str(ui_theme_tokens(is_dark)["fg_dim"])
        self._head.setIcon(_glyph_icon("down" if self._open else "right", color, 16))
        self._head.setIconSize(QSize(20, 16))   # the room parts it from the title

    def changeEvent(self, event) -> None:  # noqa: N802
        super().changeEvent(event)
        if event.type() == QEvent.Type.PaletteChange and hasattr(self, "_head"):
            self._refresh_chevron()


class _IconRail(QWidget):
    """Vertical icon navigation rail for the right panel — mirrors the web
    App.vue ``.icon-rail``: a fixed-width column of glyph buttons (native
    tooltip = the web ``.rail-tip``); the active panel's button carries an
    accent bar.  Emits ``activated(index)`` on click; the current panel is
    reflected via :meth:`set_active`.
    """

    activated = Signal(int)
    collapseToggled = Signal()

    RAIL_W = 44

    # Panel-collapse toggle — Lucide panel-right-close / panel-right-open (the
    # modern "hide the side panel" glyph).  Class-body literals: config._RG_*
    # isn't flattened in until _bootstrap runs, after this class body executes.
    _IC_COLLAPSE = ('<rect x="3" y="3" width="18" height="18" rx="2"/>'
                    '<path d="M15 3v18"/><path d="m8 9 3 3-3 3"/>')
    _IC_EXPAND = ('<rect x="3" y="3" width="18" height="18" rx="2"/>'
                  '<path d="M15 3v18"/><path d="m10 15-3-3 3-3"/>')

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("icon_rail")
        self.setAccessibleName("Right panel navigation")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        self.setFixedWidth(self.RAIL_W)
        self._lay = QVBoxLayout(self)
        self._lay.setContentsMargins(0, 4, 0, 4)
        self._lay.setSpacing(2)
        self._lay.setAlignment(Qt.AlignmentFlag.AlignTop)
        self._group = QButtonGroup(self)
        self._group.setExclusive(True)
        self._group.idClicked.connect(self.activated)
        self._buttons: List[QToolButton] = []
        self._icon_paths: List[str] = []
        self._collapse_btn: Optional[QToolButton] = None

    def add_item(self, icon_path: str, label: str) -> int:
        btn = QToolButton()
        btn.setObjectName("rail_btn")
        btn.setText(label)                       # accessibility / tests
        btn.setToolTip(label)
        btn.setAccessibleName(label)
        btn.setCheckable(True)
        btn.setAutoRaise(True)
        btn.setCursor(Qt.CursorShape.PointingHandCursor)
        btn.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonIconOnly)
        btn.setIcon(_rail_glyph_icon(icon_path, "#9E9E9E", 19))
        btn.setIconSize(QSize(19, 19))
        btn.setFixedSize(self.RAIL_W, 40)
        idx = len(self._buttons)
        self._buttons.append(btn)
        self._icon_paths.append(icon_path)
        self._group.addButton(btn, idx)
        self._lay.addWidget(btn)
        return idx

    def add_collapse_button(self) -> QToolButton:
        """Add a spring + a collapse/expand toggle pinned to the rail foot
        (web App.vue: double-click the panel seam)."""
        # Drop the top-hug so the stretch can push this button to the foot;
        # the panel buttons are fixed-size and stay put.
        self._lay.setAlignment(Qt.AlignmentFlag(0))
        self._lay.addStretch(1)
        btn = QToolButton()
        btn.setObjectName("rail_collapse")
        btn.setToolTip("Collapse panel")
        btn.setText("Collapse panel")            # accessibility / tests
        btn.setAccessibleName("Collapse panel")
        btn.setAutoRaise(True)
        btn.setCursor(Qt.CursorShape.PointingHandCursor)
        btn.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonIconOnly)
        btn.setIcon(_rail_glyph_icon(self._IC_COLLAPSE, "#9E9E9E", 19))
        btn.setIconSize(QSize(19, 19))
        btn.setFixedSize(self.RAIL_W, 40)
        btn.clicked.connect(self.collapseToggled)
        self._collapse_btn = btn
        self._lay.addWidget(btn)
        return btn

    def set_collapsed_look(self, collapsed: bool, color: str = "#9E9E9E") -> None:
        btn = self._collapse_btn
        if btn is None:
            return
        btn.setIcon(_rail_glyph_icon(
            self._IC_EXPAND if collapsed else self._IC_COLLAPSE, color, 19))
        btn.setToolTip("Expand panel" if collapsed else "Collapse panel")
        btn.setText("Expand panel" if collapsed else "Collapse panel")
        btn.setAccessibleName(btn.text())

    def set_active(self, index: int) -> None:
        if 0 <= index < len(self._buttons):
            b = self._buttons[index]
            if not b.isChecked():
                b.blockSignals(True)
                b.setChecked(True)
                b.blockSignals(False)

    def button(self, index: int) -> Optional[QToolButton]:
        """The rail button for panel *index* (Statistics=0 … AI=4), or None."""
        if 0 <= index < len(self._buttons):
            return self._buttons[index]
        return None

    def set_item_visible(self, index: int, visible: bool) -> None:
        if 0 <= index < len(self._buttons):
            self._buttons[index].setVisible(bool(visible))

    def refresh_icons(self, color: str, accent: str) -> None:
        for b, path in zip(self._buttons, self._icon_paths):
            side = _icon_px(19, _ui_font_px())
            b.setIcon(_rail_glyph_icon(path, accent if b.isChecked() else color, side))
            b.setIconSize(QSize(side, side))


class _ActivityRail(QWidget):
    """Left-edge vertical rail of investigation entry points — mirror of the
    web App.vue ``.activity-rail``.  Momentary glyph buttons (no checked
    state); emits ``activated(key)`` on click.  ``add_spring()`` before the
    last item pins Settings to the foot.
    """

    activated = Signal(str)

    RAIL_W = 44

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("activity_rail")
        # Rail also holds Snapshot / Help / Settings, so it is not "investigation
        # tools" — mirror web App.vue .activity-rail aria-label.
        self.setAccessibleName("Analysis and application tools")
        self.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        self.setFixedWidth(self.RAIL_W)
        self._lay = QVBoxLayout(self)
        self._lay.setContentsMargins(0, 4, 0, 4)
        self._lay.setSpacing(2)
        self._lay.setAlignment(Qt.AlignmentFlag.AlignTop)
        self._buttons: Dict[str, QToolButton] = {}
        self._icon_paths: Dict[str, str] = {}
        self._icon_color: str = "#9E9E9E"

    # A styled QToolButton loses Qt's auto-generated grey disabled icon, so a
    # disabled rail button gets a faded glyph baked in instead.
    _DISABLED_ICON_OPACITY = 0.38

    def add_item(self, key: str, icon_path: str, label: str) -> QToolButton:
        btn = QToolButton()
        btn.setObjectName("act_btn")
        btn.setText(label)                       # accessibility / tests
        btn.setToolTip(label)
        btn.setAccessibleName(label)
        btn.setAutoRaise(True)
        btn.setCursor(Qt.CursorShape.PointingHandCursor)
        btn.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonIconOnly)
        self._buttons[key] = btn
        self._icon_paths[key] = icon_path
        self._apply_icon(key)
        btn.setIconSize(QSize(19, 19))
        btn.setFixedSize(self.RAIL_W, 40)
        btn.clicked.connect(lambda _=False, k=key: self.activated.emit(k))
        self._lay.addWidget(btn)
        return btn

    def _apply_icon(self, key: str) -> None:
        b = self._buttons.get(key)
        if b is None:
            return
        op = 1.0 if b.isEnabled() else self._DISABLED_ICON_OPACITY
        side = _icon_px(19, _ui_font_px())
        b.setIcon(_rail_glyph_icon(self._icon_paths[key], self._icon_color, side, op))
        b.setIconSize(QSize(side, side))

    def add_spring(self) -> None:
        self._lay.addStretch(1)

    def button(self, key: str) -> Optional[QToolButton]:
        return self._buttons.get(key)

    def set_item_visible(self, key: str, visible: bool) -> None:
        b = self._buttons.get(key)
        if b is not None:
            b.setVisible(bool(visible))

    def set_item_enabled(self, key: str, enabled: bool) -> None:
        b = self._buttons.get(key)
        if b is not None and b.isEnabled() != bool(enabled):
            b.setEnabled(bool(enabled))
            b.setCursor(Qt.CursorShape.PointingHandCursor if enabled
                        else Qt.CursorShape.ForbiddenCursor)
            self._apply_icon(key)

    def refresh_icons(self, color: str) -> None:
        self._icon_color = color
        for key in self._buttons:
            self._apply_icon(key)


class _LoadSkeleton(QWidget):
    """Placeholder timeline lanes shown over the central stack while a trace
    parses — mirror of the web App.vue ``.timeline-skeleton``.  Keeps the
    central area the right shape so nothing jumps when the real scene mounts.
    """

    def __init__(self, parent=None):
        super().__init__(parent)
        self.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, True)
        self._dark = True

    def set_dark(self, dark: bool) -> None:
        self._dark = bool(dark)
        self.update()

    def paintEvent(self, _event) -> None:  # noqa: N802 (Qt override)
        import random
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        w, h = self.width(), self.height()
        tk = ui_theme_tokens(self._dark)
        view = str(tk["view"])
        p.fillRect(self.rect(), QColor(view))
        track = QColor(mix_hex(view, str(tk["fg"]), 0.06))
        seg = QColor(mix_hex(view, str(tk["accent"]), 0.24))
        p.setPen(Qt.PenStyle.NoPen)
        rows, gutter, top = 9, 76, 26
        row_h = max(14.0, (h - top - 12) / rows)
        p.setBrush(track)
        p.drawRoundedRect(QRectF(gutter, 8, max(0, w - gutter - 12), 14), UI_RADIUS_XS, UI_RADIUS_XS)
        for i in range(rows):
            y = top + i * row_h + 3
            seg_h = min(16.0, row_h - 6)
            p.setBrush(track)
            p.drawRoundedRect(QRectF(12, y + seg_h / 2 - 6, 52, 12), UI_RADIUS_XS, UI_RADIUS_XS)
            p.drawRoundedRect(QRectF(gutter, y, max(0, w - gutter - 12), seg_h), UI_RADIUS_XS, UI_RADIUS_XS)
            rng = random.Random(i * 9973 + 7)
            x = gutter + rng.random() * 30
            p.setBrush(seg)
            while x < w - 24:
                sw = 20 + rng.random() * 120
                p.drawRoundedRect(
                    QRectF(x, y + 2, min(sw, w - 12 - x), seg_h - 4), 2, 2)
                x += sw + 12 + rng.random() * 80
        p.end()


def _row_close_button(tooltip: str) -> QToolButton:
    """The cross at the end of a row of the Cursors and Marks lists."""
    btn = QToolButton()
    btn.setObjectName("row_close")
    btn.setIcon(_glyph_icon("close", str(_palette_ui_tokens()["fg_dim"]), 12))
    btn.setIconSize(QSize(12, 12))
    side = round(_ui_font_px() * 1.7)
    btn.setFixedSize(side, side)
    btn.setToolTip(tooltip)
    btn.setAccessibleName(tooltip)
    btn.setCursor(Qt.CursorShape.PointingHandCursor)
    return btn


class _MarkRowWidget(QWidget):
    """One row in the flattened Marks list (bookmark, annotation, measurement).

    Mirrors the web MarksPanel row: a coloured kind badge, a coloured
    timestamp (measurement: its Δ), an always-editable inline label field, and
    a delete button. Clicking the row (outside the input/button) jumps to it.
    """

    labelEdited = Signal(int, str, str)      # mark_id, kind, new_text
    deleteRequested = Signal(str, int)       # kind, mark_id
    jumpRequested = Signal(object)           # ns (more than Qt's 32-bit int holds)

    _KIND_COLOR = {"bookmark": "#FFD700", "annotation": "#FF8C00", "measurement": "#FFB300"}

    def __init__(self, kind: str, mark_id: int, ns: int, text: str,
                 time_str: str, tooltip: str, parent=None):
        super().__init__(parent)
        self.kind = kind
        self.mark_id = mark_id
        self.ns = ns
        tk = _palette_ui_tokens()
        color = self._KIND_COLOR.get(kind, "#FFD700")
        lay = QHBoxLayout(self)
        lay.setContentsMargins(6, 0, 6, 0)
        lay.setSpacing(4)

        # The radius may not exceed half the size: Qt then draws square corners.
        badge = QLabel({"annotation": "A", "measurement": "M"}.get(kind, "B"))
        side = max(18, round(_ui_font_px() * 1.38))
        badge.setFixedSize(side, side)
        badge.setAlignment(Qt.AlignmentFlag.AlignCenter)
        badge.setToolTip(kind.capitalize())
        badge.setStyleSheet(
            f"background:{color}; color:#000; border-radius:{badge.height() // 2}px;"
            f" font-weight:700; font-size:{round(side * 0.56)}px;")
        lay.addWidget(badge, 0)
        lay.addSpacing(4)

        time_lbl = QLabel(time_str)
        time_lbl.setObjectName("mark_time")
        if kind == "measurement":
            time_lbl.setStyleSheet(
                f"color:{readable_on(str(tk['view']), color, 4.5)};")
        time_lbl.setToolTip(tooltip)
        time_lbl.setMinimumWidth(56)
        lay.addWidget(time_lbl, 0)

        # Plain text that gets a frame under the mouse and while it is edited.
        edit = QLineEdit(text)
        edit.setObjectName("mark_label")
        edit.setCursorPosition(0)   # a long name shows its beginning
        edit.setPlaceholderText("label…")
        edit.setFrame(False)
        edit.editingFinished.connect(self._on_edit_finished)
        lay.addWidget(edit, 1)
        self._edit = edit

        del_btn = _row_close_button("Delete mark")
        del_btn.clicked.connect(lambda: self.deleteRequested.emit(self.kind, self.mark_id))
        lay.addWidget(del_btn, 0)

        self.setCursor(Qt.CursorShape.PointingHandCursor)

    def _on_edit_finished(self) -> None:
        self.labelEdited.emit(self.mark_id, self.kind, self._edit.text().strip())

    def mousePressEvent(self, event) -> None:
        # Clicks on the input/delete button are consumed by those children
        # and never reach here (matches the web row's @click.stop on both).
        if event.button() == Qt.MouseButton.LeftButton:
            self.jumpRequested.emit(self.ns)
        super().mousePressEvent(event)


class _CursorListWidget(QWidget):
    """Vertical per-cursor list for the Marks panel.

    Mirrors the web app's ``CursorPanel`` cursor list: one badge + clickable
    timestamp + delete pill per placed cursor (in slot order), a separator,
    then a ``Δn  value  (freq)`` row for every gap between time-sorted
    neighbours.  Shows a hint line while no cursor is placed.
    """

    jumpRequested   = Signal(object)   # ns (more than Qt's 32-bit int holds)
    deleteRequested = Signal(object)   # ns

    def __init__(self, parent=None):
        super().__init__(parent)
        self._lay = QVBoxLayout(self)
        self._lay.setContentsMargins(0, 0, 0, 4)
        self._lay.setSpacing(4)
        self._empty = QLabel("Click the timeline to place cursors")
        self._empty.setObjectName("marks_empty_hint")
        self._empty.setWordWrap(True)
        self._lay.addWidget(self._empty)
        self._rows: list = []

    def _clear_rows(self) -> None:
        for w in self._rows:
            w.setParent(None)
            w.deleteLater()
        self._rows.clear()

    def rebuild(self, times: list, trace, *, decimals: int = 3,
                is_dark: bool = True, ui_font_size: int | None = None) -> None:
        self._clear_rows()
        placed = [(i, t) for i, t in enumerate(times or []) if t is not None]
        if not placed or trace is None:
            self._empty.setVisible(True)
            return
        self._empty.setVisible(False)
        ts = trace.time_scale
        colors = _cursor_colors(is_dark)
        small = max(UI_TEXT_MIN_PX, round(_ui_font_px() * 0.92))

        # One row per cursor, slot order (web CursorPanel iterates `cursors`):
        #   [Cn chip]  timestamp .......................................  [×]
        # Same chip + delete idiom as the Marks rows (_MarkRowWidget).
        for slot, t in placed:
            color = colors[slot % len(colors)]
            row = QWidget()
            rl = QHBoxLayout(row)
            rl.setContentsMargins(0, 2, 0, 2)
            rl.setSpacing(8)

            badge = QLabel(f"C{slot + 1}")
            badge.setMinimumWidth(28)
            badge.setAlignment(Qt.AlignmentFlag.AlignCenter)
            badge.setToolTip(f"C{slot + 1}")
            badge.setStyleSheet(
                f"background:{color}; color:{readable_on(color, '#000000', 4.5)};"
                f" border-radius:{UI_RADIUS_SM}px; font-weight:700;"
                f" font-size:{small}px; padding:2px 6px;")
            rl.addWidget(badge, 0)

            time_btn = QPushButton(_format_time_web(t, ts, decimals=decimals))
            time_btn.setObjectName("cursor_time")
            time_btn.setFlat(True)
            time_btn.setCursor(Qt.CursorShape.PointingHandCursor)
            time_btn.setToolTip("Jump to cursor")
            time_btn.clicked.connect(
                lambda _checked=False, ns=t: self.jumpRequested.emit(ns))
            rl.addWidget(time_btn, 1)

            del_btn = _row_close_button("Remove cursor")
            del_btn.clicked.connect(
                lambda _checked=False, ns=t: self.deleteRequested.emit(ns))
            rl.addWidget(del_btn, 0)

            self._lay.addWidget(row)
            self._rows.append(row)

        # Δ rows between consecutive time-sorted cursors (web delta rows).
        sorted_t = sorted(t for _, t in placed)
        if len(sorted_t) >= 2:
            sep = QFrame()
            sep.setObjectName("marks_divider")
            self._lay.addWidget(sep)
            self._rows.append(sep)
            for i in range(1, len(sorted_t)):
                d = sorted_t[i] - sorted_t[i - 1]
                freq = _cursor_delta_frequency(d, ts)
                row = QWidget()
                rl = QHBoxLayout(row)
                rl.setContentsMargins(0, 0, 0, 0)
                rl.setSpacing(6)
                lbl = QLabel(f"Δ{i}")
                lbl.setStyleSheet(f"color:{ui_theme_tokens(is_dark)['fg_dim']};")
                lbl.setMinimumWidth(30)
                val = QLabel(_format_time_web(d, ts, decimals=decimals))
                frq = QLabel(f"({freq})")
                frq.setStyleSheet(f"color:{ui_theme_tokens(is_dark)['fg_dim']};")
                rl.addWidget(lbl, 0)
                rl.addWidget(val, 0)
                rl.addWidget(frq, 0)
                rl.addStretch(1)
                self._lay.addWidget(row)
                self._rows.append(row)


def _dialog_guard(fn):
    """Decorator: prevents a dialog-opening method from being entered while it
    is already running (e.g. due to spurious double-trigger on Linux/X11).
    The guard is held for the entire duration of the modal call via try/finally,
    so any re-entrant invocation that arrives while the dialog is open is
    silently dropped.
    """
    _attr = '_dguard_' + fn.__name__

    def _wrapper(self, *args, **kwargs):
        if getattr(self, _attr, False):
            return
        setattr(self, _attr, True)
        try:
            return fn(self, *args, **kwargs)
        finally:
            setattr(self, _attr, False)

    _wrapper.__name__ = fn.__name__
    _wrapper.__doc__  = fn.__doc__
    return _wrapper

def _new_fusion_base_style() -> QStyle:
    """Return a Fusion style for macOS tab-bar proxy styling.

    Each QProxyStyle must own a distinct base style; reusing one Fusion instance
    across multiple proxies deletes the shared C++ object after the first proxy
    is constructed.
    """
    return QStyleFactory.create("Fusion") or QApplication.style()

class _LeftTabStyle(QProxyStyle):
    """Force left tab-bar alignment (ignored by the macOS native QStyle)."""

    def __init__(self, base: Optional[QStyle] = None) -> None:
        if base is None:
            base = _new_fusion_base_style()
        super().__init__(base)
        self._base_style = base

    def styleHint(self, hint, option=None, widget=None, returnData=None):  # noqa: N802
        if hint == QStyle.StyleHint.SH_TabBar_Alignment:
            return int(Qt.AlignmentFlag.AlignLeft)
        return super().styleHint(hint, option, widget, returnData)

class _StretchTabWidget(QTabWidget):
    """Tab bar spans the widget so strip chrome is continuous (no leftover hole)."""

    def resizeEvent(self, event) -> None:  # noqa: N802
        super().resizeEvent(event)
        self._sync_tab_bar_width()

    def showEvent(self, event) -> None:  # noqa: N802
        super().showEvent(event)
        self._sync_tab_bar_width()

    def event(self, event) -> bool:  # noqa: N802
        handled = super().event(event)
        et = event.type()
        if et in (QEvent.Type.LayoutRequest, QEvent.Type.ShowToParent):
            self._sync_tab_bar_width()
        return handled

    def _sync_tab_bar_width(self) -> None:
        tb = self.tabBar()
        if tb is None:
            return
        w = max(1, self.width())
        if tb.width() != w:
            tb.setFixedWidth(w)


class _ThemedTabBar(QTabBar):
    """Fusion-aligned tab bar.

    *expanding=False* keeps file tabs compact (browser-style).
    *expanding=True* shares the strip equally (web ``.panel-tab { flex: 1 }``),
    so hiding View → Show … tabs does not leave a leftover hole.
    """

    def __init__(self, parent: Optional[QWidget] = None, *,
                 expanding: bool = False) -> None:
        super().__init__(parent)
        self._expanding = bool(expanding)
        self.setExpanding(self._expanding)
        self.setDocumentMode(False)
        self.setUsesScrollButtons(False)
        self.setDrawBase(True)
        if sys.platform == "darwin":
            self.setStyle(_LeftTabStyle())

    def showEvent(self, event) -> None:  # noqa: N802
        super().showEvent(event)
        self.setExpanding(self._expanding)


class _LeftAlignedTabBar(_ThemedTabBar):
    """Trace-file tabs: left-aligned, do not stretch across the timeline."""

    def __init__(self, parent: Optional[QWidget] = None) -> None:
        super().__init__(parent, expanding=False)

    def tabLayoutChange(self) -> None:  # noqa: N802
        super().tabLayoutChange()
        for index in range(self.count()):
            for side in (QTabBar.ButtonPosition.LeftSide, QTabBar.ButtonPosition.RightSide):
                btn = self.tabButton(index, side)
                if btn is not None:
                    btn.installEventFilter(self)
                    self._level_with_text(btn)

    def eventFilter(self, obj, event) -> bool:  # noqa: N802
        if event.type() == QEvent.Type.Move:
            self._level_with_text(obj)
        return False

    def _level_with_text(self, btn: QWidget) -> None:
        """Qt puts the close button in the middle of the tab and of the 4px
        above it, which is too high."""
        y = (self.height() + 6 - btn.height()) // 2
        if btn.y() != y:
            btn.move(btn.x(), y)

class _TimelinePane(QWidget):
    """Task timeline + dedicated time scrollbar row (below the canvas, above CPU split)."""

    def __init__(self, view: "TimelineView", parent: Optional[QWidget] = None) -> None:
        super().__init__(parent)
        self.view = view
        self.time_scroll = QScrollBar(Qt.Orientation.Horizontal, self)
        self.time_scroll.hide()
        lay = QVBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, TIMELINE_SPLITTER_GAP)
        lay.setSpacing(0)
        lay.addWidget(view, 1)
        lay.addWidget(self.time_scroll, 0)
        view.attach_time_scroll_bar(self.time_scroll)

class _SeamStrip(QWidget):
    """The strip between two parts of the window that can be dragged: a thin
    line with a short grip in the middle."""

    def enterEvent(self, event) -> None:  # noqa: N802
        self.update()
        super().enterEvent(event)

    def leaveEvent(self, event) -> None:  # noqa: N802
        self.update()
        super().leaveEvent(event)

    def paintEvent(self, _event) -> None:  # noqa: N802
        c = _palette_ui_tokens()
        hot = self.underMouse()
        w, h = self.width(), self.height()
        p = QPainter(self)
        p.fillRect(self.rect(), QColor(str(c["workspace"])))
        p.fillRect(0, h // 2, w, 1, QColor(str(c["accent" if hot else "divider"])))
        p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QColor(str(c["accent" if hot else "control_border"])))
        p.drawRoundedRect(QRectF((w - 36) / 2, h // 2 - 1, 36, 3), 1.5, 1.5)
        p.end()


class _CpuLoadStack(QWidget):
    """Timeline fills the pane; CPU load overlays the bottom.

    Show/hide never changes the timeline widget geometry, so QGraphicsView does
    not rebuild or repaint on Load toggle (the desktop cost vs the web ``v-if``).

    The overlay stops short of the task-axis scrollbar (right edge in the default
    horizontal layout) so the thumb stays visible when scrolled into the overlay
    band. Scene orth padding (``_nav_bottom_inset``) still lets last rows clear
    the strip.
    """

    splitterMoved = Signal(int, int)  # pos, index — QSplitter-compatible

    def __init__(
        self,
        timeline_pane: QWidget,
        cpu_scroll: QWidget,
        parent: Optional[QWidget] = None,
    ) -> None:
        super().__init__(parent)
        self._timeline = timeline_pane
        self._cpu = cpu_scroll
        self._handle = _SeamStrip(self)
        self._handle.setObjectName("cpu_load_handle")
        self._handle.setCursor(Qt.CursorShape.SplitVCursor)
        self._handle_h = 7
        self._cpu_h = CPU_LOAD_ROW_H
        self._cpu_visible = True
        self._dragging = False
        self._drag_global_y = 0
        self._drag_h0 = 0
        self._timeline.setParent(self)
        self._cpu.setParent(self)
        self._handle.setParent(self)
        self._handle.installEventFilter(self)

    def handle(self, index: int = 1) -> QWidget:  # noqa: ARG002
        return self._handle

    def handleWidth(self) -> int:
        return self._handle_h

    def setSizes(self, sizes: List[int]) -> None:
        if len(sizes) >= 2 and sizes[1] > 0:
            self._cpu_h = int(sizes[1])
        self._reposition()

    def sizes(self) -> List[int]:
        h = max(self.height(), 0)
        if not self._cpu_visible:
            return [h, 0]
        cpu_h = self._cpu.height() if self._cpu.isVisible() else max(self._cpu_h, 0)
        return [max(0, h - cpu_h - self._handle_h), cpu_h]

    def set_cpu_visible(self, visible: bool) -> None:
        """Show or hide the CPU overlay without resizing the timeline."""
        visible = bool(visible)
        if self._cpu_visible == visible:
            if visible:
                self._reposition()
            return
        self._cpu_visible = visible
        self._reposition()

    def cpu_visible(self) -> bool:
        return self._cpu_visible

    def resizeEvent(self, event) -> None:  # noqa: N802
        super().resizeEvent(event)
        self._reposition()

    def _orth_vbar_gutter_px(self) -> int:
        """Right inset so the task-axis vertical scrollbar is not covered.

        Default (horizontal) layout scrolls tasks with the view's vertical bar.
        Leave that strip clear; the timeline keeps full width underneath.
        """
        view = getattr(self._timeline, "view", None)
        if view is None:
            return 0
        scene = getattr(view, "_scene", None)
        if scene is not None and not getattr(scene, "_horizontal", True):
            # Vertical time axis: orth scroll is the bottom horizontal bar —
            # a right inset would not help; keep full-width overlay.
            return 0
        bar = view.verticalScrollBar()
        if bar is None:
            return 0
        # Prefer geometry in stack coords (includes view frame / layout offsets).
        if bar.isVisible() and bar.width() > 0 and self.width() > 0:
            bar_left = bar.mapTo(self, QPoint(0, 0)).x()
            return max(0, self.width() - bar_left)
        hint = bar.sizeHint().width()
        return max(0, int(hint))

    def _timeline_horizontal(self) -> bool:
        view = getattr(self._timeline, "view", None)
        return bool(getattr(getattr(view, "_scene", None), "_horizontal", True))

    def _reposition(self) -> None:
        w = max(self.width(), 0)
        h = max(self.height(), 0)
        # The timeline fills the stack in the horizontal layout, so toggling the
        # overlay does not move it.  In the vertical layout time runs down the
        # screen; there it ends above the overlay, or the end stays hidden.
        if not self._cpu_visible or h <= 0 or w <= 0:
            self._timeline.setGeometry(0, 0, w, h)
            self._handle.hide()
            self._cpu.hide()
            self._sync_nav_bottom_inset(0)
            return
        max_cpu = max(40, h - 100 - self._handle_h)
        cpu_h = max(
            _CpuLoadScrollArea._MIN_PANE_H,
            min(int(self._cpu_h),
                _cpu_load_cap_for(getattr(self._cpu, "widget", lambda: None)()),
                max_cpu),
        )
        self._cpu_h = cpu_h
        y_handle = h - cpu_h - self._handle_h
        self._timeline.setGeometry(0, 0, w, h if self._timeline_horizontal() else y_handle)
        # Keep the orth vertical scrollbar track clear of the overlay.
        overlay_w = max(0, w - self._orth_vbar_gutter_px())
        self._handle.setGeometry(0, y_handle, overlay_w, self._handle_h)
        self._cpu.setGeometry(0, y_handle + self._handle_h, overlay_w, cpu_h)
        self._handle.show()
        self._cpu.show()
        self._handle.raise_()
        self._cpu.raise_()
        # Navigator is a child of TimelineView; lift it above this overlay.
        self._sync_nav_bottom_inset_from_handle(y_handle)

    def _sync_nav_bottom_inset(self, inset: int) -> None:
        view = getattr(self._timeline, "view", None)
        if view is not None and hasattr(view, "set_nav_bottom_inset"):
            view.set_nav_bottom_inset(inset)

    def _sync_nav_bottom_inset_from_handle(self, y_handle: int) -> None:
        """Pixels of TimelineView covered by the CPU overlay / splitter handle."""
        view = getattr(self._timeline, "view", None)
        if view is None or not hasattr(view, "set_nav_bottom_inset"):
            return
        view_bottom = view.mapTo(self, QPoint(0, view.height())).y()
        # Keep a small gap so the popup sits clearly above the handle.
        inset = max(0, view_bottom - y_handle)
        view.set_nav_bottom_inset(inset)

    def eventFilter(self, obj, event) -> bool:  # noqa: N802
        if obj is not self._handle:
            return super().eventFilter(obj, event)
        et = event.type()
        if et == QEvent.Type.MouseButtonPress:
            if event.button() == Qt.MouseButton.LeftButton:
                self._dragging = True
                gp = event.globalPosition().toPoint()
                self._drag_global_y = gp.y()
                self._drag_h0 = self.sizes()[1] if self._cpu_visible else self._cpu_h
            return False
        if et == QEvent.Type.MouseMove and self._dragging:
            gp = event.globalPosition().toPoint()
            dy = gp.y() - self._drag_global_y
            # Handle sits above the CPU pane: drag up → taller CPU, down → shorter.
            self._cpu_h = self._drag_h0 - dy
            self._reposition()
            self.splitterMoved.emit(self._handle.y(), 1)
            return False
        if et == QEvent.Type.MouseButtonRelease:
            self._dragging = False
            return False
        return False

class _CpuSplitterHandleFilter(QObject):
    """Mark CPU-load splitter drags so layout/rebuild stays deferred until release."""

    def __init__(self, handle: QWidget, win: "MainWindow") -> None:
        super().__init__(handle)
        self._win = win

    def eventFilter(self, obj, event) -> bool:  # noqa: N802
        if event.type() == QEvent.Type.MouseButtonPress:
            self._win._cpu_splitter_user_drag = True
            self._win._cpu_splitter_resizing = True
            self._win._cpu_splitter_drag_timer.stop()
        elif event.type() == QEvent.Type.MouseButtonRelease:
            self._win._cpu_splitter_user_drag = False
            self._win._cpu_splitter_drag_timer.start()
        return False

class _TraceTab:
    """One open trace file: timeline widgets + TraceTabViewModel document state."""

    __slots__ = (
        "vm", "view", "cpu_load_graph", "cpu_load_scroll", "cpu_splitter",
        "_timeline_pane", "_stats_built", "_investigation", "_notebook_history",
        "_question_draft", "evidence_history", "heatmap_view_snapshot",
    )

    def __init__(self, path: str, trace: "BtfTrace", win: "MainWindow") -> None:
        self.vm = TraceTabViewModel(path, trace, win)

        self.view = TimelineView(win)
        win._wire_timeline_view(self.view)

        self.cpu_load_graph = _CpuLoadGraph(self.view)
        self.cpu_load_graph.set_dark(win._is_dark)
        win._wire_cpu_load_graph(self.view, self.cpu_load_graph)

        self.cpu_load_scroll = _CpuLoadScrollArea()
        win._setup_cpu_load_scroll(self.cpu_load_scroll, self.cpu_load_graph)

        self._timeline_pane = _TimelinePane(self.view)
        self.cpu_splitter = _CpuLoadStack(self._timeline_pane, self.cpu_load_scroll)
        self.cpu_splitter.setSizes([600, CPU_LOAD_ROW_H])
        self.cpu_splitter.splitterMoved.connect(win._on_cpu_splitter_moved)
        self.view.orientation_changed.connect(self.cpu_splitter._reposition)
        handle = self.cpu_splitter.handle(1)
        if handle is not None:
            filt = _CpuSplitterHandleFilter(handle, win)
            handle.installEventFilter(filt)
            win._cpu_splitter_handle_filters.append(filt)
        if not win._show_cpu_load:
            self.cpu_splitter.set_cpu_visible(False)
        self._stats_built = False
        self._investigation = None
        self._notebook_history = None
        # Typed in the notebook but not saved when it was closed.
        self._question_draft: Optional[str] = None
        self.evidence_history = empty_evidence_history()
        # Zoom, position and cursors from before the Migration Filter.
        self.heatmap_view_snapshot: Optional[dict] = None

    @property
    def path(self) -> str:
        return self.vm.path

    @property
    def trace(self) -> Optional["BtfTrace"]:
        return self.vm.trace

    @property
    def bookmarks(self) -> List[TraceBookmark]:
        return self.vm.bookmarks

    @bookmarks.setter
    def bookmarks(self, value: List[TraceBookmark]) -> None:
        self.vm.bookmarks = value

    @property
    def annotations(self) -> List[TraceAnnotation]:
        return self.vm.annotations

    @annotations.setter
    def annotations(self, value: List[TraceAnnotation]) -> None:
        self.vm.annotations = value

    @property
    def measurements(self) -> List[TraceMeasurement]:
        return self.vm.measurements

    @measurements.setter
    def measurements(self, value: List[TraceMeasurement]) -> None:
        self.vm.measurements = value

    @property
    def mark_next_id(self) -> int:
        return self.vm.mark_next_id

    @mark_next_id.setter
    def mark_next_id(self, value: int) -> None:
        self.vm.mark_next_id = value

    @property
    def find_hits(self) -> List[int]:
        return self.vm.find_hits

    @find_hits.setter
    def find_hits(self, value: List[int]) -> None:
        self.vm.find_hits = value

    @property
    def find_hit_idx(self) -> int:
        return self.vm.find_hit_idx

    @find_hit_idx.setter
    def find_hit_idx(self, value: int) -> None:
        self.vm.find_hit_idx = value

    @property
    def find_marker_ns(self) -> Optional[int]:
        return self.vm.find_marker_ns

    @find_marker_ns.setter
    def find_marker_ns(self, value: Optional[int]) -> None:
        self.vm.find_marker_ns = value

    @property
    def undo_stack(self) -> list:
        return self.vm.undo_stack

    @undo_stack.setter
    def undo_stack(self, value: list) -> None:
        self.vm.undo_stack = value

    @property
    def redo_stack(self) -> list:
        return self.vm.redo_stack

    @redo_stack.setter
    def redo_stack(self, value: list) -> None:
        self.vm.redo_stack = value

    @property
    def plot_mk(self) -> Optional[str]:
        return self.vm.plot_mk

    @plot_mk.setter
    def plot_mk(self, value: Optional[str]) -> None:
        self.vm.plot_mk = value

    @property
    def plot_kind(self) -> Optional[str]:
        return self.vm.plot_kind

    @plot_kind.setter
    def plot_kind(self, value: Optional[str]) -> None:
        self.vm.plot_kind = value

    @property
    def plot_preemptor(self) -> Optional[str]:
        return self.vm.plot_preemptor

    @plot_preemptor.setter
    def plot_preemptor(self, value: Optional[str]) -> None:
        self.vm.plot_preemptor = value

    @property
    def plot_open(self) -> bool:
        return self.vm.plot_open

    @plot_open.setter
    def plot_open(self, value: bool) -> None:
        self.vm.plot_open = value

    @property
    def plot_interval_id(self) -> Optional[str]:
        return self.vm.plot_interval_id

    @plot_interval_id.setter
    def plot_interval_id(self, value: Optional[str]) -> None:
        self.vm.plot_interval_id = value

class _NotebookBookmarkRow(QWidget):
    """Inline-editable bookmark row — mirror of the web ``.nb-item``:
    title field + type combo + remove, a note field, and reference chips."""

    def __init__(self, bm: dict, *, fmt, broken_ref_idx, on_change, on_remove,
                 on_ref_click, status_text="", parent=None) -> None:
        super().__init__(parent)
        self._bid = str(bm.get("id") or "")
        self._on_change = on_change
        self._building = True

        outer = QVBoxLayout(self)
        outer.setContentsMargins(10, 10, 10, 10)
        outer.setSpacing(8)
        self.setObjectName("nb_item")
        self.setProperty("broken", bool(broken_ref_idx))

        top = QHBoxLayout()
        top.setSpacing(8)
        self._title = QLineEdit(str(bm.get("title") or ""))
        self._title.editingFinished.connect(self._emit_title)
        self._type = QComboBox()
        for t in BOOKMARK_TYPES:
            self._type.addItem(BOOKMARK_TYPE_LABELS[t], t)
        idx = self._type.findData(bm.get("type"))
        if idx >= 0:
            self._type.setCurrentIndex(idx)
        self._type.activated.connect(self._emit_type)
        self._type.setFixedWidth(150)
        rm = QToolButton()
        rm.setText("🗑")
        rm.setToolTip("Remove bookmark")
        rm.setAutoRaise(True)
        rm.setCursor(Qt.CursorShape.PointingHandCursor)
        rm.clicked.connect(lambda: on_remove(self._bid))
        top.addWidget(self._title, 1)
        if status_text:
            _st = QLabel(str(status_text))
            _st.setObjectName("nb_chip")
            top.addWidget(_st)
        top.addWidget(self._type)
        top.addWidget(rm)
        outer.addLayout(top)

        self._note = QPlainTextEdit(str(bm.get("note") or ""))
        self._note.setPlaceholderText("Note")
        self._note.setFixedHeight(46)
        self._note.focusOutEvent = _wrap_focus_out(
            self._note.focusOutEvent, self._emit_note)
        outer.addWidget(self._note)

        refs = bm.get("refs") or []
        if refs:
            chips = QHBoxLayout()
            chips.setSpacing(6)
            for i, r in enumerate(refs):
                c = QToolButton()
                c.setText(_ref_chip_label(r, fmt))
                c.setToolTip(str(r.get("label") or _ref_chip_label(r, fmt)))
                c.setProperty("brokenChip", i in (broken_ref_idx or set()))
                c.setCursor(Qt.CursorShape.PointingHandCursor)
                c.setObjectName("nb_ref_chip")
                c.clicked.connect(lambda _=False, ref=r: on_ref_click(ref))
                chips.addWidget(c)
            chips.addStretch(1)
            outer.addLayout(chips)

        self._building = False

    def _emit_title(self) -> None:
        if not self._building:
            self._on_change(self._bid, {"title": self._title.text()})

    def _emit_type(self, *_a) -> None:
        if not self._building:
            self._on_change(self._bid, {"type": self._type.currentData()})

    def _emit_note(self) -> None:
        if not self._building:
            self._on_change(self._bid, {"note": self._note.toPlainText()})


def _ref_chip_label(r: dict, fmt) -> str:
    kind = str(r.get("kind") or "")
    if kind == "finding":
        return f"finding: {r.get('rule_id') or r.get('label') or '?'}"
    if kind == "metric":
        return f"metric: {r.get('metric') or r.get('label') or '?'}"
    if kind == "entity":
        return f"entity: {r.get('entity') or r.get('label') or '?'}"
    if kind == "range" and isinstance(r.get("range"), dict):
        return f"range {fmt(r['range']['start'])}–{fmt(r['range']['end'])}"
    if kind == "evidence":
        return f"evidence @ {fmt(r['time'])}" if r.get("time") is not None else "evidence"
    return kind or "ref"


def _wrap_focus_out(orig, cb):
    def _handler(event):
        orig(event)
        cb()
    return _handler


class _PaneHost:
    """Thin adapter the six ``_build_<section>`` methods write into — the right
    detail pane of the Notebook's master/detail layout (Analysis-Findings
    style). ``add`` / ``add_layout`` append to the pane's ``QVBoxLayout``."""

    def __init__(self, lay) -> None:
        self._lay = lay

    def add(self, w) -> None:
        self._lay.addWidget(w)

    def add_layout(self, lay) -> None:
        self._lay.addLayout(lay)


def _clear_qlayout(lay) -> None:
    while lay.count():
        it = lay.takeAt(0)
        w = it.widget()
        if w is not None:
            # Hide immediately — deleteLater() alone leaves the widget
            # visually in place (still parented, still at its old geometry)
            # until the event loop gets around to destroying it, which can
            # paint a stale frame on the very next repaint/grab.
            w.hide()
            w.deleteLater()
        elif it.layout() is not None:
            _clear_qlayout(it.layout())


class _EvidenceCard(QFrame):
    """§8 structured evidence card — provenance badge, source/author chips,
    stale banner, reorder ↑/↓, remove, editable title + explanation, and
    navigation buttons (Jump to evidence / Open source Statistics section).

    Source data on a measured card is read-only; only the explanation (note)
    and title are editable.
    """

    def __init__(self, item: dict, *, fmt, first: bool, last: bool,
                 on_title, on_note, on_remove, on_move, on_jump, on_open_stats,
                 restore_plan=None, on_restore_scope=None,
                 broken: bool = False, parent=None):
        super().__init__(parent)
        self.setObjectName("nb_card")
        card = item.get("card") if isinstance(item.get("card"), dict) else {}
        kind = str(item.get("kind") or "")
        measured = kind == "measured"
        self.setProperty("measured", measured)
        self.setProperty("stale", bool(item.get("stale")))
        self.setProperty("broken", bool(broken))
        bid = str(item.get("bookmark_id") or "")
        self._building = True

        lay = QVBoxLayout(self)
        lay.setContentsMargins(10, 10, 10, 10)
        lay.setSpacing(6)

        top = QHBoxLayout()
        top.setSpacing(6)
        badge = QLabel(EVIDENCE_KIND_LABELS.get(kind, EVIDENCE_KIND_LABELS[""]))
        badge.setObjectName("nb_badge")
        badge.setProperty("kind", kind or "note")
        top.addWidget(badge)
        src = card.get("source") or (
            "Contradicting" if item.get("role") == "contradicting"
            else "Supporting" if item.get("role") == "supporting"
            else "Observation")
        src_chip = QLabel(str(src))
        src_chip.setObjectName("nb_chip")
        top.addWidget(src_chip)
        author = str(card.get("author") or "user")
        author_lbl = {"ai": "AI", "btfviewer": "BTFViewer"}.get(author, "User")
        au_chip = QLabel(author_lbl)
        au_chip.setObjectName("nb_chip")
        top.addWidget(au_chip)
        if item.get("stale"):
            st = QLabel("⚠ stale")
            st.setObjectName("nb_stale")
            top.addWidget(st)
        top.addStretch(1)
        up = QToolButton()
        up.setText("↑")
        up.setToolTip("Move up")
        up.setAutoRaise(True)
        up.setEnabled(not first)
        up.clicked.connect(lambda: on_move(bid, -1))
        dn = QToolButton()
        dn.setText("↓")
        dn.setToolTip("Move down")
        dn.setAutoRaise(True)
        dn.setEnabled(not last)
        dn.clicked.connect(lambda: on_move(bid, 1))
        rm = QToolButton()
        rm.setText("🗑")
        rm.setToolTip("Remove bookmark")
        rm.setAutoRaise(True)
        rm.setCursor(Qt.CursorShape.PointingHandCursor)
        rm.clicked.connect(lambda: on_remove(bid))
        for b in (up, dn, rm):
            top.addWidget(b)
        lay.addLayout(top)

        self._title = QLineEdit(str(item.get("text") or ""))
        self._title.editingFinished.connect(
            lambda: (not self._building) and on_title(bid, self._title.text()))
        lay.addWidget(self._title)

        self._note = QPlainTextEdit(str(item.get("note") or ""))
        self._note.setPlaceholderText("Explanation (your words)")
        self._note.setFixedHeight(46)
        self._note.focusOutEvent = _wrap_focus_out(
            self._note.focusOutEvent,
            lambda: (not self._building) and on_note(bid, self._note.toPlainText()))
        lay.addWidget(self._note)

        meta_bits = []
        if card.get("task"):
            meta_bits.append(str(card["task"]))
        if card.get("core"):
            meta_bits.append(str(card["core"]))
        if card.get("value") not in (None, ""):
            unit = f" {card['unit']}" if card.get("unit") else ""
            meta_bits.append(f"{card['value']}{unit}")
        if card.get("trace_id"):
            meta_bits.append(f"trace {card['trace_id']}")
        if meta_bits:
            ml = QLabel(" · ".join(meta_bits))
            ml.setObjectName("nb_card_meta")
            lay.addWidget(ml)

        nav = item.get("nav") if isinstance(item.get("nav"), dict) else {}
        if (nav.get("jump") is not None or nav.get("range")
                or nav.get("stats_metric") or restore_plan):
            nrow = QHBoxLayout()
            nrow.setSpacing(6)
            if nav.get("jump") is not None or nav.get("range"):
                jb = QPushButton("Jump to evidence")
                jb.clicked.connect(lambda: on_jump(nav))
                nrow.addWidget(jb)
            if nav.get("stats_metric"):
                sb = QPushButton("Open source Statistics section")
                sb.clicked.connect(lambda: on_open_stats(str(nav["stats_metric"])))
                nrow.addWidget(sb)
            if restore_plan and callable(on_restore_scope):
                rb = QPushButton("Restore evidence scope…")
                rb.setToolTip(
                    "This evidence was measured under a different scope")
                rb.clicked.connect(
                    lambda _c=False, p=restore_plan: on_restore_scope(bid, p))
                nrow.addWidget(rb)
            nrow.addStretch(1)
            lay.addLayout(nrow)

        if measured:
            hint = QLabel(
                "Measured — source values, units, scope and references are "
                "read-only.")
            hint.setWordWrap(True)
            hint.setObjectName("nb_sec_hint")
            lay.addWidget(hint)

        self._building = False


_NB_STEPS = ("question", "evidence", "verify", "conclusion")
_NB_STEP_LABELS = {
    "question": "Question", "evidence": "Evidence",
    "verify": "Verify", "conclusion": "Conclusion",
}
_NB_AI_BUSY_TEXT = "The AI Assistant is still working on the last question."


class _NbStepTab(QWidget):
    """One clickable step-nav tab — numbered circle + label, with a check
    mark once the step has content. Mirrors the web step nav's 4-tab look
    (``.nb-step-nav`` / ``.nb-step``); the current one is a pill."""

    clicked = Signal()

    def __init__(self, number: int, label: str, parent=None) -> None:
        super().__init__(parent)
        self._number = number
        self._text = label
        self._done = False
        self._active = False
        self.setAccessibleName(label)
        self.setCursor(Qt.CursorShape.PointingHandCursor)
        self.setFocusPolicy(Qt.FocusPolicy.TabFocus)
        self.setAttribute(Qt.WidgetAttribute.WA_Hover, True)

    def set_state(self, *, active: bool, done: bool) -> None:
        self._active = active
        self._done = done
        self.update()

    def _face(self, bold: bool = False) -> QFont:
        f = QFont(self.font())
        f.setWeight(QFont.Weight.DemiBold if bold else QFont.Weight.Normal)
        return f

    def sizeHint(self) -> QSize:  # noqa: N802
        fm = QFontMetrics(self._face(True))
        return QSize(6 + 20 + 8 + fm.horizontalAdvance(self._text) + 14, max(32, fm.height() + 14))

    def minimumSizeHint(self) -> QSize:  # noqa: N802
        return self.sizeHint()

    def paintEvent(self, _event) -> None:  # noqa: N802
        c = _palette_ui_tokens(skin=True)
        ink = {k: QColor(str(c[k])) for k in (
            "selected", "on_selected", "accent_ui", "on_accent", "control_border", "fg_dim", "text", "hover", "focus")}
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        r = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        p.setPen(QPen(ink["focus"], 1) if self.hasFocus() else Qt.PenStyle.NoPen)
        p.setBrush(ink["selected"] if self._active else ink["hover"] if self.underMouse() else Qt.BrushStyle.NoBrush)
        p.drawRoundedRect(r, r.height() / 2, r.height() / 2)
        at = QPointF(16, self.height() / 2)
        done = self._done and not self._active
        if self._active or done:
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(ink["accent_ui"] if self._active else ink["selected"])
            p.drawEllipse(at, 10, 10)
        else:
            p.setPen(QPen(ink["control_border"], 1.2))
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.drawEllipse(at, 9.4, 9.4)
        if done:
            p.setPen(QPen(ink["accent_ui"], 1.8, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
            p.drawPolyline(QPolygonF([at + QPointF(x, y) for x, y in ((-4.0, 0.2), (-1.2, 3.0), (4.2, -3.0))]))
        else:
            f = self._face(True)
            f.setPixelSize(12)
            p.setFont(f)
            p.setPen(ink["on_accent"] if self._active else ink["fg_dim"])
            p.drawText(QRectF(at.x() - 10, at.y() - 10, 20, 20), int(Qt.AlignmentFlag.AlignCenter), str(self._number))
        p.setFont(self._face(self._active))
        p.setPen(ink["on_selected"] if self._active else ink["text"] if self._done else ink["fg_dim"])
        p.drawText(QRectF(34, 0, self.width() - 34, self.height()),
                   int(Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter), self._text)
        p.end()

    def mousePressEvent(self, event) -> None:  # noqa: N802
        if event.button() == Qt.MouseButton.LeftButton:
            self.clicked.emit()
        super().mousePressEvent(event)

    def keyPressEvent(self, event) -> None:  # noqa: N802
        if event.key() in (Qt.Key.Key_Space, Qt.Key.Key_Return, Qt.Key.Key_Enter):
            self.clicked.emit()
            return
        super().keyPressEvent(event)


class _NbCard(QFrame):
    """A card of the notebook; one with measured evidence has an accent bar."""

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self.setObjectName("nb_card")
        self._lay = QVBoxLayout(self)
        self._lay.setContentsMargins(14, 12, 14, 12)
        self._lay.setSpacing(8)

    def paintEvent(self, event) -> None:  # noqa: N802
        super().paintEvent(event)
        if not self.property("measured"):
            return
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QColor(str(_palette_ui_tokens()["accent_ui"])))
        p.drawRoundedRect(QRectF(4, 7, 3, self.height() - 14), 1.5, 1.5)
        p.end()


class _NbStatePill(QLabel):
    """The state of the investigation, with a dot before it."""

    def __init__(self, parent=None) -> None:
        super().__init__("", parent)
        self.setObjectName("nb_state")

    def paintEvent(self, event) -> None:  # noqa: N802
        super().paintEvent(event)
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QColor(str(_palette_ui_tokens()["accent_ui"])))
        p.drawEllipse(QPointF(13, self.height() / 2), 3.2, 3.2)
        p.end()


class _InvestigationNotebookDialog(QDialog):
    """Investigation Notebook — the 4-step guided flow **Question -> Evidence
    -> Verify -> Conclusion**, replacing the old six-section master/detail
    editor. Structure and vocabulary mirror the redesigned web
    ``InvestigationNotebookDialog.vue`` exactly:

      header        : title + status pill · [ ... More][X]
      step nav      : Question / Evidence / Verify / Conclusion tabs
      context strip : trace · Scope · Filters · Context details
      working area  : current step's content | AI assistance side card
      footer        : save-state note · Undo/Redo · Back/Next

    Holds a working investigation dict + an undo/redo history; every edit
    calls ``on_change(new_inv)`` (the web ``@update`` flow). ``on_collaborate``
    now additionally receives the step the request was made from, so a reply
    can be shown inline on that same step's AI assistance card rather than
    only in the (separate, panel) AI Assistant.
    """

    def __init__(
        self,
        parent=None,
        *,
        investigation=None,
        history=None,
        question_draft=None,
        findings=None,
        cursor_range=None,
        format_ns=None,
        trace=None,
        trace_name="",
        ai_enabled=False,
        has_second_trace=False,
        ai_panel=None,
        filters="",
        ui_font_size: int = UI_FONT_SIZE,
        on_change=None,
        on_status=None,
        on_ref_jump=None,
        on_open_stats=None,
        on_evidence_package=None,
        on_collaborate=None,
        on_restore_scope=None,
        on_undo_restore_scope=None,
    ) -> None:
        super().__init__(parent)
        self.setWindowTitle("Investigation Notebook")
        self.setModal(False)
        self.resize(1040, 800)
        # Every label/text box below relies on inheriting THIS font — none
        # of them may hardcode a font-size in their own stylesheet (Settings
        # -> UI font size otherwise has no effect on this dialog, reported
        # live). Widgets that need a different size use _scaled_font()
        # instead of a literal px/pt value.
        self._ui_font_size = _clamp_ui_font_px(ui_font_size or UI_FONT_SIZE)
        self.setFont(_application_ui_font(self._ui_font_size))
        self._inv = load_investigation(investigation or new_investigation())
        self._history = history or push_notebook_state(
            empty_notebook_history(), self._inv)
        self._findings = list(findings or [])
        self._cursor_range = cursor_range
        self._trace = trace
        self._fmt = format_ns or (lambda ns: str(int(ns)))
        self._trace_name = str(trace_name or "")
        self._trace_ident = trace_identity(trace, self._trace_name)
        self._ai_enabled = bool(ai_enabled)
        self._has_second_trace = bool(has_second_trace)
        self._ai_panel = ai_panel
        self._on_change = on_change
        self._on_status = on_status
        self._on_ref_jump = on_ref_jump
        self._on_open_stats = on_open_stats
        self._on_evidence_package = on_evidence_package
        self._on_collaborate = on_collaborate
        self._on_restore_scope = on_restore_scope
        self._on_undo_restore_scope = on_undo_restore_scope
        self._filters = str(filters or "")
        # Of the step shown: what saves the text of each field, and the
        # buttons that ask the AI directly.
        self._text_savers: list = []
        self._ask_btns: list = []

        # ---- transient view state (never touches durable investigation
        # data — matches the web dialog's local ``reactive({step, ...})``) ----
        self._step = "question"
        self._selected_evidence_ids: set = set()
        self._expanded_evidence_ids: set = set()
        self._question_editing = (
            question_draft is not None or not self._investigation_has_content())
        # The question as typed but not saved yet; None: not changed.
        self._question_draft: Optional[str] = question_draft
        self._selected_finding_id = ""
        self._last_ai_reply: Optional[Dict[str, str]] = None
        self._context_details_open = False
        # §10 — AI proposal reviewed inline in the right panel (no modal).
        self._ai_proposal: Optional[dict] = None
        self._ai_proposal_selected: set = set()
        self._ai_proposal_confirmed: set = set()
        # One shared "Add evidence" form — matches the web dialog exactly:
        # From Findings / Current measurement / Note are three entry points
        # into the SAME form (openEvidenceForm(kind) just pre-seeds one
        # field), not three different dialogs.
        self._evidence_form_open = False
        self._ev_draft = {
            "type": EVIDENCE_BOOKMARK_TYPES[1], "title": "", "note": "",
            "use_range": False, "finding_rule_id": "",
        }

        if self._ai_panel is not None:
            try:
                self._ai_panel.busy_changed.connect(self._on_ai_state_changed)
                self._ai_panel.status_changed.connect(self._on_ai_state_changed)
            except (AttributeError, RuntimeError):
                pass

        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)

        root.addLayout(self._build_header())
        root.addLayout(self._build_step_nav())
        root.addLayout(self._build_context_strip())
        root.addWidget(_dialog_line())
        root.addWidget(self._build_working_area(), 1)
        root.addWidget(self._build_footer())

        # The colors and shapes are in the app's stylesheet (_app_stylesheet).
        self._render()

    # ---- public API (parity with the web props/emits) ----
    def investigation(self) -> dict:
        return self._inv

    def history(self) -> dict:
        return self._history

    def set_context(self, *, findings=None, cursor_range=None, ai_enabled=None,
                    has_second_trace=None):
        old_range, self._cursor_range = self._cursor_range, cursor_range
        old = (self._findings, self._ai_enabled, self._has_second_trace)
        if findings is not None:
            self._findings = list(findings)
        if ai_enabled is not None:
            self._ai_enabled = bool(ai_enabled)
        if has_second_trace is not None:
            self._has_second_trace = bool(has_second_trace)
        if old == (self._findings, self._ai_enabled, self._has_second_trace):
            # Only the Evidence step shows the cursor range.
            if old_range != cursor_range and self._step == "evidence":
                self._save_texts()
                self._render_step_body()
            return
        self._save_texts()
        self._render()

    def set_filters(self, label) -> None:
        """The filters active in the trace (None or "": none)."""
        self._filters = str(label or "")
        self._show_filters()

    def question_draft(self) -> Optional[str]:
        """The question that was typed but not saved (None: not changed)."""
        return self._question_draft

    def keyPressEvent(self, event) -> None:  # noqa: N802
        # Enter ends a text in one line; the dialog would also click its
        # default button, which leads to the next step.
        if (event.key() in (Qt.Key.Key_Return, Qt.Key.Key_Enter)
                and isinstance(self.focusWidget(), QLineEdit)):
            event.accept()
            return
        super().keyPressEvent(event)

    def done(self, result: int) -> None:
        self._save_texts()
        super().done(result)

    def apply_proposal_result(self, inv: dict) -> None:
        """§10 — the parent applied an accepted AI proposal; adopt the result
        as one undo step and re-render."""
        self._commit(load_investigation(inv))

    def set_last_ai_reply(self, step: str, text: str) -> None:
        """Show ``text`` inline on ``step``'s AI assistance card — the fix for
        "I don't see any changes... do I need to close the notebook": the
        chat bubble itself lives in the AI Assistant panel, which this
        full-screen dialog covers."""
        self._last_ai_reply = {"step": str(step or ""), "text": str(text or "")}
        self._render_ai_side()

    # ---- helpers ----
    def _investigation_has_content(self) -> bool:
        inv = self._inv
        return bool(
            (inv.get("bookmarks") or [])
            or self._question_recorded()
            or str(inv.get("conclusion") or "").strip()
            or (inv.get("unresolved_questions") or [])
        )

    def _question_recorded(self) -> bool:
        """A new notebook is named after its trace (``_ensure_investigation``);
        any other title is a question that the user has recorded."""
        title = str(self._inv.get("title") or "").strip()
        ident = self._inv.get("trace_identity") or {}
        return bool(title) and title not in (
            self._trace_name.strip(), str(ident.get("file") or "").strip())

    def _saved_question(self) -> str:
        """What the question field starts with."""
        return (str(self._inv.get("title") or "")
                if self._investigation_has_content() else "")

    def _scaled_font(self, factor: float = 1.0, *, bold: bool = False) -> "QFont":
        """This dialog's own font, *factor* times the base Settings -> UI font
        size — the only correct way to give a widget a different size here (a
        literal ``font-size:`` in a stylesheet is fixed forever and ignores
        that setting)."""
        f = _application_ui_font(max(UI_TEXT_MIN_PX, round(self._ui_font_size * factor)))
        if bold:
            f.setWeight(QFont.Weight.DemiBold)
        return f

    def _h2(self, text: str) -> QLabel:
        lbl = QLabel(text)
        lbl.setObjectName("nb_heading")
        lbl.setFont(self._scaled_font(1.15, bold=True))
        return lbl

    def _caption(self, text: str) -> QLabel:
        lbl = QLabel(text)
        f = self._scaled_font(0.85, bold=True)
        f.setLetterSpacing(QFont.SpacingType.AbsoluteSpacing, 0.6)
        lbl.setObjectName("nb_caption")
        lbl.setFont(f)
        lbl.setProperty("tone", "dim")
        return lbl

    def _box_height(self, lines: int) -> int:
        """Height of a text box for so many lines."""
        return QFontMetrics(self._scaled_font()).lineSpacing() * lines + 16

    def _finding_options(self):
        seen, out = set(), []
        for f in self._findings:
            rid = str(f.get("rule_id") or f.get("id") or "").strip()
            if not rid or rid in seen:
                continue
            seen.add(rid)
            out.append((rid, f, f"{f.get('severity', 'info')} · {f.get('title', rid)}"))
        return out

    def _status(self, msg: str) -> None:
        if callable(self._on_status):
            self._on_status(msg)

    def _broken(self) -> dict:
        return detect_broken_references(
            self._inv, trace=self._trace,
            known_rule_ids=[rid for rid, _f, _l in self._finding_options()],
            current_identity=self._trace_ident)

    def _sections(self) -> Dict[str, dict]:
        return {s["id"]: s for s in investigation_sections(self._inv, broken=self._broken())}

    def _commit(self, new_inv: dict, *, rebuild: bool = True) -> None:
        self._inv = load_investigation(new_inv)
        self._history = push_notebook_state(self._history, self._inv)
        if callable(self._on_change):
            self._on_change(self._inv)
        if rebuild:
            self._render()
        else:
            self._render_frame()

    def _commit_text(self, new_inv: dict) -> None:
        """Take the text of a field that lost the focus.

        The step stays as it is: a new one would delete the button or the
        field that was just clicked.
        """
        if load_investigation(new_inv) != self._inv:
            self._commit(new_inv, rebuild=False)

    def _text_saver(self, text, save):
        """A callback that saves a field: ``save(text())``, but only if the
        text was changed since the field was made or saved."""
        saved = [text()]

        def run() -> None:
            now = text()
            if now != saved[0]:
                saved[0] = now
                save(now)
        self._text_savers.append(run)
        return run

    def _save_texts(self) -> None:
        """Save what is being typed. Not every control that is clicked takes
        the focus from the field."""
        for run in list(self._text_savers):
            run()

    def _bm_label(self, bid: str) -> str:
        for b in self._inv.get("bookmarks", []):
            if str(b.get("id")) == bid:
                return f"{BOOKMARK_TYPE_LABELS.get(b.get('type'), b.get('type'))}: {b.get('title')}"
        return bid

    def _cursor_range_dict(self) -> Optional[dict]:
        if not self._cursor_range:
            return None
        lo, hi = self._cursor_range
        return {"start": int(lo), "end": int(hi)}

    # ---- AI request-state bridge (mirrors web aiPanelRequestState) ----
    def _ai_status(self) -> Dict[str, Any]:
        if self._ai_panel is not None and hasattr(self._ai_panel, "request_status"):
            try:
                return self._ai_panel.request_status()
            except RuntimeError:
                pass
        return {"busy": False, "status": ""}

    def _on_ai_state_changed(self, *_a) -> None:
        # Only the AI-assistance side card depends on live busy/status —
        # avoid rebuilding the whole step body on every status tick.
        self._render_ai_side()
        self._sync_ask_buttons()

    def _sync_ask_buttons(self) -> None:
        busy = bool(self._ai_status().get("busy"))
        for btn in self._ask_btns:
            btn.setEnabled(self._ai_enabled and not busy)
            btn.setToolTip(_NB_AI_BUSY_TEXT if busy else "")

    def _cancel_ai_request(self) -> None:
        if self._ai_panel is not None and hasattr(self._ai_panel, "cancel_request"):
            try:
                self._ai_panel.cancel_request()
            except RuntimeError:
                pass

    def _collaborate(self, action_id: str, *, selected_evidence_ids=None) -> None:
        if not callable(self._on_collaborate):
            return
        reason = nb_ai_action_reason(
            action_id, self._inv, ai_enabled=self._ai_enabled,
            has_second_trace=self._has_second_trace)
        if not reason and self._ai_status().get("busy"):
            reason = _NB_AI_BUSY_TEXT  # the panel would drop the question
        if reason:
            self._status(reason)
            return
        inv = self._inv
        if action_id == "refine_question" and (self._question_draft or "").strip():
            inv = {**inv, "title": self._question_draft.strip()}
        ctx = collaborate_context(
            inv, action=action_id, findings=self._findings,
            selected_evidence_ids=list(selected_evidence_ids or []))
        self._on_collaborate(action_id, ctx, self._step)

    def _ask_ai_about(self, prompt: str) -> None:
        """A quick, targeted question about one card — bypasses the
        collaborate/proposal machinery entirely (mirrors the web
        ``query-ai`` -> ``queryAnalysisWithAi`` path)."""
        if self._ai_panel is None or not self._ai_enabled:
            self._status(NB_AI_DISABLED_REASON)
            return
        if self._ai_status().get("busy"):
            self._status(_NB_AI_BUSY_TEXT)
            return
        self.reject()  # close: the AI Assistant panel is behind this window
        if hasattr(self._ai_panel, "ask"):
            self._ai_panel.ask(prompt)
        if callable(self._on_status):
            self._on_status("Asked the AI Assistant.")

    # ---- header ----
    def _build_header(self) -> QHBoxLayout:
        header = QHBoxLayout()
        header.setContentsMargins(18, 14, 18, 8)
        header.setSpacing(8)
        self._title_lbl = QLabel("")
        self._title_lbl.setObjectName("nb_title")
        self._title_lbl.setFont(self._scaled_font(1.25, bold=True))
        # Plain text always — the investigation title is free-form user text.
        self._title_lbl.setTextFormat(Qt.TextFormat.PlainText)
        self._title_lbl.setWordWrap(True)
        header.addWidget(self._title_lbl, 1)
        self._status_pill = _NbStatePill()
        header.addWidget(self._status_pill, 0, Qt.AlignmentFlag.AlignVCenter)

        more_btn = QToolButton()
        more_btn.setText("•••")
        more_btn.setObjectName("nb_more")
        more_btn.setAccessibleName("More")
        more_btn.setToolTip("More")
        more_btn.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        more_menu = QMenu(more_btn)
        act_from_findings = more_menu.addAction("Add from Findings")
        act_from_findings.triggered.connect(self._add_from_findings_bulk)
        self._more_from_findings_act = act_from_findings
        act_history = more_menu.addAction("History…")
        act_history.triggered.connect(self._show_history_menu)
        self._more_history_act = act_history
        act_import = more_menu.addAction("Import investigation…")
        act_import.triggered.connect(self._import_json)
        act_export = more_menu.addAction("Export JSON")
        act_export.triggered.connect(self._export_json)
        act_evpack = more_menu.addAction("Evidence package…")
        act_evpack.triggered.connect(self._emit_evidence_package)
        act_evpack.setEnabled(callable(self._on_evidence_package))
        more_menu.addSeparator()
        act_new = more_menu.addAction("New investigation…")
        act_new.triggered.connect(self._start_new_investigation)
        act_close = more_menu.addAction("Close investigation")
        act_close.triggered.connect(self._close_investigation)
        more_btn.setMenu(more_menu)
        header.addWidget(more_btn)

        return header

    # ---- step nav ----
    def _build_step_nav(self) -> QHBoxLayout:
        row = QHBoxLayout()
        row.setContentsMargins(14, 0, 18, 0)
        row.setSpacing(6)
        self._step_tabs: Dict[str, _NbStepTab] = {}
        for i, sid in enumerate(_NB_STEPS):
            tab = _NbStepTab(i + 1, _NB_STEP_LABELS[sid])
            tab.clicked.connect(lambda s=sid: self._select_step(s))
            self._step_tabs[sid] = tab
            row.addWidget(tab)
        row.addStretch(1)
        return row

    # ---- context strip ----
    def _build_context_strip(self) -> QHBoxLayout:
        row = QHBoxLayout()
        row.setContentsMargins(18, 8, 18, 10)
        row.setSpacing(8)
        self._ctx_trace_chip, self._ctx_scope_chip, self._ctx_filters_chip = QLabel(""), QLabel(""), QLabel("")
        self._ctx_trace_name = _dialog_label("Trace", "dim", wrap=False)
        for name, w in (
            (self._ctx_trace_name, self._ctx_trace_chip),
            (_dialog_label("Scope", "dim", wrap=False), self._ctx_scope_chip),
            (_dialog_label("Filters", "dim", wrap=False), self._ctx_filters_chip),
        ):
            w.setTextFormat(Qt.TextFormat.PlainText)
            row.addWidget(name)
            row.addWidget(w)
            row.addSpacing(12)
        row.addStretch(1)
        details_btn = QPushButton("Context details")
        details_btn.clicked.connect(self._show_context_details)
        row.addWidget(details_btn)
        return row

    def _show_context_details(self) -> None:
        digest = collaborate_digest(
            collaborate_context(self._inv, action="review_investigation",
                                 findings=self._findings))
        box = QMessageBox(self)
        box.setWindowTitle("Context details")
        box.setText("Exactly what would be sent to the AI:")
        box.setInformativeText(digest)
        box.exec()

    # ---- working area ----
    def _build_working_area(self) -> QWidget:
        host = QWidget()
        lay = QHBoxLayout(host)
        lay.setContentsMargins(18, 12, 18, 12)
        lay.setSpacing(16)

        self._main_scroll = QScrollArea()
        self._main_scroll.setWidgetResizable(True)
        self._main_scroll.setFrameShape(QFrame.Shape.NoFrame)
        self._main_host = QWidget()
        self._main_lay = QVBoxLayout(self._main_host)
        self._main_lay.setContentsMargins(0, 0, 10, 0)
        self._main_lay.setSpacing(10)
        self._main_scroll.setWidget(self._main_host)
        lay.addWidget(self._main_scroll, 1)

        self._side_scroll = QScrollArea()
        self._side_scroll.setWidgetResizable(True)
        self._side_scroll.setFrameShape(QFrame.Shape.NoFrame)
        self._side_scroll.setFixedWidth(max(300, 23 * self._ui_font_size))
        self._side_host = QFrame()
        self._side_host.setObjectName("nb_side")
        self._side_lay = QVBoxLayout(self._side_host)
        self._side_lay.setContentsMargins(14, 12, 14, 12)
        self._side_lay.setSpacing(8)
        self._side_scroll.setWidget(self._side_host)
        lay.addWidget(self._side_scroll)
        return host

    # ---- footer ----
    def _build_footer(self) -> QWidget:
        self._save_state_lbl = _dialog_label("Changes kept in this session", "dim", wrap=False)
        self._undo_scope_btn = QPushButton("Undo scope restore")
        self._undo_scope_btn.setVisible(False)
        self._undo_scope_btn.clicked.connect(self._undo_scope_restore)
        self._undo_btn = QPushButton("Undo")
        self._undo_btn.setToolTip("Undo (notebook)")
        self._undo_btn.clicked.connect(self._undo)
        self._redo_btn = QPushButton("Redo")
        self._redo_btn.setToolTip("Redo (notebook)")
        self._redo_btn.clicked.connect(self._redo)
        self._back_btn = QPushButton("Back")
        self._back_btn.clicked.connect(self._go_back_step)
        self._next_btn = QPushButton("Next")
        self._next_btn.setProperty("role", "primary")
        self._next_btn.clicked.connect(self._go_next_step)
        return _dialog_foot(
            self._undo_btn, self._redo_btn, self._back_btn, self._next_btn,
            left=(self._save_state_lbl, self._undo_scope_btn))

    # ==================================================================
    # render
    # ==================================================================
    def _render(self) -> None:
        # Import, undo and AI proposals can take evidence away.
        there = {str(b.get("id") or "") for b in self._inv.get("bookmarks") or []}
        self._selected_evidence_ids &= there
        self._expanded_evidence_ids &= there
        self._render_frame()
        self._render_step_body()
        self._render_ai_side()

    def _show_filters(self) -> None:
        said = self._filters or "None"
        shown = self._ctx_filters_chip.fontMetrics().elidedText(
            said, Qt.TextElideMode.ElideRight, 26 * self._ui_font_size)
        self._ctx_filters_chip.setText(shown)
        self._ctx_filters_chip.setToolTip(said if shown != said else "")

    def _render_frame(self) -> None:
        """What is around the step: header, step nav, context strip, footer."""
        hdr = investigation_header(self._inv, broken=self._broken())
        self._title_lbl.setText(str(self._inv.get("title") or "Untitled investigation"))
        self._status_pill.setText(str(hdr["status_label"]))

        self._ctx_trace_chip.setText(str(hdr["trace"] or ""))
        for w in (self._ctx_trace_name, self._ctx_trace_chip):
            w.setVisible(bool(hdr["trace"]))
        self._ctx_scope_chip.setText(str(hdr["scope"]))
        self._show_filters()

        for sid, tab in self._step_tabs.items():
            tab.set_state(active=(sid == self._step), done=self._step_done(sid))

        hs = notebook_history_state(self._history)
        self._undo_btn.setEnabled(bool(hs.get("can_undo")))
        self._redo_btn.setEnabled(bool(hs.get("can_redo")))
        self._back_btn.setEnabled(_NB_STEPS.index(self._step) > 0)
        self._next_btn.setEnabled(_NB_STEPS.index(self._step) < len(_NB_STEPS) - 1)

        has_findings = bool(self._finding_options())
        self._more_from_findings_act.setEnabled(has_findings)
        self._more_from_findings_act.setToolTip(
            "Seed observations from the current Analysis findings"
            if has_findings else "No Analysis findings to seed from")
        self._more_history_act.setEnabled(int(hs.get("count") or 0) >= 2)

    def _step_done(self, sid: str) -> bool:
        if sid == "question":
            return bool(str(self._inv.get("title") or "").strip())
        if sid == "evidence":
            return bool(self._sections()["evidence"]["items"])
        if sid == "verify":
            return bool(self._sections()["hypotheses"]["items"])
        if sid == "conclusion":
            return bool(str(self._inv.get("conclusion") or "").strip())
        return False

    def _select_step(self, sid: str) -> None:
        if sid not in _NB_STEPS or sid == self._step:
            return
        self._save_texts()
        self._step = sid
        self._render()

    def _go_back_step(self) -> None:
        i = _NB_STEPS.index(self._step)
        if i > 0:
            self._select_step(_NB_STEPS[i - 1])

    def _go_next_step(self) -> None:
        i = _NB_STEPS.index(self._step)
        if i < len(_NB_STEPS) - 1:
            self._select_step(_NB_STEPS[i + 1])

    def _render_step_body(self) -> None:
        self._save_texts()
        _clear_qlayout(self._main_lay)
        self._text_savers = []
        self._ask_btns = []
        getattr(self, f"_render_{self._step}_step")()
        self._main_lay.addStretch(1)
        self._apply_scaled_font_to_text_inputs(self._main_host)

    def _apply_scaled_font_to_text_inputs(self, root) -> None:
        # QLineEdit/QPlainTextEdit do not inherit an ancestor's font the way
        # QLabel/QPushButton do — each one starts from QApplication's global
        # default font regardless of self.setFont() up the parent chain.
        # Reported live: every text box in this dialog ignored Settings ->
        # UI font size. Set it on each one explicitly, every render.
        font = self._scaled_font()
        for w in root.findChildren(QLineEdit) + root.findChildren(QPlainTextEdit):
            w.setFont(font)

    def _render_ai_side(self) -> None:
        if not hasattr(self, "_side_lay"):
            return
        _clear_qlayout(self._side_lay)
        if not self._ai_enabled:
            self._side_host.setVisible(False)
            return
        self._side_host.setVisible(True)
        self._side_lay.addWidget(_dialog_label("AI assistance", strong=True))

        status = self._ai_status()
        reply = self._last_ai_reply
        reply_for_step = (
            reply["text"] if reply and reply.get("step") == self._step and reply.get("text")
            else "")

        if status.get("busy"):
            body = QLabel(str(status.get("status") or "Working…"))
            body.setWordWrap(True)
            self._side_lay.addWidget(body)
            cancel = QPushButton("Cancel request")
            cancel.clicked.connect(self._cancel_ai_request)
            self._side_lay.addWidget(cancel)
            self._side_lay.addStretch(1)
            self._make_side_labels_selectable()
            return

        if self._ai_proposal is not None:
            self._render_ai_proposal_card()
            reply_for_step = ""  # the proposal card replaces the prose reply

        getattr(self, f"_render_{self._step}_ai_side")(reply_for_step)
        self._side_lay.addStretch(1)
        self._make_side_labels_selectable()

    # ==================================================================
    # §10 — inline AI proposal review + prose-reply rendering
    # ==================================================================
    def set_ai_proposal(self, proposal: Optional[dict]) -> None:
        """The parent got a structured proposal from the AI — review it inline
        in the right panel (mirrors the web dialog; there is no modal)."""
        self._ai_proposal = proposal if isinstance(proposal, dict) else None
        self._ai_proposal_selected = set()
        self._ai_proposal_confirmed = set()
        if self._ai_proposal is not None:
            v = validate_proposal(
                self._inv, self._ai_proposal,
                allow_other_trace=bool(self._has_second_trace))
            for op in v.get("operations") or []:
                if op.get("status") == "ok":
                    self._ai_proposal_selected.add(int(op.get("index", -1)))
        self._render_ai_side()

    def _dismiss_ai_proposal(self) -> None:
        self._ai_proposal = None
        self._ai_proposal_selected = set()
        self._ai_proposal_confirmed = set()
        self._render_ai_side()

    def _render_ai_reply_blocks(self, reply_text: str) -> None:
        """Prose AI reply -> demo-style titled sections + bullets (mirrors the
        web dialog's ``stepAiReplyBlocks``). A leaked ```json proposal and the
        ``btfnext:`` / ``btfstats:`` "next step" links are stripped so machine
        noise never renders as prose."""
        raw = str(reply_text or "")
        if not raw:
            return
        cleaned = re.sub(r"```(?:json)?\s*[\s\S]*?```", "", raw, flags=re.IGNORECASE)
        cleaned = "\n".join(
            ln for ln in cleaned.split("\n")
            if not re.search(r"\]\((?:btfnext|btfstats):", ln, re.IGNORECASE))
        blocks = parse_reply_blocks(cleaned)
        if not blocks:
            return
        card = _NbCard()
        cl = card.layout()
        cl.addWidget(self._caption("AI REPLY"))
        for blk in blocks:
            if blk.get("title"):
                t = QLabel(str(blk["title"]))
                t.setTextFormat(Qt.TextFormat.PlainText)
                t.setWordWrap(True)
                t.setProperty("strong", True)
                cl.addWidget(t)
            for it in blk.get("items") or []:
                b = QLabel(f"•  {it}")
                b.setTextFormat(Qt.TextFormat.PlainText)
                b.setWordWrap(True)
                cl.addWidget(b)
        self._side_lay.addWidget(card)

    def _proposal_op_summary(self, op: dict) -> str:
        kind = op.get("op")
        role = str(op.get("role") or op.get("type") or "")
        if kind == "add":
            return (f"Add {BOOKMARK_TYPE_LABELS.get(role, role or 'evidence')}: "
                    f"“{op.get('title') or '(untitled)'}”")
        if kind == "update":
            if "conclusion" in (op.get("changes") or {}):
                return "Replace the conclusion text"
            return f"Edit explanation of “{self._bm_label(str(op.get('bookmark_id') or ''))}”"
        if kind == "link":
            return (f"Link “{self._bm_label(str(op.get('from') or ''))}” —"
                    f"{op.get('relation') or 'relates'}→ "
                    f"“{self._bm_label(str(op.get('to') or ''))}”")
        if kind == "change_status":
            s = op.get("status_value") or op.get("status")
            return f"Set status to {NOTEBOOK_STATUS_LABELS.get(s, s)}"
        if kind == "remove":
            return f"Remove “{self._bm_label(str(op.get('bookmark_id') or ''))}”"
        return str(kind or "operation")

    def _proposal_applicable_count(self, v: dict) -> int:
        n = 0
        for op in v.get("operations") or []:
            i = int(op.get("index", -1))
            if i not in self._ai_proposal_selected:
                continue
            if op.get("status") == "ok":
                n += 1
            elif (op.get("status") == "needs_confirmation"
                  and i in self._ai_proposal_confirmed):
                n += 1
        return n

    def _proposal_op_row(self, op: dict) -> QWidget:
        i = int(op.get("index", -1))
        w = QWidget()
        lay = QHBoxLayout(w)
        lay.setContentsMargins(4, 4, 4, 4)
        lay.setSpacing(0)
        cb = QCheckBox()
        cb.setChecked(i in self._ai_proposal_selected)

        def _toggle(checked, k=i):
            (self._ai_proposal_selected.add if checked
             else self._ai_proposal_selected.discard)(k)
            self._render_ai_side()
        cb.toggled.connect(_toggle)
        lay.addWidget(cb, 0, Qt.AlignmentFlag.AlignTop)
        lay.addSpacing(8)  # QCheckBox's own hit-box crowds the next widget
        col = QVBoxLayout()
        col.setSpacing(4)
        line = QLabel(self._proposal_op_summary(op))
        line.setWordWrap(True)
        line.setTextFormat(Qt.TextFormat.PlainText)
        col.addWidget(line)
        if op.get("status") == "needs_confirmation":
            conf = QCheckBox(f"Confirm — {op.get('reason') or ''}")
            conf.setProperty("tone", "warn")
            conf.setChecked(i in self._ai_proposal_confirmed)

            def _toggle_conf(checked, k=i):
                if checked:
                    self._ai_proposal_confirmed.add(k)
                    self._ai_proposal_selected.add(k)
                else:
                    self._ai_proposal_confirmed.discard(k)
                self._render_ai_side()
            conf.toggled.connect(_toggle_conf)
            col.addWidget(conf)
        elif op.get("reason"):
            n = QLabel(str(op.get("reason")))
            n.setWordWrap(True)
            n.setObjectName("note")
            n.setProperty("tone", "dim")
            col.addWidget(n)
        lay.addLayout(col, 1)
        return w

    def _render_ai_proposal_card(self) -> None:
        v = validate_proposal(
            self._inv, self._ai_proposal,
            allow_other_trace=bool(self._has_second_trace))
        d = proposal_diff(self._inv, v)
        card = _NbCard()
        cl = card.layout()
        cl.addWidget(self._caption("AI PROPOSAL"))
        summary = str(v.get("summary") or "").strip()
        if summary:
            s = QLabel(summary)
            s.setWordWrap(True)
            s.setTextFormat(Qt.TextFormat.PlainText)
            cl.addWidget(s)
        notes = [str(x).strip() for x in (v.get("notes") or []) if str(x).strip()]
        for note in notes:
            nb = QLabel(f"• {note}")
            nb.setWordWrap(True)
            nb.setTextFormat(Qt.TextFormat.PlainText)
            nb.setContentsMargins(6, 0, 0, 0)
            cl.addWidget(nb)
        ok = bool(v.get("ok"))
        if not ok and not summary and not notes:
            cl.addWidget(QLabel(
                "Nothing in this suggestion applies to the current investigation."))
        if ok:
            by_sec = d.get("by_section", {})
            for gid, glabel in (
                ("hypotheses", "Hypotheses"), ("evidence", "Evidence"),
                ("conclusion", "Conclusion"), ("status", "Status"),
                ("links", "Links"),
            ):
                ops = by_sec.get(gid) or []
                if not ops:
                    continue
                cl.addSpacing(2)
                cl.addWidget(self._caption(glabel))
                for op in ops:
                    cl.addWidget(self._proposal_op_row(op))
        rej = d.get("rejected") or []
        if rej:
            cl.addWidget(self._caption(f"Not applicable ({len(rej)})"))
            for op in rej:
                r = QLabel(f"{self._proposal_op_summary(op)} — {op.get('reason') or ''}")
                r.setWordWrap(True)
                r.setTextFormat(Qt.TextFormat.PlainText)
                r.setObjectName("note")
                r.setProperty("tone", "dim")
                cl.addWidget(r)
        model = v.get("model") or {}
        if ok and (model.get("model") or model.get("provider")):
            m = QLabel(
                f"Proposed by {model.get('provider') or 'AI'}"
                + (f" · {model['model']}" if model.get("model") else "")
                + ". Added cards keep this provenance.")
            m.setWordWrap(True)
            m.setTextFormat(Qt.TextFormat.PlainText)
            m.setObjectName("note")
            m.setProperty("tone", "dim")
            cl.addWidget(m)
        frow = QHBoxLayout()
        frow.setSpacing(8)
        dis = QPushButton("Dismiss")
        dis.clicked.connect(self._dismiss_ai_proposal)
        frow.addWidget(dis)
        frow.addStretch(1)
        if ok:
            n_sel = self._proposal_applicable_count(v)
            add_sel = QPushButton(f"Add selected ({n_sel})")
            add_sel.setEnabled(n_sel > 0)
            add_sel.clicked.connect(lambda: self._apply_ai_proposal(v, all_ops=False))
            frow.addWidget(add_sel)
            add_all = QPushButton("Add all")
            add_all.setProperty("role", "primary")
            add_all.setDefault(True)
            add_all.clicked.connect(lambda: self._apply_ai_proposal(v, all_ops=True))
            frow.addWidget(add_all)
        cl.addLayout(frow)
        self._side_lay.addWidget(card)

    def _apply_ai_proposal(self, v: dict, *, all_ops: bool) -> None:
        self._save_texts()
        now = datetime.datetime.now(datetime.timezone.utc).isoformat()
        if all_ops:
            confirmed = [
                int(op.get("index", -1)) for op in (v.get("operations") or [])
                if op.get("status") == "needs_confirmation"]
            inv, applied, _ = apply_proposal(
                self._inv, v, accept_all=True, confirmed_indices=confirmed, now=now)
        else:
            inv, applied, _ = apply_proposal(
                self._inv, v,
                accept_indices=sorted(self._ai_proposal_selected),
                confirmed_indices=sorted(self._ai_proposal_confirmed), now=now)
        self._ai_proposal = None
        self._ai_proposal_selected = set()
        self._ai_proposal_confirmed = set()
        if not applied:
            self._status("No proposal changes applied.")
            self._render_ai_side()
            return
        self._commit(load_investigation(inv))
        self._status(
            f"Applied {len(applied)} AI proposal change"
            f"{'' if len(applied) == 1 else 's'}")

    def _make_side_labels_selectable(self) -> None:
        # QLabel defaults to NoTextInteraction — every label in this panel
        # (status text, AI replies, suggestions) must be mouse-selectable so
        # the text can be copied, e.g. to paste into an evidence Explanation
        # or an explanation's Reasoning field. Applied panel-wide, once, so
        # no future label here needs to remember this individually.
        flags = (Qt.TextInteractionFlag.TextSelectableByMouse
                 | Qt.TextInteractionFlag.TextSelectableByKeyboard)
        for lbl in self._side_host.findChildren(QLabel):
            lbl.setTextInteractionFlags(flags)
            lbl.setCursor(Qt.CursorShape.IBeamCursor)

    # ==================================================================
    # Question step
    # ==================================================================
    def _render_question_step(self) -> None:
        if self._investigation_has_content() and not self._question_editing:
            self._main_lay.addWidget(self._h2("What do you want to understand?"))
            card = _NbCard()
            cl = card.layout()
            qlbl = QLabel(str(self._inv.get("title") or ""))
            qlbl.setTextFormat(Qt.TextFormat.PlainText)
            qlbl.setWordWrap(True)
            qlbl.setProperty("strong", True)
            cl.addWidget(qlbl)
            brow = QHBoxLayout()
            brow.setSpacing(8)
            edit_btn = QPushButton("Edit question")
            edit_btn.clicked.connect(self._edit_question)
            cont_btn = QPushButton("Continue investigation")
            cont_btn.setDefault(True)
            cont_btn.clicked.connect(lambda: self._select_step("evidence"))
            brow.addWidget(edit_btn)
            brow.addWidget(cont_btn)
            brow.addStretch(1)
            cl.addLayout(brow)
            self._main_lay.addWidget(card)
            return

        self._main_lay.addWidget(self._h2("What do you want to understand?"))
        hint = QLabel("Start with a question about this trace.")
        hint.setProperty("tone", "dim")
        self._main_lay.addWidget(hint)

        self._question_edit = QPlainTextEdit(
            self._saved_question() if self._question_draft is None
            else self._question_draft)
        self._question_edit.textChanged.connect(self._keep_question_draft)
        self._question_edit.setPlaceholderText(
            "What do you want to understand about this trace?")
        self._question_edit.setFixedHeight(self._box_height(3))
        self._main_lay.addWidget(self._question_edit)

        scope_card = _NbCard()
        sl = scope_card.layout()
        sl.addWidget(self._caption("RECORDED SCOPE"))
        srow = QHBoxLayout()
        srow.addWidget(QLabel(self._trace_name or "—"))
        srow.addWidget(QLabel(f"Range: {investigation_header(self._inv)['scope']}"))
        srow.addStretch(1)
        sl.addLayout(srow)
        self._main_lay.addWidget(scope_card)

        top_findings = top_findings_for_start(self._findings, limit=3)
        if top_findings:
            find_card = _NbCard()
            fl = find_card.layout()
            fl.addWidget(self._caption("START FROM A FINDING"))
            self._finding_group = QButtonGroup(find_card)
            for f in top_findings:
                rid = str(f.get("rule_id") or f.get("id") or "")
                rb = QRadioButton(f"{f.get('severity', 'info')} · {f.get('title', rid)}")
                rb.setChecked(rid == self._selected_finding_id)
                rb.toggled.connect(
                    lambda checked, r=rid: checked and setattr(
                        self, "_selected_finding_id", r))
                self._finding_group.addButton(rb)
                fl.addWidget(rb)
            self._main_lay.addWidget(find_card)

        self._main_lay.addLayout(self._build_next_action_row(
            {"id": "go", "label": "Save question" if self._investigation_has_content()
             else "Start investigation"},
            lambda _id: self._start_or_save_question()))

    def _render_question_ai_side(self, reply_text: str) -> None:
        body = QLabel(
            "AI can help you word a clearer, more specific question. "
            "This step never requires AI.")
        body.setWordWrap(True)
        self._side_lay.addWidget(body)
        btn = QPushButton("Help refine question")
        btn.clicked.connect(lambda: self._collaborate("refine_question"))
        self._side_lay.addWidget(btn)
        if reply_text:
            suggestion = parse_question_suggestion(reply_text)
            if suggestion:
                sug = _NbCard()
                sl = sug.layout()
                sl.addWidget(self._caption("REVISE QUESTION"))
                stext = QLabel(suggestion)
                stext.setTextFormat(Qt.TextFormat.PlainText)
                stext.setWordWrap(True)
                sl.addWidget(stext)
                use = QPushButton("Use this question")
                use.clicked.connect(lambda: self._use_refined_question(suggestion))
                sl.addWidget(use)
                self._side_lay.addWidget(sug)
            else:
                self._render_ai_reply_blocks(reply_text)

    def _keep_question_draft(self) -> None:
        text = self._question_edit.toPlainText()
        self._question_draft = (
            None if text == self._saved_question() else text)

    def _edit_question(self) -> None:
        self._question_editing = True
        self._question_draft = None
        self._render()

    def _start_or_save_question(self) -> None:
        text = self._question_edit.toPlainText().strip()
        if not text:
            return
        was_empty = not self._investigation_has_content()
        next_inv = load_investigation({**self._inv, "title": text})
        had = len(next_inv["bookmarks"])
        # A new notebook has the name of the trace as its title and so counts
        # as one with content: the chosen finding is added in either case.
        rid = str(self._selected_finding_id or "")
        if rid:
            match = next((f for r, f, _l in self._finding_options() if r == rid), None)
            if match:
                next_inv = scaffold_investigation_from_findings(
                    next_inv, findings=[match], cursor_range=self._cursor_range_dict(),
                    limit=1, include_info=True)
        self._question_editing = False
        self._question_draft = None
        self._selected_finding_id = ""
        self._commit(next_inv)
        if was_empty or len(next_inv["bookmarks"]) > had:
            self._select_step("evidence")

    def _use_refined_question(self, suggestion: str) -> None:
        self._question_draft = None
        self._commit(load_investigation({**self._inv, "title": suggestion}))

    # ==================================================================
    # Evidence step
    # ==================================================================
    def _render_evidence_step(self) -> None:
        self._main_lay.addWidget(self._h2("Review the evidence"))
        hint = QLabel("Check what the trace shows before choosing an explanation.")
        hint.setWordWrap(True)
        hint.setProperty("tone", "dim")
        head_row = QHBoxLayout()
        head_row.setSpacing(8)
        head_row.addWidget(hint, 1)
        add_btn = QToolButton()
        add_btn.setText("Add evidence")
        add_btn.setProperty("role", "menu")
        add_btn.setPopupMode(QToolButton.ToolButtonPopupMode.InstantPopup)
        add_menu = QMenu(add_btn)
        act_ff = add_menu.addAction("From Findings")
        act_ff.setEnabled(bool(self._finding_options()))
        act_ff.triggered.connect(lambda: self._open_evidence_form("finding"))
        act_cm = add_menu.addAction("Current measurement")
        act_cm.setEnabled(bool(self._cursor_range))
        act_cm.setToolTip(
            "" if self._cursor_range
            else "Place at least two cursors to record a current measurement")
        act_cm.triggered.connect(lambda: self._open_evidence_form("measurement"))
        act_note = add_menu.addAction("Note")
        act_note.triggered.connect(lambda: self._open_evidence_form("note"))
        add_btn.setMenu(add_menu)
        head_row.addWidget(add_btn)
        self._main_lay.addLayout(head_row)

        if self._evidence_form_open:
            self._main_lay.addWidget(self._build_evidence_form())

        items = self._sections()["evidence"]["items"]
        for i, it in enumerate(items):
            self._main_lay.addWidget(self._build_evidence_card(it, i + 1))

        self._main_lay.addLayout(self._build_next_action_row(
            self._evidence_next_action(), self._on_evidence_next_action))

    def _build_evidence_card(self, item: dict, index: int) -> QFrame:
        bid = str(item.get("bookmark_id") or "")
        card = _NbCard()
        kind = str(item.get("kind") or "")
        card.setProperty("measured", kind == "measured")
        card.setProperty("stale", bool(item.get("stale")))
        lay = card.layout()

        top = QHBoxLayout()
        top.setSpacing(10)
        cb = QCheckBox()
        cb.setChecked(bid in self._selected_evidence_ids)
        cb.toggled.connect(lambda checked, b=bid: self._toggle_evidence_selected(b, checked))
        top.addWidget(cb)
        badge = QLabel(f"E{index}")
        badge.setObjectName("nb_badge")
        badge.setProperty("kind", kind or "note")
        top.addWidget(badge)
        # Plain text + font-weight, never <b>...</b> — QLabel's rich-text mode
        # (triggered by any HTML tag) does not inherit the QPalette text
        # color and renders black regardless of theme, invisible on dark
        # backgrounds. Plain text correctly follows palette(text).
        title = QLabel(str(item.get("text") or ""))
        title.setTextFormat(Qt.TextFormat.PlainText)
        title.setProperty("strong", True)
        title.setWordWrap(True)
        top.addWidget(title, 1)
        if item.get("stale"):
            st = QLabel("⚠ stale")
            st.setObjectName("nb_stale")
            top.addWidget(st)
        lay.addLayout(top)

        card_data = item.get("card") if isinstance(item.get("card"), dict) else {}
        src = card_data.get("source") or (
            "Contradicting" if item.get("role") == "contradicting"
            else "Supporting" if item.get("role") == "supporting" else "Observation")
        meta = QLabel(
            f"{EVIDENCE_KIND_LABELS.get(kind, EVIDENCE_KIND_LABELS[''])} · {src}")
        meta.setTextFormat(Qt.TextFormat.PlainText)
        meta.setProperty("tone", "dim")
        lay.addWidget(meta)

        # Always visible and editable — this IS "add evidence to the note":
        # type or paste into it directly (e.g. from an AI reply on the right)
        # and it commits on focus-out. Matches the web card's <textarea
        # class="nb-ev-note"> exactly; it must never be gated behind Details,
        # which holds read-only metadata only (below).
        note = QPlainTextEdit(str(item.get("note") or ""))
        note.setPlaceholderText("Explanation (your words)")
        note.setFixedHeight(self._box_height(3))
        note.focusOutEvent = _wrap_focus_out(note.focusOutEvent, self._text_saver(
            note.toPlainText, lambda _t, b=bid, w=note: self._ev_note(b, w.toPlainText())))
        lay.addWidget(note)

        expanded = bid in self._expanded_evidence_ids
        actions = QHBoxLayout()
        actions.setSpacing(8)
        nav = item.get("nav") if isinstance(item.get("nav"), dict) else {}
        # The Notebook is a full-screen window over the timeline / Statistics,
        # so a "view source" navigation closes it first (state is kept in the
        # tab history and restored when it is reopened) — mirrors the web card.
        if nav.get("jump") is not None or nav.get("range"):
            src_btn = QPushButton("View source")
            src_btn.clicked.connect(lambda: self._ev_jump(nav))
            actions.addWidget(src_btn)
        if nav.get("stats_metric"):
            stats_btn = QPushButton("Open Statistics")
            stats_btn.clicked.connect(
                lambda: self._ev_open_stats(str(nav["stats_metric"])))
            actions.addWidget(stats_btn)
        ask_btn = QPushButton("Ask AI about this")
        self._ask_btns.append(ask_btn)
        self._sync_ask_buttons()
        ask_btn.clicked.connect(
            lambda: self._ask_ai_about(
                f"About this evidence: {item.get('text')}\n{note.toPlainText()}"))
        actions.addWidget(ask_btn)
        details_btn = QPushButton("Details")
        details_btn.clicked.connect(lambda: self._toggle_evidence_details(bid))
        actions.addWidget(details_btn)
        actions.addStretch(1)
        rm_btn = QToolButton()
        rm_btn.setIcon(_snap_icon("trash", str(_palette_ui_tokens()["fg_dim"]), 16))
        rm_btn.setIconSize(QSize(16, 16))
        rm_btn.setAccessibleName(f"Delete evidence E{index}")
        rm_btn.setToolTip(f"Delete evidence E{index}")
        rm_btn.clicked.connect(lambda: self._delete_evidence(bid))
        actions.addWidget(rm_btn)
        lay.addLayout(actions)

        if expanded:
            # Read-only provenance metadata — never the note (that's always
            # visible and editable above). Matches the web card's expanded
            # "Details" block field-for-field.
            hdr = investigation_header(self._inv)
            author = str(card_data.get("author") or "user")
            author_label = {"ai": "AI", "btfviewer": "BTFViewer"}.get(author, "User")
            detail_rows = [("Trace", hdr.get("trace") or "")]
            task, core = card_data.get("task"), card_data.get("core")
            if task:
                detail_rows.append(("Task / core", f"{task} · {core}" if core else str(task)))
            detail_rows.append(("Recorded scope", hdr.get("scope") or ""))
            if card_data.get("created_at"):
                detail_rows.append(("Timestamp", str(card_data["created_at"])))
            detail_rows.append(("Source", src))
            detail_rows.append(("Added", author_label))
            prov = card_data.get("ai_provenance") or {}
            detail_rows.append(("Proposed by", " · ".join(
                str(prov[k]) for k in ("provider", "model") if prov.get(k))))
            for k, v in detail_rows:
                if not v:
                    continue
                row = QLabel(f"{k}: {v}")
                row.setTextFormat(Qt.TextFormat.PlainText)
                row.setProperty("tone", "dim")
                lay.addWidget(row)
            plan = evidence_scope_restore_plan(
                card_data, current_scope=self._cursor_range_dict(), fmt=self._fmt)
            if plan and callable(self._on_restore_scope):
                rb = QPushButton("Restore evidence scope…")
                rb.clicked.connect(lambda: self._ev_restore_scope(bid, plan))
                lay.addWidget(rb)
        return card

    def _delete_evidence(self, bid: str) -> None:
        if QMessageBox.question(
                self, "Delete evidence",
                "Delete this evidence item? (Undo restores it.)") \
                != QMessageBox.StandardButton.Yes:
            return
        self._selected_evidence_ids.discard(bid)
        self._commit(remove_bookmark(self._inv, bid))

    def _toggle_evidence_details(self, bid: str) -> None:
        if bid in self._expanded_evidence_ids:
            self._expanded_evidence_ids.discard(bid)
        else:
            self._expanded_evidence_ids.add(bid)
        self._render_step_body()

    def _toggle_evidence_selected(self, bid: str, checked: bool) -> None:
        if checked:
            self._selected_evidence_ids.add(bid)
        else:
            self._selected_evidence_ids.discard(bid)
        # Rebuild the step body so the next-action row's label/enabled state
        # (e.g. "Select evidence…" -> "Check evidence with AI") picks up the
        # new selection — it was previously left stuck disabled. Safe to
        # rebuild from inside this checkbox's own toggled handler: the old
        # checkbox is only scheduled for deleteLater(), and the new one is
        # recreated with the correct (already-updated) checked state.
        self._render_step_body()
        self._render_ai_side()

    def _render_evidence_ai_side(self, reply_text: str) -> None:
        n = len(self._sections()["evidence"]["items"])
        sel = len(self._selected_evidence_ids)
        body = QLabel(f"{n} evidence item(s), {sel} selected.")
        body.setWordWrap(True)
        self._side_lay.addWidget(body)
        gather = QPushButton("Gather evidence with AI")
        gather.setEnabled(self._ai_enabled and not self._ai_status().get("busy"))
        gather.clicked.connect(lambda: self._collaborate("gather_evidence"))
        self._side_lay.addWidget(gather)
        hint = QLabel(
            "Calls trace tools across several rounds, then proposes measured "
            "evidence cards for you to review and add.")
        hint.setProperty("tone", "dim")
        hint.setWordWrap(True)
        self._side_lay.addWidget(hint)
        self._render_ai_reply_blocks(reply_text)

    def _evidence_next_action(self) -> dict:
        n = len(self._sections()["evidence"]["items"])
        sel = len(self._selected_evidence_ids)
        if n == 0:
            return {"id": "none", "label": "Add evidence to continue", "disabled": True}
        if sel == 0:
            return {"id": "select", "label": "Select all evidence"}
        return {"id": "check", "label": "Check evidence with AI"}

    def _on_evidence_next_action(self, action_id: str) -> None:
        if action_id == "check":
            self._collaborate(
                "review_investigation", selected_evidence_ids=self._selected_evidence_ids)
        elif action_id == "select":
            # One click ticks every evidence item; the resolver then flips to
            # "Check evidence with AI". Untick individually to narrow it.
            self._selected_evidence_ids = {
                str(it.get("bookmark_id") or "")
                for it in self._sections()["evidence"]["items"]}
            self._selected_evidence_ids.discard("")
            self._render_step_body()
            self._render_ai_side()

    def _open_evidence_form(self, kind: str) -> None:
        """From Findings / Current measurement / Note are three entry
        points into ONE shared form — matches the web dialog's
        ``openEvidenceForm(kind)`` exactly: pre-seed one field, then show
        the same type + title + note + refs form regardless of which menu
        item was clicked."""
        self._evidence_form_open = True
        if kind == "measurement":
            self._ev_draft["use_range"] = True
        elif kind == "finding":
            self._ev_draft["type"] = EVIDENCE_BOOKMARK_TYPES[1]  # supporting
        self._render_step_body()

    def _build_evidence_form(self) -> QFrame:
        box = _NbCard()
        lay = box.layout()

        row1 = QHBoxLayout()
        type_cb = QComboBox()
        for t in EVIDENCE_BOOKMARK_TYPES:
            type_cb.addItem(BOOKMARK_TYPE_LABELS[t], t)
        idx = type_cb.findData(self._ev_draft["type"])
        type_cb.setCurrentIndex(idx if idx >= 0 else 0)
        type_cb.currentIndexChanged.connect(
            lambda: self._ev_draft.__setitem__("type", type_cb.currentData()))
        row1.addWidget(type_cb)
        title_edit = QLineEdit(self._ev_draft["title"])
        title_edit.setPlaceholderText("Evidence title")
        title_edit.textChanged.connect(
            lambda t: self._ev_draft.__setitem__("title", t))
        row1.addWidget(title_edit, 1)
        add_btn = QPushButton("Add")
        add_btn.setEnabled(bool(self._ev_draft["title"].strip()))
        title_edit.textChanged.connect(
            lambda t: add_btn.setEnabled(bool(t.strip())))
        title_edit.returnPressed.connect(self._add_evidence_draft)
        add_btn.clicked.connect(self._add_evidence_draft)
        row1.addWidget(add_btn)
        lay.addLayout(row1)

        note_edit = QPlainTextEdit(self._ev_draft["note"])
        note_edit.setPlaceholderText("Note (optional)")
        note_edit.setFixedHeight(self._box_height(2))
        note_edit.textChanged.connect(
            lambda: self._ev_draft.__setitem__("note", note_edit.toPlainText()))
        lay.addWidget(note_edit)

        if self._cursor_range:
            lo, hi = self._cursor_range
            range_cb = QCheckBox(
                f"Attach current cursor range ({self._fmt(lo)} – {self._fmt(hi)})")
            range_cb.setChecked(bool(self._ev_draft["use_range"]))
            range_cb.toggled.connect(
                lambda checked: self._ev_draft.__setitem__("use_range", checked))
            lay.addWidget(range_cb)

        opts = self._finding_options()
        if opts:
            frow = QHBoxLayout()
            frow.setSpacing(8)
            frow.addWidget(QLabel("Link finding"))
            finding_cb = QComboBox()
            finding_cb.addItem("— none —", "")
            for rid, _f, lbl in opts:
                finding_cb.addItem(lbl, rid)
            fidx = finding_cb.findData(self._ev_draft["finding_rule_id"])
            finding_cb.setCurrentIndex(fidx if fidx >= 0 else 0)
            finding_cb.currentIndexChanged.connect(
                lambda: self._ev_draft.__setitem__(
                    "finding_rule_id", finding_cb.currentData()))
            frow.addWidget(finding_cb, 1)
            lay.addLayout(frow)
        return box

    def _add_evidence_draft(self) -> None:
        d = self._ev_draft
        title = str(d["title"]).strip()
        if not title:
            return
        refs = []
        cur = self._cursor_range_dict()
        if d["use_range"] and cur:
            refs.append({"kind": "range", "range": cur})
        if d["finding_rule_id"]:
            refs.append({"kind": "finding", "rule_id": d["finding_rule_id"]})
        # Before the commit, which draws the step again.
        self._ev_draft = {
            "type": EVIDENCE_BOOKMARK_TYPES[1], "title": "", "note": "",
            "use_range": False, "finding_rule_id": "",
        }
        self._evidence_form_open = False
        self._commit(add_bookmark(
            self._inv, type=d["type"], title=title, note=str(d["note"]), refs=refs))

    def _add_from_findings_bulk(self) -> None:
        rng = self._cursor_range_dict()
        before = len(self._inv.get("bookmarks") or [])
        nxt = scaffold_investigation_from_findings(
            self._inv, findings=self._findings, cursor_range=rng)
        added = len(nxt.get("bookmarks") or []) - before
        if added <= 0:
            self._status("Nothing new to add — every finding is already in the notebook.")
            return
        self._commit(nxt)
        self._status(f"Added {added} bookmark{'' if added == 1 else 's'} from findings")

    def _ev_note(self, bid: str, note: str) -> None:
        b = next((x for x in self._inv.get("bookmarks", []) if str(x["id"]) == bid), None)
        if b is not None and str(b.get("note") or "") != str(note or ""):
            self._commit_text(update_evidence_explanation(self._inv, bid, note))

    def _ev_jump(self, nav: dict) -> None:
        if not callable(self._on_ref_jump):
            return
        self.reject()  # close: this window covers the timeline
        rng = nav.get("range")
        if isinstance(rng, (list, tuple)) and len(rng) == 2:
            self._on_ref_jump(int(rng[0]), int(rng[1]))
        elif nav.get("jump") is not None:
            self._on_ref_jump(int(nav["jump"]), int(nav["jump"]))

    def _ev_open_stats(self, metric: str) -> None:
        if callable(self._on_open_stats):
            self.reject()  # close: this window covers the Statistics panel
            self._on_open_stats(str(metric))

    def _ev_restore_scope(self, _bid: str, plan: dict) -> None:
        if not callable(self._on_restore_scope) or not isinstance(plan, dict):
            return
        box = QMessageBox(self)
        box.setWindowTitle("Restore evidence scope")
        box.setIcon(QMessageBox.Icon.Question)
        box.setText(str(plan.get("summary") or "") + "\n\nRestoring will:")
        box.setInformativeText("\n".join(f"•  {c}" for c in plan.get("changes") or []))
        restore = box.addButton("Restore scope", QMessageBox.ButtonRole.AcceptRole)
        box.addButton("Cancel", QMessageBox.ButtonRole.RejectRole)
        box.exec()
        if box.clickedButton() is restore:
            self._on_restore_scope(int(plan["start"]), int(plan["end"]))
            self._undo_scope_btn.setVisible(callable(self._on_undo_restore_scope))
            self._status("Evidence scope restored — use “Undo scope restore”.")

    def _undo_scope_restore(self) -> None:
        if callable(self._on_undo_restore_scope):
            self._on_undo_restore_scope()
        self._undo_scope_btn.setVisible(False)
        self._status("Scope restore undone.")

    # ==================================================================
    # Verify step
    # ==================================================================
    def _links_to(self, bid: str, relations) -> list:
        rels = set(relations)
        out = []
        for link in self._inv.get("links", []):
            if link.get("relation") not in rels:
                continue
            if str(link.get("to")) == bid:
                out.append(str(link.get("from")))
            elif str(link.get("from")) == bid:
                out.append(str(link.get("to")))
        return out

    def _checks_for(self, explanation_id: str) -> list:
        ids = set(self._links_to(explanation_id, {"verifies"}))
        return [b for b in self._inv.get("bookmarks", [])
                if str(b.get("id")) in ids and b.get("type") == BM_VERIFICATION]

    def _unassigned_checks(self) -> list:
        assigned = set()
        for link in self._inv.get("links", []):
            if link.get("relation") == "verifies":
                assigned.add(str(link.get("from")))
        return [b for b in self._inv.get("bookmarks", [])
                if b.get("type") == BM_VERIFICATION and str(b.get("id")) not in assigned]

    def _render_verify_step(self) -> None:
        self._main_lay.addWidget(self._h2("Test possible explanations"))
        hint = QLabel("Use evidence to support, contradict, or leave each explanation unresolved.")
        hint.setProperty("tone", "dim")
        self._main_lay.addWidget(hint)

        top_row = QHBoxLayout()
        top_row.setSpacing(8)
        add_btn = QPushButton("Add explanation")
        add_btn.clicked.connect(self._add_explanation)
        top_row.addWidget(add_btn)
        sugg_btn = QPushButton("Suggest explanations")
        sugg_btn.setEnabled(not bool(nb_ai_action_reason(
            "draft_hypotheses", self._inv, ai_enabled=self._ai_enabled,
            has_second_trace=self._has_second_trace)))
        sugg_btn.clicked.connect(lambda: self._collaborate("draft_hypotheses"))
        top_row.addWidget(sugg_btn)
        top_row.addStretch(1)
        self._main_lay.addLayout(top_row)

        items = self._sections()["hypotheses"]["items"]
        for it in items:
            self._main_lay.addWidget(self._build_explanation_card(it))

        unassigned = self._unassigned_checks()
        if unassigned:
            box = _NbCard()
            bl = box.layout()
            bl.addWidget(self._caption("OTHER CHECKS"))
            for chk in unassigned:
                row = QLabel(f"Action: {chk.get('title') or ''}")
                row.setTextFormat(Qt.TextFormat.PlainText)
                bl.addWidget(row)
            self._main_lay.addWidget(box)

        self._main_lay.addLayout(self._build_next_action_row(
            self._verify_next_action(), self._on_verify_next_action))

    def _build_explanation_card(self, it: dict) -> QFrame:
        bid = str(it.get("bookmark_id") or "")
        card = _NbCard()
        lay = card.layout()
        top = QHBoxLayout()
        top.setSpacing(8)
        title = QLineEdit(str(it.get("text") or ""))
        save_title = self._text_saver(title.text, lambda text: self._commit_text(
            update_bookmark(self._inv, bid, title=text)))

        def _title_done() -> None:
            save_title()
            if not title.text().strip():  # an empty title is not taken
                title.setText(next(
                    (str(b.get("title") or "") for b in self._inv.get("bookmarks", [])
                     if str(b.get("id")) == bid), ""))
        title.editingFinished.connect(_title_done)
        # editingFinished is silent when the window loses the focus.
        title.focusOutEvent = _wrap_focus_out(title.focusOutEvent, save_title)
        top.addWidget(title, 1)
        status = QLabel(str(it.get("status") or "open").upper())
        status.setObjectName("nb_pill")
        top.addWidget(status)
        lay.addLayout(top)

        reason = QPlainTextEdit(str(it.get("note") or ""))
        reason.setPlaceholderText("Reasoning")
        reason.setFixedHeight(self._box_height(3))
        reason.focusOutEvent = _wrap_focus_out(reason.focusOutEvent, self._text_saver(
            reason.toPlainText, lambda text: self._commit_text(
                update_evidence_explanation(self._inv, bid, text))))
        lay.addWidget(reason)

        supp_ids = self._links_to(bid, {"supports"})
        contra_ids = self._links_to(bid, {"contradicts"})
        lay.addWidget(self._caption("SUPPORTING EVIDENCE"))
        lay.addWidget(_evidence_ref_list(supp_ids, self._bm_label))
        lay.addWidget(self._caption("CONTRADICTING EVIDENCE"))
        lay.addWidget(_evidence_ref_list(contra_ids, self._bm_label))

        checks = self._checks_for(bid)
        lay.addWidget(self._caption(f"CHECKS TO COMPLETE ({len(checks)})"))
        for chk in checks:
            chk_lbl = QLabel(f"Action: {chk.get('title') or ''}")
            chk_lbl.setTextFormat(Qt.TextFormat.PlainText)
            lay.addWidget(chk_lbl)

        crow = QHBoxLayout()
        crow.setSpacing(8)
        add_check = QPushButton("Add a check")
        add_check.clicked.connect(lambda: self._add_check_for(bid))
        crow.addWidget(add_check)
        link_ev = QPushButton("Link evidence")
        link_ev.clicked.connect(lambda: self._link_evidence_to(bid))
        crow.addWidget(link_ev)
        crow.addStretch(1)
        lay.addLayout(crow)
        return card

    def _render_verify_ai_side(self, reply_text: str) -> None:
        checks = sum(len(self._checks_for(str(it.get("bookmark_id"))))
                     for it in self._sections()["hypotheses"]["items"])
        n_hyp = len(self._sections()["hypotheses"]["items"])
        body = QLabel(f"{checks} open check(s) across {n_hyp} explanation(s).")
        body.setWordWrap(True)
        self._side_lay.addWidget(body)
        btn = QPushButton("Suggest explanations")
        btn.setEnabled(not bool(nb_ai_action_reason(
            "draft_hypotheses", self._inv, ai_enabled=self._ai_enabled,
            has_second_trace=self._has_second_trace)))
        btn.clicked.connect(lambda: self._collaborate("draft_hypotheses"))
        self._side_lay.addWidget(btn)
        self._render_ai_reply_blocks(reply_text)

    def _verify_next_action(self) -> dict:
        if not self._sections()["hypotheses"]["items"]:
            return {"id": "none", "label": "Add an explanation to continue", "disabled": True}
        return {"id": "conclude", "label": "Go to Conclusion"}

    def _on_verify_next_action(self, action_id: str) -> None:
        if action_id == "conclude":
            self._select_step("conclusion")

    def _add_explanation(self) -> None:
        self._commit(add_bookmark(
            self._inv, type=BM_HYPOTHESIS, title="Likely cause — edit this",
            note="What single explanation best fits the observations above? "
                 "Link the observations that support it."))

    def _add_check_for(self, explanation_id: str) -> None:
        title, ok = QInputDialog.getText(self, "New check", "What will you do?")
        if not ok or not str(title).strip():
            return
        nxt = add_bookmark(self._inv, type=BM_VERIFICATION, title=str(title).strip())
        new_id = nxt["bookmarks"][-1]["id"]
        nxt = link_bookmarks(nxt, new_id, explanation_id, "verifies")
        self._commit(nxt)

    def _link_evidence_to(self, explanation_id: str) -> None:
        evidence = self._sections()["evidence"]["items"]
        if not evidence:
            self._status("Add evidence before linking it.")
            return
        dlg = QDialog(self)
        dlg.setWindowTitle("Link evidence")
        dlg.setMinimumWidth(420)
        root = QVBoxLayout(dlg)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)
        lay = QVBoxLayout()
        lay.setContentsMargins(*_DIALOG_MARGINS)
        lay.setSpacing(8)
        lay.addWidget(_dialog_label("Evidence", strong=True))
        boxes = []
        for it in evidence:
            cb = QCheckBox(str(it.get("text") or ""))
            cb.setProperty("bid", str(it.get("bookmark_id") or ""))
            boxes.append(cb)
            lay.addWidget(cb)
        lay.addSpacing(6)
        lay.addWidget(_dialog_label("Relation", strong=True))
        rel_row = QHBoxLayout()
        rel_row.setSpacing(16)
        supports_rb = QRadioButton("Supports")
        supports_rb.setChecked(True)
        contradicts_rb = QRadioButton("Contradicts")
        rel_row.addWidget(supports_rb)
        rel_row.addWidget(contradicts_rb)
        rel_row.addStretch(1)
        lay.addLayout(rel_row)
        root.addLayout(lay)
        cancel_btn, ok_btn = QPushButton("Cancel"), QPushButton("OK")
        ok_btn.setProperty("role", "primary")
        ok_btn.setDefault(True)
        ok_btn.clicked.connect(dlg.accept)
        cancel_btn.clicked.connect(dlg.reject)
        root.addWidget(_dialog_foot(cancel_btn, ok_btn))
        if dlg.exec() != QDialog.DialogCode.Accepted:
            return
        relation = "contradicts" if contradicts_rb.isChecked() else "supports"
        nxt = self._inv
        for cb in boxes:
            if cb.isChecked():
                nxt = link_bookmarks(nxt, cb.property("bid"), explanation_id, relation)
        self._commit(nxt)

    # ==================================================================
    # Conclusion step
    # ==================================================================
    def _render_conclusion_step(self) -> None:
        self._main_lay.addWidget(self._h2("Summarize what the evidence supports"))
        hint = QLabel("Write a conclusion you can export, even if some checks are still open.")
        hint.setProperty("tone", "dim")
        self._main_lay.addWidget(hint)

        self._conclusion_edit = QPlainTextEdit(str(self._inv.get("conclusion") or ""))
        self._conclusion_edit.setPlaceholderText(
            "What does the evidence support? Leave blank until it does.")
        self._conclusion_edit.setFixedHeight(self._box_height(5))
        self._conclusion_edit.focusOutEvent = _wrap_focus_out(
            self._conclusion_edit.focusOutEvent, self._text_saver(
                self._conclusion_edit.toPlainText,
                lambda _t: self._commit_conclusion_draft()))
        self._main_lay.addWidget(self._conclusion_edit)

        arow = QHBoxLayout()
        arow.setSpacing(8)
        draft_btn = QPushButton("Draft conclusion")
        draft_btn.setEnabled(not bool(nb_ai_action_reason(
            "draft_conclusion", self._inv, ai_enabled=self._ai_enabled,
            has_second_trace=self._has_second_trace)))
        draft_btn.clicked.connect(lambda: self._collaborate("draft_conclusion"))
        review_btn = QPushButton("Review conclusion")
        review_btn.clicked.connect(lambda: self._collaborate("review_investigation"))
        arow.addWidget(draft_btn)
        arow.addWidget(review_btn)
        arow.addStretch(1)
        self._main_lay.addLayout(arow)

        cited = _NbCard()
        cl = cited.layout()
        cl.addWidget(self._caption("CITED EVIDENCE"))
        crow = QHBoxLayout()
        crow.setSpacing(8)
        for i, _it in enumerate(self._sections()["evidence"]["items"]):
            chip = QLabel(f"E{i + 1}")
            chip.setObjectName("nb_chip")
            crow.addWidget(chip)
        crow.addStretch(1)
        cl.addLayout(crow)
        self._main_lay.addWidget(cited)

        open_checks = [it for it in self._sections()["open_checks"]["items"]
                       if it.get("source") == "verification"]
        if open_checks:
            box = _NbCard()
            bl = box.layout()
            bl.addWidget(self._caption(f"UNRESOLVED CHECKS ({len(open_checks)})"))
            for it in open_checks:
                row = QHBoxLayout()
                pill = QLabel("Not checked")
                pill.setObjectName("nb_pill")
                row.addWidget(pill)
                chk_text = QLabel(str(it.get("text") or ""))
                chk_text.setTextFormat(Qt.TextFormat.PlainText)
                row.addWidget(chk_text)
                row.addStretch(1)
                bl.addLayout(row)
            self._main_lay.addWidget(box)

        broken = self._broken()
        stale_box = _NbCard()
        sbl = stale_box.layout()
        sbl.addWidget(self._caption("STALE REFERENCES"))
        n_issues = len(broken.get("issues") or []) + bool(broken.get("stale_trace"))
        sbl.addWidget(QLabel(
            "None — every citation still resolves to current evidence."
            if not n_issues else f"{n_issues} reference(s) no longer resolve."))
        self._main_lay.addWidget(stale_box)

        lim_box = _NbCard()
        ll = lim_box.layout()
        ll.addWidget(self._caption("LIMITATIONS"))
        limits = []
        if broken.get("stale_trace"):
            limits.append("This investigation was recorded against a different trace "
                          "than the one now open.")
        if open_checks:
            limits.append(f"{len(open_checks)} unresolved check(s) — the export will label them explicitly.")
        for text in limits or ["None recorded."]:
            lim = QLabel(text)
            if limits:
                lim.setProperty("tone", "warn")
            lim.setWordWrap(True)
            ll.addWidget(lim)
        self._main_lay.addWidget(lim_box)

        # Export report — mirrors the web dialog's Export report card.
        export_card = _NbCard()
        xl = export_card.layout()
        xl.addWidget(self._caption("EXPORT REPORT"))
        desc1 = QLabel(
            "Exports this investigation as a JSON data file (Question, Scope, "
            "Hypotheses, Evidence, Open checks, Conclusion) — re-importable from "
            "the menu at the top.")
        desc1.setWordWrap(True)
        desc1.setProperty("tone", "dim")
        xl.addWidget(desc1)
        desc2 = QLabel(
            "For a formatted HTML report you can open in a browser or share, use "
            "the Statistics panel's “Export HTML” — it bundles the "
            "statistics tables and the Analysis Findings for the current scope.")
        desc2.setWordWrap(True)
        desc2.setProperty("tone", "dim")
        xl.addWidget(desc2)
        xrow = QHBoxLayout()
        xrow.addStretch(1)
        export_btn = QPushButton("Export report")
        export_btn.clicked.connect(self._export_json)
        xrow.addWidget(export_btn)
        xl.addLayout(xrow)
        self._main_lay.addWidget(export_card)

    def _render_conclusion_ai_side(self, reply_text: str) -> None:
        hint = QLabel("Ask for a review to see gaps and contradictions here.")
        hint.setProperty("tone", "dim")
        hint.setWordWrap(True)
        self._side_lay.addWidget(hint)
        btn = QPushButton("Review investigation")
        btn.clicked.connect(lambda: self._collaborate("review_investigation"))
        self._side_lay.addWidget(btn)
        self._render_ai_reply_blocks(reply_text)

    def _commit_conclusion_draft(self) -> None:
        txt = self._conclusion_edit.toPlainText().strip()
        if txt != (self._inv.get("conclusion") or ""):
            self._commit_text(set_conclusion(self._inv, txt))

    # ==================================================================
    # shared: next-action row, More menu actions, undo/redo/history
    # ==================================================================
    def _build_next_action_row(self, action: dict, on_click) -> QHBoxLayout:
        row = QHBoxLayout()
        row.addStretch(1)
        btn = QPushButton(action.get("label", ""))
        btn.setProperty("role", "primary")
        btn.setDefault(True)
        btn.setEnabled(not action.get("disabled"))
        btn.clicked.connect(lambda: on_click(action.get("id")))
        row.addWidget(btn)
        return row

    def _start_new_investigation(self) -> None:
        if self._investigation_has_content():
            resp = QMessageBox.question(
                self, "New investigation",
                "Start a new investigation? The current one will be replaced "
                "(Undo restores it).")
            if resp != QMessageBox.StandardButton.Yes:
                return
        self._save_texts()
        self._clear_ai_proposal()
        # The one it replaces may be an import from another trace.
        foreign = self._broken()["stale_trace"]
        self._commit(new_investigation(
            title="",
            trace_identity=self._trace_ident if foreign else self._inv.get("trace_identity"),
            analysis_range=None if foreign else self._inv.get("analysis_range")))
        self._step = "question"
        self._selected_evidence_ids = set()
        self._expanded_evidence_ids = set()
        self._question_editing = True
        self._question_draft = None
        self._selected_finding_id = ""
        self._render()

    def _close_investigation(self) -> None:
        resp = QMessageBox.question(
            self, "Close investigation",
            "Close this investigation? You can reopen it later from the workspace.")
        if resp == QMessageBox.StandardButton.Yes:
            self._clear_ai_proposal()
            self._commit(set_status(self._inv, NB_STATUS_CLOSED))

    def _show_history_menu(self) -> None:
        st = notebook_history_state(self._history)
        n = int(st.get("count") or 0)
        if n < 2:
            return
        cur = int(st.get("index", -1))
        menu = QMenu(self)
        for i in range(n):
            act = menu.addAction(f"{'● ' if i == cur else '   '}Snapshot {i + 1} of {n}")
            act.triggered.connect(lambda _c=False, k=i: self._restore_snapshot(
                notebook_goto(self._history, k)))
        menu.exec(self.mapToGlobal(self.rect().center()))

    def _clear_ai_proposal(self) -> None:
        """Drop a pending AI proposal — it was validated against the
        investigation being replaced / restored / closed."""
        self._ai_proposal = None
        self._ai_proposal_selected = set()
        self._ai_proposal_confirmed = set()

    def _restore_snapshot(self, history) -> None:
        self._clear_ai_proposal()
        self._history = history
        snap = notebook_history_state(self._history).get("current")
        if snap:
            self._inv = load_investigation(snap)
            if callable(self._on_change):
                self._on_change(self._inv)
        self._render()

    def _undo(self) -> None:
        self._save_texts()
        self._restore_snapshot(notebook_undo(self._history))

    def _redo(self) -> None:
        self._save_texts()
        self._restore_snapshot(notebook_redo(self._history))

    def _emit_evidence_package(self) -> None:
        if not callable(self._on_evidence_package):
            return
        q, ok = QInputDialog.getText(
            self, "Evidence pack",
            "Question the AI evidence package should answer:",
            text=self._inv.get("title") or "")
        if ok:
            self._on_evidence_package(str(q).strip())

    def _import_json(self) -> None:
        path, _f = QFileDialog.getOpenFileName(
            self, "Import investigation", "", "JSON (*.json);;All files (*)")
        if not path:
            return
        try:
            with open(path, "r", encoding="utf-8") as fh:
                inv = parse_investigation_file(fh.read())
        except (OSError, ValueError) as exc:
            QMessageBox.warning(self, "Import investigation", f"Could not import:\n{exc}")
            return
        self._save_texts()
        self._clear_ai_proposal()
        self._question_draft = None
        self._commit(inv)

    def _export_json(self) -> None:
        base = (self._trace_name or "investigation").rsplit(".btf", 1)[0] or "investigation"
        path, _f = QFileDialog.getSaveFileName(
            self, "Export investigation", f"{base}-investigation.json",
            "JSON (*.json);;All files (*)")
        if not path:
            return
        try:
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(dump_investigation(self._inv))
        except OSError as exc:
            QMessageBox.warning(self, "Export investigation", f"Could not export:\n{exc}")


def _dim_text_color() -> str:
    """The shared ``fg_dim`` token for the live theme (4.5:1 on its surfaces).

    Not ``palette(mid)`` — ``QPalette::Mid`` is a bevel/divider shading role
    the app's theme setup (``MainWindow._apply_theme``) never assigns a
    value to, so it falls back to a Qt-computed default that can land very
    close to the window background (near-invisible "dim" text, reported
    live in dark theme).
    """
    return str(_palette_ui_tokens()["fg_dim"])


def _palette_ui_tokens(*, skin: bool = False) -> dict:
    """Shared UI tokens for whichever theme the live app palette is in;
    *skin*: with the colors of controls."""
    app = QApplication.instance()
    pal = app.palette() if app is not None else QPalette()
    dark = pal.color(QPalette.ColorRole.Window).lightness() < 128
    return skin_tokens(dark) if skin else ui_theme_tokens(dark)


def _evidence_ref_list(ids, label_fn) -> QLabel:
    if not ids:
        lbl = QLabel("None linked yet")
        lbl.setProperty("tone", "dim")
        return lbl
    lbl = QLabel(" · ".join(label_fn(i) for i in ids))
    lbl.setTextFormat(Qt.TextFormat.PlainText)
    lbl.setWordWrap(True)
    return lbl


# Target labels + hints — byte-for-byte parity with the web dialog
# (web/src/utils/exportActions.js EXPORT_TARGET_LABELS / EXPORT_TARGET_HINTS).
_EXPORT_TARGET_LABELS = {
    "workspace": "Portable workspace (.btfw)",
    "perfetto": "Perfetto / Chrome Trace JSON",
    "btf-slice": "Cursor-range BTF file",
}
_EXPORT_TARGET_HINTS = {
    "workspace": "Trace + view state + analysis findings + trace health + investigation notebook + a rendered HTML report, in one ZIP-compatible file.",  # noqa: E501
    "perfetto": "Open in https://ui.perfetto.dev — full loaded trace or the current viewport.",  # noqa: E501
    "btf-slice": "A .btf containing only the events between the earliest and latest cursors.",  # noqa: E501
}
_EXPORT_SLICE_DISABLED_REASON = "Place at least two cursors (C1–Cn) to mark the range."
# Same five lines as the web dialog's workspace summary (ExportDialog.vue).
_EXPORT_WORKSPACE_SUMMARY = (
    "View state & cursors",
    "Analysis findings",
    "Trace health status",
    "Investigation notebook",
    "Rendered statistics HTML report",
)


_EXPORT_DIALOG_WIDTH = 460  # web: width: min(460px, calc(100vw - 32px))

# Trailing trace / archive suffix stripped from a source path to form an export
# default name — lockstep with web exportActions.js EXPORT_BASENAME_RE.
_EXPORT_BASENAME_RE = re.compile(
    r"\.(btf\.gz|btf\.bz2|btf\.zip|btf|btfw|json|gz|bz2|zip)$", re.IGNORECASE)


def _export_base_name(path: str, fallback: str) -> str:
    """``…/example-8cores.btf.gz`` → ``…/example-8cores`` (any BTF/archive ext)."""
    s = str(path or "").strip()
    if not s:
        return fallback
    return _EXPORT_BASENAME_RE.sub("", s) or fallback


def _staged_trace_ext(data: bytes) -> str:
    """Extension whose codec matches *data*'s magic bytes — used when staging a
    ``.btfw``'s embedded trace, whose manifest name may claim a compression the
    bytes don't actually have (anonymized / web-authored workspace)."""
    m = bytes(data or b"")[:4]
    if m.startswith(b"\x1f\x8b"):
        return ".btf.gz"
    if m.startswith(b"BZh"):
        return ".btf.bz2"
    if m.startswith(b"PK"):
        return ".btf.zip"
    return ".btf"
_EXPORT_ANONYMIZE_LABEL = "Anonymize task names (Task-1, Task-2, …)"
_EXPORT_ANONYMIZE_HINT = (
    "Every task name in the exported trace, Perfetto file, findings, health and "
    "notebook is replaced with a stable Task-N alias."
)


class _ExportDialog(QDialog):
    """Unified Export chooser — portable workspace (.btfw) · Perfetto JSON ·
    cursor-range BTF.  Replaces the separate Perfetto / Save-BTF toolbar buttons.

    Pixel-for-pixel the web ``ExportDialog.vue``: fixed ``460px`` width, radio
    "cards" (label + dim hint sub-line) that highlight on hover, the same
    outline colour in light and dark, and a **fixed-size** per-target options
    area (a ``QStackedWidget``, the desktop analogue of the web grid-overlap
    stack) so changing the selection never resizes the window.
    ``result_choice()`` returns
    ``{"target", "embed_trace", "perfetto_scope", "anonymize"}`` or ``None``.
    """

    def __init__(self, parent=None, *, has_range=False, format_ns=None,
                 cursor_range=None, has_findings=True, has_investigation=True):
        super().__init__(parent)
        self.setWindowTitle("Export")
        self._has_findings = bool(has_findings)
        self._has_investigation = bool(has_investigation)
        self.setModal(True)
        self._fmt = format_ns or (lambda ns: str(int(ns)))
        self._choice = None

        dark = bool(getattr(parent, "_is_dark", True))
        c = skin_tokens(dark)
        accent = str(c["accent_ui"])
        self.setStyleSheet(f"""
            QFrame#exp_target_card, QStackedWidget#exp_opts_stack > QWidget {{
                background: {c['bar']};
                border: 1px solid {c['sep']};
                border-radius: {UI_RADIUS_LG}px;
            }}
            QFrame#exp_target_card:hover {{ background: {c['hover']}; }}
            QFrame#exp_target_card:disabled {{ background: transparent; }}
            QFrame#exp_target_card[chosen="true"] {{
                background: {wash(dark, accent)}; border-color: {accent};
            }}
            QFrame#exp_target_card QRadioButton {{ font-weight: 600; }}
            QLabel#exp_hint {{ color: {c['fg_dim']}; font-size: {_ui_px(12)}; }}
            QLabel#exp_hint:disabled {{ color: {c['tb_disabled']}; }}
        """)

        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.setSpacing(0)
        lay = QVBoxLayout()
        lay.setContentsMargins(18, 14, 18, 16)
        lay.setSpacing(12)
        outer.addLayout(lay)
        # Snug + non-resizable; with a QStackedWidget the snug size is constant
        # across selections. The content minimum width below fixes the dialog
        # at the web's 460px (SetFixedSize would clobber a plain setFixedWidth).
        outer.setSizeConstraint(QLayout.SizeConstraint.SetFixedSize)

        # --- Target radio "cards" (label + dim wrapped hint) -----------------
        self._cards: List[Tuple[QFrame, QRadioButton]] = []
        self._grp = QButtonGroup(self)
        self._rb_workspace = QRadioButton(_EXPORT_TARGET_LABELS["workspace"])
        self._rb_perfetto = QRadioButton(_EXPORT_TARGET_LABELS["perfetto"])
        self._rb_slice = QRadioButton(_EXPORT_TARGET_LABELS["btf-slice"])
        cards = QVBoxLayout()
        cards.setSpacing(8)
        for i, (rb, key) in enumerate((
                (self._rb_workspace, "workspace"),
                (self._rb_perfetto, "perfetto"),
                (self._rb_slice, "btf-slice"))):
            self._grp.addButton(rb, i)
            disabled = key == "btf-slice" and not has_range
            hint_text = (_EXPORT_SLICE_DISABLED_REASON if disabled
                         else _EXPORT_TARGET_HINTS[key])
            cards.addWidget(self._exp_target_card(rb, hint_text, disabled))
        lay.addLayout(cards)
        self._rb_workspace.setChecked(True)
        self._rb_slice.setEnabled(bool(has_range))

        # --- Fixed-size per-target options (QStackedWidget) -----------------
        self._opts = QStackedWidget()
        self._opts.setObjectName("exp_opts_stack")
        # Reserve room for the tallest page on every page (matches the web
        # grid-overlap stack), so switching pages does not change the size.
        self._opts.setSizePolicy(QSizePolicy.Policy.Preferred,
                                 QSizePolicy.Policy.Fixed)
        # Pins the whole dialog to the web's 460px (see comment above).
        self._opts.setMinimumWidth(_EXPORT_DIALOG_WIDTH - 36)

        # page 0 — workspace
        ws_page = QWidget()
        ws_lay = QVBoxLayout(ws_page)
        ws_lay.setContentsMargins(12, 10, 12, 12)
        ws_lay.setSpacing(6)
        self._embed_cb = QCheckBox(
            "Embed the trace file (portable — opens anywhere)")
        self._embed_cb.setChecked(True)
        ws_lay.addWidget(self._embed_cb)
        # Same "— none in scope" / "— empty" notes as web ExportDialog.vue.
        _notes = {
            "Analysis findings": "" if self._has_findings else " — none in scope",
            "Investigation notebook": "" if self._has_investigation else " — empty",
        }
        summary = QLabel(
            "\n".join(f"•  {line}{_notes.get(line, '')}"
                      for line in _EXPORT_WORKSPACE_SUMMARY))
        summary.setObjectName("exp_hint")
        ws_lay.addWidget(summary)
        ws_lay.addStretch(1)
        self._opts.addWidget(ws_page)

        # page 1 — perfetto scope
        pf_page = QWidget()
        pf_lay = QVBoxLayout(pf_page)
        pf_lay.setContentsMargins(12, 10, 12, 12)
        pf_lay.setSpacing(6)
        self._pf_full = QRadioButton("Full loaded trace")
        self._pf_vp = QRadioButton("Current timeline viewport only")
        self._pf_full.setChecked(True)
        self._pf_grp = QButtonGroup(self)
        self._pf_grp.addButton(self._pf_full)
        self._pf_grp.addButton(self._pf_vp)
        pf_lay.addWidget(self._pf_full)
        pf_lay.addWidget(self._pf_vp)
        pf_lay.addStretch(1)
        self._opts.addWidget(pf_page)

        # page 2 — cursor-range BTF
        sl_page = QWidget()
        sl_lay = QVBoxLayout(sl_page)
        sl_lay.setContentsMargins(12, 10, 12, 12)
        sl_lay.setSpacing(6)
        if has_range and cursor_range:
            lo, hi = cursor_range
            sl_text = (f"Writes events in [{self._fmt(lo)}, {self._fmt(hi)})"
                       "  (earliest → latest cursor).")
        else:
            sl_text = "Place at least two cursors to mark the range."
        sl_lbl = QLabel(sl_text)
        sl_lbl.setWordWrap(True)
        sl_lay.addWidget(sl_lbl)
        sl_lay.addStretch(1)
        self._opts.addWidget(sl_page)

        lay.addWidget(self._opts)

        # --- Anonymize (applies to every target) --------------------------
        self._anon_cb = QCheckBox(_EXPORT_ANONYMIZE_LABEL)
        self._anon_cb.setChecked(False)
        self._anon_cb.setToolTip(_EXPORT_ANONYMIZE_HINT)
        lay.addWidget(self._anon_cb)
        anon_hint = QLabel(_EXPORT_ANONYMIZE_HINT)
        anon_hint.setObjectName("exp_hint")
        anon_hint.setWordWrap(True)
        lay.addWidget(anon_hint)

        self._grp.buttonToggled.connect(lambda *_: self._sync())
        self._sync()

        cancel = QPushButton("Cancel")
        cancel.clicked.connect(self.reject)
        ok_btn = QPushButton("Export")
        ok_btn.setProperty("role", "primary")
        ok_btn.setDefault(True)
        ok_btn.clicked.connect(self._accept)
        outer.addWidget(_dialog_foot(cancel, ok_btn))

    def _exp_target_card(self, radio: QRadioButton, hint_text: str,
                         disabled: bool) -> QWidget:
        """A bordered row: the radio button + a dim, word-wrapped hint below.
        A click anywhere on it chooses it. Its colours come from the
        dialog-level stylesheet."""
        card = QFrame()
        card.setObjectName("exp_target_card")
        cl = QVBoxLayout(card)
        cl.setContentsMargins(12, 9, 12, 10)
        cl.setSpacing(2)
        cl.addWidget(radio)
        hint = QLabel(hint_text)
        hint.setObjectName("exp_hint")
        hint.setWordWrap(True)
        # Below the text of the radio button, not below its circle.
        hint.setIndent(0)
        hint.setContentsMargins(24, 0, 0, 0)
        cl.addWidget(hint)
        if disabled:
            card.setEnabled(False)
        card.installEventFilter(self)
        self._cards.append((card, radio))
        return card

    def eventFilter(self, obj, event):  # noqa: N802
        if event.type() == QEvent.Type.MouseButtonPress:
            for card, radio in self._cards:
                if obj is card and radio.isEnabled():
                    radio.setChecked(True)
                    radio.setFocus(Qt.FocusReason.MouseFocusReason)
        return super().eventFilter(obj, event)

    def _sync(self) -> None:
        if self._rb_perfetto.isChecked():
            self._opts.setCurrentIndex(1)
        elif self._rb_slice.isChecked():
            self._opts.setCurrentIndex(2)
        else:
            self._opts.setCurrentIndex(0)
        for card, radio in self._cards:
            card.setProperty("chosen", radio.isChecked())
            card.style().unpolish(card)
            card.style().polish(card)

    def _accept(self) -> None:
        if self._rb_perfetto.isChecked():
            target = "perfetto"
        elif self._rb_slice.isChecked():
            target = "btf-slice"
        else:
            target = "workspace"
        self._choice = {
            "target": target,
            "embed_trace": self._embed_cb.isChecked(),
            "perfetto_scope": "viewport" if self._pf_vp.isChecked() else "full",
            "anonymize": self._anon_cb.isChecked(),
        }
        self.accept()

    def result_choice(self):
        return self._choice


class _CommandPaletteDialog(QDialog):
    """Ctrl+K jump list for existing surfaces (no extra toolbar buttons)."""

    def __init__(
        self,
        parent=None,
        *,
        recent=None,
        frequent=None,
        is_available=None,
    ) -> None:
        super().__init__(parent)
        self.setWindowTitle("Command palette")
        self.setModal(True)
        self.chosen = ""
        self._recent = [str(x) for x in (recent or []) if x]
        self._frequent = {}
        for k, v in dict(frequent or {}).items():
            try:
                self._frequent[str(k)] = int(v)
            except (TypeError, ValueError):
                continue
        self._is_available = is_available
        lay = QVBoxLayout(self)
        lay.setContentsMargins(12, 12, 12, 10)
        lay.setSpacing(8)
        self._edit = QLineEdit()
        self._edit.setPlaceholderText("Jump to Analysis, Statistics, AI…")
        self._edit.setClearButtonEnabled(True)
        self._list = QListWidget()
        self._list.setUniformItemSizes(True)
        self._list.setFrameShape(QFrame.Shape.NoFrame)
        lay.addWidget(self._edit)
        lay.addWidget(self._list)
        hint = QLabel("Ctrl/Cmd+K · Enter to run · Esc to close")
        hint.setObjectName("palette_hint")
        hint.setProperty("tone", "dim")
        lay.addWidget(hint)
        self._row_h = max(30, _ui_font_px() + 17)
        self.setStyleSheet(f"""
            QLineEdit {{ padding:{_qss_pad(_ui_font_px(), _ctrl_h(_ui_font_px()) + 4, 2)}px 9px; }}
            QListWidget {{ background:transparent; border:none; padding:0; }}
            QListWidget::item {{ border-radius:{UI_RADIUS_SM}px; margin:1px 0; padding:0; }}
            QLabel#palette_hint, QLabel#palette_key {{ font-size:{_ui_px(12)}; }}
        """)
        self.resize(460, 392)
        self._edit.textChanged.connect(self._filter)
        self._list.itemActivated.connect(self._accept_item)
        self._list.itemClicked.connect(self._accept_item)
        self._edit.installEventFilter(self)
        self._filter("")

    def _availability(self, aid: str) -> Tuple[bool, str]:
        if self._is_available is None:
            return True, ""
        try:
            ok, reason = self._is_available(aid)
            return bool(ok), str(reason or "")
        except Exception:
            return True, ""

    def _filter(self, text: str) -> None:
        self._list.clear()
        actions = list(COMMAND_PALETTE_ACTIONS)
        q = str(text or "").strip()
        if q:
            actions.extend(command_palette_stats_section_actions())
        rows = command_palette_rank(
            actions,
            text,
            recent_ids=self._recent,
            frequent_counts=self._frequent,
            availability_fn=self._availability,
        )
        for row in rows:
            aid = str(row.get("id") or "")
            label = str(row.get("label") or "")
            shortcut = str(row.get("shortcut") or "")
            available = bool(row.get("available", True))
            reason = str(row.get("reason") or "")
            item = QListWidgetItem()
            item.setData(Qt.ItemDataRole.UserRole, aid)
            item.setData(Qt.ItemDataRole.UserRole + 1, available)
            tip = reason if not available else (
                f"{label}  ({shortcut})" if shortcut else label
            )
            item.setToolTip(tip)
            if not available:
                item.setForeground(QBrush(QColor(_dim_text_color())))
            row_w = QWidget()
            row_w.setAttribute(Qt.WidgetAttribute.WA_TransparentForMouseEvents, True)
            hl = QHBoxLayout(row_w)
            hl.setContentsMargins(10, 4, 10, 4)
            hl.setSpacing(8)
            lab = QLabel(label)
            lab.setEnabled(available)
            hl.addWidget(lab, 1)
            if shortcut:
                sc = QLabel(shortcut)
                sc.setObjectName("palette_key")
                sc.setProperty("tone", "dim")
                hl.addWidget(sc, 0, Qt.AlignmentFlag.AlignRight)
            item.setSizeHint(QSize(0, self._row_h))
            self._list.addItem(item)
            self._list.setItemWidget(item, row_w)
        if self._list.count():
            self._list.setCurrentRow(0)

    def _move_selection(self, delta: int) -> bool:
        """Move list highlight (Web ``onPaletteKeydown`` clamp, not wrap)."""
        n = self._list.count()
        if n <= 0:
            return False
        row = self._list.currentRow()
        if row < 0:
            row = 0
        else:
            row = max(0, min(n - 1, row + delta))
        self._list.setCurrentRow(row)
        item = self._list.item(row)
        if item is not None:
            self._list.scrollToItem(item)
        return True

    def _accept_item(self, item: QListWidgetItem) -> None:
        if item is None:
            return
        if item.data(Qt.ItemDataRole.UserRole + 1) is False:
            tip = item.toolTip() or "Unavailable"
            QToolTip.showText(self._list.mapToGlobal(self._list.visualItemRect(item).center()), tip, self._list)
            return
        self.chosen = str(item.data(Qt.ItemDataRole.UserRole) or "")
        self.accept()

    def eventFilter(self, obj, event):  # noqa: N802
        # MainWindow binds bare arrows as ApplicationShortcut (timeline pan);
        # claim the override so Up/Down move the palette list while typing.
        if obj is self._edit:
            if event.type() == QEvent.Type.ShortcutOverride:
                if event.key() in (
                    Qt.Key.Key_Up, Qt.Key.Key_Down,
                    Qt.Key.Key_Return, Qt.Key.Key_Enter,
                ):
                    event.accept()
                    return True
            if event.type() == QEvent.Type.KeyPress:
                key = event.key()
                if key == Qt.Key.Key_Down:
                    self._move_selection(1)
                    return True
                if key == Qt.Key.Key_Up:
                    self._move_selection(-1)
                    return True
                if key in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
                    self._accept_item(self._list.currentItem())
                    return True
        return super().eventFilter(obj, event)

    def keyPressEvent(self, event) -> None:
        key = event.key()
        if key == Qt.Key.Key_Down:
            self._move_selection(1)
            return
        if key == Qt.Key.Key_Up:
            self._move_selection(-1)
            return
        if key in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
            self._accept_item(self._list.currentItem())
            return
        super().keyPressEvent(event)


class _ToolTipTranslucencyFilter(QObject):
    """Keeps QToolTip's native window translucent and shaped to its rounded
    corners across its own repaints.

    Setting WA_TranslucentBackground once, when the tooltip widget is first
    shown, is not enough on its own: Qt's stylesheet engine clears that
    attribute again the moment the widget polishes/repaints and picks up
    the QToolTip QSS rule's explicit background color (a translucent window
    with an opaque-background style rule looks contradictory to Qt, so it
    resolves it by dropping the translucency) — verified by instrumenting a
    real QToolTip show: the attribute reads True immediately after being
    set, then False again by the time the tip is actually on screen.

    Translucency alone still was not enough: the *native* window can be
    larger than the QSS-painted rounded rect (room reserved for the
    platform's own drop shadow, for one), and on macOS that gap plus the
    shadow itself shows through as a stray dark sliver — most visible along
    the bottom edge, and far more visible against a light-theme tooltip's
    pale fill than a dark-theme one. setMask() clips the *actual* native
    window to the exact rounded-rect the QSS draws, so nothing — background
    bleed-through or the platform's own shadow — can appear past it.

    This filter is installed on the tooltip widget itself (see MainWindow.
    eventFilter's Show handling) and reapplies both on every event that
    could have just undone them, which is what actually makes them stick.
    """

    _RADIUS = 6  # keep in sync with the QToolTip QSS rule's border-radius

    _REASSERT_ON = (
        QEvent.Type.Paint, QEvent.Type.UpdateRequest,
        QEvent.Type.Polish, QEvent.Type.StyleChange, QEvent.Type.Resize,
    )

    def eventFilter(self, obj, event) -> bool:  # noqa: N802
        if event.type() in self._REASSERT_ON:
            try:
                obj.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
                rect = obj.rect()
                if not rect.isEmpty():
                    path = QPainterPath()
                    path.addRoundedRect(QRectF(rect), self._RADIUS, self._RADIUS)
                    obj.setMask(QRegion(path.toFillPolygon().toPolygon()))
            except RuntimeError:
                pass
        return False


def _status_dot_icon(color_hex: str, diameter: int = 8) -> QIcon:
    """Small filled circle icon — the Trace Health pill's status dot
    (web's TraceHealthBadge.vue ``.th-dot``), since QSS alone can't paint a
    separately-colored dot inside a QToolButton's text/icon area. Rendered
    at 2x and marked devicePixelRatio so it stays crisp on HiDPI displays.
    """
    scale = 2
    # The room at its right parts it from the text.
    px = QPixmap((diameter + 3) * scale, diameter * scale)
    px.setDevicePixelRatio(scale)
    px.fill(Qt.GlobalColor.transparent)
    painter = QPainter(px)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
    painter.setPen(Qt.PenStyle.NoPen)
    painter.setBrush(QColor(color_hex))
    painter.drawEllipse(0, 0, diameter, diameter)
    painter.end()
    return QIcon(px)


class _TraceHealthDetailDialog(QDialog):
    """Trace Health detail popup opened from the status-bar pill.

    Text and structure mirror web's TraceHealthBadge.vue ``.th-pop`` exactly
    (status word · issue count, the same explanatory note verbatim, and a
    per-check list with a colored severity dot, summary, and Range/Limited
    meta lines) — the native window titlebar/close stands in for the web
    popup's own header row and ✕ button, since Qt already provides those.
    """

    _WIDTH = 460

    def __init__(self, result: dict, parent=None, *, is_dark: bool = True,
                 ui_font_size: int = UI_FONT_SIZE) -> None:
        super().__init__(parent)
        self.setWindowTitle("Trace Health")
        self.setModal(True)
        c = MainWindow._theme_tokens(is_dark)
        # Floor at 9pt regardless of the app's own (often compact, 6-8pt)
        # toolbar/status-bar font: this is a detail popup meant to be read,
        # not a dense chrome control, so it should never shrink below legible
        # — only scale UP if the user's chosen UI font is already larger.
        ui_px = _clamp_ui_font_px(ui_font_size, UI_FONT_SIZE)
        self.setFont(_application_ui_font(ui_px))
        ui_fs = _ui_font_stylesheet_size(ui_px)
        status_fs = _ui_font_stylesheet_size(ui_px + 2)
        meta_fs = ui_fs
        note_fs = ui_fs

        status = str(result.get("status") or "pass")
        n = int(result.get("issue_count") or 0)
        label = trace_health_status_label(status)
        status_color = {"pass": c["sem_ok"], "caution": c["sem_warn"],
                        "insufficient": c["sem_err"]}.get(status, c["text"])
        checks = list(result.get("checks") or [])

        def _fmt_range(rng: dict) -> str:
            lo = rng.get("lo", rng.get("start"))
            hi = rng.get("hi", rng.get("end"))
            if lo is None or hi is None:
                return ""
            return f"{lo} – {hi}"

        outer = QVBoxLayout(self)
        outer.setContentsMargins(*_DIALOG_MARGINS)
        outer.setSpacing(0)

        status_row = QHBoxLayout()
        status_row.setSpacing(6)
        status_lbl = QLabel(label)
        status_lbl.setStyleSheet(f"font-weight:600; font-size:{status_fs}; color:{status_color};")
        status_row.addWidget(status_lbl)
        sub_lbl = QLabel(f"· {n} structural issue(s)")
        sub_lbl.setStyleSheet(f"font-size:{ui_fs}; color:{c['sub_text']};")
        status_row.addWidget(sub_lbl)
        status_row.addStretch(1)
        outer.addLayout(status_row)

        note = QLabel(
            "Structural checks on the parsed event model, independent of AI and of "
            "<i>Trace Health (TICK)</i>. Passing means the statistics below rest on a "
            "consistent event stream — not that the system is healthy.")
        note.setTextFormat(Qt.TextFormat.RichText)
        note.setWordWrap(True)
        note.setStyleSheet(f"font-size:{note_fs}; color:{c['sub_text']}; margin-top:6px;")
        outer.addWidget(note)

        if not checks:
            ok_line = QLabel("No structural issues detected in the analysed range.")
            ok_line.setWordWrap(True)
            ok_line.setStyleSheet(f"font-size:{note_fs}; color:{c['sub_text']}; margin-top:10px;")
            outer.addWidget(ok_line)
        else:
            scroll = QScrollArea()
            scroll.setWidgetResizable(True)
            scroll.setFrameShape(QFrame.Shape.NoFrame)
            scroll.setMaximumHeight(420)
            scroll.setStyleSheet("background:transparent; border:none;")
            list_host = QWidget()
            list_host.setStyleSheet("background:transparent;")
            list_lay = QVBoxLayout(list_host)
            list_lay.setContentsMargins(0, 8, 0, 0)
            list_lay.setSpacing(0)
            sev_color = {"warning": c["sem_warn"], "error": c["sem_err"]}
            for i, chk in enumerate(checks):
                row = QWidget()
                row.setObjectName("trace_health_row")
                row_border = f"border-top:1px solid {c['sep']};" if i > 0 else ""
                # By name: without it every label in the row gets the line too.
                row.setStyleSheet(
                    f"QWidget#trace_health_row {{ background:transparent; {row_border} }}")
                row_lay = QHBoxLayout(row)
                row_lay.setContentsMargins(0, 10, 0, 10)
                row_lay.setSpacing(10)
                dot = QLabel()
                dot.setPixmap(_status_dot_icon(
                    sev_color.get(str(chk.get("severity") or ""), c["sub_text"]), 8
                ).pixmap(8, 8))
                # 4 px above the dot, which would cut it in half at 8 px high.
                dot.setFixedSize(8, 12)
                dot.setContentsMargins(0, 4, 0, 0)
                row_lay.addWidget(dot, 0, Qt.AlignmentFlag.AlignTop)
                body = QVBoxLayout()
                body.setSpacing(2)
                summary = QLabel(str(chk.get("summary") or ""))
                summary.setWordWrap(True)
                summary.setStyleSheet(f"font-size:{ui_fs}; color:{c['text']};")
                body.addWidget(summary)
                range_text = _fmt_range(chk.get("affected_range") or {})
                if range_text:
                    rng_lbl = QLabel(f"Range: {range_text}")
                    rng_lbl.setStyleSheet(f"font-size:{meta_fs}; color:{c['sub_text']};")
                    body.addWidget(rng_lbl)
                limits = [str(m) for m in (chk.get("metric_limitations") or []) if str(m)]
                if limits:
                    lim_lbl = QLabel(f"Limited: {', '.join(limits)}")
                    lim_lbl.setWordWrap(True)
                    lim_lbl.setStyleSheet(f"font-size:{meta_fs}; color:{c['sub_text']};")
                    body.addWidget(lim_lbl)
                row_lay.addLayout(body, 1)
                list_lay.addWidget(row)
            scroll.setWidget(list_host)
            outer.addWidget(scroll)
            # As high as its rows are at this width, if that is not too much.
            list_host.ensurePolished()
            scroll.setMinimumHeight(min(260, list_lay.heightForWidth(self._WIDTH - 36)))

        avail = metric_availability_lines(result)
        if avail:
            avail_lbl = QLabel("Not fully available:\n" + "\n".join(avail))
            avail_lbl.setWordWrap(True)
            avail_lbl.setStyleSheet(
                f"font-size:{note_fs}; color:{c['sub_text']}; margin-top:8px;")
            outer.addWidget(avail_lbl)

        self.setMinimumWidth(400)
        self.resize(self._WIDTH, max(self.sizeHint().height(), outer.heightForWidth(self._WIDTH)))


# ---- Live UI-font rescale for widgets styled once at construction ---------
# Widgets restyle through _apply_theme / apply_ui_font_size when the UI font
# changes, but some set a stylesheet only in __init__. After those hooks run,
# any widget whose stylesheet is still byte-identical gets its px font sizes
# rescaled. The first-seen stylesheet and its pt are kept on the widget so
# repeated changes scale from the original values instead of compounding
# rounding. Widgets whose text size is not the UI font (e.g. snapshot
# annotations) opt out with the _UI_PX_FIXED_PROP property.
_UI_PX_FIXED_PROP = "btfFixedFontSize"
_UI_PX_REF_PROP = "btfUiPxRef"
_UI_PX_DECL_RE = re.compile(r"(font-size\s*:\s*)(\d+)px")


def _snapshot_px_stylesheets() -> dict:
    """``{id(widget): (widget, styleSheet)}`` for widgets with px font sizes."""
    out = {}
    for w in QApplication.allWidgets():
        ss = w.styleSheet()
        if ss and "font-size" in ss and _UI_PX_DECL_RE.search(ss):
            out[id(w)] = (w, ss)
    return out


def _rescale_stale_px_stylesheets(before: dict, old_pt: int, new_pt: int) -> int:
    """Rescale px font sizes of widgets nobody restyled; returns how many changed."""
    if not before or old_pt == new_pt or old_pt <= 0:
        return 0
    changed = 0
    for w in QApplication.allWidgets():
        prev = before.get(id(w))
        if prev is None or prev[0] is not w or w.property(_UI_PX_FIXED_PROP):
            continue
        ss = w.styleSheet()
        if ss != prev[1]:
            continue  # restyled by its own hook at the new size
        ref = w.property(_UI_PX_REF_PROP)
        if isinstance(ref, (list, tuple)) and len(ref) == 3 and ref[2] == ss:
            ref_ss, ref_pt = str(ref[0]), int(ref[1])
        else:
            ref_ss, ref_pt = ss, int(old_pt)
        scale = new_pt / max(ref_pt, 1)
        new_ss = _UI_PX_DECL_RE.sub(
            lambda m: f"{m.group(1)}{max(UI_TEXT_MIN_PX, int(round(int(m.group(2)) * scale)))}px",
            ref_ss)
        if new_ss != ss:
            w.setStyleSheet(new_ss)
            changed += 1
        w.setProperty(_UI_PX_REF_PROP, [ref_ss, ref_pt, new_ss])
    return changed


def _app_palette(c: Dict[str, str]) -> QPalette:
    """The colors *c* of a theme for what the stylesheet does not reach."""
    palette = QPalette()
    palette.setColor(QPalette.Window,          QColor(c['win_bg']))
    palette.setColor(QPalette.WindowText,      QColor(c['text']))
    palette.setColor(QPalette.Base,            QColor(c['win_base']))
    palette.setColor(QPalette.AlternateBase,   QColor(c['view_alt']))
    palette.setColor(QPalette.Text,            QColor(c['text']))
    palette.setColor(QPalette.PlaceholderText, QColor(c['fg_dim']))
    palette.setColor(QPalette.Button,          QColor(c['control']))
    palette.setColor(QPalette.ButtonText,      QColor(c['text']))
    palette.setColor(QPalette.Highlight,       QColor(c['selection_bg']))
    palette.setColor(QPalette.HighlightedText, QColor(c['text']))
    palette.setColor(QPalette.Link,            QColor(c['accent_ui']))
    for _role in (QPalette.Text, QPalette.WindowText, QPalette.ButtonText):
        palette.setColor(QPalette.ColorGroup.Disabled, _role, QColor(c['disabled']))
    palette.setColor(QPalette.ToolTipBase,     QColor(c['tooltip_bg']))
    palette.setColor(QPalette.ToolTipText,     QColor(c['tooltip_fg']))
    return palette


def _app_stylesheet(is_dark: bool, px: int) -> str:
    """The app-wide stylesheet at an interface text size of *px*.

    Shapes, spacing and colors are those of the Rust app: see ``ui_theme`` for
    the colors and ``config.UI_RADIUS_*`` for the radii.
    """
    c = skin_tokens(is_dark)
    fs = _ui_font_stylesheet_size(px)
    small = _ui_font_stylesheet_size(max(UI_TEXT_MIN_PX, round(px * 0.88)))
    h, row = _ctrl_h(px), _row_h(px)
    pad = _qss_pad(px, h)            # push buttons
    pad_edit = _qss_pad(px, h, 2)    # line edits and combo boxes add 2 px
    pad_spin = _qss_pad(px, h, 7)    # the editor in a spin box is higher
    pad_small = _qss_pad(px, h - 4)
    pad_row = _qss_pad(px, row + 4)
    pad_chip = _qss_pad(round(px * 0.88), h - 6, 1)
    line = QFontMetrics(_application_ui_font(px)).height()
    r_xs, r_sm, r_md, r_lg = UI_RADIUS_XS, UI_RADIUS_SM, UI_RADIUS_MD, UI_RADIUS_LG
    # Cards tinted by what they tell; a label on its own has the padding of one.
    washes = "\n".join(
        f'    QFrame[wash="{name}"] {{ background:{wash(is_dark, str(c[key]))};'
        f" border:1px solid {wash_border(is_dark, str(c[key]))}; border-radius:{r_md}px; }}\n"
        f'    QLabel[wash="{name}"] {{ padding:8px 11px; }}'
        for name, key in (("err", "sem_err"), ("ok", "sem_ok"), ("warn", "sem_warn"), ("dim", "fg_dim")))
    # A pill (web --app-r-pill): Qt draws square corners when the radius is
    # more than half the height (the text and 1 px around).
    line_s = QFontMetrics(_application_ui_font(max(UI_TEXT_MIN_PX, round(px * 0.88)))).height()
    count_r = (line_s + 2) // 2
    pill_r = (line + 8) // 2
    chip_accent = c["accent_ui"]
    warn = c["sem_warn"]
    img = _qss_image
    dim, fg = c["fg_dim"], c["text"]
    return f"""
    /* border-radius here only looks right because eventFilter() below
       sets WA_TranslucentBackground on the native QToolTip window the
       moment it's shown — without that, the native window stays an
       opaque rectangle regardless of QSS, and the corners this radius
       cuts away would show through as a stray square frame. If that event
       filter ever stops running, drop this radius rather than leaving it. */
    QToolTip  {{ background:{c['tooltip_bg']}; color:{c['tooltip_fg']}; border:1px solid {c['tooltip_border']};
                 padding:4px 8px; border-radius:{r_md}px; font-size:{fs}; }}
    QMenuBar  {{ background:{c['bar']}; color:{fg}; font-size:{fs}; padding:2px; spacing:0; border:none; }}
    QMenuBar::item {{ background:transparent; padding:5px 6px; border-radius:{r_sm}px; }}
    QMenuBar::item:selected {{ background:{c['hover']}; color:{fg}; }}
    QMenuBar::item:pressed {{ background:{c['pressed']}; }}
    QMenu     {{ background:{c['menu_bg']}; color:{fg}; font-size:{fs};
                 border:1px solid {c['sep']}; border-radius:{r_lg}px; padding:5px; }}
    QMenu::item {{ padding:{pad_row}px 14px {pad_row}px 10px; border-radius:{r_sm}px; }}
    QMenu::item:selected {{ background:{c['hover']}; color:{fg}; }}
    /* QMenu's own `color` above is a flat override that otherwise wins over
       Qt's normal palette-driven disabled-state dimming, so a disabled
       action would look like an enabled one. Needs its own rule. */
    QMenu::item:disabled {{ color:{c['tb_disabled']}; background:transparent; }}
    QMenu::separator {{ height:1px; background:{c['sep']}; margin:5px 8px; }}
    QMenu::indicator {{ width:16px; height:16px; left:6px; }}
    QMenu::indicator:checked {{ image:{img('check', c['accent_ui'], 16)}; }}
    QMenu::right-arrow {{ image:{img('right', dim, 16)}; width:16px; height:16px; margin-right:4px; }}
    QToolBar  {{ background:{c['bar']}; color:{fg}; border:none; spacing:2px;
                 padding:4px; font-size:{fs}; border-bottom:1px solid {c['sep']}; }}
    QToolBar::separator {{ width:1px; background:{c['sep']}; margin:7px 4px; }}
    QToolButton {{ font-size:{fs}; color:{fg}; background:transparent; border:none;
                 border-radius:{r_md}px; padding:3px; }}
    QToolButton:hover    {{ background:{c['hover']}; color:{fg}; }}
    QToolButton:pressed  {{ background:{c['pressed']}; color:{fg}; }}
    QToolButton:checked  {{ background:{c['selected']}; color:{c['on_selected']}; }}
    QToolButton:disabled {{ color:{c['tb_disabled']}; background:transparent; }}
    QToolButton:checked:disabled {{ background:{c['selected']}; }}
    QToolButton::menu-indicator {{ image:{img('down', dim, 10)}; width:10px; height:10px;
                 subcontrol-origin:padding; subcontrol-position:right center; right:6px; }}
    QToolButton[popupMode="1"]::menu-button {{ border:none; width:14px; }}
    /* Qt makes tool buttons 3px larger than their style says. */
    QToolBar QToolButton {{ min-height:{h - 9}px; min-width:{h - 9}px; padding:3px; }}
    QToolBar QToolButton[toolButtonStyle="2"] {{ padding:3px 2px 3px 5px; }}
    QToolBar QComboBox {{ padding-top:{_qss_pad(px, h - 2)}px; padding-bottom:{_qss_pad(px, h - 2)}px; }}
    QStatusBar  {{ background:{c['bar']}; color:{c['status_text']}; font-size:{fs};
                   border-top:1px solid {c['sep']}; }}
    QStatusBar::item {{ border:none; }}
    QStatusBar QSizeGrip {{ background:transparent; image:none; width:8px; }}
    QStatusBar QLabel {{ font-size:{fs}; color:{c['sub_text']}; }}
    QStatusBar QLabel#zoomScaleLabel {{ font-size:{fs}; color:{c['status_text']}; }}
    QStatusBar QCheckBox {{ font-size:{fs}; color:{c['sub_text']}; padding:0 4px; }}
    /* Trace Health pill: the dot is an icon (see _status_dot_icon), not
       paintable via QSS alone. */
    QToolButton#statusHealthBtn {{
        border:1px solid {c['control_border']}; border-radius:{pill_r}px; padding:2px 12px 2px 10px;
        margin:3px 0; background:{c['control']}; color:{fg}; font-weight:600; font-size:{fs};
    }}
    QToolButton#statusHealthBtn:hover {{ background:{c['hover']}; }}
    QToolButton#statusHealthBtn[healthStatus="pass"] {{ background:{wash(is_dark, c['sem_ok'])}; border-color:{wash_border(is_dark, c['sem_ok'])}; }}
    QToolButton#statusHealthBtn[healthStatus="caution"] {{ background:{wash(is_dark, warn)}; border-color:{wash_border(is_dark, warn)}; }}
    QToolButton#statusHealthBtn[healthStatus="insufficient"] {{ background:{wash(is_dark, c['sem_err'])}; border-color:{wash_border(is_dark, c['sem_err'])}; }}
    QLabel      {{ font-size:{fs}; }}
    /* Unified context strip: one zone; each bar keeps its semantic colour as
       a 3px left stripe. */
    QWidget#context_strip {{
        background:{c['bar']};
        border-bottom:1px solid {c['sep']};
    }}
    QWidget#trace_quality_banner {{
        background:transparent; color:{fg};
        border-left:3px solid {warn};
    }}
    QWidget#trace_quality_banner QLabel#trace_quality_summary {{
        color:{fg}; font-size:{fs};
    }}
    QWidget#trace_quality_details {{
        background:transparent; color:{fg};
        border-left:3px solid {warn};
        border-top:1px solid {c['sep']};
    }}
    QWidget#trace_quality_details QLabel {{
        color:{fg}; font-size:{small};
    }}
    QWidget#cursor_scope_banner {{
        background:transparent; color:{fg};
        border-left:3px solid {c['accent']};
        border-top:1px solid {c['sep']};
    }}
    QWidget#cursor_scope_banner QLabel#cursor_scope_prompt {{
        color:{fg}; font-size:{fs};
    }}
    QWidget#cursor_scope_banner QLabel#cursor_scope_warn {{
        color:{c['sub_text']}; font-size:{small};
    }}
    QWidget#cursor_scope_banner QToolButton#cursor_scope_close {{
        background:transparent; border:none; border-radius:{r_sm}px;
        padding:0;
    }}
    QWidget#cursor_scope_banner QToolButton#cursor_scope_close:hover {{
        background:{c['hover']};
    }}
    QWidget#stats_ref_chrome {{ background:{c['win_bg']}; border:none; border-bottom:1px solid {c['sep']}; }}
    QLabel#stats_ref_breadcrumb {{ color:{dim}; }}
    QWidget#stats_ref_side {{ background:{c['win_bg']}; border:none; border-right:1px solid {c['sep']}; }}
    QListWidget#stats_ref_toc {{ background:transparent; border:none; }}
    QListWidget#stats_ref_toc::item {{ border:none; border-radius:{r_md}px; padding:4px 9px; margin:0 6px 0 0; }}
    QListWidget#stats_ref_toc::item:hover {{ background:{c['hover']}; }}
    QListWidget#stats_ref_toc::item:selected {{ background:{c['tb_checked_bg']}; color:{fg}; }}
    QListWidget#stats_ref_toc::item:disabled {{ background:transparent; color:{dim}; }}
    QWidget#evidence_inspector_bar {{
        background:transparent; color:{fg};
        border-left:3px solid {c['accent']};
        border-top:1px solid {c['sep']};
    }}
    QWidget#evidence_inspector_bar QLabel#evidence_inspector_text {{
        color:{c['sub_text']}; font-size:{small};
    }}
    QPushButton#helper_banner_btn {{
        background:{c['control']}; color:{fg};
        border:1px solid {c['control_border']}; border-radius:{r_md}px;
        padding:{pad_small}px 12px; font-size:{fs}; min-height:0;
    }}
    QPushButton#helper_banner_btn:hover {{ background:{c['hover']}; }}
    QPushButton#helper_banner_btn:disabled {{
        color:{c['tb_disabled']}; background:{c['disabled_bg']}; border-color:{c['sep']};
    }}
    QPushButton#helper_banner_btn_primary {{
        background:{c['accent']}; color:{c['on_accent']};
        border:1px solid {c['accent']}; border-radius:{r_md}px;
        padding:{pad_small}px 12px; font-size:{fs}; font-weight:600; min-height:0;
    }}
    QPushButton#helper_banner_btn_primary:hover {{
        background:{c['accent_hover']}; border-color:{c['accent_hover']};
    }}
    QWidget#activity_rail {{ background:{c['bar']};
                             border-right:1px solid {c['sep']}; }}
    QToolButton#act_btn {{ background:transparent; border:none; padding:0;
                           margin:2px 4px; border-radius:{r_md + 1}px; }}
    QToolButton#act_btn:hover {{ background:{c['hover']}; }}
    QToolButton#act_btn:pressed {{ background:{c['pressed']}; }}
    QToolButton#act_btn:focus {{ border:2px solid {c['focus']}; }}
    QToolButton#act_btn:disabled {{ background:transparent; }}
    QWidget#demo_status_banner {{
        background:{wash(is_dark, c['accent'])}; color:{fg}; padding:0px;
        border-bottom:1px solid {wash_border(is_dark, c['accent'])};
    }}
    QWidget#demo_status_banner QPushButton {{
        background:transparent; border:none; border-radius:{r_sm}px; padding:0;
        color:{fg};
    }}
    QWidget#demo_status_banner QPushButton:hover {{ background:{c['hover']}; }}
    QWidget#demo_status_banner QPushButton:disabled {{ color:{c['tb_disabled']}; }}
    QWidget#demo_status_banner QComboBox {{ padding:2px 24px 2px 8px; font-size:{fs}; }}
    QWidget#demo_status_banner QLabel {{ color:{fg}; font-size:{fs}; }}
    QCheckBox, QRadioButton {{ font-size:{fs}; color:{fg}; spacing:8px; background:transparent; }}
    QCheckBox:disabled, QRadioButton:disabled {{ color:{c['tb_disabled']}; }}
    QCheckBox::indicator, QGroupBox::indicator, QTreeView::indicator, QListView::indicator, QTableView::indicator {{
                 width:14px; height:14px; border-radius:4px;
                 border:1px solid {c['cb_border']}; background:{c['cb_bg']}; }}
    QCheckBox::indicator:hover {{ border-color:{dim}; }}
    QCheckBox::indicator:checked, QGroupBox::indicator:checked, QTreeView::indicator:checked, QListView::indicator:checked, QTableView::indicator:checked {{
                 background:{c['accent']}; border-color:{c['accent']};
                 image:{img('check', c['on_accent'], 14)}; }}
    QCheckBox::indicator:checked:hover {{ background:{c['accent_hover']}; border-color:{c['accent_hover']}; }}
    QCheckBox::indicator:indeterminate {{ background:{c['accent']}; border-color:{c['accent']};
                 image:{img('dash', c['on_accent'], 14)}; }}
    QCheckBox::indicator:disabled {{ background:{c['disabled_bg']}; border-color:{c['sep']}; image:none; }}
    QCheckBox::indicator:checked:disabled {{ image:{img('check', c['tb_disabled'], 14)}; }}
    QCheckBox::indicator:focus, QRadioButton::indicator:focus {{ border-color:{c['focus']}; }}
    QRadioButton::indicator {{ width:14px; height:14px; border-radius:8px;
                 border:1px solid {c['cb_border']}; background:{c['cb_bg']}; }}
    QRadioButton::indicator:hover {{ border-color:{dim}; }}
    QRadioButton::indicator:checked {{ background:{c['accent']}; border-color:{c['accent']};
                 image:{img('dot', c['on_accent'], 14)}; }}
    QSpinBox, QDoubleSpinBox, QDateTimeEdit {{ background:{c['input_bg']}; color:{c['input_fg']};
                 border:1px solid {c['input_border']}; border-radius:{r_md}px; font-size:{fs};
                 padding:{pad_spin}px 24px {pad_spin}px 8px;
                 selection-background-color:{c['selection_bg']}; selection-color:{fg}; }}
    QSpinBox:hover, QDoubleSpinBox:hover {{ border-color:{c['input_hover']}; }}
    QSpinBox:focus, QDoubleSpinBox:focus {{ border-color:{c['focus']}; }}
    QSpinBox:disabled, QDoubleSpinBox:disabled {{ color:{c['tb_disabled']}; background:{c['disabled_bg']}; border-color:{c['sep']}; }}
    QSpinBox::up-button, QDoubleSpinBox::up-button, QSpinBox::down-button, QDoubleSpinBox::down-button {{
                 subcontrol-origin:border; width:22px; border:none; background:transparent; }}
    QSpinBox::up-button, QDoubleSpinBox::up-button {{ subcontrol-position:top right;
                 border-top-right-radius:{r_md}px; margin:1px 1px 0 0; }}
    QSpinBox::down-button, QDoubleSpinBox::down-button {{ subcontrol-position:bottom right;
                 border-bottom-right-radius:{r_md}px; margin:0 1px 1px 0; }}
    QSpinBox::up-button:hover, QDoubleSpinBox::up-button:hover,
    QSpinBox::down-button:hover, QDoubleSpinBox::down-button:hover {{ background:{c['hover']}; }}
    QSpinBox::up-arrow, QDoubleSpinBox::up-arrow {{ image:{img('up', dim, 10)}; width:10px; height:10px; }}
    QSpinBox::down-arrow, QDoubleSpinBox::down-arrow {{ image:{img('down', dim, 10)}; width:10px; height:10px; }}
    QSpinBox::up-arrow:off, QDoubleSpinBox::up-arrow:off {{ image:{img('up', c['tb_disabled'], 10)}; }}
    QSpinBox::down-arrow:off, QDoubleSpinBox::down-arrow:off {{ image:{img('down', c['tb_disabled'], 10)}; }}
    QLineEdit   {{ background:{c['input_bg']}; color:{c['input_fg']};
                 border:1px solid {c['input_border']}; border-radius:{r_md}px; font-size:{fs};
                 padding:{pad_edit}px 8px;
                 selection-background-color:{c['selection_bg']}; selection-color:{fg}; }}
    QLineEdit:hover {{ border-color:{c['input_hover']}; }}
    QLineEdit:focus {{ border-color:{c['focus']}; }}
    QLineEdit:disabled {{ color:{c['tb_disabled']}; background:{c['disabled_bg']}; border-color:{c['sep']}; }}
    /* The editor in a cell of a table or list, and that of a combo box. */
    QAbstractItemView QLineEdit {{ padding:0 4px; border-radius:{r_xs}px; }}
    QComboBox QLineEdit, QAbstractSpinBox QLineEdit {{ padding:0; border:none; background:transparent; }}
    QPlainTextEdit, QTextEdit, QTextBrowser {{
                 background:{c['input_bg']}; color:{c['input_fg']};
                 border:1px solid {c['input_border']}; border-radius:{r_md}px; padding:4px;
                 selection-background-color:{c['selection_bg']}; selection-color:{fg}; }}
    QPlainTextEdit:focus, QTextEdit:focus {{ border-color:{c['focus']}; }}
    QComboBox   {{ background:{c['control']}; color:{fg};
                 border:1px solid {c['input_border']}; border-radius:{r_md}px; font-size:{fs};
                 padding:{pad_edit}px 26px {pad_edit}px 10px; }}
    /* Qt takes the width of the arrow off the editor by itself. */
    QComboBox:editable {{ padding-right:2px; }}
    QComboBox:hover {{ background:{c['hover']}; }}
    QComboBox:focus, QComboBox:on {{ border-color:{c['focus']}; }}
    QComboBox:disabled {{ color:{c['tb_disabled']}; background:{c['disabled_bg']}; border-color:{c['sep']}; }}
    QComboBox::drop-down {{ subcontrol-origin:padding; subcontrol-position:center right;
                 width:24px; border:none; background:transparent; }}
    QComboBox::down-arrow {{ image:{img('down', dim, 16)}; width:16px; height:16px; }}
    QComboBox::down-arrow:disabled {{ image:{img('down', c['tb_disabled'], 16)}; }}
    QComboBox QAbstractItemView {{ background:{c['combo_view_bg']}; color:{fg};
                 border:1px solid {c['sep']}; border-radius:{r_md}px; padding:4px; outline:0;
                 selection-background-color:{c['selected']}; selection-color:{c['on_selected']};
                 font-size:{fs}; }}
    QComboBox QAbstractItemView::item {{ padding:0 8px; min-height:{row}px; border-radius:{r_sm}px; }}
    QComboBox QAbstractItemView::item:selected {{ background:{c['selected']}; color:{c['on_selected']}; }}
    QSlider::groove:horizontal {{ height:4px; border-radius:2px; background:{c['control_border']}; }}
    QSlider::sub-page:horizontal {{ height:4px; border-radius:2px; background:{c['accent']}; }}
    QSlider::handle:horizontal {{ width:12px; height:12px; margin:-6px 0; border-radius:8px;
                 background:{c['win_base']}; border:2px solid {c['accent']}; }}
    QSlider::handle:horizontal:hover {{ background:{c['hover']}; }}
    QSlider::groove:horizontal:disabled, QSlider::sub-page:horizontal:disabled {{ background:{c['sep']}; }}
    QSlider::handle:horizontal:disabled {{ border-color:{c['control_border']}; }}
    QProgressBar {{ background:{c['track']}; border:none; border-radius:4px; color:{fg};
                 text-align:center; font-size:{small}; }}
    QProgressBar::chunk {{ background:{c['accent']}; border-radius:4px; }}
    QDockWidget {{ border:none; font-size:{fs}; }}
    QDockWidget::title {{ background:{c['bar']}; color:{dim};
                          padding:6px 10px; }}
    QMainWindow::separator {{ background:{c['sep']}; width:1px; height:1px; }}
    QMainWindow::separator:hover {{ background:{c['accent']}; }}
    QPushButton {{ background:{c['control']}; color:{fg};
                 border:1px solid {c['control_border']}; border-radius:{r_md}px;
                 padding:{pad}px 14px; font-size:{fs}; }}
    QPushButton:hover   {{ background:{c['hover']}; }}
    QPushButton:pressed, QPushButton:checked {{ background:{c['pressed']}; }}
    QPushButton:focus   {{ border-color:{c['focus']}; }}
    QPushButton:disabled {{ color:{c['tb_disabled']}; background:{c['disabled_bg']}; border-color:{c['sep']}; }}
    QPushButton[role="primary"], QDialogButtonBox QPushButton:default {{
                 background:{c['accent']}; color:{c['on_accent']};
                 border-color:{c['accent']}; font-weight:600; }}
    QPushButton[role="primary"]:hover, QPushButton[role="primary"]:pressed,
    QDialogButtonBox QPushButton:default:hover {{
                 background:{c['accent_hover']}; border-color:{c['accent_hover']}; }}
    QPushButton[role="primary"]:focus {{ border:2px solid {mix_hex(c['accent'], fg, 0.5)};
                 padding:{pad - 1}px 13px; }}
    QPushButton[role="primary"]:disabled {{ color:{c['tb_disabled']};
                 background:{c['disabled_bg']}; border-color:{c['sep']}; }}
    QPushButton[role="warn"] {{ background:{wash(is_dark, warn)}; border-color:{wash_border(is_dark, warn)}; }}
    QPushButton[role="warn"]:hover {{ background:{mix_hex(wash(is_dark, warn), warn, 0.12)}; }}
    /* A choice of a few in a row, the current one on a raised card. */
    QFrame#segment_track {{ background:{c['track']}; border:none; border-radius:{r_md}px; }}
    QPushButton[role="segment"] {{ background:transparent; border:1px solid transparent; color:{dim};
                 border-radius:{r_sm}px; padding:{_qss_pad(px, h - 6)}px 12px; }}
    QPushButton[role="segment"]:hover {{ background:{c['hover']}; }}
    QPushButton[role="segment"]:checked {{ background:{c['segment']}; border-color:{c['sep']};
                 color:{fg}; font-weight:600; }}
    QPushButton[role="segment"]:focus {{ border-color:{c['focus']}; }}
    /* A tool button that opens a menu, beside push buttons. */
    QToolButton[role="menu"] {{ background:{c['control']}; color:{fg};
                 border:1px solid {c['control_border']}; border-radius:{r_md}px;
                 padding:{max(0, pad - 2)}px 27px {max(0, pad - 1)}px 11px; }}
    QToolButton[role="menu"]:hover {{ background:{c['hover']}; }}
    QToolButton[role="menu"]:pressed {{ background:{c['pressed']}; }}
    QToolButton[role="menu"]:disabled {{ color:{c['tb_disabled']}; background:{c['disabled_bg']}; border-color:{c['sep']}; }}
    QToolButton[role="menu"]::menu-indicator {{ image:{img('down', dim, 16)}; width:16px; height:16px; right:6px; }}
    QLabel[role="chip"] {{ background:{c['track']}; color:{dim}; border-radius:{r_sm}px; padding:3px 8px; }}
    QPushButton[role="quiet"] {{ background:transparent; border-color:transparent; padding:{pad}px 10px; }}
    QPushButton[role="quiet"]:hover {{ background:{c['hover']}; }}
    QPushButton[role="quiet"]:focus {{ border-color:{c['focus']}; }}
    QMessageBox QLabel, QInputDialog QLabel {{ font-size:{fs}; font-weight:400; }}
    QInputDialog QLineEdit {{ min-width:{px * 22}px; }}
    QDialogButtonBox QPushButton {{ min-width:60px; }}
    /* The button to go on with is the last one, on all systems. */
    QDialogButtonBox {{ button-layout:3; dialogbuttonbox-buttons-have-icons:0; }}
    QListWidget, QTreeWidget, QListView, QTreeView {{ background:{c['win_base']}; color:{fg};
                 border:1px solid {c['sep']}; border-radius:{r_lg}px; padding:4px; outline:0; font-size:{fs}; }}
    QListWidget::item, QTreeWidget::item {{ font-size:{fs}; border-radius:{r_sm}px; padding:3px 6px; }}
    QListWidget::item:selected, QTreeWidget::item:selected {{ background:{c['selected']}; color:{c['on_selected']}; }}
    QListWidget::item:hover:!selected, QTreeWidget::item:hover:!selected {{ background:{c['hover']}; }}
    QTableWidget, QTableView {{ background:{c['win_base']}; color:{fg}; alternate-background-color:{c['view_alt']};
                 border:1px solid {c['sep']}; border-radius:{r_md}px; font-size:{fs}; outline:0;
                 gridline-color:{c['sep']}; selection-background-color:{c['selected']};
                 selection-color:{c['on_selected']}; }}
    QTreeWidget#corridorInspectorTree {{ border-radius:{r_md}px; padding:0; show-decoration-selected:1; }}
    QTreeWidget#corridorInspectorTree::item {{ border-radius:0; border:none; padding:3px 0; }}
    QTreeWidget#corridorInspectorTree QHeaderView::section {{ background:{c['view_alt']}; color:{dim};
                 border:none; border-bottom:1px solid {c['sep']}; padding:5px 6px; font-weight:600; }}
    QTreeWidget#corridorInspectorTree QHeaderView::up-arrow {{ image:{img('up', c['accent_ui'], 10)}; width:10px; height:10px; }}
    QTreeWidget#corridorInspectorTree QHeaderView::down-arrow {{ image:{img('down', c['accent_ui'], 10)}; width:10px; height:10px; }}
    QTableWidget#stats_table {{ background:{c['win_base']}; color:{fg};
                 border:none; gridline-color:transparent; }}
    QTableWidget#stats_table::item {{ color:{fg};
                 border:none; padding:0px 6px; }}
    QHeaderView {{ background:{c['view_alt']}; border:none; }}
    QHeaderView#stats_table_header::section {{ background:{c['view_alt']};
                 color:{dim}; border:none; padding:0px 10px 0px 6px; }}
    QTableCornerButton::section {{ background:{c['view_alt']}; border:none; }}
    QLabel#small_text {{ font-size:{small}; }}
    QLabel#analysisDetailTitle {{ font-size:{_ui_font_stylesheet_size(round(px * 1.1))}; font-weight:600; }}
    QListWidget#findings_list::item {{ padding:0; }}
    QLabel[strong="true"] {{ font-weight:600; }}
    QLabel[tone="dim"] {{ color:{dim}; }}
    QLabel[tone="link"] {{ color:{readable_on(c['workspace'], c['accent_ui'], 4.5)}; }}
    QLabel[tone="ok"] {{ color:{readable_on(c['workspace'], c['success'], 4.5)}; }}
    QLabel[tone="warn"] {{ color:{readable_on(c['workspace'], c['warning'], 4.5)}; }}
    QLabel[tone="err"] {{ color:{readable_on(c['workspace'], c['destructive'], 4.5)}; }}
    QWidget#stats_summary {{ background:{c['win_base']}; border:1px solid {c['sep']};
                 border-radius:{UI_RADIUS_LG}px; }}
    QWidget#stats_section_header_row {{ background:transparent; border-radius:{UI_RADIUS_MD}px; }}
    QWidget#stats_section_header_row:hover {{ background:{c['hover']}; }}
    QLabel#marks_panel_hdr {{ color:{dim}; font-weight:600;
                 padding:4px 2px 2px; }}
    QLabel#marks_sub_hdr  {{ color:{fg}; font-weight:600;
                 padding:4px 0 4px; }}
    QListWidget#marks_list {{ background:{c['input_bg']}; border-radius:{r_md}px; padding:4px; }}
    QListWidget#marks_list::item {{ padding:0; }}
    /* The rows of the Cursors and Marks lists */
    QLabel#mark_time {{ color:{dim}; }}
    QPushButton#cursor_time {{ border:none; background:transparent; text-align:left; padding:0 2px; }}
    QPushButton#cursor_time:hover {{ color:{c['accent_ui']}; text-decoration:underline; }}
    QLineEdit#mark_label {{ background:transparent; border:1px solid transparent;
                 border-radius:{r_sm}px; padding:2px 6px; }}
    QLineEdit#mark_label:hover {{ border-color:{c['control_border']}; }}
    QLineEdit#mark_label:focus {{ border-color:{c['focus']}; background:{c['input_bg']}; }}
    QToolButton#row_close {{ padding:0; border-radius:{r_sm}px; }}
    QToolButton#row_close:hover {{ background:{c['pressed']}; }}
{washes}
    QCheckBox[tone="warn"] {{ color:{readable_on(c['workspace'], c['warning'], 4.5)}; }}
    QFrame#nb_card {{ background:{c['win_base']}; border:1px solid {c['sep']}; border-radius:{r_lg}px; }}
    QFrame#nb_card[stale="true"], QFrame#nb_card[broken="true"] {{ border-color:{wash_border(is_dark, c['warning'])}; }}
    QFrame#nb_side {{ background:transparent; border:1px solid {c['sep']}; border-radius:{r_lg}px; }}
    QLabel#nb_state {{ border:1px solid {c['control_border']}; border-radius:{(line + 8) // 2}px; padding:3px 11px 3px 23px; }}
    QLabel#nb_pill, QLabel#nb_chip {{ background:{c['menu_bg']}; color:{dim}; border:1px solid {c['control_border']};
                 border-radius:{(line + 6) // 2}px; padding:2px 9px; }}
    QLabel#nb_badge {{ background:{wash(is_dark, c['fg_dim'])}; color:{dim}; border:none; border-radius:{r_sm}px; padding:1px 7px; font-weight:600; }}
    QLabel#nb_badge[kind="measured"] {{ background:{c['selected']}; color:{readable_on(c['selected'], c['accent_ui'], 4.5)}; }}
    QLabel#nb_badge[kind="estimate"] {{ background:{wash(is_dark, c['warning'])}; color:{readable_on(wash(is_dark, c['warning']), c['warning'], 4.5)}; }}
    QLabel#nb_stale {{ color:{readable_on(c['win_base'], c['warning'], 4.5)}; font-weight:600; }}
    QLabel#nb_title {{ font-size:{_ui_font_stylesheet_size(round(px * 1.25))}; }}
    QLabel#nb_heading {{ font-size:{_ui_font_stylesheet_size(round(px * 1.15))}; }}
    QLabel#nb_caption {{ font-size:{_ui_font_stylesheet_size(max(UI_TEXT_MIN_PX, round(px * 0.85)))}; }}
    QToolButton#nb_more {{ padding:{pad}px 8px; }}
    QToolButton#nb_more::menu-indicator {{ image:none; width:0; }}
    QLabel#kpi_value {{ font-size:{_ui_font_stylesheet_size(round(px * 1.35))}; }}
    QListWidget#compareRail {{ background:transparent; border:none; padding:0; }}
    QListWidget#compareRail::item {{ padding:5px 10px; margin:1px 0; border-radius:{r_md}px; }}
    QListWidget#compareRail::item:disabled {{ color:{dim}; background:transparent; margin:0; padding:0 10px 4px 10px; }}
    QTableWidget#card_table {{ border-radius:{r_md}px; }}
    QTableWidget#card_table::item {{ border:none; border-top:1px solid {c['sep']}; padding:3px 10px; }}
    QTableWidget#card_table QHeaderView {{ background:transparent; }}
    QTableWidget#card_table QHeaderView::section {{ border:none; padding:5px 10px; }}
    QLineEdit#search_field {{ padding-left:2px; }}
    QLabel#note {{ font-size:{_ui_font_stylesheet_size(max(UI_TEXT_MIN_PX, round(px * 0.92)))}; }}
    QTableWidget#card_table QHeaderView::section:first {{ border-top-left-radius:{r_md - 1}px; }}
    QTableWidget#card_table QHeaderView::section:last, QTableWidget#card_table QHeaderView::section:only-one {{ border-top-right-radius:{r_md - 1}px; }}
    QFrame#dialog_card {{ background:{c['win_base']}; border:1px solid {c['sep']}; border-radius:{r_lg}px; }}
    QFrame#marks_divider, QFrame#dialog_line {{ background-color:{c['sep']}; border:none;
                 min-height:1px; max-height:1px; }}
    /* Collapsible cards of the Marks page */
    QWidget#rp_card {{ background:{c['win_base']};
                 border:1px solid {c['sep']};
                 border-radius:{r_lg}px; }}
    QToolButton#rp_card_head {{ background:transparent; border:none; border-radius:{r_md}px;
                 color:{fg}; font-weight:600; text-align:left;
                 margin:2px; padding:5px 8px; font-size:{fs}; }}
    QToolButton#rp_card_head:hover {{ background:{c['hover']}; }}
    QToolButton#rp_card_head:focus {{ border:1px solid {c['focus']}; padding:4px 7px; }}
    QLabel#rp_card_count {{ color:{c['on_selected']};
                 background:{c['selected']}; border-radius:{count_r}px;
                 padding:1px 7px; font-size:{small}; font-weight:600; }}
    /* Right-panel icon rail and the head of each page */
    QWidget#icon_rail {{ background:{c['bar']};
                 border-left:1px solid {c['sep']}; }}
    QToolButton#rail_btn, QToolButton#rail_collapse {{ background:transparent; border:none; padding:0;
                 margin:2px 4px; border-radius:{r_md + 1}px; }}
    QToolButton#rail_btn:hover, QToolButton#rail_collapse:hover {{ background:{c['hover']}; }}
    QToolButton#rail_btn:checked {{ background:{c['selected']}; }}
    QToolButton#rail_btn:focus, QToolButton#rail_collapse:focus {{ border:2px solid {c['focus']}; }}
    QPushButton#rp_expand_btn {{ padding:{pad_small + 1}px 14px; }}
    QWidget#welcome_page {{ background:{c['workspace']}; }}
    QLabel#welcome_title {{ color:{fg}; font-size:{_ui_font_stylesheet_size(px * 1.7)};
                 font-weight:600; }}
    QLabel#welcome_msg {{ color:{dim}; }}
    QLabel#welcome_recent_hdr {{ color:{dim}; font-weight:600; }}
    QPushButton#welcome_recent {{ text-align:left; padding:{pad_row + 2}px 10px; border:none;
                 background:transparent; border-radius:{r_md}px; }}
    QPushButton#welcome_recent:hover {{ background:{c['hover']}; }}
    QWidget#rp_page_header {{ background:{c['win_bg']};
                 border-bottom:1px solid {c['sep']}; min-height:{h + 12}px; }}
    QLabel#rp_title {{ color:{fg}; font-weight:600;
                 font-size:{_ui_font_stylesheet_size(px + 1)}; }}
    QLabel#core_chip_label {{ color:{dim}; font-size:{fs}; margin-right:4px; }}
    QLabel#legend_header {{ color:{dim}; font-weight:600; }}
    QLabel#legend_cores_hint {{ color:{dim}; font-size:{small}; }}
    QListWidget#legend_task_list::item {{ padding:0 7px; }}
    /* Core filter chips: off = dim text on an empty chip. */
    QToolButton#core_chip {{ color:{c['on_selected']};
                 background:{c['selected']};
                 border:1px solid {c['selected']}; border-radius:{r_sm}px;
                 padding:{pad_chip}px 9px; margin:0; font-size:{small};
                 font-weight:600; }}
    QToolButton#core_chip:hover {{ border-color:{c['accent']}; }}
    QToolButton#core_chip:!checked {{ color:{dim}; background:transparent;
                 border-color:{c['control_border']}; }}
    QToolButton#core_chip_clear {{ color:{chip_accent};
                 background:transparent; border:none; padding:0 6px;
                 font-size:{small}; font-weight:600; }}
    QToolButton#core_chip_clear:hover {{ text-decoration:underline; }}
    /* Browser-style Find bar */
    QFrame#findbar {{ border:1px solid {c['input_border']};
                 border-radius:{r_md}px; background:{c['input_bg']}; }}
    QLineEdit#find_input {{ border:none; background:transparent;
                 padding:{pad_edit}px 0; }}
    QLabel#find_status {{ color:{dim}; font-size:{small};
                 padding:0 4px; }}
    QLabel#find_mode_label, QLabel#find_note, QLabel#find_empty_text, QLabel#find_mode_help,
    QLabel#marks_empty_hint, QLabel#stats_empty_hint {{ color:{dim}; font-size:{fs}; }}
    QToolButton#findbar_step {{ border:none; background:transparent; padding:0;
                 border-radius:{r_sm}px; }}
    QToolButton#findbar_step:hover {{ background:{c['hover']}; }}
    QToolButton#findbar_step:disabled {{ background:transparent; }}
    QToolButton#find_example {{ border:1px solid {c['sep']};
                 border-radius:{(line_s + 10) // 2}px; padding:4px 14px; background:{c['menu_bg']};
                 color:{dim}; font-size:{small}; }}
    QToolButton#find_example:hover {{ background:{c['hover']}; color:{fg};
                 border-color:{c['control_border']}; }}
    QTableWidget::item {{ font-size:{fs}; padding:2px 6px; }}
    QTableWidget::item:selected {{ background:{c['selected']}; color:{c['on_selected']}; }}
    QHeaderView::section {{ background:{c['view_alt']}; color:{dim};
                 border:none; border-bottom:1px solid {c['sep']}; font-weight:600;
                 padding:5px 8px; font-size:{fs}; }}
    QHeaderView::up-arrow {{ image:{img('up', dim, 10)}; width:10px; height:10px; subcontrol-position:right center; right:4px; }}
    QHeaderView::down-arrow {{ image:{img('down', dim, 10)}; width:10px; height:10px; subcontrol-position:right center; right:4px; }}
    QTabWidget::pane {{ background:{c['win_bg']}; border:none; border-top:1px solid {c['sep']}; }}
    QTabWidget {{ background:{c['win_bg']}; }}
    QTabBar {{ background:transparent; font-size:{fs}; }}
    QStackedWidget {{ background:{c['win_bg']}; }}
    QTabBar::tab               {{ background:transparent; color:{dim};
                                   padding:{pad}px 12px; border:none;
                                   border-bottom:2px solid transparent;
                                   font-size:{fs}; }}
    QTabBar::tab:selected      {{ color:{fg};
                                   border-bottom:2px solid {c['accent']}; }}
    QTabBar::tab:hover:!selected {{ color:{fg}; background:{c['hover']}; border-top-left-radius:{r_md}px; border-top-right-radius:{r_md}px; }}
    QTabBar::close-button {{ image:{img('close', dim, 14)}; subcontrol-position:right; border-radius:{r_sm}px;
                 width:18px; height:18px; margin-right:4px; }}
    QTabBar::close-button:hover {{ image:{img('close', fg, 14)}; background:{c['pressed']}; }}
    QScrollArea {{ background:{c['scroll_bg']}; border:none; }}
    QAbstractScrollArea::corner {{ background:transparent; border:none; }}
    QScrollBar:vertical   {{ background:transparent; width:10px;
                             border:none; margin:0; }}
    QScrollBar:horizontal {{ background:transparent; height:10px;
                             border:none; margin:0; }}
    QScrollBar::handle:vertical   {{ background:{c['sb_handle']};
                                     min-height:28px; border-radius:3px; margin:2px; }}
    QScrollBar::handle:horizontal {{ background:{c['sb_handle']};
                                     min-width:28px; border-radius:3px; margin:2px; }}
    QScrollBar::handle:vertical:hover,
    QScrollBar::handle:horizontal:hover {{ background:{c['sb_handle_hov']}; }}
    QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical   {{ height:0; }}
    QScrollBar::add-line:horizontal, QScrollBar::sub-line:horizontal {{ width:0; }}
    QScrollBar::add-page:vertical, QScrollBar::sub-page:vertical   {{ background:none; }}
    QScrollBar::add-page:horizontal, QScrollBar::sub-page:horizontal {{ background:none; }}
    /* A thin line with a short grip. */
    QSplitter::handle {{ background:transparent; }}
    QSplitter::handle:hover {{ background:{c['hover']}; }}
    QSplitter::handle:vertical {{ height:7px; image:{img('grip-h', c['sb_handle'], 24)}; }}
    QSplitter::handle:horizontal {{ width:7px; image:{img('grip-v', c['sb_handle'], 24)}; }}
    QTabWidget#trace_tab_widget {{ background:{c['bar']}; }}
    QTabWidget#trace_tab_widget::tab-bar {{ alignment: left; }}
    QTabWidget#trace_tab_widget::pane {{ background:{c['win_bg']}; border:none; border-top:1px solid {c['sep']}; top:-1px; }}
    QTabWidget#trace_tab_widget QTabBar#trace_tab_bar {{
                 background:{c['bar']}; border-bottom:1px solid {c['sep']}; }}
    QTabWidget#trace_tab_widget QTabBar#trace_tab_bar::tab {{
                 background:transparent; color:{dim}; padding:{pad + 1}px 8px {pad + 1}px 14px;
                 border:1px solid transparent; border-top:2px solid transparent; border-bottom:none;
                 border-top-left-radius:{r_md}px; border-top-right-radius:{r_md}px;
                 margin:4px 2px 0 0; font-size:{fs}; }}
    QTabWidget#trace_tab_widget QTabBar#trace_tab_bar::tab:first,
    QTabWidget#trace_tab_widget QTabBar#trace_tab_bar::tab:only-one {{ margin-left:6px; }}
    QTabWidget#trace_tab_widget QTabBar#trace_tab_bar::tab:selected {{
                 background:{c['win_bg']}; color:{fg};
                 border-color:{c['sep']}; border-top:2px solid {c['accent']}; }}
    QTabWidget#trace_tab_widget QTabBar#trace_tab_bar::tab:hover:!selected {{
                 background:{c['hover']}; color:{fg}; }}
    QTabWidget#panel_tab_widget {{ background:{c['win_bg']}; }}
    QTabWidget#panel_tab_widget::pane {{ background:{c['win_bg']}; border:none; }}
    QWidget#right_dock_host {{ background:{c['win_bg']}; }}
    QDockWidget#dock_panel {{ background:{c['win_bg']}; }}
    QTabWidget#marks_tab_widget {{ background:{c['win_bg']}; }}
    QTabWidget#marks_tab_widget::pane {{ background:{c['win_bg']};
                 border:none; border-top:1px solid {c['sep']}; top:-1px; }}
    QTabWidget#marks_tab_widget QTabBar#marks_tab_bar {{
                 background:{c['win_bg']}; }}
    """ + button_qss("primary", c, object_name="welcome_open_btn", height=h + 4) \
        + button_qss("secondary", c, object_name="welcome_demo_btn", height=h + 4)


class _SteadyLabel(QLabel):
    """A label at least *width* wide, so that its neighbours stay in place when
    a short text changes. (With ``setMinimumWidth`` a longer one is cut.)"""

    def __init__(self, text: str, width: int) -> None:
        super().__init__(text)
        self._width = width

    def sizeHint(self) -> QSize:  # noqa: N802
        return super().sizeHint().expandedTo(QSize(self._width, 0))

    def minimumSizeHint(self) -> QSize:  # noqa: N802
        return super().minimumSizeHint().expandedTo(QSize(self._width, 0))


class MainWindow(MvvmSettingsMixin, QMainWindow):

    _demo_thread_ended = Signal(object, str)     # runner, message for the status bar

    # ------------------------------------------------------------------
    # Lifecycle
    # ------------------------------------------------------------------

    def __init__(self):
        super().__init__()
        self.setWindowIcon(app_icon())
        self._vm = MainViewModel(self)
        self._tabs: List[_TraceTab] = []
        # The window before the last AI answer that changed it, per tab, and
        # the tab's cursors and marks before and after each batch.
        self._ai_tool_undo: List[Tuple[_TraceTab, dict, List[Tuple[dict, dict]]]] = []
        self._previous_tab_index: int = -1
        self._tab_switch_guard: bool = False
        self._bound_scene = None
        self._legend_cancel_fn = None
        self._parse_thread: Optional[_ParseThread] = None
        self._orphaned_parse_threads: List[_ParseThread] = []
        self._settings = _RcSettings()
        self._dock_width_apply_guard: bool = False
        self._applying_dock_prefs: bool = False
        self._restoring_settings: bool = False
        self._dock_layout_settling: bool = False
        self._startup_dock_layout_done: bool = False
        self._startup_dock_timer: Optional[QTimer] = None
        self._dock_startup_metrics: Optional[str] = None
        self._dock_startup_needs_defaults: bool = False
        self._dock_width_pending: Optional[float] = None
        self._dock_stabilize_timer: Optional[QTimer] = None
        self._right_dock_custom_drag: bool = False
        self._focus_mode: bool = False
        self._progress_dialog: Optional["_LoadProgressBridge"] = None
        self._pending_demo: Optional[dict] = None
        self._pending_workspace: Optional[dict] = None
        self._pending_workspace_path: Optional[str] = None
        self._demo_runner: Optional[InAppDemoRunner] = None
        self._demo_tab: Optional[_TraceTab] = None
        self._demo_overlay: Optional[DemoPointerOverlay] = None
        self._demo_message_overlay: Optional[DemoMessageOverlay] = None
        self._demo_thread: Optional[threading.Thread] = None
        self._demo_thread_ended.connect(self._on_demo_thread_done)
        self._demo_nav_armed: bool = False
        self._demo_nav_arm_timer: Optional[QTimer] = None
        self._demo_esc_at: float = 0.0
        self._demo_skip_at: float = 0.0

        self._find_marker_items: List[QGraphicsItem] = []
        self._heatmap_dlg: Optional[_CorridorInspectorDialog] = None
        # The tab whose notebook asked the AI last.
        self._notebook_collab_tab: Optional[_TraceTab] = None
        self._chord_dlg: Optional[_CorridorInspectorDialog] = None
        self._defer_stats_refresh: bool = False
        self._shutting_down: bool = False
        self._persisting_settings: bool = False
        self._applying_theme: bool = False
        self._theme_widgets_pending: bool = False
        self._theme_op_id: int = 0
        self._theme_change_in_flight: bool = False
        self._tb_icon_actions: list = []   # (QAction, icon_path_data) for theme-aware icons
        self._cpu_splitter_resizing: bool = False
        self._cpu_splitter_user_drag: bool = False
        self._cpu_splitter_programmatic: bool = False
        self._cpu_splitter_handle_filters: List[QObject] = []
        self._pending_open_paths: List[str] = []
        # The tab of the last session that is being opened now.
        self._session_restore_path: str = ""
        # The tab that comes to the front when all are open ("": go by index).
        self._session_restore_front: str = ""
        self._cpu_splitter_drag_timer = QTimer(self)
        self._cpu_splitter_drag_timer.setSingleShot(True)
        self._cpu_splitter_drag_timer.setInterval(120)
        self._cpu_splitter_drag_timer.timeout.connect(self._on_cpu_splitter_drag_end)
        self._cpu_load_autofit_timer = QTimer(self)
        self._cpu_load_autofit_timer.setSingleShot(True)
        self._cpu_load_autofit_timer.setInterval(80)
        self._cpu_load_autofit_timer.timeout.connect(self._on_cpu_load_autofit_timeout)

        self._app_filter_on = False              # while this window filters the app's events
        self._styled_for: Optional[tuple] = None  # (dark, text size) of the app's stylesheet

        self.setWindowTitle("BTFViewer")
        self.resize(DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT)

        # Seed the styles used by widgets that set their fonts at construction.
        self._ui_font_size_val = _saved_font_px(
            self._settings, "interface_font_px", "ui_font_size", UI_FONT_SIZE)
        self._is_dark = (self._settings.get("view", "theme", "dark") == "dark")
        self._follow_system = self._settings.get_bool("view", "follow_system", False)
        _hints = QApplication.instance().styleHints()
        if hasattr(_hints, "colorSchemeChanged"):
            _hints.colorSchemeChanged.connect(self._on_system_theme)
        if self._follow_system:
            _dark = _system_is_dark()
            self._is_dark = self._is_dark if _dark is None else _dark
        self._apply_theme(self._is_dark)

        self._build_ui()
        self._build_menus()
        self._build_toolbar()
        self._build_status_bar()
        # Re-apply the selected theme now that all widgets/docks exist.
        self._apply_theme(self._is_dark)
        self._view_mode = "task"

        _tab_fwd = QShortcut(QKeySequence("Ctrl+Tab"), self)
        _tab_fwd.setContext(Qt.ShortcutContext.WidgetWithChildrenShortcut)
        _tab_fwd.activated.connect(lambda: self._cycle_trace_tab(True))
        _tab_bwd = QShortcut(QKeySequence("Ctrl+Shift+Tab"), self)
        _tab_bwd.setContext(Qt.ShortcutContext.WidgetWithChildrenShortcut)
        _tab_bwd.activated.connect(lambda: self._cycle_trace_tab(False))
        if sys.platform == "darwin":
            # Qt's "Ctrl" is the Command key there, and Cmd+Tab never arrives:
            # macOS switches apps with it. "Meta" is the Control key.
            _tab_fwd.setKeys([QKeySequence("Ctrl+Tab"), QKeySequence("Meta+Tab")])
            _tab_bwd.setKeys([QKeySequence("Ctrl+Shift+Tab"),
                              QKeySequence("Meta+Shift+Tab")])

        # Find / Find Next / Find Previous keys live on the Navigate-menu
        # actions (see _build_menus). Standalone QShortcuts here duplicated
        # those bindings and raised "Ambiguous shortcut overload: Ctrl+F".

        _sc_palette = QShortcut(QKeySequence("Ctrl+K"), self)
        _sc_palette.setContext(Qt.ShortcutContext.ApplicationShortcut)
        _sc_palette.activated.connect(self._open_command_palette)

        for _key in (Qt.Key.Key_Left, Qt.Key.Key_Right, Qt.Key.Key_Up, Qt.Key.Key_Down):
            _sc = QShortcut(QKeySequence(_key), self)
            _sc.setContext(Qt.ShortcutContext.ApplicationShortcut)
            _sc.activated.connect(
                lambda k=_key: self._pan_timeline_arrow(k))

        # Restore all persisted settings (geometry, zoom, orientation, ...).
        # Install the demo key filter after restore: app.setStyleSheet during
        # theme apply must not re-enter this QObject through the app filter.
        self._restore_settings()
        self._tooltip_translucency_filter = _ToolTipTranslucencyFilter(self)
        self._tooltip_filter_installed: set = set()
        app = QApplication.instance()
        if app is not None:
            app.installEventFilter(self)
            self._app_filter_on = True
        self._vm.settings.settings_changed.connect(self._on_settings_changed)
        self._wired_tab_vm: Optional[TraceTabViewModel] = None
        self._vm.active_tab_changed.connect(self._wire_active_tab_vm_signals)

        app = QApplication.instance()
        if app is not None:
            app.aboutToQuit.connect(self._on_app_about_to_quit)

        self._demo_api_server = None
        if demo_api_enabled():
            try:
                self._demo_api_server = start_demo_api(
                    self._demo_handle, parent=self)
                listen_host, listen_port = self._demo_api_server.server_address[:2]
                wanted = demo_api_port()
                if int(listen_port) != int(wanted):
                    print(
                        f"[demo-api] port {wanted} busy; listening on "
                        f"{listen_host}:{listen_port}",
                        flush=True,
                    )
                else:
                    print(
                        f"[demo-api] listening on {listen_host}:{listen_port}",
                        flush=True,
                    )
            except OSError as exc:
                print(f"[demo-api] failed to start: {exc}", flush=True)

    def showEvent(self, event) -> None:  # noqa: N802
        super().showEvent(event)
        self._schedule_startup_dock_layout()

    def _schedule_startup_dock_layout(self, delay_ms: int = 50) -> None:
        """Coalesced post-show dock restore (sizes, then visibility on next tick)."""
        if self._startup_dock_layout_done or self._shutting_down:
            return
        timer = self._startup_dock_timer
        if timer is None:
            timer = QTimer(self)
            timer.setSingleShot(True)
            timer.timeout.connect(self._run_startup_dock_layout)
            self._startup_dock_timer = timer
        timer.start(max(0, int(delay_ms)))

    def _run_startup_dock_layout(self) -> None:
        """Apply persisted dock sizes; visibility is applied after resizeDocks()."""
        if self._startup_dock_layout_done or self._shutting_down:
            return
        if not hasattr(self, "_panel_dock"):
            return
        self._dock_layout_settling = True
        try:
            self._reload_panel_visibility_prefs_from_rc()
            self._apply_dock_visibility_respecting_rc()
            if self._dock_startup_needs_defaults:
                self._apply_default_dock_sizes()
            elif self._dock_startup_metrics:
                self._apply_dock_metrics_sizes(self._dock_startup_metrics)
            else:
                self._apply_default_dock_sizes()
            self._apply_dock_visibility_respecting_rc()
            if self._show_stats:
                self._focus_statistics_panel()
            self._apply_panel_collapsed_from_settings()
            self._apply_focus_mode_from_settings()
        finally:
            self._dock_layout_settling = False
            self._restoring_settings = False
            self._startup_dock_layout_done = True
        QTimer.singleShot(150, self._verify_startup_dock_visibility)
        QTimer.singleShot(400, self._verify_startup_dock_visibility)

    def _verify_startup_dock_visibility(self) -> None:
        """Last-chance pass if Qt layout settled with docks still hidden."""
        if self._shutting_down or not hasattr(self, "_panel_dock"):
            return
        self._reload_panel_visibility_prefs_from_rc()
        panel_on = self._right_panel_wanted()
        panel_bad = panel_on and not self._panel_dock.isVisible()
        if not panel_bad:
            return
        self._dock_layout_settling = True
        try:
            self._apply_dock_visibility_respecting_rc()
        finally:
            self._dock_layout_settling = False

    def eventFilter(self, obj, event) -> bool:  # noqa: N802
        # App-wide filter (demo Esc/Space). Never call super().eventFilter here:
        # QMainWindow's override can re-enter this method while Qt is polishing
        # widgets during app.setStyleSheet, which hangs GUI tests.
        if getattr(self, "_in_app_event_filter", False):
            return False
        if getattr(self, "_applying_theme", False) or getattr(
                self, "_restoring_settings", False):
            return False
        self._in_app_event_filter = True
        try:
            if event.type() == QEvent.Type.Show and isinstance(obj, (QMessageBox, QInputDialog)):
                lay = obj.layout()
                if lay is not None:
                    lay.setContentsMargins(18, 16, 18, 16)
                    if isinstance(obj, QInputDialog):
                        lay.setSpacing(10)
            if event.type() == QEvent.Type.Show and isinstance(obj, QWidget):
                # QToolTip's real widget is created internally by Qt with the
                # Qt::ToolTip window flag; catching its first Show here is the
                # only hook the public API gives to touch it at all. Without
                # WA_TranslucentBackground, its native window paints as an
                # opaque rectangle no matter what QSS says — border-radius
                # only cuts corners out of the *content*, so the corners the
                # QSS "removed" show through as a leftover square frame (see
                # the QToolTip QSS rule above for what that looks like).
                # A one-time setAttribute() here is not enough by itself —
                # see _ToolTipTranslucencyFilter for why it needs reasserting
                # on every later repaint too.
                # Window *type* (ToolTip, Popup, Dialog, ...) lives in the low
                # byte of windowFlags(), not as an independent bit — testing
                # `flags & Qt.WindowType.ToolTip` directly is wrong and false
                # -positives on other types that happen to share a set bit
                # (e.g. Popup = 9 = 0b1001 also matches ToolTip = 13 = 0b1101).
                # Masking first is the only correct way to read the type out.
                if (obj.windowFlags() & Qt.WindowType.WindowType_Mask) == Qt.WindowType.ToolTip:
                    obj.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
                    if id(obj) not in self._tooltip_filter_installed:
                        self._tooltip_filter_installed.add(id(obj))
                        obj.installEventFilter(self._tooltip_translucency_filter)
            if (event.type() == QEvent.Type.KeyPress
                    and self._demo_runner is not None
                    and not getattr(event, "isAutoRepeat", lambda: False)()):
                key = event.key()
                if key == Qt.Key.Key_Escape:
                    self._on_demo_escape()
                    return True
                if key == Qt.Key.Key_Space:
                    if self._demo_nav_armed:
                        self._demo_runner.toggle_pause()
                    return True
            # Esc leaves Focus Mode — but only when nothing else owns the key:
            # no guided demo (handled above), no modal dialog / popup, the main
            # window is active, and the user is not typing in a field or editor.
            if (event.type() == QEvent.Type.KeyPress
                    and event.key() == Qt.Key.Key_Escape
                    and not getattr(event, "isAutoRepeat", lambda: False)()
                    and getattr(self, "_focus_mode", False)
                    and self._demo_runner is None
                    and QApplication.activeModalWidget() is None
                    and QApplication.activePopupWidget() is None
                    and QApplication.activeWindow() in (None, self)):
                fw = QApplication.focusWidget()
                typing = isinstance(fw, (
                    QLineEdit, QComboBox, QPlainTextEdit, QTextEdit,
                    QSpinBox, QDoubleSpinBox,
                ))
                other_window = fw is not None and not (
                    fw is self or self.isAncestorOf(fw))
                if not typing and not other_window:
                    self._set_focus_mode(False)
                    return True
            return False
        except RuntimeError:
            return False
        finally:
            self._in_app_event_filter = False

    def _on_app_about_to_quit(self) -> None:
        """Last-chance parse-thread join (closeEvent already did the heavy lifting)."""
        self._stop_inapp_demo()
        self._stop_parse_thread(wait_ms=200)

    def _dismiss_auxiliary_windows(self) -> None:
        """Close modeless dialogs so they do not prolong QWidget teardown."""
        viewer = getattr(self, "_stats_reference_viewer", None)
        if viewer is not None:
            viewer.close()
        if hasattr(self, "_stats_panel"):
            self._stats_panel.clear_plot_session()
        self._close_heatmap_dialog()
        self._close_chord_dialog()
        if self._progress_dialog is not None:
            self._progress_dialog.deleteLater()
            self._progress_dialog = None

    @property
    def _active_tab_vm(self) -> Optional[TraceTabViewModel]:
        tab = self._active_tab
        return tab.vm if tab is not None else None

    @property
    def _evidence_history(self) -> dict:
        """The evidence jumps in the trace in front."""
        tab = self._active_tab
        return tab.evidence_history if tab is not None else empty_evidence_history()

    @_evidence_history.setter
    def _evidence_history(self, value: dict) -> None:
        tab = self._active_tab
        if tab is not None:
            tab.evidence_history = value

    @property
    def _bookmarks(self) -> List[TraceBookmark]:
        vm = self._active_tab_vm
        return vm.bookmarks if vm is not None else []

    @_bookmarks.setter
    def _bookmarks(self, value: List[TraceBookmark]) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.bookmarks = value

    @property
    def _annotations(self) -> List[TraceAnnotation]:
        vm = self._active_tab_vm
        return vm.annotations if vm is not None else []

    @_annotations.setter
    def _annotations(self, value: List[TraceAnnotation]) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.annotations = value

    @property
    def _measurements(self) -> List[TraceMeasurement]:
        vm = self._active_tab_vm
        return vm.measurements if vm is not None else []

    @_measurements.setter
    def _measurements(self, value: List[TraceMeasurement]) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.measurements = value

    @property
    def _mark_next_id(self) -> int:
        vm = self._active_tab_vm
        return vm.mark_next_id if vm is not None else 1

    @_mark_next_id.setter
    def _mark_next_id(self, value: int) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.mark_next_id = value

    @property
    def _find_hits(self) -> List[int]:
        vm = self._active_tab_vm
        return vm.find_hits if vm is not None else []

    @_find_hits.setter
    def _find_hits(self, value: List[int]) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.find_hits = value

    @property
    def _find_hit_idx(self) -> int:
        vm = self._active_tab_vm
        return vm.find_hit_idx if vm is not None else -1

    @_find_hit_idx.setter
    def _find_hit_idx(self, value: int) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.find_hit_idx = value

    @property
    def _find_marker_ns(self) -> Optional[int]:
        vm = self._active_tab_vm
        return vm.find_marker_ns if vm is not None else None

    @_find_marker_ns.setter
    def _find_marker_ns(self, value: Optional[int]) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.find_marker_ns = value

    @property
    def _undo_stack(self) -> list:
        vm = self._active_tab_vm
        return vm.undo_stack if vm is not None else []

    @_undo_stack.setter
    def _undo_stack(self, value: list) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.undo_stack = value

    @property
    def _redo_stack(self) -> list:
        vm = self._active_tab_vm
        return vm.redo_stack if vm is not None else []

    @_redo_stack.setter
    def _redo_stack(self, value: list) -> None:
        vm = self._active_tab_vm
        if vm is not None:
            vm.redo_stack = value

    @property
    def _active_tab(self) -> Optional[_TraceTab]:
        if not hasattr(self, "_tab_widget"):
            return None
        idx = self._tab_widget.currentIndex()
        if 0 <= idx < len(self._tabs):
            return self._tabs[idx]
        return None

    @property
    def _view(self) -> TimelineView:
        tab = self._active_tab
        if tab is not None:
            return tab.view
        return self._settings_view

    @property
    def _trace(self) -> Optional[BtfTrace]:
        tab = self._active_tab
        return tab.trace if tab is not None else None

    @property
    def _current_file(self) -> str:
        tab = self._active_tab
        return tab.path if tab is not None else ""

    @property
    def _cpu_load_graph(self) -> _CpuLoadGraph:
        tab = self._active_tab
        if tab is not None:
            return tab.cpu_load_graph
        return self._settings_cpu_graph

    @property
    def _cpu_load_scroll(self) -> QScrollArea:
        tab = self._active_tab
        if tab is not None:
            return tab.cpu_load_scroll
        return self._settings_cpu_scroll

    @property
    def _cpu_splitter(self) -> "_CpuLoadStack":
        tab = self._active_tab
        if tab is not None:
            return tab.cpu_splitter
        raise RuntimeError("No active trace tab")

    def _iter_tab_views(self):
        for tab in self._tabs:
            yield tab.view
        if hasattr(self, "_settings_view"):
            yield self._settings_view

    def _find_tab_index(self, path: str) -> int:
        return self._vm.tab_for_path(path, normalizer=_normalize_open_path)

    def _wire_timeline_view(self, view: TimelineView) -> None:
        # A manual zoom (toolbar/keyboard/wheel/pinch/Fit/1:1/demo op) must
        # cancel any in-flight AI zoom_to_range animation, or its next tick
        # silently overwrites the manual zoom a moment later.
        view._on_manual_zoom = self._ai_stop_zoom_anim
        view.zoom_changed.connect(lambda tpp, v=view: self._on_zoom_changed(tpp, v))
        view.viewport_changed.connect(
            lambda v=view: self._on_timeline_viewport_changed(v))
        view.label_width_changed.connect(
            lambda w, v=view: self._on_label_width_changed(w, v))
        view.cursors_changed.connect(lambda times, v=view: self._on_cursors_changed(times, v))
        view.mark_moved.connect(self._on_mark_moved)
        view.mark_dragging.connect(self._on_mark_dragging)
        view.bookmark_requested.connect(self._add_bookmark_at_ns)
        view.annotation_requested.connect(self._add_annotation_at_ns)
        view.measurement_requested.connect(self._add_measurement)
        view.measurement_dragging.connect(self._on_measurement_dragging)
        view.measurement_moved.connect(self._save_current_trace_state)
        view.explain_region_requested.connect(self._on_explain_region_with_ai)
        view.add_region_to_investigation_requested.connect(
            self._on_add_region_to_investigation)
        view.ask_ai_event_requested.connect(self._on_ask_ai_event)
        view.clear_bookmarks_requested.connect(self._clear_all_bookmarks)
        view.clear_annotations_requested.connect(self._clear_all_annotations)
        view.clear_measurements_requested.connect(self._clear_all_measurements)
        view.clear_all_marks_requested.connect(self._clear_all_marks)
        view.pre_change.connect(self._push_undo_snapshot)
        view.horizontalScrollBar().valueChanged.connect(
            lambda _val, v=view: self._on_view_scrolled(v))
        view.verticalScrollBar().valueChanged.connect(
            lambda _val, v=view: self._on_view_scrolled(v))

    def _setup_cpu_load_scroll(self, scroll: _CpuLoadScrollArea, graph: _CpuLoadGraph) -> None:
        """Wire CPU load graph into a scroll area with vertical scroll when cores overflow."""
        scroll.setWidget(graph)
        scroll.setWidgetResizable(False)
        scroll.setMinimumHeight(_CpuLoadScrollArea._MIN_PANE_H)
        scroll.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Ignored)
        scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        scroll.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAsNeeded)
        graph._scroll_area = scroll

        class _CpuLoadScrollSync(QObject):
            def __init__(self, g: _CpuLoadGraph, v: "TimelineView", sa: QScrollArea) -> None:
                super().__init__(g)
                self._graph = g
                self._view = v
                self._scroll = sa

            def eventFilter(self, obj, event):  # noqa: N802
                if event.type() == QEvent.Type.Resize:
                    self._graph._schedule_sync_scroll_size()
                    return False
                if event.type() == QEvent.Type.Wheel:
                    pos = (event.position().toPoint()
                           if hasattr(event, "position") else event.position().toPoint())
                    self._graph._handle_wheel(event, pos, obj)
                    return True
                if event.type() == QEvent.Type.NativeGesture and _is_zoom_native_gesture(event):
                    pt = _native_gesture_local_pos(event)
                    global_pos = self._scroll.viewport().mapToGlobal(pt)
                    anchor = self._view.mapFromGlobal(global_pos)
                    factor = _native_gesture_zoom_factor(event)
                    if factor > 0.1:
                        self._view._fit_mode = False
                        self._view._do_zoom(factor, anchor)
                    return True
                return False

        filt = _CpuLoadScrollSync(graph, graph._view, scroll)
        graph._scroll_sync_filter = filt
        scroll.viewport().installEventFilter(filt)
        scroll.installEventFilter(filt)
        scroll.verticalScrollBar().valueChanged.connect(lambda _v: graph.update())
        graph._sync_scroll_size()
        self._sync_cpu_load_scroll_theme(scroll, graph, self._is_dark)

    def _wire_cpu_load_graph(self, view: TimelineView, graph: _CpuLoadGraph) -> None:
        def _repaint_cpu_graph(*_args) -> None:
            graph.update()

        view.zoom_changed.connect(_repaint_cpu_graph)
        view.horizontalScrollBar().valueChanged.connect(_repaint_cpu_graph)
        view.verticalScrollBar().valueChanged.connect(_repaint_cpu_graph)
        view.verticalScrollBar().rangeChanged.connect(_repaint_cpu_graph)
        def _on_highlight_changed(task_name, locked) -> None:
            graph.set_task(task_name, locked)
            if not self._cpu_splitter_user_sized:
                self._autofit_cpu_load_height()
            self._refresh_task_inspector()

        view._scene.highlight_changed.connect(_on_highlight_changed)
        view._scene.hover_changed.connect(_repaint_cpu_graph)
        view._scene.marks_changed.connect(_repaint_cpu_graph)
        view.cursors_changed.connect(lambda _: _repaint_cpu_graph())

        view.label_width_changed.connect(lambda _w: _repaint_cpu_graph())
        view.label_width_resizing.connect(lambda _w: _repaint_cpu_graph())

        def _on_task_filter_changed() -> None:
            graph.updateGeometry()
            graph.update()
            self._autofit_cpu_load_height()

        view._scene.task_filter_changed.connect(_on_task_filter_changed)

        def _on_tag_representation_changed(_channel, _representation):
            if view is self._view and hasattr(self, "_stats_panel"):
                self._stats_panel.rebuild(view._scene._trace)
                self._stats_panel._refresh_open_plot()
                self._persist_tag_settings()

        view._scene.tag_representation_changed.connect(_on_tag_representation_changed)

        def _on_cpu_expand_all_toggled(_expanded: bool) -> None:
            if view is self._view and not self._cpu_splitter_user_sized:
                self._autofit_cpu_load_height()

        graph.expand_all_toggled.connect(_on_cpu_expand_all_toggled)

        class _CpuGraphViewportSync(QObject):
            def eventFilter(self, obj, event):
                if event.type() == QEvent.Type.Resize:
                    graph.update()
                return False

        filt = _CpuGraphViewportSync(graph)
        graph._viewport_sync_filter = filt
        view.viewport().installEventFilter(filt)

    def _sync_timeline_view_theme(self, view: TimelineView, is_dark: bool) -> None:
        """Keep QGraphicsView and its viewport background in sync with the app theme."""
        c = self._theme_tokens(is_dark)
        bg = QColor(c["win_bg"])
        view.setBackgroundBrush(QBrush(bg))
        for w in (view, view.viewport()):
            pal = w.palette()
            pal.setColor(QPalette.Window, bg)
            pal.setColor(QPalette.Base, bg)
            w.setPalette(pal)
            w.setAutoFillBackground(True)

    def _sync_cpu_load_scroll_theme(
        self, scroll: QScrollArea, graph: _CpuLoadGraph, is_dark: bool,
    ) -> None:
        """Keep CPU load scroll area and graph widget backgrounds in sync with the theme."""
        c = self._theme_tokens(is_dark)
        bg = QColor(c["scroll_bg"])
        graph.set_dark(is_dark)
        scroll.setObjectName("cpu_load_scroll")
        scroll.viewport().setObjectName("cpu_load_scroll_viewport")
        scroll.viewport().setAutoFillBackground(True)
        graph.setAutoFillBackground(True)
        for w in (scroll, scroll.viewport(), graph):
            pal = w.palette()
            pal.setColor(QPalette.Window, bg)
            pal.setColor(QPalette.Base, bg)
            w.setPalette(pal)
        graph.update()

    def _sync_status_bar_theme(self, c: dict) -> None:
        """macOS native QStatusBar often ignores QSS; sync palette + fill."""
        if not hasattr(self, "statusBar"):
            return
        sb = self.statusBar()
        bg = QColor(c["bar"])
        fg = QColor(c["status_text"])
        sub = QColor(c["sub_text"])
        sb.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        sb.setAutoFillBackground(True)
        pal = sb.palette()
        pal.setColor(QPalette.Window, bg)
        pal.setColor(QPalette.Base, bg)
        pal.setColor(QPalette.WindowText, fg)
        pal.setColor(QPalette.Button, bg)
        pal.setColor(QPalette.ButtonText, sub)
        sb.setPalette(pal)
        labels = (
            getattr(self, "_status_file", None),
            getattr(self, "_status_range", None),
            getattr(self, "_zoom_scale_label", None),
            getattr(self, "_zoom_visible_label", None),
        )
        for lab in labels:
            if lab is None:
                continue
            lp = lab.palette()
            lp.setColor(QPalette.Window, bg)
            lp.setColor(QPalette.WindowText, fg if lab is self._zoom_scale_label else sub)
            lab.setPalette(lp)
            lab.setAutoFillBackground(True)
        for cb in (
            getattr(self, "_sti_toggle_cb", None),
            getattr(self, "_grid_toggle_cb", None),
        ):
            if cb is None:
                continue
            cp = cb.palette()
            cp.setColor(QPalette.Window, bg)
            cp.setColor(QPalette.WindowText, sub)
            cp.setColor(QPalette.Button, bg)
            cp.setColor(QPalette.ButtonText, sub)
            cb.setPalette(cp)
            cb.setAutoFillBackground(True)

    def _sync_trace_tab_widget_theme(self, is_dark: bool) -> None:
        """Keep trace-file tab bar and pane backgrounds in sync with the app theme."""
        if not hasattr(self, "_tab_widget"):
            return
        c = self._theme_tokens(is_dark)
        win_bg = QColor(c["win_bg"])

        tw = self._tab_widget
        tb = tw.tabBar()
        tb.setExpanding(False)
        if sys.platform == "darwin" and not getattr(self, "_trace_tabs_left_style_applied", False):
            tb.setStyle(_LeftTabStyle())
            tw.setStyle(_LeftTabStyle())
            self._trace_tabs_left_style_applied = True

        for w in (tw, tb):
            pal = w.palette()
            pal.setColor(QPalette.Window, QColor(c["mid"]))
            pal.setColor(QPalette.Base, win_bg)
            pal.setColor(QPalette.Button, QColor(c["bar"]))
            pal.setColor(QPalette.ButtonText, QColor(c["fg_dim"]))
            w.setPalette(pal)
            w.setAutoFillBackground(True)

        for attr in ("_central_stack", "_welcome_page"):
            host = getattr(self, attr, None)
            if host is None:
                continue
            pal = host.palette()
            pal.setColor(QPalette.Window, win_bg)
            pal.setColor(QPalette.Base, win_bg)
            host.setPalette(pal)
            host.setAutoFillBackground(True)
        self._unify_tab_strip_heights()

    def _sync_panel_tabs_theme(self, is_dark: bool) -> None:
        """Keep Statistics / Marks / Find tab surfaces in sync with the app theme."""
        if not hasattr(self, "_panel_tabs"):
            return
        c = self._theme_tokens(is_dark)
        win_bg = QColor(c["win_bg"])

        tw = self._panel_tabs
        tb = tw.tabBar()
        tb.setExpanding(True)
        if sys.platform == "darwin" and not getattr(self, "_panel_tabs_left_style_applied", False):
            tw.setStyle(_LeftTabStyle())
            tb.setStyle(_LeftTabStyle())
            self._panel_tabs_left_style_applied = True
        tw.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        tb.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        mid_bg = QColor(c["mid"])
        pal = tw.palette()
        pal.setColor(QPalette.Window, mid_bg)
        pal.setColor(QPalette.Base, win_bg)
        pal.setColor(QPalette.Button, QColor(c["bar"]))
        pal.setColor(QPalette.ButtonText, QColor(c["fg_dim"]))
        tw.setPalette(pal)
        tw.setAutoFillBackground(True)
        pal = tb.palette()
        pal.setColor(QPalette.Window, mid_bg)
        pal.setColor(QPalette.Base, mid_bg)
        pal.setColor(QPalette.Button, QColor(c["bar"]))
        pal.setColor(QPalette.ButtonText, QColor(c["fg_dim"]))
        tb.setPalette(pal)
        tb.setAutoFillBackground(True)

        for host in (
            getattr(self, "_marks_host", None),
            getattr(self, "_find_host", None),
            getattr(self, "_stats_panel", None),
        ):
            if host is None:
                continue
            pal = host.palette()
            pal.setColor(QPalette.Window, win_bg)
            pal.setColor(QPalette.Base, win_bg)
            host.setPalette(pal)
            host.setAutoFillBackground(True)

        panel_dock = getattr(self, "_panel_dock", None)
        if panel_dock is not None:
            pal = panel_dock.palette()
            pal.setColor(QPalette.Window, mid_bg)
            pal.setColor(QPalette.Base, win_bg)
            panel_dock.setPalette(pal)
            panel_dock.setAutoFillBackground(True)
        dock_host = getattr(self, "_panel_dock_host", None)
        if dock_host is not None:
            pal = dock_host.palette()
            pal.setColor(QPalette.Window, mid_bg)
            pal.setColor(QPalette.Base, win_bg)
            dock_host.setPalette(pal)
            dock_host.setAutoFillBackground(True)
        self._unify_tab_strip_heights()

    def _unify_tab_strip_heights(self) -> None:
        """Keep file tabs and panel tabs on one equal-height chrome row."""
        if not hasattr(self, "_tab_widget") or not hasattr(self, "_panel_tabs"):
            return
        bars = [self._tab_widget.tabBar(), self._panel_tabs.tabBar()]
        bars = [b for b in bars if b is not None]
        if not bars:
            return
        for bar in bars:
            bar.setMinimumHeight(0)
            bar.setMaximumHeight(16777215)
        h = max(bar.sizeHint().height() for bar in bars)
        if h <= 0:
            return
        for bar in bars:
            bar.setFixedHeight(h)
        for tw in (self._tab_widget, self._panel_tabs):
            sync = getattr(tw, "_sync_tab_bar_width", None)
            if callable(sync):
                sync()

    def _apply_view_settings(self, view: TimelineView) -> None:
        with view._scene.suspend_rebuild():
            self._set_view_settings(view)
        view.set_horizontal(self._vm.settings.horizontal)
        if hasattr(view, "set_ai_enabled"):
            view.set_ai_enabled(self._ai_feature_enabled())

    def _set_view_settings(self, view: TimelineView) -> None:
        """What the timeline is built from: one rebuild shows it all."""
        view.set_font_size(self._font_size_val)
        view.set_max_cursors(self._max_cursors_val)
        sc = view._scene
        view.set_label_width(self._label_width_val)
        sc.set_row_height(self._row_height_val)
        sc.set_row_gap(self._row_gap_val)
        sc.set_timescale_per_px_default(self._timescale_per_px_default_val)
        sc.set_sti_row_h(self._sti_row_h_val)
        sc.set_sti_waveform_h(self._sti_waveform_h_val)
        sc.set_sti_line_style(self._sti_line_style_val)
        sc.set_hover_highlight(self._hover_highlight_val)
        sc.set_time_decimals(self._time_decimals_val)
        sc.set_theme(self._is_dark, rebuild=False)
        self._sync_timeline_view_theme(view, self._is_dark)
        view.set_show_sti(self._show_sti)
        view.set_show_grid(self._show_grid)
        view.set_view_mode(self._view_mode if hasattr(self, "_view_mode") else "task")

    def _sync_cpu_load_graph(self, tab: _TraceTab) -> None:
        """Align one tab's CPU load graph with global view mode and timeline state."""
        graph = tab.cpu_load_graph
        graph.set_dark(self._is_dark)
        mode = self._view_mode if hasattr(self, "_view_mode") else "task"
        graph.set_view_mode(mode)
        graph.set_row_h(self._cpu_load_row_h_val)
        graph.set_time_decimals(self._time_decimals_val)
        # Timeline lock survives tab switch; set_trace() used to wipe the CPU
        # filter. Re-apply so Load shows the highlighted task, not all tasks.
        locked = getattr(tab.view._scene, "_locked_task", None)
        graph.set_task(locked, locked is not None)

    def _capture_legend_filters_to_scene(self, scene) -> None:
        """Copy shared legend UI into *scene* without rebuild (tab switch / persist)."""
        if scene is None:
            return
        self._legend._filter_emit_timer.stop()
        scene._task_filter_q = self._legend._search.text().strip().lower()
        scene._migrated_only_filter = bool(
            self._legend._migrated_only_cb.isChecked()
            and not scene._heatmap_filter_mks)
        scene._core_filter_keys = (
            set(self._legend._core_filter_keys) if self._legend._core_filter_keys else None)

    def _sync_legend_filters_from_scene(self, scene) -> None:
        """Refresh shared legend UI from *scene* filter state."""
        if scene is None:
            return
        self._legend.set_filter_text(scene._task_filter_q)
        self._legend.set_migrated_only_checked(scene._migrated_only_filter)
        self._legend.set_heatmap_filter(scene._heatmap_filter_label, scene._heatmap_filter_mks)
        self._legend.set_view_mode(self._view_mode)
        self._legend.set_core_filter(
            list(scene._core_filter_keys) if scene._core_filter_keys else None)

    def _stash_tab_state(self, tab: _TraceTab) -> None:
        tab.vm.stats.copy_from_panel(self._stats_panel)
        tab.vm.stats.cursor_times = list(tab.view._scene.cursor_times())
        tab.vm.capture_viewport_from_view(tab.view)
        tab.vm.find_query = self._find_input.text()
        tab.vm.find_query = self._find_input.text()
        mode = self._find_mode_combo.currentData()
        tab.vm.find_mode = str(mode) if mode else normalize_find_mode(
            self._find_mode_combo.currentText())
        tab.vm.set_plot_session(*self._stats_panel.capture_plot_session())
        self._persist_trace_state(
            tab.path, tab.bookmarks, tab.annotations, tab.measurements, tab.mark_next_id)
        self._persist_tab_view_state(tab)

    def _restore_find_widgets_from_tab(self, tab: _TraceTab) -> None:
        """Restore Find panel widgets from per-tab view-model (no recompute)."""
        self._find_input.blockSignals(True)
        self._find_mode_combo.blockSignals(True)
        try:
            self._find_input.setText(tab.vm.find_query)
            mode_key = normalize_find_mode(tab.vm.find_mode)
            idx = self._find_mode_combo.findData(mode_key)
            if idx < 0:
                idx = self._find_mode_combo.findText(
                    tab.vm.find_mode, Qt.MatchFlag.MatchFixedString)
            if idx >= 0:
                self._find_mode_combo.setCurrentIndex(idx)
            self._update_find_mode_help()
        finally:
            self._find_input.blockSignals(False)
            self._find_mode_combo.blockSignals(False)

    def _wire_active_tab_vm_signals(self, _vm=None) -> None:
        """Connect undo_changed on the active tab VM (MVVM → toolbar)."""
        vm = self._active_tab_vm
        if vm is self._wired_tab_vm:
            self._sync_undo_actions()
            return
        if self._wired_tab_vm is not None:
            try:
                self._wired_tab_vm.undo_changed.disconnect(self._sync_undo_actions)
            except TypeError:
                pass
        self._wired_tab_vm = vm
        if vm is not None:
            vm.undo_changed.connect(self._sync_undo_actions)
        self._sync_undo_actions()

    def _sync_undo_actions(self) -> None:
        if not hasattr(self, "_act_undo"):
            return
        vm = self._active_tab_vm
        self._act_undo.setEnabled(bool(vm and vm.undo_stack))
        self._act_redo.setEnabled(bool(vm and vm.redo_stack))

    def _persist_tag_settings(self, *_args) -> None:
        if hasattr(self, "_find_input") and self._find_input.text().strip():
            self._recompute_find_hits()
        tab = self._active_tab
        if tab is not None and tab.path and tab.trace is not None:
            self._settings.set("tag_representations", self._trace_state_key(tab.path),
                               json.dumps(tab.trace.tag_representations))

    def _persist_tab_view_state(self, tab: _TraceTab) -> None:
        """Save zoom/cursor layout for one tab (keyed by trace path hash)."""
        if not tab.path or tab.trace is None:
            return
        tab.vm.capture_viewport_from_view(tab.view)
        key = self._trace_state_key(tab.path)
        self._settings.set("tag_representations", key,
                           json.dumps(tab.trace.tag_representations), flush=False)
        self._settings.remember(
            "tab_view", key, viewport_to_json(tab.vm.viewport), 16)

    def _load_tab_view_state(self, tab: _TraceTab) -> None:
        """Restore zoom/cursors saved for *tab* in btf_viewer.rc."""
        view = tab.view
        sc = view._scene
        for section in ("tag_representations", "tab_view"):
            self._settings.refresh(section, self._trace_state_key(tab.path))
        self._settings.touch("tab_view", self._trace_state_key(tab.path))
        try:
            saved = json.loads(self._settings.get(
                "tag_representations", self._trace_state_key(tab.path), "{}"))
        except (ValueError, TypeError):
            saved = {}
        if tab.trace is not None and isinstance(saved, dict):
            tab.trace.tag_representations = {
                ch: _tag_preferences(value) for ch, value in saved.items()
                if ch in tab.trace.tag_channels
                and (isinstance(value, dict) or value in ("uint32", "int32", "float32", "log2-uint32"))}
            sc.rebuild()
        raw = self._settings.get("tab_view", self._trace_state_key(tab.path), "")
        vp = viewport_from_json(raw)
        if vp is None:
            view.zoom_changed.emit(sc.timescale_per_px)
            view._refresh_nav_pan_window(force_show=view._navigator_eligible())
            return
        tab.vm.viewport = vp
        apply_viewport(view, vp)

    def _persist_open_tabs(self) -> None:
        """Write open tab paths and active tab index to btf_viewer.rc."""
        tab = self._active_tab
        if tab is not None:
            self._capture_legend_filters_to_scene(tab.view._scene)
        for tab in self._tabs:
            self._persist_tab_view_state(tab)
        paths = [tab.path for tab in self._tabs]
        active_idx = self._tab_widget.currentIndex() if self._tabs else -1
        if self._session_restore_active_idx >= 0:
            # Closed while the last session is still being opened: the tabs
            # that are not there yet stay in the list.
            waiting = [self._session_restore_path, *self._session_restore_queue]
            paths += [p for p in waiting if p and p not in paths]
            active_idx = self._session_restore_active_idx
            front = getattr(self, "_session_restore_front", "")
            if front in paths:
                active_idx = paths.index(front)
        if 0 <= active_idx < len(paths):
            last_file = paths[active_idx]
        elif paths:
            last_file = paths[-1]
        else:
            last_file = ""
        archive = _split_zip_member_path(last_file)[0] if last_file else ""
        last_dir = os.path.dirname(archive) if archive else self._settings.get(
            "files", "last_dir", os.path.expanduser("~"))
        self._settings.set_many("files", {
            "open_tabs_json": json.dumps(paths, ensure_ascii=True),
            "active_tab_index": str(max(0, active_idx)),
            "last_file": last_file,
            "last_dir": last_dir,
        }, flush=False)
        self._settings.prune_section("tab_view", 16, flush=False)

    def _saved_tab_paths(self) -> List[str]:
        """The traces that the settings file lists as open."""
        try:
            loaded = json.loads(self._settings.get("files", "open_tabs_json", "") or "[]")
        except (TypeError, ValueError):
            return []
        return [str(p) for p in loaded if str(p).strip()] if isinstance(loaded, list) else []

    def _restore_session_tabs(self) -> None:
        """Re-open tabs saved in the previous session (called at startup)."""
        paths = self._saved_tab_paths()
        if not paths:
            last = self._settings.get("files", "last_file", "")
            if last and not os.path.isabs(_split_zip_member_path(last)[0]):
                base_dir = os.path.dirname(os.path.abspath(__file__))
                last = _normalize_open_path(os.path.join(base_dir, last))
            if last:
                paths = [last]
        unique = _filter_existing_open_paths(paths)
        if not unique:
            self._report_settings_io_failure()
            return
        saved_active = max(0, self._settings.get_int("files", "active_tab_index", 0))
        # The index counts in the saved list: files that are gone, or that
        # can't be opened later on, move the tabs after them.
        front = _normalize_open_path(paths[saved_active]) if saved_active < len(paths) else ""
        self._session_restore_active_idx = (
            unique.index(front) if front in unique else min(saved_active, len(unique) - 1))
        self._session_restore_front = unique[self._session_restore_active_idx]
        self._session_restore_queue = unique[1:]
        self._session_restore_path = unique[0]
        self._open_file(unique[0])

    def _continue_session_restore(self) -> None:
        """Load the next tab from the startup queue, then focus the saved active tab."""
        if self._load_in_progress:
            return
        if self._session_restore_queue:
            path = self._session_restore_queue.pop(0)
            self._session_restore_path = path
            self._open_file(path)
            return
        self._session_restore_path = ""
        if self._session_restore_active_idx >= 0 and self._tabs:
            idx = self._find_tab_index(self._session_restore_front)
            if idx < 0:
                idx = min(self._session_restore_active_idx, len(self._tabs) - 1)
            self._tab_switch_guard = True
            try:
                self._tab_widget.setCurrentIndex(idx)
            finally:
                self._tab_switch_guard = False
            self._previous_tab_index = idx
            self._restore_tab_state(self._tabs[idx])
            # They still show the trace that was loaded last.
            self._update_trace_quality_banner()
            self._update_evidence_inspector_bar()
            self._update_cursor_scope_banner()
            self._focus_statistics_panel()
            QTimer.singleShot(0, self._focus_statistics_panel)
        self._session_restore_active_idx = -1
        self._session_restore_front = ""

    def _stash_active_tab_state(self) -> None:
        tab = self._active_tab
        if tab is None:
            return
        self._capture_legend_filters_to_scene(tab.view._scene)
        self._stash_tab_state(tab)

    def _restore_tab_state(self, tab: _TraceTab) -> None:
        self._rebuild_bookmark_list()
        self._rebuild_annotation_list()
        self._restore_find_widgets_from_tab(tab)
        # Also while another trace is loading: the numbers must be those of the
        # trace in front, and a load that is cancelled would not update them.
        self._sync_panels_to_active_tab()
        tab._stats_built = True
        self._wire_active_tab_vm_signals()

    def _focus_statistics_panel(
        self, force: bool = False, *, keep_focus_mode: Optional[bool] = None,
    ) -> None:
        """Show and activate the Statistics tab in the right panel."""
        if force:
            self._show_stats = True
            self._sync_panel_tab_visibility()
        if not self._show_stats:
            return
        self._focus_panel_tab(
            _PANEL_TAB_STATS,
            keep_focus_mode=not force if keep_focus_mode is None else keep_focus_mode)

    def _focus_panel_tab(self, tab_index: int, *, keep_focus_mode: bool = False) -> None:
        """Show the right panel dock and switch to *tab_index*.

        Focus Mode hides the panel. It ends when the user asks for a panel; with
        *keep_focus_mode* (a trace was opened, a mark added) the panel stays hidden
        and shows the tab later.
        """
        if getattr(self, "_focus_mode", False) and not keep_focus_mode:
            self._set_focus_mode(False)
        if not getattr(self, "_focus_mode", False):
            self._panel_dock.setVisible(True)
            self._panel_dock.raise_()
        if self._panel_tabs.isTabVisible(tab_index):
            self._panel_tabs.setCurrentIndex(tab_index)

    def _on_icon_rail_activated(self, index: int) -> None:
        """Icon-rail click → switch the right-panel content stack.  If the
        panel is collapsed to the rail, a click also pops it back open
        (web App.vue ``selectRightPanelTab``)."""
        if getattr(self, "_panel_collapsed", False):
            self._set_panel_collapsed(False)
        tabs = getattr(self, "_panel_tabs", None)
        if tabs is not None and 0 <= index < tabs.count() and tabs.isTabVisible(index):
            tabs.setCurrentIndex(index)

    def _toggle_panel_collapsed(self) -> None:
        self._set_panel_collapsed(not getattr(self, "_panel_collapsed", False))

    def _set_panel_collapsed(self, collapsed: bool, *, persist: bool = True) -> None:
        """Collapse the right panel to just its icon rail, or restore it."""
        collapsed = bool(collapsed)
        dock = getattr(self, "_panel_dock", None)
        content = getattr(self, "_rp_content", None)
        rail = getattr(self, "_icon_rail", None)
        if dock is None or content is None:
            return
        self._panel_collapsed = collapsed
        if rail is not None:
            dark = bool(getattr(self, "_is_dark", True))
            rail.set_collapsed_look(collapsed, str(skin_tokens(dark)["icon_tint"]))
        if collapsed:
            if getattr(self, "_report_expanded", False):
                self._set_report_expanded(False, persist_width=False)
            w = int(dock.width())
            if w > _IconRail.RAIL_W + 8:
                self._panel_saved_width = w
            content.setVisible(False)
            dock.setMinimumWidth(_IconRail.RAIL_W)
            dock.setMaximumWidth(_IconRail.RAIL_W)
            self.resizeDocks([dock], [_IconRail.RAIL_W], Qt.Orientation.Horizontal)
        else:
            content.setVisible(True)
            dock.setMinimumWidth(_RIGHT_DOCK_MIN_W)
            dock.setMaximumWidth(_RIGHT_DOCK_MAX_W)
            target = self._panel_saved_width or _RIGHT_DOCK_DEFAULT_W
            self._resize_right_dock_column(target)
        if persist and hasattr(self, "_settings"):
            self._settings.set("panel", "collapsed",
                               "true" if collapsed else "false", flush=False)
        self._sync_report_expand_button()

    def _report_expand_tab_id(self, index: int | None = None) -> str:
        tabs = getattr(self, "_panel_tabs", None)
        idx = self._panel_tabs.currentIndex() if index is None and tabs is not None else index
        if idx == _PANEL_TAB_STATS:
            return "stats"
        if idx == _PANEL_TAB_AI:
            return "ai"
        return ""

    def _toggle_report_expanded(self) -> None:
        self._set_report_expanded(not getattr(self, "_report_expanded", False))

    def _suspend_report_expansion_for_evidence(self) -> None:
        """Evidence jumps need the timeline: drop to the normal layout and
        offer "Back to report" to re-expand the same report."""
        if not getattr(self, "_report_expanded", False):
            return
        self._set_report_expanded(False)
        self._report_return_pending = True
        self._sync_report_expand_button()

    def _set_report_expanded(self, expanded: bool, *, persist_width: bool = True) -> None:
        """Widen Statistics/AI to ~82% of the window, or restore the prior width."""
        dock = getattr(self, "_panel_dock", None)
        if dock is None:
            return
        expanded = bool(expanded)
        self._report_return_pending = False
        if expanded:
            if not report_expand_allowed(self._report_expand_tab_id()):
                return
            if getattr(self, "_panel_collapsed", False):
                self._set_panel_collapsed(False)
            if persist_width and not getattr(self, "_report_expanded", False):
                w = int(dock.width())
                if w > _IconRail.RAIL_W + 8:
                    self._panel_pre_expand_width = w
            self._report_expanded = True
            target = max(_RIGHT_DOCK_MIN_W, expanded_report_width(
                self.width(), current=getattr(self, "_panel_pre_expand_width", 0)))
            self._resize_right_dock_column(target)
        else:
            self._report_expanded = False
            target = (
                getattr(self, "_panel_pre_expand_width", 0)
                or getattr(self, "_panel_saved_width", 0)
                or _RIGHT_DOCK_DEFAULT_W
            )
            target = min(max(_RIGHT_DOCK_MIN_W, int(target)), _RIGHT_DOCK_MAX_W)
            self._resize_right_dock_column(target)
        self._sync_report_expand_button()

    def _sync_report_expand_button(self) -> None:
        btn = getattr(self, "_rp_expand_btn", None)
        if btn is None:
            return
        allowed = (
            report_expand_allowed(self._report_expand_tab_id())
            and not getattr(self, "_panel_collapsed", False)
        )
        btn.setVisible(allowed)
        state = report_expand_button(
            getattr(self, "_report_expanded", False),
            getattr(self, "_report_return_pending", False))
        btn.setText(state["label"])
        btn.setToolTip(state["tooltip"])
        btn.setAccessibleName(state["label"])

    def _apply_panel_collapsed_from_settings(self) -> None:
        """Restore the collapsed state after the window is shown and the dock
        layout has settled (deferred from _restore_settings)."""
        s = getattr(self, "_settings", None)
        if s is None:
            return
        if s.get_bool("panel", "collapsed", False):
            self._set_panel_collapsed(True, persist=False)

    # ---- Focus mode (web App.vue `focusMode`) --------------------------------

    def _toggle_focus_mode(self) -> None:
        self._set_focus_mode(not getattr(self, "_focus_mode", False))

    def _set_focus_mode(self, on: bool, *, persist: bool = True) -> None:
        """Hide the side panel, activity rail and trace tab bar — timeline only."""
        on = bool(on)
        self._focus_mode = on
        act = getattr(self, "_act_focus_mode", None)
        if act is not None and act.isChecked() != on:
            act.blockSignals(True)
            act.setChecked(on)
            act.blockSignals(False)
        rail = getattr(self, "_activity_rail", None)
        if rail is not None:
            rail.setVisible(not on)
        tw = getattr(self, "_tab_widget", None)
        if tw is not None and tw.tabBar() is not None:
            tw.tabBar().setVisible(not on)
        # _right_panel_wanted() now returns False while _focus_mode is set, so
        # the shared pref-driven path hides the dock (and re-shows it on exit).
        if getattr(self, "_panel_dock", None) is not None:
            if on:
                self._apply_dock_visibility_from_prefs()
            else:
                self._apply_dock_visibility_respecting_rc()
        if not on:
            self._unify_tab_strip_heights()
        if persist and hasattr(self, "_settings"):
            self._settings.set("view", "focus_mode",
                               "true" if on else "false", flush=False)
        if on:
            self.statusBar().showMessage(
                "Focus Mode — Shift+F or Esc to exit", 4000)

    def _apply_focus_mode_from_settings(self) -> None:
        s = getattr(self, "_settings", None)
        if s is not None and s.get_bool("view", "focus_mode", False):
            self._set_focus_mode(True, persist=False)

    def _on_panel_tab_changed(self, index: int) -> None:
        """Sync the icon rail + per-panel header title to the active panel, and
        re-sync AI empty-state chips when the AI panel becomes current."""
        rail = getattr(self, "_icon_rail", None)
        if rail is not None:
            rail.set_active(index)
            self._refresh_icon_rail_icons()
        hdr = getattr(self, "_rp_page_header", None)
        tabs = getattr(self, "_panel_tabs", None)
        if hdr is not None and tabs is not None and 0 <= index < tabs.count():
            name = tabs.tabText(index)
            hdr.setText('AI Assistant' if name == 'AI' else name)
        if getattr(self, "_report_expanded", False) and not report_expand_allowed(
                self._report_expand_tab_id(index)):
            self._set_report_expanded(False)
        else:
            self._sync_report_expand_button()
        if index != _PANEL_TAB_AI:
            return
        panel = getattr(self, "_ai_panel", None)
        if panel is not None and hasattr(panel, "_on_ai_panel_shown"):
            panel._on_ai_panel_shown()

    def _refresh_icon_rail_icons(self) -> None:
        rail = getattr(self, "_icon_rail", None)
        if rail is None:
            return
        dark = bool(getattr(self, "_is_dark", True))
        c = skin_tokens(dark)
        muted, accent = str(c["icon_tint"]), str(c["accent_ui"])
        rail.refresh_icons(muted, accent)
        rail.set_collapsed_look(getattr(self, "_panel_collapsed", False), muted)
        self._refresh_activity_rail_icons()

    def _refresh_activity_rail_icons(self) -> None:
        rail = getattr(self, "_activity_rail", None)
        if rail is None:
            return
        dark = bool(getattr(self, "_is_dark", True))
        rail.refresh_icons(str(skin_tokens(dark)["icon_tint"]))

    def _on_activity_rail_activated(self, key: str) -> None:
        """Left activity-rail click → open the matching entry point."""
        {
            "heatmap": self._open_migration_heatmap,
            "analysis": self._open_analysis_findings,
            "notebook": self._open_investigation_notebook,
            "compare": self._open_trace_compare,
            "snapshot": self._on_save_image,
            "help": self._on_keyboard_shortcuts,
            "settings": self._open_settings,
        }.get(key, lambda: None)()

    def _sync_activity_rail(self) -> None:
        """Mirror the toolbar entry-point enable/visibility onto the left rail."""
        rail = getattr(self, "_activity_rail", None)
        if rail is None:
            return
        trace = getattr(self, "_trace", None)
        rail.set_item_visible(
            "heatmap", trace is not None and _trace_is_multi_core(trace))
        rail.set_item_visible("analysis", trace is not None)
        rail.set_item_visible("notebook", trace is not None)
        # Compare always shows once a trace is loaded; it just greys out until a
        # second trace tab exists (mirrors web App.vue).
        n_tabs = len(getattr(self, "_tabs", ()))
        rail.set_item_visible("compare", trace is not None)
        rail.set_item_enabled("compare", n_tabs >= 2)
        cbtn = rail.button("compare")
        if cbtn is not None:
            cbtn.setToolTip(
                "Compare traces" if n_tabs >= 2
                else "Compare traces — open a second trace to enable")
        rail.set_item_visible("snapshot", trace is not None)

    def _sync_context_strip_visibility(self) -> None:
        """Show the context strip only while one of its bars wants to show.

        Uses ``not isHidden()`` (the widget's own flag) rather than
        ``isVisible()`` — a child of the still-hidden strip always reports
        ``isVisible() == False``.
        """
        strip = getattr(self, "_context_strip", None)
        if strip is None:
            return
        strip.setVisible(any(not w.isHidden() for w in (
            getattr(self, "_trace_quality_banner", None),
            getattr(self, "_trace_quality_details", None),
            getattr(self, "_evidence_inspector_bar", None),
            getattr(self, "_cursor_scope_banner", None),
        ) if w is not None))

    def _sync_panel_tab_visibility(self) -> None:
        """Apply show_stats / show_marks / show_find / show_ai to panel tab visibility."""
        if not hasattr(self, "_panel_tabs"):
            return
        want = {
            _PANEL_TAB_STATS: self._show_stats,
            _PANEL_TAB_MARKS: self._show_marks,
            _PANEL_TAB_FIND: self._show_find,
            _PANEL_TAB_LEGEND: self._show_legend,
            _PANEL_TAB_AI: self._ai_panel_wanted(),
        }
        for i, flag in want.items():
            self._panel_tabs.setTabVisible(i, flag)
        visible = [i for i, flag in want.items() if flag]
        # Fall back off a now-hidden current tab first: QTabWidget ignores
        # setTabVisible(currentIndex(), False), so hiding the current panel only
        # sticks once current has moved.
        if visible and not want.get(self._panel_tabs.currentIndex(), False):
            self._panel_tabs.setCurrentIndex(visible[0])
            for i, flag in want.items():
                self._panel_tabs.setTabVisible(i, flag)
        rail = getattr(self, "_icon_rail", None)
        if rail is not None:
            for i, flag in want.items():
                rail.set_item_visible(i, flag)
        # Keep the rail highlight + header title honest after a visibility change.
        self._on_panel_tab_changed(self._panel_tabs.currentIndex())
        tb = self._panel_tabs.tabBar()
        if tb is not None:
            tb.setExpanding(True)
        self._unify_tab_strip_heights()
        self._sync_panel_menu_checks()

    def _sync_panel_menu_checks(self) -> None:
        """Keep View menu check marks honest about the panel flags.

        setChecked() only emits toggled(), not triggered(), so this never
        re-enters the toggle slots.
        """
        for attr, flag in (
            ("_act_show_legend", getattr(self, "_show_legend", True)),
            ("_act_show_marks", self._show_marks),
            ("_act_show_find", self._show_find),
            ("_act_show_ai", getattr(self, "_show_ai", True)),
        ):
            act = getattr(self, attr, None)
            if act is not None and act.isChecked() != flag:
                act.setChecked(flag)

    def _ai_feature_enabled(self) -> bool:
        """Settings → AI → Enable AI Assistant."""
        s = getattr(self, "_settings", None)
        if s is None:
            return True
        return s.get_bool("ai", "enabled", True)

    def _ai_panel_wanted(self) -> bool:
        """AI tab is shown only when the feature is enabled and Display shows it."""
        return bool(getattr(self, "_show_ai", True)) and self._ai_feature_enabled()

    def _right_panel_wanted(self) -> bool:
        if getattr(self, "_focus_mode", False):
            return False   # focus mode hides the whole right panel
        return bool(
            self._show_stats
            or self._show_marks
            or self._show_find
            or self._show_legend
            or self._ai_panel_wanted()
        )

    def _toggle_show_legend_panel(self) -> None:
        self._show_legend = not self._show_legend
        if hasattr(self, "_act_show_legend"):
            self._act_show_legend.setChecked(self._show_legend)
        self._sync_panel_tab_visibility()
        if self._show_legend:
            self._focus_panel_tab(_PANEL_TAB_LEGEND)

    def _toggle_show_marks_panel(self) -> None:
        self._show_marks = not self._show_marks
        self._act_show_marks.setChecked(self._show_marks)
        self._sync_panel_tab_visibility()
        if self._show_marks:
            self._focus_panel_tab(_PANEL_TAB_MARKS)

    def _toggle_show_find_panel(self) -> None:
        self._show_find = not self._show_find
        self._act_show_find.setChecked(self._show_find)
        self._sync_panel_tab_visibility()
        if self._show_find:
            self._focus_find()
        else:
            self._recompute_find_hits()

    def _dismiss_load_progress(self, progress_dialog: Optional["_LoadProgressBridge"] = None) -> None:
        """Close the load progress overlay (safe if already dismissed)."""
        dlg = progress_dialog if progress_dialog is not None else self._progress_dialog
        if dlg is None:
            return
        try:
            dlg.deleteLater()
        except RuntimeError:
            pass
        if self._progress_dialog is dlg:
            self._progress_dialog = None
        self._end_inline_load()
        if QApplication.overrideCursor() is not None:
            QApplication.restoreOverrideCursor()

    # ---- Inline load progress (web App.vue: status-bar line + skeleton) ----

    def _request_active_load_cancel(self) -> None:
        thread = getattr(self, "_parse_thread", None)
        if thread is not None:
            thread.requestInterruption()

    def _begin_inline_load(self, label: str) -> None:
        self._loading_name = label or "trace"
        lbl = getattr(self, "_status_load_lbl", None)
        if lbl is not None:
            self.statusBar().clearMessage()   # it would lie under this one
            lbl.setText(f"  Loading {self._loading_name}…")
            lbl.setVisible(True)
        btn = getattr(self, "_status_load_cancel", None)
        if btn is not None:
            btn.setVisible(True)
        stack = getattr(self, "_central_stack", None)
        skel = getattr(self, "_load_skeleton", None)
        if stack is not None and skel is not None:
            skel.set_dark(bool(getattr(self, "_is_dark", True)))
            # Skeleton only on a fresh load (web `v-if="loading && !trace"`);
            # a reload keeps the current timeline visible.
            if self._trace is None and stack.currentIndex() != 1:
                stack.setCurrentWidget(skel)

    def _on_load_progress(self, pct: int, msg: str) -> None:
        lbl = getattr(self, "_status_load_lbl", None)
        if lbl is None:
            return
        name = getattr(self, "_loading_name", "trace")
        parts = [f"  Loading {name}…"]
        if msg:
            parts.append(str(msg))
        if pct:
            parts.append(f"{int(pct)}%")
        lbl.setText(" · ".join(parts))

    def _end_inline_load(self) -> None:
        for attr in ("_status_load_lbl", "_status_load_cancel"):
            w = getattr(self, attr, None)
            if w is not None:
                w.setVisible(False)
        stack = getattr(self, "_central_stack", None)
        skel = getattr(self, "_load_skeleton", None)
        if stack is not None and skel is not None and stack.currentWidget() is skel:
            stack.setCurrentIndex(1 if self._trace is not None else 0)

    def _sync_panels_light(self) -> None:
        """Legend and bindings without rebuilding the statistics panel."""
        self._sync_heatmap_dialog_to_tab()
        self._sync_chord_dialog_to_tab()
        tab = self._active_tab
        trace = self._trace
        if tab is None or trace is None:
            return
        self._legend.rebuild(trace, show_sti=self._show_sti)
        sc = tab.view._scene
        self._sync_legend_filters_from_scene(sc)
        self._sync_show_all_tasks_btn()
        self._sync_core_filter_chip()
        self._stats_panel._ui_font_size = self._ui_font_size_val
        tab.vm.stats.apply_to_panel(self._stats_panel, refresh_stats=False)
        self._stats_panel.set_cursor_times(self._view._scene.cursor_times(), refresh_stats=False)
        self._bind_legend_to_scene(sc)

    def _sync_panels_stats_and_chrome(self) -> None:
        """Statistics panel, CPU graph, and toolbar chrome after trace load."""
        tab = self._active_tab
        trace = self._trace
        if tab is None or trace is None:
            return
        self._stats_panel._ui_font_size = self._ui_font_size_val
        self._stats_panel.rebuild(trace)
        _budget = self._settings.get_float("analysis", "cpu_budget_pct", 0.0)
        _dl_text = self._settings.get("analysis", "task_deadlines", "")
        self._stats_panel.set_analysis_settings(
            _budget, _parse_task_deadlines_text(_dl_text))
        QTimer.singleShot(0, self._stats_panel.sync_util_layout)
        self._cpu_load_graph.set_trace(trace)
        self._cpu_load_graph.set_font_size(self._font_size_val)
        self._sync_cpu_load_graph(tab)
        self._recompute_find_hits()
        self._refresh_find_marker()
        self._refresh_zoom_ui_unit()
        self._on_cursors_changed(self._view._scene.cursor_times(), self._view)
        self._sync_toolbar_to_active_tab()
        self._update_status_for_active_tab()
        self._update_tab_actions()
        if self._show_cpu_load:
            if self._cpu_splitter_user_sized:
                self._apply_saved_cpu_splitter(tab)
            else:
                self._autofit_cpu_load_height()

    def _sync_panels_to_active_tab(self) -> None:
        self._sync_panels_light()
        self._sync_panels_stats_and_chrome()

    def _update_status_for_active_tab(self) -> None:
        trace = self._trace
        if trace is None:
            self._status_file.setText("  No file loaded")
            self._status_file.setToolTip("")
            self.setWindowTitle("BTFViewer")
            self._refresh_trace_health()
            return
        fname = _trace_display_name(self._current_file)
        ts = _format_time(trace.time_max - trace.time_min, trace.time_scale,
                          decimals=self._time_decimals_val)
        n_tasks = len(trace.tasks)
        n_seg = len(trace.segments)
        n_sti = len(trace.sti_events)
        # Match web status-bar summary: creator · tasks · segments · STI · total
        parts: list[str] = []
        creator = (trace.meta or {}).get("creator", "").strip()
        if creator:
            parts.append(creator)
        parts.append(f"{n_tasks} tasks")
        parts.append(f"{n_seg:,} segments")
        parts.append(f"{n_sti:,} STI events")
        parts.append(f"{ts} total")
        summary = " · ".join(parts)
        self.setWindowTitle(f"BTFViewer – {fname}")
        self._status_file.setText(f"  {fname}  |  {summary}")
        tip = self._current_file or fname
        self._status_file.setToolTip(f"{tip}\n{summary}")
        self._refresh_trace_health()

    def _has_cursor_range(self) -> bool:
        if self._trace is None:
            return False
        view = getattr(self, "_view", None)
        scene = getattr(view, "_scene", None) if view is not None else None
        if scene is None:
            return False
        try:
            return len(scene.cursor_times()) >= 2
        except (AttributeError, TypeError):
            return False

    def _current_health_scope(self) -> tuple:
        """(lo, hi) for structural health — the cursor range when scope-to-cursors
        is on and at least two cursors are placed, else (None, None)."""
        panel = getattr(self, "_stats_panel", None)
        if (self._trace is not None
                and getattr(panel, "_scope_to_cursors", False)
                and self._has_cursor_range()):
            try:
                times = sorted(int(t) for t in self._view._scene.cursor_times())
                return times[0], times[-1]
            except (AttributeError, TypeError, ValueError):
                return None, None
        return None, None

    def _refresh_trace_health(self) -> None:
        """Recompute the structural Trace Health result and update the status pill."""
        btn = getattr(self, "_status_health_btn", None)
        if btn is None:
            return
        if self._trace is None:
            self._trace_health_result = None
            btn.setVisible(False)
            return
        lo, hi = self._current_health_scope()

        def _fmt(ns: int):
            return _format_time(int(ns), self._trace.time_scale,
                                decimals=self._time_decimals_val)

        try:
            result = build_trace_health_result(self._trace, lo, hi, format_ns=_fmt)
        except Exception:
            self._trace_health_result = None
            btn.setVisible(False)
            return
        self._trace_health_result = result
        status = str(result.get("status") or "pass")
        n = int(result.get("issue_count", 0) or 0)
        label = trace_health_status_label(status)
        c = self._theme_tokens(self._is_dark)
        dot_hex = {"pass": c["sem_ok"], "caution": c["sem_warn"],
                   "insufficient": c["sem_err"]}.get(status, c["sub_text"])
        btn.setIcon(_status_dot_icon(dot_hex))
        btn.setText(f"{label}" + (f" · {n}" if n else ""))
        btn.setProperty("healthStatus", status)
        # Dynamic-property QSS selectors (QToolButton#statusHealthBtn[healthStatus=...])
        # only re-evaluate after an explicit unpolish/polish, not on setProperty alone.
        btn.style().unpolish(btn)
        btn.style().polish(btn)
        btn.setToolTip(trace_health_summary(result) + " — click for detail")
        btn.setVisible(True)

    def _show_trace_health_detail(self) -> None:
        result = getattr(self, "_trace_health_result", None)
        if not result:
            return
        dlg = _TraceHealthDetailDialog(result, parent=self, is_dark=self._is_dark,
                                        ui_font_size=getattr(self, "_ui_font_size_val", UI_FONT_SIZE))
        dlg.exec()

    def _sync_file_export_actions(self, has_range: Optional[bool] = None) -> None:
        """Enable snapshot / SVG / Export with a trace loaded (the Export dialog
        gates the cursor-range BTF option on C1–Cn itself)."""
        has_trace = self._trace is not None
        if has_range is None:
            has_range = self._has_cursor_range()
        for act in (
            getattr(self, "_act_save_img", None),
            getattr(self, "_act_save_svg", None),
            getattr(self, "_act_copy_img", None),
            getattr(self, "_act_export", None),
            getattr(self, "_tb_snap_btn", None),
            getattr(self, "_tb_save_svg_btn", None),
            getattr(self, "_tb_export_btn", None),
        ):
            if act is not None:
                act.setEnabled(has_trace)
        for act in (
            getattr(self, "_act_notebook", None),
            getattr(self, "_tb_notebook_btn", None),
        ):
            if act is not None:
                act.setEnabled(has_trace)

    def _update_tab_actions(self) -> None:
        self._sync_file_export_actions()
        if hasattr(self, "_act_close_tab"):
            has_tabs = len(self._tabs) > 0
            self._act_close_tab.setEnabled(has_tabs)
            self._act_close_all_tabs.setEnabled(has_tabs)

    def _bind_legend_to_scene(self, scene) -> None:
        if self._bound_scene is scene:
            return
        self._unbind_legend_from_scene()
        self._bound_scene = scene
        self._legend_cancel_fn = lambda: scene.set_highlighted_task(None)
        self._legend.cancel_highlight.connect(self._legend_cancel_fn)
        self._legend.filter_changed.connect(scene.set_task_filter)
        scene.highlight_changed.connect(self._on_scene_highlight_for_legend)

    def _unbind_legend_from_scene(self) -> None:
        if self._bound_scene is None:
            return
        scene = self._bound_scene
        try:
            if self._legend_cancel_fn is not None:
                self._legend.cancel_highlight.disconnect(self._legend_cancel_fn)
            self._legend.filter_changed.disconnect(scene.set_task_filter)
            scene.highlight_changed.disconnect(self._on_scene_highlight_for_legend)
        except (TypeError, RuntimeError):
            pass
        self._bound_scene = None
        self._legend_cancel_fn = None

    def _on_scene_highlight_for_legend(self, task, locked: bool) -> None:
        self._legend.set_locked_task(task if locked else None)
        self._refresh_task_inspector()

    def _on_trace_tab_moved(self, src: int, dst: int) -> None:
        """A tab was dragged: keep our lists in the order of the tab bar."""
        count = len(self._tabs)
        if not (0 <= src < count and 0 <= dst < count):
            return
        order = list(range(count))
        order.insert(dst, order.pop(src))
        self._tabs.insert(dst, self._tabs.pop(src))
        self._vm.move_tab(src, dst)
        new_index = {old: new for new, old in enumerate(order)}
        self._previous_tab_index = new_index.get(self._previous_tab_index, -1)
        self._renumber_compare_tabs(new_index)
        self._sync_ai_compare_template()

    def _renumber_compare_tabs(self, new_index: Dict[int, int]) -> None:
        dlg = getattr(self, "_ai_compare_dlg", None)
        if dlg is not None:
            try:
                dlg.renumber_tabs(new_index)
            except RuntimeError:
                self._ai_compare_dlg = None

    def _on_current_tab_changed(self, index: int) -> None:
        # Moving the tab in front changes its index only.
        if index != self._previous_tab_index:
            self._on_trace_tab_changed(index)

    def _close_findings_dialog(self) -> None:
        """The findings and their triage marks belong to one trace."""
        dlg = getattr(self, "_analysis_findings_dlg", None)
        if dlg is not None:
            try:
                dlg.close()
            except RuntimeError:
                pass
            self._analysis_findings_dlg = None
        # Only now: a dialog that closes hands its marks over.
        self._findings_triage_state = {}

    def _on_trace_tab_changed(self, index: int) -> None:
        if self._tab_switch_guard:
            return
        self._stop_demo_off_its_tab()
        prev = self._previous_tab_index
        linked_rel = None
        if (getattr(self, "_link_compare_viewports", False)
                and len(self._tabs) >= 2
                and 0 <= prev < len(self._tabs)
                and prev != index):
            prev_view = self._tabs[prev].view
            prev_tr = getattr(self._tabs[prev], "trace", None)
            if prev_tr is not None:
                try:
                    vp_lo, vp_hi = prev_view._visible_time_ns_range()
                    span = max(1, int(prev_tr.time_max) - int(prev_tr.time_min))
                    tmin = int(prev_tr.time_min)
                    linked_rel = (
                        (vp_lo - tmin) / span,
                        (vp_hi - tmin) / span,
                    )
                except Exception:
                    linked_rel = None
        if 0 <= prev < len(self._tabs) and prev != index:
            prev_tab = self._tabs[prev]
            self._capture_legend_filters_to_scene(prev_tab.view._scene)
            self._stash_tab_state(prev_tab)
            self._stats_panel.clear_plot_session()
            self._close_findings_dialog()
        if 0 <= index < len(self._tabs):
            tab = self._tabs[index]
            self._vm.set_active_index(index)
            self._restore_tab_state(tab)
            self._stats_panel.restore_plot_session(
                tab.trace, tab.plot_mk, tab.plot_kind, tab.plot_open,
                preemptor=tab.plot_preemptor,
                interval_id=tab.plot_interval_id,
                mutex_object=tab.vm.plot_mutex_object)
            if linked_rel is not None and tab.trace is not None:
                span = max(1, int(tab.trace.time_max) - int(tab.trace.time_min))
                tmin = int(tab.trace.time_min)
                lo = int(tmin + linked_rel[0] * span)
                hi = int(tmin + linked_rel[1] * span)
                if hi > lo:
                    view = tab.view
                    scene = view._scene
                    view.begin_programmatic_viewport()
                    try:
                        view._fit_mode = False
                        vp = view.viewport().rect()
                        vp_px = max(vp.width() if scene._horizontal else vp.height(), 100)
                        scene.zoom_to_range(lo, hi, vp_px)
                        view.scroll_to_ns((lo + hi) // 2)
                        view.zoom_changed.emit(scene.timescale_per_px)
                    finally:
                        view.end_programmatic_viewport()
        else:
            self._vm.set_active_index(-1)
            self._update_tab_actions()
        self._previous_tab_index = index
        self._update_trace_quality_banner()
        self._update_evidence_inspector_bar()
        self._update_cursor_scope_banner()
        self._sync_ai_compare_template()
        self._finding_overlay_timer.start()
        self._notebook_follow_tab()

    def _close_trace_tab(self, index: int) -> None:
        if index < 0 or index >= len(self._tabs):
            return
        in_front = self._active_tab is self._tabs[index]
        if in_front:
            self._stash_active_tab_state()
            self._stats_panel.clear_plot_session()
            self._close_findings_dialog()
        tab = self._tabs[index]
        tab.view._zoom_timer.stop()
        tab.view._pan_timer.stop()
        tab.view._pan_heartbeat.stop()
        tab.view._resize_timer.stop()
        tab.cpu_load_graph.set_trace(None)
        sc = tab.view._scene
        if self._bound_scene is sc:
            self._unbind_legend_from_scene()
        sc._trace = None
        sc.rebuild()   # empties the scene; its lists of items refer to the trace too
        self._tab_switch_guard = True
        try:
            self._tab_widget.removeTab(index)
        finally:
            self._tab_switch_guard = False
        self._tabs.pop(index)
        self._vm.remove_tab(index)
        self._stop_demo_off_its_tab()
        if self._demo_tab is tab:
            self._demo_tab = None
        self._wire_active_tab_vm_signals()
        # The window owns the view-model: without this it keeps the whole trace.
        tab.vm.trace = None
        tab.vm.deleteLater()
        self._renumber_compare_tabs({
            i: i - (i > index) for i in range(len(self._tabs) + 1) if i != index})
        if any(u[0] is tab for u in self._ai_tool_undo):
            self._ai_tool_undo = [u for u in self._ai_tool_undo if u[0] is not tab]
            if not self._ai_tool_undo:
                self._ai_panel.drop_undo()
        tab.cpu_splitter.deleteLater()
        if self._demo_runner is None and all(t.path != tab.path for t in self._tabs):
            leave_stage(tab.path, self._settings.RC_PATH)
        if not self._tabs:
            self._central_stack.setCurrentIndex(0)
            self._unbind_legend_from_scene()
            self._vm.set_active_index(-1)
            self._rebuild_bookmark_list()
            self._rebuild_annotation_list()
            self._previous_tab_index = -1
            self._update_status_for_active_tab()
            self._clear_panels_for_empty_session()
            self._notebook_follow_tab()
        elif not in_front:
            # The tab being looked at stays; only its place in the row moves.
            self._previous_tab_index = self._tab_widget.currentIndex()
        else:
            new_idx = min(index, len(self._tabs) - 1)
            # Guard the setCurrentIndex so the auto-selection that Qt already
            # performed during removeTab (guard was True then) doesn't fire a
            # second handler call, then explicitly drive _on_trace_tab_changed
            # once — this guarantees stats/toolbar are rebuilt even when the
            # QTabWidget's current index didn't change (already at new_idx).
            self._tab_switch_guard = True
            try:
                self._tab_widget.setCurrentIndex(new_idx)
            finally:
                self._tab_switch_guard = False
            self._on_trace_tab_changed(new_idx)
        self._update_tab_actions()
        self._sync_ai_compare_template()
        self._sync_notebook_context()

    def _add_trace_tab(self, path: str, trace: BtfTrace) -> _TraceTab:
        tab = _TraceTab(path, trace, self)
        # Start with the table heights in use: those of the last session, or of
        # the tab in front.
        if getattr(self, "_stats_panel", None) is not None:
            tab.vm.stats.section_table_heights.update(
                self._stats_panel.section_table_heights())
        self._vm.add_tab(tab.vm)
        self._apply_view_settings(tab.view)
        c = self._theme_tokens(self._is_dark)
        win_bg = QColor(c["win_bg"])
        tab_pal = tab.cpu_splitter.palette()
        tab_pal.setColor(QPalette.Window, win_bg)
        tab.cpu_splitter.setPalette(tab_pal)
        tab.cpu_splitter.setAutoFillBackground(True)
        self._tabs.append(tab)
        use_stage(path)
        self._central_stack.setCurrentIndex(1)
        self._tab_switch_guard = True
        try:
            idx = self._tab_widget.addTab(tab.cpu_splitter, _trace_display_name(path))
            self._tab_widget.setTabToolTip(idx, path)
            self._tab_widget.setCurrentIndex(idx)
        finally:
            self._tab_switch_guard = False
        # Undo follows this tab from now on; the guard kept the handler from it.
        self._wire_active_tab_vm_signals()
        self._previous_tab_index = idx
        self._update_evidence_inspector_bar()
        self._sync_ai_compare_template()
        self._notebook_follow_tab()
        return tab

    # ------------------------------------------------------------------
    # Lifecycle persistence
    # ------------------------------------------------------------------

    def _any_visible_right_dock(self) -> bool:
        for dock in self._right_docks():
            if dock.isVisible() and not dock.isFloating():
                if self.dockWidgetArea(dock) == Qt.DockWidgetArea.RightDockWidgetArea:
                    return True
        return False

    def _current_right_dock_width(self) -> int:
        widths: list[int] = []
        for dock in self._right_docks():
            if dock.isVisible() and not dock.isFloating():
                if self.dockWidgetArea(dock) == Qt.DockWidgetArea.RightDockWidgetArea:
                    widths.append(int(dock.width()))
        if widths:
            return max(widths)
        return _RIGHT_DOCK_DEFAULT_W

    def _right_docks(self) -> Tuple[QDockWidget, ...]:
        dock = getattr(self, "_panel_dock", None)
        return (dock,) if dock is not None else ()

    def _visible_right_docks(self) -> List[QDockWidget]:
        docks: List[QDockWidget] = []
        for dock in self._right_docks():
            if dock.isVisible() and not dock.isFloating():
                if self.dockWidgetArea(dock) == Qt.DockWidgetArea.RightDockWidgetArea:
                    docks.append(dock)
        return docks

    def _relax_right_dock_content_widths(self) -> None:
        """Prevent dock children from pinning a wide minimum after the panel is expanded."""
        for dock in self._right_docks():
            dock.setMinimumWidth(_RIGHT_DOCK_MIN_W)
            host = dock.widget()
            if host is not None:
                _relax_widget_tree(host)
                host.setMaximumWidth(16777215)
        panel = getattr(self, "_stats_panel", None)
        if panel is not None:
            panel.relax_content_width()
        legend = getattr(self, "_legend", None)
        if legend is not None:
            legend.restore_row_layout()
        if getattr(self, "_cursor_table", None) is not None:
            self._apply_cursor_table_columns()

    def _resize_right_dock_column(self, w: int) -> None:
        docks = list(self._right_docks())
        if not docks:
            return
        sizes = [w] * len(docks)
        # Pin min=max during the layout pass so content sizeHints cannot keep
        # the column stuck at the previous width (AI templates minHint ~560).
        for dock in docks:
            dock.setMinimumWidth(w)
            dock.setMaximumWidth(w)
        try:
            if self.isMaximized() or self.isFullScreen():
                self.resizeDocks(docks, sizes, Qt.Orientation.Horizontal)
                return
            # resizeDocks() on Windows can change the outer window width instead of
            # only stealing/giving space to the central widget — pin the frame.
            frame = self.geometry()
            self.resizeDocks(docks, sizes, Qt.Orientation.Horizontal)
            if self.geometry() != frame:
                self.setGeometry(frame)
                self.resizeDocks(docks, sizes, Qt.Orientation.Horizontal)
        finally:
            for dock in docks:
                dock.setMinimumWidth(_RIGHT_DOCK_MIN_W)
                if getattr(self, "_report_expanded", False):
                    dock.setMaximumWidth(16777215)
                else:
                    dock.setMaximumWidth(_RIGHT_DOCK_MAX_W)

    def _schedule_stabilize_right_dock_layout(self) -> None:
        """Coalesce native dock splitter resizes into one stabilization pass."""
        timer = self._dock_stabilize_timer
        if timer is None:
            timer = QTimer(self)
            timer.setSingleShot(True)
            timer.setInterval(0)
            timer.timeout.connect(self._stabilize_right_dock_layout)
            self._dock_stabilize_timer = timer
        timer.start()

    def _stabilize_right_dock_layout(self) -> None:
        """Reconcile dock/central split after native splitter drags."""
        if getattr(self, "_panel_collapsed", False):
            return
        if getattr(self, "_report_expanded", False):
            return
        self._apply_right_dock_width(self._current_right_dock_width())

    def _apply_right_dock_width(self, width: float) -> None:
        self._dock_width_pending = float(width)
        self._run_right_dock_width_apply()

    def _run_right_dock_width_apply(self) -> None:
        if self._dock_width_apply_guard:
            return
        if getattr(self, "_panel_collapsed", False):
            self._dock_width_pending = None
            return
        if getattr(self, "_report_expanded", False):
            self._dock_width_pending = None
            return
        if self._dock_width_pending is None:
            return
        self._dock_width_apply_guard = True
        try:
            while self._dock_width_pending is not None:
                width = self._dock_width_pending
                self._dock_width_pending = None
                w = max(_RIGHT_DOCK_MIN_W, min(_RIGHT_DOCK_MAX_W, int(width)))
                self._relax_right_dock_content_widths()
                self._resize_right_dock_column(w)
                self._relax_right_dock_content_widths()
            panel = getattr(self, "_stats_panel", None)
            if panel is not None:
                QTimer.singleShot(0, panel.sync_util_layout)
        finally:
            self._dock_width_apply_guard = False
            if self._dock_width_pending is not None:
                QTimer.singleShot(0, self._run_right_dock_width_apply)

    @staticmethod
    def _apply_right_dock_min_width(dock: QDockWidget) -> None:
        """Keep all right-column docks on the same resize floor."""
        dock.setMinimumWidth(_RIGHT_DOCK_MIN_W)
        dock.setMaximumWidth(_RIGHT_DOCK_MAX_W)
        host = dock.widget()
        if host is not None:
            host.setMinimumWidth(0)
            if host.layout() is not None:
                _relax_layout_width_constraints(host.layout())

    def _apply_default_dock_sizes(self) -> None:
        """Apply startup dock dimensions.

        Called via QTimer.singleShot(0) so the window is already visible and
        the dock layout engine has completed its first pass - resizeDocks() is
        a no-op when called before the window is shown.

                Default structure: one right dock with tabbed pages
                (Statistics / Marks / Find / Legend / AI).
        """
        self._resize_right_dock_column(_RIGHT_DOCK_DEFAULT_W)
        self._focus_statistics_panel()
        self._relax_right_dock_content_widths()
        _wire_splitter_handle_cursors(self)
        self._sync_panel_seam_resizers()

    def _apply_dock_metrics_sizes(self, packed: str) -> None:
        """Apply persisted dock widths/heights (visibility handled separately)."""
        try:
            parts = [int(p.strip()) for p in packed.split(",")]
            if len(parts) != 5:
                return
            right_w, _legend_h, _marks_h, _stats_h, label_w = parts
        except (ValueError, TypeError):
            return

        if right_w > 0:
            self._resize_right_dock_column(right_w)
        if label_w >= 60:
            self._label_width_val = label_w
            self._view.set_label_width(label_w)
        self._relax_right_dock_content_widths()
        _wire_splitter_handle_cursors(self)
        self._sync_panel_seam_resizers()

    def _dock_profile_key(self, width: int, height: int) -> str:
        """Build a stable per-window-size key for dock/layout persistence."""
        return f"{max(400, int(width))}x{max(300, int(height))}"

    def _collect_dock_metrics(self) -> str:
        """Return compact CSV metrics snapshot for dock sizes."""
        # While collapsed the dock is ~44px, with an expanded report ~82% of the
        # window — persist the width before that, the user's real column size.
        if getattr(self, "_panel_collapsed", False):
            right_w = int(getattr(self, "_panel_saved_width", 0))
        elif getattr(self, "_report_expanded", False):
            right_w = int(
                getattr(self, "_panel_pre_expand_width", 0) or _RIGHT_DOCK_DEFAULT_W)
        else:
            right_w = int(self._panel_dock.width())
        panel_h = int(self._panel_dock.height())
        label_w = int(self._view._scene._label_width)
        return f"{right_w},0,{panel_h},{panel_h},{label_w}"

    def _restore_dock_metrics(self, packed: str) -> None:
        """Apply dock-size metrics persisted via _collect_dock_metrics()."""
        self._apply_dock_metrics_sizes(packed)

    def _apply_view_prefs_from_vm(self) -> None:
        """Apply AppSettingsViewModel values to timeline widgets (after RC load)."""
        self._apply_settings_to_all_tabs()

    def _on_settings_changed(self) -> None:
        """Push AppSettingsViewModel changes to all open tabs and chrome."""
        if (self._shutting_down or self._persisting_settings
                or self._load_in_progress or self._theme_change_in_flight):
            return
        self._apply_settings_to_all_tabs()

    def _apply_settings_to_all_tabs(self) -> None:
        """Apply AppSettingsViewModel values to timeline widgets and docks."""
        if getattr(self, "_applying_settings", False):
            return
        if not hasattr(self, "_view"):
            return
        self._applying_settings = True
        try:
            self._apply_settings_to_all_tabs_impl()
        finally:
            self._applying_settings = False

    def _reload_panel_visibility_prefs_from_rc(self) -> None:
        """Re-read Layout panel flags from btf_viewer.rc (authoritative for panel visibility)."""
        s = self._settings
        self._show_legend = s.get_bool("view", "show_legend", True)
        self._show_stats = s.get_bool("view", "show_stats", True)
        self._show_marks = s.get_bool("view", "show_marks", True)
        self._show_find = s.get_bool("view", "show_find", True)
        self._show_ai = s.get_bool("view", "show_ai", True)
        self._sync_panel_menu_checks()

    def _ensure_right_docks_layout(self) -> None:
        """Keep the tabbed right panel attached after float/close."""
        if not hasattr(self, "_panel_dock"):
            return
        panel = self._panel_dock
        if self.dockWidgetArea(panel) == Qt.DockWidgetArea.NoDockWidgetArea:
            self.addDockWidget(Qt.DockWidgetArea.RightDockWidgetArea, panel)

    def _block_dock_widget_signals(self, block: bool) -> None:
        dock = getattr(self, "_panel_dock", None)
        if dock is not None:
            dock.blockSignals(block)

    def _set_dock_visible(self, dock: QDockWidget, visible: bool) -> None:
        """Show/hide a dock; re-attach and sync toggleViewAction."""
        if visible and dock is getattr(self, "_panel_dock", None):
            self._ensure_right_docks_layout()
        action = dock.toggleViewAction()
        if action is not None:
            action.blockSignals(True)
            try:
                checked = action.isChecked()
                if visible and not checked:
                    action.setChecked(True)
                    action.trigger()
                elif not visible and checked:
                    action.setChecked(False)
                    action.trigger()
            finally:
                action.blockSignals(False)
        if visible:
            dock.setVisible(True)
            dock.show()
        else:
            dock.setVisible(False)

    def _apply_dock_visibility_from_prefs(self) -> None:
        """Show/hide the right panel from view prefs; legend is a tab inside it."""
        if not hasattr(self, "_panel_dock"):
            return
        self._applying_dock_prefs = True
        self._block_dock_widget_signals(True)
        try:
            self._sync_panel_tab_visibility()
            panel_on = self._right_panel_wanted()
            if panel_on:
                self._set_dock_visible(self._panel_dock, True)
                self._panel_dock.raise_()
            else:
                self._set_dock_visible(self._panel_dock, False)
        finally:
            self._block_dock_widget_signals(False)
            self._applying_dock_prefs = False

    def _apply_dock_visibility_respecting_rc(self) -> None:
        """Apply dock visibility; re-read RC once if the panel failed to show."""
        self._apply_dock_visibility_from_prefs()
        if not hasattr(self, "_panel_dock"):
            return
        panel_on = self._right_panel_wanted()
        panel_bad = panel_on and not self._panel_dock.isVisible()
        if panel_bad:
            self._reload_panel_visibility_prefs_from_rc()
            self._apply_dock_visibility_from_prefs()

    def _sync_panel_visibility_prefs_for_persist(self) -> bool:
        """Legend visibility is the show_legend tab flag (not a separate dock)."""
        return self._show_legend

    def _apply_settings_to_all_tabs_impl(self) -> None:
        self._apply_theme_if_changed()
        for view in self._iter_tab_views():
            self._apply_view_settings(view)
        for tab in self._tabs:
            self._sync_cpu_load_graph(tab)

        if not self._show_cpu_load:
            for tab in self._tabs:
                tab.cpu_splitter.set_cpu_visible(False)
            if hasattr(self, "_tb_cpu_load_btn"):
                self._tb_cpu_load_btn.setChecked(False)
        elif hasattr(self, "_tb_cpu_load_btn"):
            self._tb_cpu_load_btn.setChecked(True)
            for tab in self._tabs:
                tab.cpu_splitter.set_cpu_visible(True)

        self._cpu_load_graph.set_row_h(self._cpu_load_row_h_val)

        horizontal = self._vm.settings.horizontal
        if hasattr(self, "_act_horiz"):
            self._act_horiz.setChecked(horizontal)
            self._act_vert.setChecked(not horizontal)
            self._tb_horiz_btn.setChecked(horizontal)
            self._tb_vert_btn.setChecked(not horizontal)
        self._sync_view_mode_toolbar()
        if self._vm.settings.colorblind:
            self._set_colorblind_safe(True)

        self._set_show_sti(self._show_sti, persist=False)
        self._set_show_grid(self._show_grid, persist=False)

        if not self._restoring_settings:
            self._apply_dock_visibility_from_prefs()
        self._finding_overlay_timer.start()

    @staticmethod
    def _title_bar_on_screen(x: int, y: int, width: int) -> bool:
        """Whether a window at *x*, *y* could be seen and dragged: the screen it
        was on may be gone."""
        bar = QRect(int(x), int(y), int(width), 40)
        for screen in QApplication.screens():
            seen = screen.availableGeometry().intersected(bar)
            if seen.width() >= 100 and seen.height() >= 10:
                return True
        return False

    def _restore_settings(self) -> None:
        """Apply all values from btf_viewer.rc after the UI has been built."""
        self._restoring_settings = True
        self._dock_startup_metrics = None
        self._dock_startup_needs_defaults = False
        s = self._settings

        # Window geometry
        w = s.get_int("window", "width",  DEFAULT_WINDOW_WIDTH)
        h = s.get_int("window", "height", DEFAULT_WINDOW_HEIGHT)
        self.resize(max(400, w), max(300, h))
        x = s.get_int("window", "x", DEFAULT_WINDOW_X)
        y = s.get_int("window", "y", DEFAULT_WINDOW_Y)
        # Otherwise the system finds a place, as for a first start.
        if self._title_bar_on_screen(x, y, self.width()):
            self.move(x, y)
        if s.get_bool("window", "maximized", False):
            self.showMaximized()

        self._vm.settings.load_theme_from_rc(s)
        self._vm.settings.load_view_prefs_from_rc(s)
        self._apply_view_prefs_from_vm()

        if hasattr(self, "_stats_panel"):
            _stats_heights = {
                _sid: s.get_int("stats", f"table_height_{_sid}", _default)
                for _sid, _default in default_section_table_heights().items()}
            # What an older version saved without a change by the user.
            for _sid, _default in default_section_table_heights().items():
                if _stats_heights[_sid] in (137, 148, 162, 235):
                    _stats_heights[_sid] = _default
            self._stats_panel.apply_section_table_heights(_stats_heights)
            self._stats_panel.set_section_pins(
                s.get("stats", "pinned_sections", ""), emit=False)
            self._stats_panel.set_section_order(
                stats_section_order_from_rc(
                    s.get("stats", "section_order", ""),
                    s.get("stats", "section_order_version", "")), emit=False)
            self._stats_panel.set_section_collapsed_map(
                s.get("stats", "section_collapsed", ""), emit=False)

        # Dock layout: sizes from dock_metrics; visibility from [view] show_* keys.
        # Qt saveState/restoreState embeds dock visibility and fights show_legend,
        # so we no longer restore the serialized dock_state blob (v10+).
        _DOCK_LAYOUT_VERSION = DEFAULT_DOCK_LAYOUT_VERSION
        _profile_key = self._dock_profile_key(self.width(), self.height())

        _saved_profile_lw = s.get_int("dock_profile_label_width", _profile_key, -1)
        if _saved_profile_lw < 60:
            _saved_profile_lw = s.get_int("view", "label_width", LABEL_WIDTH)
        if _saved_profile_lw >= 60:
            self._label_width_val = _saved_profile_lw
            self._view.set_label_width(_saved_profile_lw)

        _saved_metrics = (
            s.get("window", "dock_metrics", "").strip()
            or s.get("dock_profile_metrics", _profile_key, "").strip()
        )
        _saved_ver = s.get("window", "dock_layout_version", "0")
        if _saved_ver != _DOCK_LAYOUT_VERSION:
            # New layout version: drop persisted dock sizes so code defaults
            # apply (e.g. wider right panel for wrapping AI chips).
            s.set_many("window", {
                "dock_state": "",
                "dock_metrics": "",
                "dock_layout_version": _DOCK_LAYOUT_VERSION,
            }, flush=False)
            self._dock_startup_needs_defaults = True
        elif _saved_metrics:
            self._dock_startup_metrics = _saved_metrics
        else:
            self._dock_startup_needs_defaults = True

        # Panel visibility and resizeDocks run once after the window is shown.
        self._schedule_startup_dock_layout()

        # Keep the Light-theme menu label in sync when we restored a light theme.
        if not self._is_dark:
            self._act_theme.setText("Switch to &Dark Theme")

        self._refresh_zoom_ui_unit()
        # Migrate AI rc keys and sync MCP debug-log enable from [ai] mcp_log.
        self._ai_read_settings()

    def resizeEvent(self, event) -> None:  # noqa: N802
        """Re-autofit CPU load pane height when the window grows (stretch factor 0)."""
        super().resizeEvent(event)
        self._sync_panel_seam_resizers()
        self._unify_tab_strip_heights()
        if hasattr(self, "_zoom_visible_label"):
            self._make_room_for_status_message(self.statusBar().currentMessage())
        if getattr(self, "_report_expanded", False):
            target = max(_RIGHT_DOCK_MIN_W, expanded_report_width(
                self.width(), current=getattr(self, "_panel_pre_expand_width", 0)))
            self._resize_right_dock_column(target)
        if (self._shutting_down or self._cpu_splitter_user_sized
                or not self._show_cpu_load or self._active_tab is None):
            return
        self._cpu_load_autofit_timer.start()

    def _on_cpu_load_autofit_timeout(self) -> None:
        if (self._shutting_down or self._cpu_splitter_user_sized
                or not self._show_cpu_load):
            return
        self._autofit_cpu_load_height()

    def closeEvent(self, event) -> None:
        """Persist runtime state and exit quickly (avoid blocking GC on large traces)."""
        self._shutting_down = True
        self._block_dock_widget_signals(True)

        # Undo the app-wide event filter installed in __init__ — without this
        # every closed MainWindow keeps intercepting every event dispatched
        # anywhere in the process for the rest of its lifetime (a real leak
        # for embedders/tests that create more than one MainWindow).
        app = QApplication.instance()
        if app is not None:
            app.removeEventFilter(self)
        self._app_filter_on = False

        for tab in self._tabs:
            tab.view._zoom_timer.stop()
            tab.view._pan_timer.stop()
            tab.view._pan_heartbeat.stop()
            tab.view._resize_timer.stop()
        self._cpu_load_autofit_timer.stop()
        if hasattr(self, "_settings_view"):
            self._settings_view._zoom_timer.stop()
            self._settings_view._pan_timer.stop()
            self._settings_view._pan_heartbeat.stop()
            self._settings_view._resize_timer.stop()

        self._dismiss_auxiliary_windows()

        # Stop an in-flight parse if the user quits during load.  On exit we do
        # not block indefinitely — orphan a still-running worker and let the OS
        # reclaim the process rather than freezing the UI for a large trace.
        if not self._stop_parse_thread(wait_ms=1000):
            self._disconnect_parse_signals()
            self._parse_thread = None

        self._save_current_trace_state()
        # Persist while docks are still visible — hide() would fire spurious
        # visibilityChanged(False) and save show_legend=false incorrectly.
        self._persist_settings()
        self._report_settings_io_failure(prefix="Settings save warning")
        leave_all_stages(self._settings.RC_PATH, self._saved_tab_paths())

        self.hide()
        app = QApplication.instance()
        if app is not None:
            app.processEvents()

        # Drop focus before tearing down QGraphicsView widgets. Otherwise
        # PySide/Qt can SEGV in QWidget::clearFocus during atexit shutdown
        # (~QGraphicsView → clearFocus with a half-destroyed focus chain).
        if app is not None:
            fw = app.focusWidget()
            if fw is not None:
                fw.clearFocus()
        for tab in self._tabs:
            try:
                tab.view.clearFocus()
                tab.view.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            except RuntimeError:
                pass
        if hasattr(self, "_settings_view"):
            try:
                self._settings_view.clearFocus()
                self._settings_view.setFocusPolicy(Qt.FocusPolicy.NoFocus)
            except RuntimeError:
                pass

        self._teardown_scene()
        super().closeEvent(event)

    def _report_settings_io_failure(self, prefix: str = "Settings warning") -> None:
        """Surface any deferred settings I/O failure in the status area."""
        err = self._settings.last_error()
        if not err:
            notice = self._settings.take_notice()
            if notice:
                self.statusBar().showMessage(notice, 15000)
            return
        self.statusBar().showMessage(f"{prefix}: {err}", 6000)
        self._settings.clear_error()

    def _persist_settings(self) -> None:
        """Write all runtime state to the config file (btf_viewer.rc)."""
        s = self._settings
        _MAX_DOCK_PROFILES = 12
        self._persisting_settings = True
        try:
            # Read live label width without touching AppSettingsViewModel setters
            # (those emit settings_changed and rebuild the whole UI on large traces).
            label_width = int(self._view._scene._label_width)
            self._vm.settings._model.label_width = label_width

            # Window geometry - only save non-maximised size/position so we can
            # restore the proper normal-state geometry if the user un-maximises.
            if self.isMaximized():
                s.set("window", "maximized", "true", flush=False)
            else:
                s.set_many("window", {
                    "maximized": "false",
                    "width":     str(self.width()),
                    "height":    str(self.height()),
                    "x":         str(self.x()),
                    "y":         str(self.y()),
                }, flush=False)

            show_legend = self._show_legend

            # View settings
            s.set_many("view", {
                "theme":         "dark" if self._is_dark else "light",
                "horizontal":    str(self._view._scene._horizontal).lower(),
                "view_mode":     self._view_mode,
                "show_sti":      str(self._show_sti).lower(),
                "show_grid":     str(self._show_grid).lower(),
                "show_legend":   str(show_legend).lower(),
                "show_stats":    str(self._show_stats).lower(),
                "show_marks":    str(self._show_marks).lower(),
                "show_find":     str(self._show_find).lower(),
                "show_ai":       str(getattr(self, "_show_ai", True)).lower(),
                "timeline_font_px":  str(self._font_size_val),
                "interface_font_px": str(self._ui_font_size_val),
                "max_cursors":   str(self._max_cursors_val),
                "label_width":       str(label_width),
                "row_height":        str(self._row_height_val),
                "row_gap":           str(self._row_gap_val),
                "timescale_per_px_default": str(self._timescale_per_px_default_val),
                "hover_highlight":   str(self._hover_highlight_val).lower(),
                "time_decimals":     str(self._time_decimals_val),
            }, flush=False)

            if self._cpu_splitter_bottom_h is not None and self._cpu_splitter_bottom_h > 0:
                s.set_many("view", {
                    "cpu_splitter_bottom_h": str(self._cpu_splitter_bottom_h),
                    "cpu_splitter_user_sized": str(self._cpu_splitter_user_sized).lower(),
                }, flush=False)

            if hasattr(self, "_stats_panel"):
                for _sid, _h in self._stats_panel.section_table_heights().items():
                    s.set("stats", f"table_height_{_sid}", str(_h), flush=False)
                s.set(
                    "stats", "pinned_sections",
                    stats_pins_to_rc(self._stats_panel.section_pins()),
                    flush=False,
                )
                s.set_many("stats", {
                    "section_order": stats_section_order_to_rc(
                        self._stats_panel.section_order()),
                    "section_order_version": STATS_SECTION_ORDER_VERSION,
                }, flush=False)
                s.set(
                    "stats", "section_collapsed",
                    section_collapsed_to_rc(self._stats_panel._section_collapsed),
                    flush=False,
                )

            # Dock layout - serialise dock sizes/positions (visibility is in [view]).
            _DOCK_LAYOUT_VERSION = DEFAULT_DOCK_LAYOUT_VERSION
            _dock_bytes: QByteArray = self.saveState()
            _dock_b64 = bytes(_dock_bytes.toBase64()).decode("ascii")
            s.set_many("window", {
                "dock_state":          _dock_b64,
                "dock_metrics":        self._collect_dock_metrics(),
                "dock_layout_version": _DOCK_LAYOUT_VERSION,
            }, flush=False)

            # Per-window-size layout/profile persistence (dock/page geometry + left panel).
            _profile_key = self._dock_profile_key(self.width(), self.height())
            s.set("dock_profiles", _profile_key, _dock_b64, flush=False)
            s.set("dock_profile_label_width", _profile_key, str(label_width), flush=False)
            s.set("dock_profile_metrics", _profile_key, self._collect_dock_metrics(), flush=False)
            # Keep only the newest size profiles and keep both sections aligned.
            s.prune_section("dock_profiles", _MAX_DOCK_PROFILES, flush=False)
            _keys = set(s._cfg.options("dock_profiles")) if s._cfg.has_section("dock_profiles") else set()
            s.align_section_keys("dock_profile_label_width", _keys)
            s.align_section_keys("dock_profile_metrics", _keys)

            # Zoom - save current ns/px so we can re-apply it the next time the
            # same file is opened.  -1 means "use fit-to-width" (no saved zoom).
            if self._view._scene._trace is not None and not self._view._fit_mode:
                s.set("zoom", "timescale_per_px", str(self._view._scene.timescale_per_px), flush=False)
            else:
                s.set("zoom", "timescale_per_px", "-1", flush=False)

            # Cursor positions - saved as space-separated ns timestamps so they are
            # restored the next time the same file is opened.
            _cursor_times = self._view._scene.cursor_times()
            s.set("cursors", "positions",
                  " ".join(str(t) for t in _cursor_times) if _cursor_times else "",
                  flush=False)
            self._persist_open_tabs()
            s.flush()
            self._report_settings_io_failure(prefix="Settings save warning")
        finally:
            self._persisting_settings = False

    def _finish_parse_thread(self, wait_ms: int = 30_000) -> bool:
        """Disconnect, join, and schedule deletion of the current parser thread."""
        thread = self._parse_thread
        if thread is None:
            return True
        self._disconnect_parse_signals()
        self._parse_thread = None
        if thread.isRunning():
            thread.wait(wait_ms)
        if thread.isRunning():
            # Still running after the wait budget: destroying the Python wrapper
            # now while the underlying QThread is alive risks a crash, so keep a
            # reference and let Qt delete it once the thread actually finishes.
            thread.finished.connect(thread.deleteLater)
            self._orphaned_parse_threads.append(thread)
            return False
        thread.release_gc()
        thread.deleteLater()
        return True

    def _stop_parse_thread(self, wait_ms: int) -> bool:
        """Stop current parser thread safely; return True when fully stopped."""
        thread = self._parse_thread
        if thread is None:
            return True
        if thread.isRunning():
            thread.requestInterruption()
        return self._finish_parse_thread(wait_ms=wait_ms)

    def _teardown_scene(self) -> None:
        """Detach trace data quickly on exit.

        Avoid ``QGraphicsScene.clear()`` and background ``del`` threads here:
        both can take many seconds on multi-million-segment traces and block
        process exit (non-daemon GC threads hold the interpreter open).
        """
        global _info_popup
        if _info_popup is not None:
            _info_popup.hide()
            _info_popup = None

        for tab in self._tabs:
            tab.cpu_load_graph.set_trace(None)
            sc = tab.view._scene
            sc._trace = None
            sc._frozen_items = []
            sc._frozen_top_items = []
            sc._cursor_items = []
            sc._hover_overlay_items = []
            sc._hover_items = []
            sc._hover_line_ns = None
            sc._task_row_rects = {}
            tab.vm.trace = None
        self._tabs.clear()

    def dragEnterEvent(self, event) -> None:
        if event.mimeData().hasUrls():
            for u in event.mimeData().urls():
                path = u.toLocalFile() or ""
                if not path:
                    continue
                if (is_btf_open_path(path)
                        or str(path).lower().endswith(WORKSPACE_EXT)
                        or path.lower().endswith(".xml")
                        or Path(path).is_dir()):
                    event.acceptProposedAction()
                    return

    @staticmethod
    def _drop_candidate_paths(raw: str) -> list:
        """Resolve a dropped file/folder URL to one or more open paths."""
        if not raw:
            return []
        p = Path(raw)
        if p.is_file() and str(raw).lower().endswith(WORKSPACE_EXT):
            return [raw]
        if p.is_file() and is_btf_open_path(raw):
            return [raw]
        if p.is_file() and p.suffix.lower() == ".xml":
            if discover_demo_pack(raw):
                return [raw]
            folder = p.parent
        elif p.is_dir():
            if discover_demo_pack(raw):
                return [raw]
            folder = p
        else:
            folder = None
        if folder is None or not folder.is_dir():
            return []
        found = []
        try:
            for child in sorted(folder.iterdir()):
                if child.is_file() and is_btf_open_path(str(child)):
                    found.append(str(child))
        except OSError:
            return []
        return found

    def dropEvent(self, event) -> None:
        paths: List[str] = []
        for url in event.mimeData().urls():
            for path in self._drop_candidate_paths(url.toLocalFile()):
                if path not in paths:
                    paths.append(path)
        if paths:
            # One after the other: each has to be loaded before the next.
            for path in paths:
                if path not in self._pending_open_paths:
                    self._pending_open_paths.append(path)
            if self._load_in_progress:
                self._status_file.setText("  Queued — finishing current load…")
            self._drain_pending_open_paths()
        else:
            QMessageBox.information(
                self, "Open",
                "Drop a .btf / .btf.gz file, a .btfw package (workspace or demo), "
                "a demo .xml next to its trace, or a folder that contains a BTF trace.",
            )

    # ------------------------------------------------------------------
    # Theme
    # ------------------------------------------------------------------

    @staticmethod
    def _theme_tokens(is_dark: bool) -> dict:
        """The colors of one theme, for stylesheets and palettes.

        They are set in ``ui_theme.UI_THEME``; edit them there.
        """
        return skin_tokens(is_dark)

    def _apply_theme_if_changed(self) -> None:
        """Restyle the app only for other colors or another text size: that
        takes about half a second."""
        if self._styled_for != (self._is_dark, self._ui_font_size_val):
            self._apply_theme(self._is_dark)

    @contextmanager
    def _app_filter_off(self):
        """Without :meth:`eventFilter` while many widgets are restyled or made.

        Qt sends each of them several events. This window looks at none of them
        then, and passing every one to Python takes up to a third of the time.
        """
        app = QApplication.instance()
        if app is None or not self._app_filter_on:
            yield
            return
        app.removeEventFilter(self)
        self._app_filter_on = False
        try:
            yield
        finally:
            app.installEventFilter(self)
            self._app_filter_on = True

    def _apply_theme(self, is_dark: bool, *, op: int | None = None) -> None:
        """Apply the dark or light UI theme to the entire application.

        This is the single authoritative method for all theme changes.
        Color values are defined in ``_theme_tokens``; all QSS and widget
        overrides are driven from that table so there is only one place
        to edit when adjusting a color.

        Heavy per-widget sync and rebuilds are deferred to the next event-loop
        tick so they do not run while Qt is still repolishing widgets after
        ``app.setStyleSheet`` (avoids macOS crashes).
        """
        if op is not None and op != self._theme_op_id:
            return
        if self._applying_theme:
            if op is not None:
                QTimer.singleShot(20, lambda: self._apply_theme_if_current(op, is_dark))
            return
        self._applying_theme = True
        app = QApplication.instance()
        if app is not None:
            app.setProperty("btf_applying_theme", True)
        _ok = False
        self.setUpdatesEnabled(False)
        try:
            self._is_dark = bool(is_dark)
            _set_render_dark_mode(self._is_dark)

            # Application-wide font (menus, toolbar, status bar).
            _ui_font_size = getattr(self, '_ui_font_size_val', UI_FONT_SIZE)
            base_font = _application_ui_font(_ui_font_size)
            app.setFont(base_font)
            # macOS native QToolTip often ignores QSS font-size; setFont is required
            # for status-bar / toolbar tips to track Settings → UI font.
            QToolTip.setFont(base_font)
            _apply_info_popup_ui_font(_ui_font_size, parent=self)

            # macOS native combo widgets ignore inherited/stylesheet font-size;
            # force it directly on the toolbar combo if it exists already.
            combo = getattr(self, '_zoom_preset_combo', None)
            if combo is not None:
                combo.setFont(base_font)
                combo.setFixedWidth(72 + 2 * _ui_font_size)
            badge = getattr(self, '_tb_limit_badge', None)
            fbadge = getattr(self, '_tb_filter_badge', None)
            if badge is not None:
                self._update_limit_badge()
            if fbadge is not None:
                self._update_filter_badge()
            self._refresh_icon_rail_icons()

            c = self._theme_tokens(is_dark)
            close = getattr(self, "_cursor_scope_close_btn", None)
            if close is not None:
                close.setIcon(_glyph_icon("close", c["icon_tint"], 11))

            with self._app_filter_off():
                # --- Title bars -----------------------------------------------
                _set_color_scheme(None if self._follow_system else self._is_dark)

                # --- Qt palette -----------------------------------------------
                app.setPalette(_app_palette(c))

                # --- App-wide QSS ---------------------------------------------
                app.setStyleSheet(_app_stylesheet(is_dark, _ui_font_size))
            self._styled_for = (self._is_dark, _ui_font_size)
            _ok = True
        finally:
            self.setUpdatesEnabled(True)
            self._applying_theme = False
            if app is not None:
                app.setProperty("btf_applying_theme", False)
            if not _ok and op is not None:
                self._release_theme_change()

        if hasattr(self, '_view'):
            self._schedule_theme_widgets(op)
        elif op is not None:
            # No view yet (called before _build_ui); nothing to schedule.
            self._release_theme_change()

        stats_ref = getattr(self, "_stats_reference_viewer", None)
        if stats_ref is not None:
            stats_ref.sync_theme(self._is_dark)

    def _schedule_theme_widgets(self, op: int | None = None) -> None:
        """Defer per-widget theme sync until after app QSS has settled."""
        if self._shutting_down:
            return
        if op is None:
            op = self._theme_op_id
        if not self._theme_widgets_pending:
            self._theme_widgets_pending = True
            QTimer.singleShot(10, lambda: self._apply_theme_widgets_if_current(op))

    def _apply_theme_widgets_if_current(self, op: int) -> None:
        if op != self._theme_op_id:
            self._theme_widgets_pending = False
            return
        QTimer.singleShot(0, lambda: self._apply_theme_widgets_chrome(op))

    def _apply_theme_widgets_chrome(self, op: int) -> None:
        """Dock chrome, stats, toolbar — no timeline/graphics surfaces."""
        if op != self._theme_op_id or self._shutting_down:
            return
        self._apply_theme_widgets(op=op)

    def _apply_theme_widgets_timeline(self, op: int) -> None:
        """Timeline / CPU-load surfaces (deferred from chrome pass)."""
        if op != self._theme_op_id or self._shutting_down:
            return
        is_dark = self._is_dark
        c = self._theme_tokens(is_dark)
        if not hasattr(self, '_view'):
            self._release_theme_change()
            return
        win_bg = QColor(c["win_bg"])
        defer_rebuilds = False
        _ok = False
        self.setUpdatesEnabled(False)
        try:
            for view in self._iter_tab_views():
                self._sync_timeline_view_theme(view, is_dark)
                view._scene.set_theme(is_dark, rebuild=False)
            for tab in self._tabs:
                tab_pal = tab.cpu_splitter.palette()
                tab_pal.setColor(QPalette.Window, win_bg)
                tab.cpu_splitter.setPalette(tab_pal)
                tab.cpu_splitter.setAutoFillBackground(True)
                handle = tab.cpu_splitter.handle()
                handle.setAutoFillBackground(True)
                handle.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
                hpal = handle.palette()
                hpal.setColor(QPalette.Window, QColor(c["sep"]))
                handle.setPalette(hpal)
                self._sync_cpu_load_scroll_theme(
                    tab.cpu_load_scroll, tab.cpu_load_graph, is_dark,
                )
            if hasattr(self, "_settings_cpu_scroll") and hasattr(self, "_settings_cpu_graph"):
                self._sync_cpu_load_scroll_theme(
                    self._settings_cpu_scroll, self._settings_cpu_graph, is_dark,
                )
            defer_rebuilds = any(
                v._scene._trace is not None for v in self._iter_tab_views())
            _ok = True
        finally:
            self.setUpdatesEnabled(True)
            if not _ok:
                self._release_theme_change()
        if defer_rebuilds:
            QTimer.singleShot(0, lambda: self._finish_theme_rebuilds_if_current(op))
        else:
            self._release_theme_change()

    def _apply_theme_widgets(self, *, op: int | None = None) -> None:
        """Per-widget palette/stylesheet sync (runs on the next event-loop tick)."""
        self._theme_widgets_pending = False
        if op is not None and op != self._theme_op_id:
            return
        if self._shutting_down:
            return
        if self._applying_theme:
            if op is not None:
                QTimer.singleShot(20, lambda: self._apply_theme_widgets_if_current(op))
            return
        self._applying_theme = True
        app = QApplication.instance()
        if app is not None:
            app.setProperty("btf_applying_theme", True)
        is_dark = self._is_dark
        c = self._theme_tokens(is_dark)
        _ui_font_size = getattr(self, '_ui_font_size_val', UI_FONT_SIZE)
        defer_rebuilds = False
        _ok = False
        self.setUpdatesEnabled(False)
        try:
            if hasattr(self, '_cursor_range_hint'):
                _pal = self._cursor_range_hint.palette()
                _pal.setColor(QPalette.WindowText, QColor(c['muted_text']))
                self._cursor_range_hint.setPalette(_pal)
            if hasattr(self, '_find_status'):
                _pal = self._find_status.palette()
                _pal.setColor(QPalette.WindowText, QColor(c['muted_text']))
                self._find_status.setPalette(_pal)
            if hasattr(self, '_cursor_list'):
                # Rebuild so the cursor badges/delete pills pick up the new theme.
                self._rebuild_cursor_table()
            if hasattr(self, '_view'):
                defer_rebuilds = any(
                    v._scene._trace is not None for v in self._iter_tab_views())
            self._sync_trace_tab_widget_theme(is_dark)
            self._sync_panel_tabs_theme(is_dark)
            if hasattr(self, '_legend'):
                self._legend.update_theme(is_dark, defer_rebuild=defer_rebuilds)
            if getattr(self, '_legend_host', None) is not None:
                _legend_host = self._legend_host
                _host_pal = _legend_host.palette()
                _host_pal.setColor(QPalette.Window, QColor(c['win_bg']))
                _host_pal.setColor(QPalette.Base, QColor(c['win_bg']))
                _legend_host.setPalette(_host_pal)
            if hasattr(self, '_stats_panel'):
                self._stats_panel.set_dark(is_dark, refresh_tables=False)
            if hasattr(self, '_stats_panel'):
                self._stats_panel._ui_font_size = _ui_font_size
                self._stats_panel._sync_stats_panel_chrome_font()
            if hasattr(self, '_cursor_bar'):
                self._cursor_bar.update_theme(is_dark, _ui_font_size)
            self._sync_status_bar_theme(c)
            self._sync_find_icons(c)
            panel = getattr(self, "_ai_panel", None)
            if panel is not None and hasattr(panel, "apply_theme"):
                panel.apply_theme(is_dark)
            _ic_color = str(c["icon_tint"])
            if getattr(self, '_tb_icon_actions', None):
                side = _icon_px(17, _ui_font_px())
                self._tb.setIconSize(QSize(side, side))
                for _act, _ic_path in self._tb_icon_actions:
                    _act.setIcon(_tool_icon(_ic_path, c, side))
                for _act in (self._tb_task_btn, self._tb_core_btn, self._tb_cpu_load_btn):
                    _button = self._tb.widgetForAction(_act)
                    if _button is not None:
                        _button.setIconSize(QSize(side + 9, side))   # the room parts it from the text
            if hasattr(self, '_tb_show_all_tasks_btn'):
                _all_fg = c.get('tb_checked_fg', _ic_color)
                self._tb_show_all_tasks_btn.setIcon(
                    _heatmap_clear_icon(_all_fg, is_dark=is_dark))
            if hasattr(self, '_tb_theme_btn'):
                _theme_ic = _IC_THEME_LIGHT if is_dark else _IC_THEME_DARK
                self._tb_theme_btn.setIcon(_tool_icon(_theme_ic, c))
                self._tb_theme_btn.setToolTip(
                    "Switch to light theme" if is_dark else "Switch to dark theme"
                )
            if hasattr(self, '_act_theme'):
                self._act_theme.setText(
                    "Switch to &Light Theme" if is_dark else "Switch to &Dark Theme"
                )
            self._sync_toolbar_theme(c)
            _ok = True
        finally:
            self.setUpdatesEnabled(True)
            self._applying_theme = False
            if app is not None:
                app.setProperty("btf_applying_theme", False)
            if not _ok:
                self._release_theme_change()

        if defer_rebuilds:
            rebuild_op = op if op is not None else self._theme_op_id
            QTimer.singleShot(0, lambda: self._apply_theme_widgets_timeline(rebuild_op))
        else:
            if hasattr(self, '_stats_panel') and self._stats_panel._trace is not None:
                QTimer.singleShot(0, self._stats_panel._refresh_stats_table_themes)
            self._release_theme_change()

    def _release_theme_change(self) -> None:
        self._theme_change_in_flight = False

    def _finish_theme_rebuilds_if_current(self, op: int) -> None:
        if op != self._theme_op_id:
            self._release_theme_change()
            return
        self._finish_theme_rebuilds()

    def _finish_theme_rebuilds(self) -> None:
        if self._shutting_down:
            self._release_theme_change()
            return
        op = self._theme_op_id
        if hasattr(self, '_stats_panel'):
            QTimer.singleShot(0, self._stats_panel._refresh_stats_table_themes)
        QTimer.singleShot(50, lambda: self._rebuild_timelines_for_theme_if_current(op))

    def _rebuild_timelines_for_theme_if_current(self, op: int) -> None:
        if op != self._theme_op_id or self._shutting_down:
            self._release_theme_change()
            return
        self.setUpdatesEnabled(False)
        try:
            for view in self._iter_tab_views():
                sc = view._scene
                if sc._trace is not None:
                    sc.rebuild()
                    view.viewport().update()
            # Legend swatches cache task/core colours at build time and were
            # skipped above (update_theme(defer_rebuild=True)); colorblind-safe
            # colours depend on the theme (black/white swap), so the legend
            # must be rebuilt here too, or swatches go stale after a toggle.
            if self._colorblind_val and hasattr(self, "_legend") and self._trace is not None:
                self._legend.rebuild(self._trace, show_sti=self._show_sti)
        finally:
            self.setUpdatesEnabled(True)
            self._release_theme_change()

    def _sync_toolbar_theme(self, c: dict) -> None:
        """Explicit toolbar palette (Windows / Fusion may ignore QSS text colour)."""
        tb = getattr(self, "_tb", None)
        if tb is None:
            return
        fg = QColor(c["text"])
        bg = QColor(c["bar"])
        pal = tb.palette()
        pal.setColor(QPalette.ColorRole.Window, bg)
        pal.setColor(QPalette.ColorRole.WindowText, fg)
        pal.setColor(QPalette.ColorRole.ButtonText, fg)
        pal.setColor(QPalette.ColorRole.Text, fg)
        pal.setColor(QPalette.ColorRole.Button, bg)
        tb.setPalette(pal)
        tb.setAutoFillBackground(True)
        for btn in tb.findChildren(QToolButton):
            if btn.objectName() == "tbLimitBadge":
                continue
            bp = btn.palette()
            bp.setColor(QPalette.ColorRole.ButtonText, fg)
            bp.setColor(QPalette.ColorRole.WindowText, fg)
            btn.setPalette(bp)
        combo = getattr(self, "_zoom_preset_combo", None)
        if combo is not None:
            cp = combo.palette()
            cp.setColor(QPalette.ColorRole.Text, fg)
            cp.setColor(QPalette.ColorRole.ButtonText, fg)
            combo.setPalette(cp)

    # Thin wrappers kept for any external callers.
    def _apply_dark_theme(self)  -> None: self._apply_theme(True)
    def _apply_light_theme(self) -> None: self._apply_theme(False)

    def _toggle_theme(self) -> None:
        if self._theme_change_in_flight:
            return
        self._theme_change_in_flight = True
        self._theme_op_id += 1
        op = self._theme_op_id
        self._is_dark = not self._is_dark
        self._settings.set("view", "theme", "dark" if self._is_dark else "light")
        if self._follow_system:
            self._follow_system = False
            self._settings.set("view", "follow_system", "false")
        QTimer.singleShot(0, lambda: self._apply_theme_if_current(op, self._is_dark))

    def _on_system_theme(self, *_args) -> None:
        """The desktop turned light or dark: go with it, if so chosen."""
        dark = _system_is_dark() if self._follow_system else None
        if dark is not None and dark != self._is_dark:
            self._is_dark = dark
            self._theme_op_id += 1
            op = self._theme_op_id
            QTimer.singleShot(0, lambda: self._apply_theme_if_current(op, dark))

    def _apply_theme_if_current(self, op: int, is_dark: bool) -> None:
        if op != self._theme_op_id:
            return
        self._apply_theme(is_dark, op=op)

    # ------------------------------------------------------------------
    # UI construction
    # ------------------------------------------------------------------

    def _build_ui(self) -> None:
        # Hidden settings template view (used before any trace tab exists).
        self._settings_view = TimelineView(self)
        self._wire_timeline_view(self._settings_view)
        self._settings_cpu_graph = _CpuLoadGraph(self._settings_view)
        self._settings_cpu_graph.set_dark(self._is_dark)
        self._wire_cpu_load_graph(self._settings_view, self._settings_cpu_graph)
        # A child of the window, so that it goes with it: left over, it would be
        # styled again without the view that its graph draws.
        self._settings_cpu_scroll = QScrollArea(self)
        self._setup_cpu_load_scroll(self._settings_cpu_scroll, self._settings_cpu_graph)
        self._settings_cpu_scroll.hide()

        # Undo / Redo stacks live in TraceTabViewModel (per tab).
        self._undo_suppress: bool = False

        self._welcome_page = QWidget()
        self._welcome_page.setObjectName("welcome_page")
        _wl = QVBoxLayout(self._welcome_page)
        _wl.setContentsMargins(24, 24, 24, 24)
        _wl.setSpacing(0)
        _wl.addStretch(42)
        welcome_icon = QLabel()
        welcome_icon.setPixmap(app_icon().pixmap(QSize(64, 64)))
        welcome_icon.setAlignment(Qt.AlignmentFlag.AlignCenter)
        _wl.addWidget(welcome_icon)
        _wl.addSpacing(18)
        welcome_title = QLabel("BTF Trace Viewer")
        welcome_title.setObjectName("welcome_title")
        welcome_title.setAlignment(Qt.AlignmentFlag.AlignCenter)
        _wl.addWidget(welcome_title)
        _wl.addSpacing(8)
        welcome_msg = QLabel(empty_state_message("no_trace"))
        welcome_msg.setObjectName("welcome_msg")
        welcome_msg.setAlignment(Qt.AlignmentFlag.AlignCenter)
        welcome_msg.setWordWrap(True)
        _wl.addWidget(welcome_msg)
        _wl.addSpacing(22)
        welcome_row = QHBoxLayout()
        welcome_row.setSpacing(10)
        welcome_row.addStretch(1)
        self._welcome_open_btn = QPushButton("Open…")
        self._welcome_open_btn.setObjectName("welcome_open_btn")
        self._welcome_open_btn.setToolTip("Open a BTF trace, demo pack, or workspace")
        self._welcome_open_btn.setAccessibleName("Open a BTF trace")
        self._welcome_open_btn.clicked.connect(self._on_open)
        welcome_row.addWidget(self._welcome_open_btn)
        self._welcome_demo_btn = QPushButton("Load bundled demo")
        self._welcome_demo_btn.setObjectName("welcome_demo_btn")
        self._welcome_demo_btn.setToolTip("Load the bundled demo trace")
        self._welcome_demo_btn.setAccessibleName("Load the bundled demo trace")
        self._welcome_demo_btn.clicked.connect(self._on_welcome_demo)
        welcome_row.addWidget(self._welcome_demo_btn)
        welcome_row.addStretch(1)
        _wl.addLayout(welcome_row)
        # The last files, see _rebuild_welcome_recent.
        self._welcome_recent = QWidget()
        self._welcome_recent.setMaximumWidth(480)
        self._welcome_recent_lay = QVBoxLayout(self._welcome_recent)
        self._welcome_recent_lay.setContentsMargins(0, 28, 0, 0)
        self._welcome_recent_lay.setSpacing(0)
        recent_row = QHBoxLayout()
        recent_row.addStretch(1)
        recent_row.addWidget(self._welcome_recent, 100)
        recent_row.addStretch(1)
        _wl.addLayout(recent_row)
        _wl.addStretch(58)

        self._tab_widget = _StretchTabWidget()
        self._tab_widget.setTabBar(_LeftAlignedTabBar(self._tab_widget))
        # Before they are styled: a name given later counts from the next time.
        self._tab_widget.setObjectName("trace_tab_widget")
        self._tab_widget.tabBar().setObjectName("trace_tab_bar")
        self._tab_widget.setTabsClosable(True)
        # Native document-mode tabs on macOS ignore QSS/palette theme updates.
        self._tab_widget.setDocumentMode(False)
        if sys.platform == "darwin":
            self._tab_widget.setStyle(_LeftTabStyle())
        self._tab_widget.setMovable(True)
        self._tab_widget.tabCloseRequested.connect(self._close_trace_tab)
        self._tab_widget.currentChanged.connect(self._on_current_tab_changed)
        self._tab_widget.tabBar().tabMoved.connect(self._on_trace_tab_moved)

        self._load_skeleton = _LoadSkeleton()
        self._central_stack = QStackedWidget()
        self._central_stack.addWidget(self._welcome_page)   # 0
        self._central_stack.addWidget(self._tab_widget)     # 1
        self._central_stack.addWidget(self._load_skeleton)  # 2 (parsing)
        self._central_stack.setCurrentIndex(0)

        def _helper_btn(text: str, *, primary: bool = False) -> QPushButton:
            btn = QPushButton(text)
            btn.setObjectName(
                "helper_banner_btn_primary" if primary else "helper_banner_btn")
            btn.setCursor(Qt.CursorShape.PointingHandCursor)
            btn.setFlat(False)
            btn.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
            return btn

        # Trace quality banner (Web parity: summary + action buttons + details).
        self._trace_quality_banner = QWidget()
        self._trace_quality_banner.setObjectName("trace_quality_banner")
        self._trace_quality_banner.setVisible(False)
        _tq_lay = QHBoxLayout(self._trace_quality_banner)
        _tq_lay.setContentsMargins(12, 6, 12, 6)
        _tq_lay.setSpacing(8)
        self._trace_quality_summary = QLabel("")
        self._trace_quality_summary.setObjectName("trace_quality_summary")
        self._trace_quality_summary.setWordWrap(True)
        _tq_lay.addWidget(self._trace_quality_summary, 1)
        self._trace_quality_details_btn = _helper_btn("Review details")
        self._trace_quality_details_btn.clicked.connect(
            self._toggle_trace_quality_details)
        _tq_lay.addWidget(self._trace_quality_details_btn, 0)
        self._trace_quality_continue_btn = _helper_btn("Continue with limitations")
        self._trace_quality_continue_btn.clicked.connect(
            self._on_trace_quality_continue)
        _tq_lay.addWidget(self._trace_quality_continue_btn, 0)
        self._trace_quality_guide_btn = _helper_btn("Open capture guidance")
        self._trace_quality_guide_btn.clicked.connect(
            self._open_trace_quality_guidance)
        _tq_lay.addWidget(self._trace_quality_guide_btn, 0)
        self._trace_quality_details_open = False
        self._trace_quality_details = QLabel("")
        self._trace_quality_details.setObjectName("trace_quality_details")
        self._trace_quality_details.setWordWrap(True)
        self._trace_quality_details.setTextFormat(Qt.TextFormat.RichText)
        self._trace_quality_details.setContentsMargins(12, 8, 12, 10)
        self._trace_quality_details.setVisible(False)

        # Evidence inspector bar (Web parity).
        self._evidence_inspector_bar = QWidget()
        self._evidence_inspector_bar.setObjectName("evidence_inspector_bar")
        self._evidence_inspector_bar.setVisible(False)
        _ei_lay = QHBoxLayout(self._evidence_inspector_bar)
        _ei_lay.setContentsMargins(12, 6, 12, 6)
        _ei_lay.setSpacing(8)
        self._evidence_back_btn = _helper_btn("Back")
        self._evidence_back_btn.setToolTip("Previous evidence jump")
        self._evidence_back_btn.clicked.connect(self._step_evidence_back)
        _ei_lay.addWidget(self._evidence_back_btn, 0)
        self._evidence_fwd_btn = _helper_btn("Forward")
        self._evidence_fwd_btn.setToolTip("Next evidence jump")
        self._evidence_fwd_btn.clicked.connect(self._step_evidence_forward)
        _ei_lay.addWidget(self._evidence_fwd_btn, 0)
        self._evidence_inspector_text = QLabel("")
        self._evidence_inspector_text.setObjectName("evidence_inspector_text")
        self._evidence_inspector_text.setWordWrap(True)
        _ei_lay.addWidget(self._evidence_inspector_text, 1)

        # Offer Enable Limit to C1–Cn when ≥2 cursors and scope is off.
        # Web parity: left-packed flex row (justify-content: flex-start).
        self._cursor_scope_banner = QWidget()
        self._cursor_scope_banner.setObjectName("cursor_scope_banner")
        self._cursor_scope_banner.setVisible(False)
        _cs_lay = QHBoxLayout(self._cursor_scope_banner)
        _cs_lay.setContentsMargins(12, 6, 12, 6)
        _cs_lay.setSpacing(8)
        _cs_lay.setAlignment(
            Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self._cursor_scope_prompt = QLabel("")
        self._cursor_scope_prompt.setObjectName("cursor_scope_prompt")
        self._cursor_scope_prompt.setWordWrap(False)
        self._cursor_scope_prompt.setAlignment(
            Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self._cursor_scope_prompt.setSizePolicy(
            QSizePolicy.Policy.Maximum, QSizePolicy.Policy.Preferred)
        _cs_lay.addWidget(self._cursor_scope_prompt, 0)
        self._cursor_scope_enable_btn = _helper_btn(
            "Enable Limit to C1–Cn", primary=True)
        self._cursor_scope_enable_btn.clicked.connect(self._apply_cursors_as_scope)
        _cs_lay.addWidget(self._cursor_scope_enable_btn, 0)
        self._cursor_scope_warn = QLabel("")
        self._cursor_scope_warn.setObjectName("cursor_scope_warn")
        self._cursor_scope_warn.setWordWrap(False)
        self._cursor_scope_warn.setAlignment(
            Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self._cursor_scope_warn.setTextInteractionFlags(
            Qt.TextInteractionFlag.TextSelectableByMouse)
        self._cursor_scope_warn.setSizePolicy(
            QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Preferred)
        self._cursor_scope_warn.setVisible(False)
        _cs_lay.addWidget(self._cursor_scope_warn, 0)
        _cs_lay.addStretch(1)
        self._cursor_scope_close_btn = QToolButton()
        self._cursor_scope_close_btn.setObjectName("cursor_scope_close")
        self._cursor_scope_close_btn.setIconSize(QSize(11, 11))
        self._cursor_scope_close_btn.setAutoRaise(True)
        self._cursor_scope_close_btn.setToolTip("Dismiss")
        self._cursor_scope_close_btn.setAccessibleName("Dismiss cursor scope helper")
        self._cursor_scope_close_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        self._cursor_scope_close_btn.setFixedSize(18, 18)
        self._cursor_scope_close_btn.clicked.connect(self._dismiss_cursor_scope_banner)
        _cs_lay.addWidget(self._cursor_scope_close_btn, 0)
        # None = not dismissed; int = cursor count when the helper was dismissed.
        self._cursor_scope_dismissed_count: Optional[int] = None

        self._demo_status_banner = DemoStatusBanner()
        self._demo_status_banner.prevClicked.connect(self._on_demo_prev)
        self._demo_status_banner.pauseClicked.connect(self._on_demo_pause)
        self._demo_status_banner.nextClicked.connect(self._on_demo_next)
        self._demo_status_banner.voiceChanged.connect(self._on_demo_voice_lang)

        self._central_host = QWidget()
        _central_lay = QVBoxLayout(self._central_host)
        _central_lay.setContentsMargins(0, 0, 0, 0)
        _central_lay.setSpacing(0)
        _central_lay.addWidget(self._demo_status_banner)

        # Unified context strip: the trace-quality / evidence-inspector /
        # cursor-scope bars share one bordered zone (web App.vue .context-strip)
        # instead of stacking as loose full-width bars.  demo_status stays out
        # of it (it is a playback control, not a context banner).
        self._context_strip = QWidget()
        self._context_strip.setObjectName("context_strip")
        self._context_strip.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        self._context_strip.setVisible(False)
        _cx_lay = QVBoxLayout(self._context_strip)
        _cx_lay.setContentsMargins(0, 0, 0, 0)
        _cx_lay.setSpacing(0)
        _cx_lay.addWidget(self._trace_quality_banner)
        _cx_lay.addWidget(self._trace_quality_details)
        _cx_lay.addWidget(self._evidence_inspector_bar)
        _cx_lay.addWidget(self._cursor_scope_banner)
        _central_lay.addWidget(self._context_strip)

        # Left activity rail (investigation entry points) beside the timeline
        # stack — mirror of the web App.vue .activity-rail next to .left-pane.
        self._activity_rail = _ActivityRail()
        for _k, _p, _lbl in (
            ("heatmap", _RG_HEATMAP, "Migration & Corridor Inspector"),
            ("analysis", _RG_ANALYSIS, "Analysis findings"),
            ("notebook", _RG_NOTEBOOK, "Investigation notebook"),
            ("compare", _RG_COMPARE, "Compare traces"),
            ("snapshot", _RG_SNAPSHOT, "Snapshot Editor"),
        ):
            self._activity_rail.add_item(_k, _p, _lbl)
        self._activity_rail.add_spring()
        self._activity_rail.add_item("help", _RG_HELP, "Help & keyboard shortcuts")
        self._activity_rail.add_item("settings", _RG_SETTINGS, "Settings")
        self._activity_rail.activated.connect(self._on_activity_rail_activated)

        _stack_row = QWidget()
        _stack_row_lay = QHBoxLayout(_stack_row)
        _stack_row_lay.setContentsMargins(0, 0, 0, 0)
        _stack_row_lay.setSpacing(0)
        _stack_row_lay.addWidget(self._activity_rail, 0)
        _stack_row_lay.addWidget(self._central_stack, 1)
        _central_lay.addWidget(_stack_row, 1)
        self.setCentralWidget(self._central_host)

        # --- Legend panel (hosted in the right-panel Legend tab) ---
        self._build_legend_panel()

        # --- Statistics panel (widget only; hosted in right-panel tabs) ---
        self._build_stats_panel()

        # --- Marks dock (bookmarks + annotations + measurements) ---
        # Flattened layout (Cursors / Cursor Range / Marks stacked sections),
        # matching the web app's MarksPanel — no sub-tabs.
        marks_host = QWidget()
        marks_host.setMinimumWidth(0)
        self._marks_host = marks_host
        self._marks_scroll = QScrollArea()
        self._marks_scroll.setWidgetResizable(True)
        self._marks_scroll.setFrameShape(QFrame.Shape.NoFrame)
        self._marks_scroll.setWidget(marks_host)
        marks_v = QVBoxLayout(marks_host)
        marks_v.setContentsMargins(12, 12, 12, 12)
        marks_v.setSpacing(10)
        # In-memory open/closed state for the three Marks-tab cards (web:
        # App.vue ``marksSectionOpen``; not persisted).
        self._marks_card_state = {"cursors": True, "range": True, "marks": True}

        def _sub_header(text: str) -> QLabel:
            # Web `.comparison-title`: lighter inline caption, no rule.
            lbl = QLabel(text)
            lbl.setObjectName("marks_sub_hdr")
            return lbl

        # ---- Cursors card (web App.vue .rp-card, key "cursors") ----
        self._marks_card_cursors = _CollapsibleCard("Cursors")
        self._marks_card_cursors.toggled.connect(
            lambda o: self._marks_card_state.__setitem__("cursors", o))
        marks_v.addWidget(self._marks_card_cursors)
        cur_v = self._marks_card_cursors.body_layout

        # Per-cursor list + Δ rows (web: <div class="cursor-list">).  The whole
        # Cursors section is content-height (web sections are not fixed-size): it
        # grows one row per cursor and the Marks list below takes the slack.
        self._cursor_list = _CursorListWidget()
        self._cursor_list.setSizePolicy(
            QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Maximum)
        self._cursor_list.jumpRequested.connect(self._jump_to_ns)
        self._cursor_list.deleteRequested.connect(self._on_cursor_delete)
        cur_v.addWidget(self._cursor_list)

        # "Task at cursor" comparison table (web: <div class="comparison-block">
        # with a light `.comparison-title`, not a bordered panel header).
        self._cursor_task_header = _sub_header("Task at cursor")
        cur_v.addWidget(self._cursor_task_header)
        # Per-core toggle chips — the shared Core Filter (web: the
        # <CoreFilterChips> row above CursorPanel's comparison table).  Trims
        # the Task column to the selected cores and also filters the timeline.
        self._cursor_core_chips = _CoreFilterChips(label="Cores")
        self._cursor_core_chips.setToolTip(
            "Same Core Filter as the Legend — also filters the timeline")
        self._cursor_core_chips.core_filter_changed.connect(
            self._on_cursor_core_filter)
        self._cursor_core_chips.setVisible(False)
        cur_v.addWidget(self._cursor_core_chips)
        self._cursor_table = QTableWidget(0, 4)
        # Borderless / no-grid / no-zebra look, matching the web comparison
        # table and the Statistics tab tables (reuses the #stats_table QSS).
        self._cursor_table.setObjectName("stats_table")
        self._cursor_table.horizontalHeader().setObjectName("stats_table_header")
        self._cursor_table.setHorizontalHeaderLabels(["#", "Time", "Task", "Δ C1"])
        _dc1_hdr = self._cursor_table.horizontalHeaderItem(3)
        if _dc1_hdr is not None:
            _dc1_hdr.setTextAlignment(
                Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        self._cursor_table.setSelectionMode(QAbstractItemView.SelectionMode.NoSelection)
        self._cursor_table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self._cursor_table.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        self._cursor_table.verticalHeader().setVisible(False)
        self._cursor_table.setShowGrid(False)
        self._cursor_table.setAlternatingRowColors(False)
        self._cursor_table.setFrameShape(QFrame.Shape.NoFrame)
        self._cursor_table.setTextElideMode(Qt.TextElideMode.ElideRight)
        self._cursor_table.horizontalHeader().setDefaultAlignment(
            Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter)
        self._cursor_table.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self._cursor_table.setSizePolicy(
            QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Fixed)
        self._cursor_table.setCursor(Qt.CursorShape.PointingHandCursor)
        self._cursor_table.cellClicked.connect(self._on_cursor_table_clicked)
        self._cursor_table.horizontalScrollBar().rangeChanged.connect(
            self._fit_cursor_table_height)
        self._apply_cursor_table_columns()
        cur_v.addWidget(self._cursor_table)

        # "Clear All" sits at the foot of the section (web: <div class="cursor-actions">).
        cur_clear_row = QHBoxLayout()
        cur_clear_row.setContentsMargins(0, 0, 0, 0)
        self._cursors_clear_all_btn = QPushButton("Clear All")
        self._cursors_clear_all_btn.setObjectName("cursors_clear_all_btn")
        self._cursors_clear_all_btn.setToolTip("Clear all cursors (Shift+C)")
        self._cursors_clear_all_btn.setEnabled(False)
        self._cursors_clear_all_btn.clicked.connect(lambda: self._view.clear_cursors())
        cur_clear_row.addWidget(self._cursors_clear_all_btn, 1)
        cur_v.addLayout(cur_clear_row)
        # (cur_v is the Cursors card body layout — already parented)

        # ---- Cursor Range card (web App.vue .rp-card, key "range") ----
        self._marks_card_range = _CollapsibleCard("Cursor Range")
        self._marks_card_range.toggled.connect(
            lambda o: self._marks_card_state.__setitem__("range", o))
        marks_v.addWidget(self._marks_card_range)
        _range_card_v = self._marks_card_range.body_layout

        def _range_row(key: str) -> tuple:
            row = QWidget()
            row_lay = QHBoxLayout(row)
            row_lay.setContentsMargins(0, 0, 0, 0)
            row_lay.setSpacing(12)
            key_lbl = QLabel(key)
            key_lbl.setObjectName("marks_empty_hint")
            val_lbl = QLabel("")
            row_lay.addWidget(key_lbl, 0)
            row_lay.addStretch(1)
            row_lay.addWidget(val_lbl, 0)
            return row, val_lbl

        self._cursor_range_body = QWidget()
        cr_v = QVBoxLayout(self._cursor_range_body)
        cr_v.setContentsMargins(0, 0, 0, 0)
        cr_v.setSpacing(5)
        self._cr_span_row, self._cr_span_val = _range_row("Span")
        cr_v.addWidget(self._cr_span_row)
        self._cr_slices_row, self._cr_slices_val = _range_row("Slices")
        cr_v.addWidget(self._cr_slices_row)
        self._cr_top_row, self._cr_top_val = _range_row("Top task")
        cr_v.addWidget(self._cr_top_row)
        self._cr_min_row, self._cr_min_val = _range_row("Seg min")
        cr_v.addWidget(self._cr_min_row)
        self._cr_avg_row, self._cr_avg_val = _range_row("Seg avg")
        cr_v.addWidget(self._cr_avg_row)
        self._cr_max_row, self._cr_max_val = _range_row("Seg max")
        cr_v.addWidget(self._cr_max_row)
        _range_card_v.addWidget(self._cursor_range_body)
        self._cursor_range_hint = _MarksWrappedHint("Place 2 or more cursors to measure a range")
        _range_card_v.addWidget(self._cursor_range_hint)
        self._cursor_range_body.setVisible(False)

        # ---- Marks card (web App.vue .rp-card, key "marks") ----
        # The web redesign dropped MarksPanel's own "Marks (N)" sub-header — the
        # count now lives in the card badge (see _rebuild_marks_list).
        self._marks_card_marks = _CollapsibleCard("Marks", expanding=True)
        self._marks_card_marks.toggled.connect(
            lambda o: self._marks_card_state.__setitem__("marks", o))
        marks_v.addWidget(self._marks_card_marks, 1)
        _marks_card_v = self._marks_card_marks.body_layout

        self._marks_list = QListWidget()
        self._marks_list.setObjectName("marks_list")
        self._marks_list.setFrameShape(QFrame.Shape.NoFrame)
        self._marks_list.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self._marks_list.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        self._marks_list.setUniformItemSizes(True)
        # The Marks list is the one flexible row: it absorbs the vertical slack
        # so the content-height Cursors section above stays compact (web: the
        # `.mark-list` is `flex: 1`).
        self._marks_list.setSizePolicy(
            QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Expanding)
        _mark_del_key = QShortcut(QKeySequence(Qt.Key.Key_Delete), self._marks_list)
        _mark_del_key.setContext(Qt.ShortcutContext.WidgetShortcut)
        _mark_del_key.activated.connect(self._delete_selected_mark)
        _marks_card_v.addWidget(self._marks_list, 1)

        self._marks_empty_hint = _MarksWrappedHint(empty_state_message("no_marks"))
        self._marks_empty_hint.setAlignment(
            Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
        # When the list is hidden (no marks) the hint takes the list's slack so
        # the Export/Import row stays pinned at the foot — web keeps
        # `.marks-section { flex: 1 }` whether or not there are marks.
        self._marks_empty_hint.setSizePolicy(
            QSizePolicy.Policy.Preferred, QSizePolicy.Policy.Expanding)
        self._marks_empty_hint.setVisible(False)
        _marks_card_v.addWidget(self._marks_empty_hint, 1)

        marks_io_host = _StatsFlowHost()
        marks_io_row = marks_io_host.layout()
        marks_export_btn = QPushButton("Export Marks")
        self._marks_export_btn = marks_export_btn
        marks_export_btn.setToolTip("Export Marks (bookmarks + annotations + measurements) to a CSV file")
        marks_export_btn.setEnabled(False)
        marks_export_btn.clicked.connect(self._export_marks_csv)
        marks_import_btn = QPushButton("Import Marks")
        marks_import_btn.setToolTip("Import Marks (bookmarks + annotations + measurements) from a CSV file")
        marks_import_btn.clicked.connect(self._import_marks_csv)
        self._marks_clear_b_btn = QPushButton("Clear B")
        self._marks_clear_b_btn.setToolTip("Clear all bookmarks (Shift+B)")
        self._marks_clear_b_btn.setEnabled(False)
        self._marks_clear_b_btn.clicked.connect(self._clear_all_bookmarks)
        self._marks_clear_a_btn = QPushButton("Clear A")
        self._marks_clear_a_btn.setToolTip("Clear all annotations (Shift+A)")
        self._marks_clear_a_btn.setEnabled(False)
        self._marks_clear_a_btn.clicked.connect(self._clear_all_annotations)
        self._marks_clear_m_btn = QPushButton("Clear M")
        self._marks_clear_m_btn.setToolTip("Clear all measurements")
        self._marks_clear_m_btn.setEnabled(False)
        self._marks_clear_m_btn.clicked.connect(self._clear_all_measurements)
        marks_session_btn = QPushButton("Session")
        marks_session_btn.setToolTip(
            "Export portable session JSON (cursors, marks, viewport — Web compatible)")
        marks_session_btn.clicked.connect(self._export_portable_session)
        marks_session_import_btn = QPushButton("Import Session")
        marks_session_import_btn.setToolTip("Import portable session JSON")
        marks_session_import_btn.clicked.connect(self._import_portable_session)
        for btn in (marks_export_btn, marks_import_btn,
                    self._marks_clear_b_btn, self._marks_clear_a_btn, self._marks_clear_m_btn,
                    marks_session_btn, marks_session_import_btn):
            btn.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
            marks_io_row.addWidget(btn)
        _marks_card_v.addWidget(marks_io_host)
        marks_v.addStretch(0)

        # --- Find panel (tab content) — browser-style bar (web: FindPanel.vue
        #     .findbar: leading magnifier, input, clear, inline "N / M" counter,
        #     ‹ › steppers), then the Match row, then an empty / no-match note.
        find_host = QWidget()
        find_host.setMinimumWidth(0)
        self._find_host = find_host
        find_v = QVBoxLayout(find_host)
        find_v.setContentsMargins(14, 14, 14, 14)
        find_v.setSpacing(10)

        self._findbar = QFrame()
        self._findbar.setObjectName("findbar")
        _fb = QHBoxLayout(self._findbar)
        _fb.setContentsMargins(5, 0, 5, 0)
        _fb.setSpacing(1)
        # Inline "N / M" counter — kept as ``_find_status`` (created before the
        # input, web parity: FindPanel's counter span).
        self._find_status = QLabel("")
        self._find_status.setObjectName("find_status")
        self._find_status.setAlignment(
            Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        self._find_input = QLineEdit()
        self._find_input.setObjectName("find_input")
        self._find_input.setPlaceholderText("Find task, annotation, migration…")
        self._find_input.setClearButtonEnabled(True)          # web .findbar-clear
        self._find_lens = self._find_input.addAction(
            QIcon(), QLineEdit.ActionPosition.LeadingPosition)
        self._find_input.setToolTip(
            "Search the active tab. Enter = next match; Shift+Enter / F3 / "
            "Shift+F3 step hits on the timeline.")
        self._find_input.textChanged.connect(self._recompute_find_hits)
        self._find_input.returnPressed.connect(self._find_next)
        _fb.addWidget(self._find_input, 1)
        _fb.addWidget(self._find_status)
        self._find_prev_btn = QToolButton()
        self._find_prev_btn.setObjectName("findbar_step")
        self._find_prev_btn.setAccessibleName("Previous match")
        self._find_prev_btn.setToolTip("Find previous match  (Shift+F3)")
        self._find_prev_btn.clicked.connect(self._find_prev)
        self._find_next_btn = QToolButton()
        self._find_next_btn.setObjectName("findbar_step")
        self._find_next_btn.setAccessibleName("Next match")
        self._find_next_btn.setToolTip("Find next match  (F3)")
        self._find_next_btn.clicked.connect(self._find_next)
        self._find_prev_btn.setEnabled(False)
        self._find_next_btn.setEnabled(False)
        for _b in (self._find_prev_btn, self._find_next_btn):
            _b.setIconSize(QSize(12, 12))
            _b.setFixedSize(24, 24)
            _fb.addWidget(_b)
        find_v.addWidget(self._findbar)

        _mode_row = QHBoxLayout()
        _mode_row.setContentsMargins(0, 0, 0, 0)
        _mode_row.setSpacing(12)
        _mode_lbl = QLabel("Match")
        _mode_lbl.setObjectName("find_mode_label")
        _mode_row.addWidget(_mode_lbl)
        self._find_mode_combo = QComboBox()
        for label, key, tip in FIND_MODE_CHOICES:
            self._find_mode_combo.addItem(label, key)
            idx = self._find_mode_combo.count() - 1
            self._find_mode_combo.setItemData(idx, tip, Qt.ItemDataRole.ToolTipRole)
        self._find_mode_combo.setCurrentIndex(0)
        self._find_mode_combo.setToolTip(
            "Choose what the query matches. Hover an item for a short description.")
        self._find_mode_combo.currentIndexChanged.connect(self._on_find_mode_changed)
        _mode_row.addWidget(self._find_mode_combo, 1)
        find_v.addLayout(_mode_row)

        self._find_mode_help = QLabel(find_mode_help("contains"))
        self._find_mode_help.setObjectName("find_mode_help")
        self._find_mode_help.setWordWrap(True)
        self._find_mode_help.setAlignment(
            Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignTop)
        # Long explanation stays in the combo Tooltip only, not a visible line.
        self._find_mode_help.setVisible(False)
        find_v.addWidget(self._find_mode_help)

        # "No matches" note (web: <p class="find-note">).
        self._find_note = QLabel("")
        self._find_note.setObjectName("find_note")
        self._find_note.setWordWrap(True)
        self._find_note.setVisible(False)
        find_v.addWidget(self._find_note)

        # Empty state — icon + prompt + example chips (web: <div class="find-empty">).
        self._find_empty = QWidget()
        _fe = QVBoxLayout(self._find_empty)
        _fe.setContentsMargins(4, 32, 4, 4)
        _fe.setSpacing(14)
        self._find_empty_icon = _fe_icon = QLabel()
        _fe_icon.setAlignment(Qt.AlignmentFlag.AlignHCenter)
        _fe.addWidget(_fe_icon)
        _fe_text = QLabel(empty_state_message("no_find_query"))
        _fe_text.setObjectName("find_empty_text")
        _fe_text.setWordWrap(True)
        _fe_text.setAlignment(Qt.AlignmentFlag.AlignHCenter)
        _fe.addWidget(_fe_text)
        _fe_chips = QHBoxLayout()
        _fe_chips.setSpacing(6)
        _fe_chips.addStretch(1)
        for _ex in ("IDLE", "TICK", "Core_0"):
            _b = QToolButton()
            _b.setObjectName("find_example")
            _b.setText(_ex)
            _b.clicked.connect(lambda _c=False, q=_ex: self._apply_find_example(q))
            _fe_chips.addWidget(_b)
        _fe_chips.addStretch(1)
        _fe.addLayout(_fe_chips)
        find_v.addWidget(self._find_empty)
        find_v.addStretch(1)

        # --- AI Assistant panel (tab content) ---
        self._ai_panel = create_ai_assistant_panel(
            self,
            get_context=self._ai_build_context,
            get_settings=self._ai_read_settings,
            on_open_settings=lambda: self._open_settings("AI"),
            on_save_settings=self._ai_save_settings_patch,
            on_jump=self._ai_jump_time_unit,
            on_range=self._ai_zoom_range_unit,
            on_highlight=self._ai_highlight_task,
            on_open_stats=self._ai_open_stats_section,
            on_execute_tools=self._ai_execute_tools,
            on_keep_undo=self._ai_keep_undo,
            on_undo_tools=self._ai_undo_tools,
            on_gui_state=self._ai_gui_state_for_report,
            get_loaded_tabs=self._ai_list_loaded_tabs,
            build_compare_context=self._ai_build_compare_context,
            get_active_trace=self._ai_active_trace,
            get_task_names=lambda: trace_task_names(
                *(tab.trace for tab in self._tabs if tab.trace is not None)),
        )

        # --- Right panel: Statistics / Marks / Find / Legend / AI (web parity) ---
        self._panel_tabs = _StretchTabWidget()
        self._panel_tabs.setTabBar(_ThemedTabBar(self._panel_tabs, expanding=True))
        self._panel_tabs.setObjectName("panel_tab_widget")
        self._panel_tabs.tabBar().setObjectName("panel_tab_bar")
        self._panel_tabs.setDocumentMode(False)
        self._panel_tabs.addTab(self._stats_panel, "Statistics")
        self._panel_tabs.addTab(self._marks_scroll, "Marks")
        self._panel_tabs.addTab(find_host, "Find")
        self._panel_tabs.addTab(self._legend_host, "Legend")
        self._panel_tabs.addTab(self._ai_panel, "AI")
        self._panel_tabs.currentChanged.connect(self._on_panel_tab_changed)
        # Web redesign: the text tab strip is replaced by a vertical icon rail
        # on the right edge + a per-panel header row (App.vue .icon-rail /
        # .rp-page-header).  The QTabWidget stays as the content stack; its own
        # tab bar is hidden and the rail drives setCurrentIndex().
        self._panel_tabs.tabBar().hide()

        self._rp_page_header = QLabel("")
        self._rp_page_header.setObjectName("rp_title")
        _rp_hdr_wrap = QWidget()
        _rp_hdr_wrap.setObjectName("rp_page_header")
        _rp_hdr_wrap.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        _rp_hw = QHBoxLayout(_rp_hdr_wrap)
        _rp_hw.setContentsMargins(14, 6, 14, 6)
        _rp_hw.setSpacing(8)
        _rp_hw.addWidget(self._rp_page_header, 1)
        self._rp_expand_btn = QPushButton("Expand report")
        self._rp_expand_btn.setObjectName("rp_expand_btn")
        self._rp_expand_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        self._rp_expand_btn.setToolTip("Give the report most of the workspace")
        self._rp_expand_btn.setAccessibleName("Expand report")
        # Fixed keeps _relax_widget_tree() from forcing Ignored (zero width).
        self._rp_expand_btn.setSizePolicy(QSizePolicy.Policy.Fixed, QSizePolicy.Policy.Fixed)
        self._rp_expand_btn.clicked.connect(self._toggle_report_expanded)
        self._rp_expand_btn.hide()
        _rp_hw.addWidget(self._rp_expand_btn, 0)
        self._report_expanded = False
        self._report_return_pending = False
        self._panel_pre_expand_width = 0

        self._rp_content = QWidget()
        _rp_content = self._rp_content
        _rp_cc = QVBoxLayout(_rp_content)
        _rp_cc.setContentsMargins(0, 0, 0, 0)
        _rp_cc.setSpacing(0)
        _rp_cc.addWidget(_rp_hdr_wrap, 0)
        _rp_cc.addWidget(self._panel_tabs, 1)

        self._icon_rail = _IconRail()
        for _ic_path, _ic_label in (
            (_RG_STATS, "Statistics"),
            (_RG_MARKS, "Marks"),
            (_RG_FIND, "Find"),
            (_RG_LEGEND, "Legend"),
            (_RG_AI, "AI"),
        ):
            self._icon_rail.add_item(_ic_path, _ic_label)
        self._icon_rail.add_collapse_button()
        self._icon_rail.activated.connect(self._on_icon_rail_activated)
        self._icon_rail.collapseToggled.connect(self._toggle_panel_collapsed)
        # Restored from rc after the window is shown (_apply_panel_collapsed).
        self._panel_collapsed = False
        self._panel_saved_width = 0

        _rp_area = QWidget()
        _rp_area.setObjectName("rp_area")
        _rp_pa = QHBoxLayout(_rp_area)
        _rp_pa.setContentsMargins(0, 0, 0, 0)
        _rp_pa.setSpacing(0)
        _rp_pa.addWidget(_rp_content, 1)
        _rp_pa.addWidget(self._icon_rail, 0)

        panel_dock = QDockWidget("", self)
        panel_dock.setObjectName("dock_panel")
        self._panel_dock_host = _RightDockHost(_rp_area)
        panel_dock.setWidget(self._panel_dock_host)
        # No title bar: stats tabs sit on the same row as the trace-file tabs.
        _hidden_title = QWidget(panel_dock)
        _hidden_title.setObjectName("dock_hidden_title")
        _hidden_title.setFixedHeight(0)
        panel_dock.setTitleBarWidget(_hidden_title)
        panel_dock.setFeatures(QDockWidget.DockWidgetFeature.NoDockWidgetFeatures)
        self._apply_right_dock_min_width(panel_dock)
        panel_dock.setMinimumHeight(200)
        self.addDockWidget(Qt.DockWidgetArea.RightDockWidgetArea, panel_dock)
        self._panel_dock = panel_dock

        self._sync_panel_tab_visibility()
        self._focus_statistics_panel()
        self._sync_report_expand_button()
        # Default dock sizes are applied in _restore_settings via QTimer.singleShot
        # AFTER the window is shown, where resizeDocks() is actually effective.

        # Visibility is Settings → Display (tabs), not a dock close button.
        self._panel_dock.visibilityChanged.connect(self._on_panel_dock_visibility_changed)

        self._wire_resize_cursors()

        # --- Signal wiring: legend <-> scene highlight sync (bound per active tab) ---
        self._legend.task_clicked.connect(self._on_legend_task_clicked)
        self._legend.task_hovered.connect(self._on_legend_task_hovered)
        self._legend.migrated_filter_changed.connect(self._on_legend_migrated_filter)
        self._legend.clear_heatmap_filter.connect(self._clear_heatmap_task_filter)
        self._legend.core_filter_changed.connect(self._on_legend_core_filter)

    def _on_close_tab_action(self) -> None:
        idx = self._tab_widget.currentIndex()
        if idx >= 0:
            self._close_trace_tab(idx)

    def _clear_panels_for_empty_session(self) -> None:
        """Drop last-trace chrome after Close All / last tab close."""
        if getattr(self, "_report_expanded", False):
            self._set_report_expanded(False)
        self._report_return_pending = False
        self._sync_report_expand_button()
        if hasattr(self, "_stats_panel"):
            self._stats_panel.clear_trace()
        if hasattr(self, "_legend"):
            self._legend.rebuild(None, show_sti=self._show_sti)
        if hasattr(self, "_find_input"):
            self._find_input.blockSignals(True)
            self._find_input.clear()
            self._find_input.blockSignals(False)
        self._set_find_counter("")
        if hasattr(self, "_find_empty"):
            self._find_empty.setVisible(True)
        if hasattr(self, "_find_note"):
            self._find_note.setVisible(False)
        self._close_heatmap_dialog()
        self._close_chord_dialog()
        self._sync_activity_rail()
        self._update_trace_quality_banner()
        self._update_evidence_inspector_bar()
        self._update_cursor_scope_banner()

    def _on_close_all_tabs_action(self) -> None:
        for _ in range(len(self._tabs)):
            self._close_trace_tab(0)

    def _wire_resize_cursors(self) -> None:
        """Resize cursors on splitters and the timeline / right-panel seam."""
        self._central_seam_resizer = _PanelSeamResizer(
            self._central_host, self, "right")
        self._dock_seam_resizer = _PanelSeamResizer(
            self._panel_tabs, self, "left")
        resize_guard = _RightDockResizeGuard(self, self._panel_dock)
        self._panel_dock.installEventFilter(resize_guard)
        self._panel_dock._dock_resize_guard = resize_guard
        QTimer.singleShot(0, lambda: _wire_splitter_handle_cursors(self))
        QTimer.singleShot(0, self._sync_panel_seam_resizers)

    def _sync_panel_seam_resizers(self) -> None:
        """Keep the 8px seam grips aligned and above timeline / panel content."""
        if getattr(self, "_shutting_down", False):
            return
        visible = self._any_visible_right_dock()
        for attr in ("_central_seam_resizer", "_dock_seam_resizer"):
            grip = getattr(self, attr, None)
            if grip is None:
                continue
            if visible:
                grip.show()
                grip.sync_geometry()
            else:
                grip.hide()

    def _build_legend_panel(self) -> None:
        """Create the legend widget hosted in the right-panel Legend tab."""
        self._legend = _LegendWidget()
        self._legend.setMinimumWidth(0)
        legend_host = QWidget()
        legend_host.setObjectName("legend_tab_host")
        legend_host.setAutoFillBackground(True)
        legend_v = QVBoxLayout(legend_host)
        legend_v.setContentsMargins(0, 0, 0, 0)
        legend_v.setSpacing(0)
        legend_v.addWidget(self._legend)
        self._legend_host = legend_host

    def _build_stats_panel(self) -> None:
        """Create the statistics panel widget (hosted in the right-panel tab bar)."""
        self._stats_panel = _StatsPanel()
        self._stats_panel.task_clicked.connect(self._on_legend_task_clicked)
        self._stats_panel.task_select_requested.connect(self._select_task)
        self._stats_panel.segment_jump.connect(self._on_segment_jump)
        self._stats_panel.plot_point_clicked.connect(self._on_stats_plot_point_clicked)
        self._stats_panel.stats_reference_requested.connect(self._open_stats_reference)
        self._stats_panel.explore_range_requested.connect(self._on_explore_range)
        self._stats_panel.core_clicked.connect(self._on_stats_core_clicked)
        self._stats_panel.open_pair_heatmap.connect(self._on_open_pair_heatmap)
        self._stats_panel.open_pair_chord.connect(self._on_open_pair_chord)
        self._stats_panel.filter_timeline_requested.connect(
            self._on_stats_filter_timeline)
        self._stats_panel.open_settings_requested.connect(self._open_settings)
        self._stats_panel.section_pins_changed.connect(self._on_section_pins_changed)
        self._stats_panel.section_order_changed.connect(self._on_section_order_changed)
        self._stats_panel.section_collapsed_changed.connect(
            self._on_section_collapsed_changed)
        self._stats_panel.query_ai_requested.connect(self._on_stats_query_ai)
        self._stats_panel.tag_representation_changed.connect(self._persist_tag_settings)
        self._stats_panel.tag_representation_changed.connect(
            lambda _channel, _representation: self._view._scene.rebuild())
        self._stats_panel.set_ai_enabled(self._ai_feature_enabled())
        # Opening a trace rebuilds Statistics several times; mark it once.
        self._finding_overlay_timer = QTimer(self)
        self._finding_overlay_timer.setSingleShot(True)
        self._finding_overlay_timer.setInterval(0)
        self._finding_overlay_timer.timeout.connect(self._refresh_finding_overlays)
        self._stats_panel.rebuilt.connect(self._finding_overlay_timer.start)
        self._notebook_context_timer = QTimer(self)
        self._notebook_context_timer.setSingleShot(True)
        self._notebook_context_timer.setInterval(120)
        self._notebook_context_timer.timeout.connect(self._sync_notebook_context)
        self._stats_panel.rebuilt.connect(self._notebook_context_timer.start)
        self._stats_panel._scope_cb.toggled.connect(
            lambda _checked=False: (self._update_cursor_scope_banner(),
                                    self._refresh_trace_health()))
        self.setAcceptDrops(True)

    def _ai_busy_notice(self) -> bool:
        """Say so if the AI Assistant is still busy: it takes no question then."""
        panel = getattr(self, "_ai_panel", None)
        if panel is None or not hasattr(panel, "request_status"):
            return False
        if panel.request_status().get("busy") is not True:
            return False
        self.statusBar().showMessage(_NB_AI_BUSY_TEXT, 4000)
        return True

    def _on_stats_query_ai(self, template_id: str, extra: str = "") -> None:
        if not self._ai_feature_enabled():
            self._open_settings("AI")
            return
        self._focus_ai_panel()
        if self._ai_busy_notice():
            return
        panel = getattr(self, "_ai_panel", None)
        if panel is not None and hasattr(panel, "query_template"):
            QTimer.singleShot(
                0,
                lambda t=template_id, ex=extra: panel.query_template(t, extra=ex),
            )

    def _on_section_pins_changed(self, _pins: list) -> None:
        """Persist pinned statistics sections to btf_viewer.rc immediately."""
        if self._restoring_settings or self._shutting_down:
            return
        try:
            self._settings.set(
                "stats", "pinned_sections",
                stats_pins_to_rc(self._stats_panel.section_pins()),
                flush=True,
            )
        except Exception:
            pass

    def _on_section_order_changed(self, _order: list) -> None:
        """Persist statistics section order to btf_viewer.rc immediately."""
        if self._restoring_settings or self._shutting_down:
            return
        try:
            self._settings.set_many("stats", {
                "section_order": stats_section_order_to_rc(
                    self._stats_panel.section_order()),
                "section_order_version": STATS_SECTION_ORDER_VERSION,
            }, flush=True)
        except Exception:
            pass

    def _on_section_collapsed_changed(self, _flags: dict) -> None:
        """Persist statistics section collapse map to btf_viewer.rc immediately."""
        if self._restoring_settings or self._shutting_down:
            return
        try:
            self._settings.set(
                "stats", "section_collapsed",
                section_collapsed_to_rc(self._stats_panel._section_collapsed),
                flush=True,
            )
        except Exception:
            pass

    def _build_menus(self) -> None:
        mb = self.menuBar()

        # --- File menu ---
        fm = mb.addMenu("&File")
        self._act_open = fm.addAction("&Open…", self._on_open, QKeySequence.Open)
        self._recent_menu = fm.addMenu("Open &Recent")
        self._rebuild_recent_menu()
        fm.addSeparator()
        self._act_save_img = fm.addAction("Snapshot &Editor…", self._on_save_image)
        self._act_save_img.setShortcuts([QKeySequence("Ctrl+S"), QKeySequence("S")])
        self._act_save_img.setEnabled(False)
        self._act_save_svg = fm.addAction("Save as &SVG…", self._on_save_svg, "Ctrl+Shift+S")
        self._act_save_svg.setEnabled(False)
        self._act_copy_img = fm.addAction("&Copy Image to Clipboard", self._on_copy_image, "Ctrl+Shift+C")
        self._act_copy_img.setEnabled(False)
        self._act_export = fm.addAction(
            "&Export…", self._on_export, "Ctrl+Shift+E")
        self._act_export.setToolTip(
            "Export a portable workspace (.btfw), Perfetto JSON, or the "
            "cursor-range BTF slice.")
        self._act_export.setEnabled(False)
        self._act_close_tab = fm.addAction("Close &Tab", self._on_close_tab_action, QKeySequence.Close)
        self._act_close_tab.setEnabled(False)
        self._act_close_all_tabs = fm.addAction("Close &All Tabs", self._on_close_all_tabs_action)
        self._act_close_all_tabs.setEnabled(False)
        fm.addSeparator()
        _quit_act = fm.addAction("E&xit", self.close)
        _quit_act.setShortcut(QKeySequence("Ctrl+Q"))

        # --- Edit menu (undo/redo) ---
        em = mb.addMenu("&Edit")
        self._act_undo = em.addAction("&Undo", self._cmd_undo, QKeySequence.Undo)
        self._act_undo.setEnabled(False)
        self._act_redo = em.addAction("&Redo", self._cmd_redo, QKeySequence.Redo)
        self._act_redo.setShortcuts([QKeySequence("Ctrl+Y"), QKeySequence("Ctrl+Shift+Z")])   # override platform default
        self._act_redo.setEnabled(False)

        # --- View menu (layout, visibility, zoom, mode, theme) ---
        vm = mb.addMenu("&View")
        self._act_horiz = vm.addAction("&Horizontal layout", lambda: self._set_orientation(True))
        self._act_vert  = vm.addAction("&Vertical layout",   lambda: self._set_orientation(False))
        self._act_horiz.setShortcut(QKeySequence("H"))
        self._act_vert.setShortcut(QKeySequence("V"))
        self._act_horiz.setCheckable(True)
        self._act_vert.setCheckable(True)
        self._act_horiz.setChecked(True)
        vm.addSeparator()
        self._act_zoom_in = vm.addAction("&Zoom In", lambda: self._view.zoom_in())
        self._act_zoom_in.setShortcuts([
            QKeySequence.ZoomIn, QKeySequence("+"), QKeySequence("="),
        ])
        self._act_zoom_out = vm.addAction(
            "Zoom &Out", lambda: self._view.zoom_out())
        self._act_zoom_out.setShortcuts([
            QKeySequence.ZoomOut, QKeySequence("-"), QKeySequence("_"),
        ])
        self._act_zoom_out.setEnabled(False)
        _fit_act = vm.addAction("Fit &Trace",  lambda: self._view.zoom_fit())
        _fit_act.setShortcuts([QKeySequence("Ctrl+0"), QKeySequence("F")])
        vm.addSeparator()
        self._act_task_view = vm.addAction("Task &View", lambda: self._set_view_mode("task"))
        self._act_core_view = vm.addAction("&Core View", lambda: self._set_view_mode("core"))
        self._act_task_view.setShortcut(QKeySequence("1"))
        self._act_core_view.setShortcut(QKeySequence("2"))
        self._act_task_view.setCheckable(True)
        self._act_core_view.setCheckable(True)
        self._act_task_view.setChecked(True)
        vm.addSeparator()
        self._act_theme = vm.addAction("Switch to &Light Theme", self._toggle_theme)
        self._act_theme.setShortcut(QKeySequence("D"))
        _grid_act = vm.addAction("Toggle &Grid lines", lambda: self._set_show_grid(not self._show_grid))
        _grid_act.setShortcut(QKeySequence("G"))
        _sti_act  = vm.addAction("Toggle &STI events", lambda: self._set_show_sti(not self._show_sti))
        _sti_act.setShortcut(QKeySequence("I"))
        vm.addSeparator()
        # "Focus &Mode" (not "&Focus"): 'F' is already the View-menu mnemonic
        # for "Show &Find Panel", and bare 'F' is the "Fit Trace" shortcut —
        # binding it here too raised "Ambiguous shortcut overload: F".
        self._act_focus_mode = vm.addAction("Focus &Mode", self._toggle_focus_mode)
        self._act_focus_mode.setCheckable(True)
        self._act_focus_mode.setChecked(self._focus_mode)
        self._act_focus_mode.setShortcut(QKeySequence("Shift+F"))
        self._act_focus_mode.setToolTip(
            "Hide the side panel, activity rail and trace tabs — timeline only "
            "(Shift+F or Esc to exit)")
        vm.addSeparator()
        self._act_notebook = vm.addAction(
            "&Investigation Notebook…", self._open_investigation_notebook)
        self._act_notebook.setToolTip(
            "Typed bookmarks, evidence chain and conclusion for this trace")
        self._act_notebook.setEnabled(False)
        vm.addSeparator()
        vm.addAction("⚙ &Settings…", self._open_settings, "Ctrl+,")
        vm.addSeparator()
        self._act_show_legend = vm.addAction("Show Le&gend Panel", self._toggle_show_legend_panel)
        self._act_show_legend.setCheckable(True)
        self._act_show_legend.setChecked(self._show_legend)
        self._act_show_marks = vm.addAction("Show &Marks Panel", self._toggle_show_marks_panel)
        self._act_show_marks.setCheckable(True)
        self._act_show_marks.setChecked(self._show_marks)
        self._act_show_find = vm.addAction("Show &Find Panel", self._toggle_show_find_panel)
        self._act_show_find.setCheckable(True)
        self._act_show_find.setChecked(self._show_find)
        self._act_show_ai = vm.addAction("Show &AI Assistant", self._toggle_show_ai_panel)
        self._act_show_ai.setCheckable(True)
        self._act_show_ai.setChecked(getattr(self, "_show_ai", True))
        self._sync_ai_menu()

        # --- Cursors menu ---
        cm = mb.addMenu("&Cursors")
        cm.addAction("Place cursor at pointer\tC",
                     lambda: self._view.add_cursor_at_hover_or_center(), "C")
        cm.addAction("Clear all cursors\tShift+C",
                     lambda: self._view.clear_cursors(), "Shift+C")
        cm.addSeparator()
        cm.addAction("Tip: Left-click on timeline to place cursor").setEnabled(False)
        cm.addAction("Right-click on timeline for context menu (Remove nearest cursor)").setEnabled(False)

        # --- Navigate menu ---
        nm = mb.addMenu("&Navigate")
        act_bookmark = nm.addAction("Add &Bookmark", self._add_bookmark_at_center, "Ctrl+B")
        act_bookmark.setShortcuts([QKeySequence("Ctrl+B"), QKeySequence("B")])
        act_annotation = nm.addAction("Add &Annotation…", self._prompt_annotation_at_center, "Ctrl+Shift+B")
        act_annotation.setShortcuts([QKeySequence("Ctrl+Shift+B"), QKeySequence("A")])
        nm.addAction("Clear all &Bookmarks", self._clear_all_bookmarks, "Shift+B")
        nm.addAction("Clear all Ann&otations", self._clear_all_annotations, "Shift+A")
        nm.addAction("Clear all &Measurements", self._clear_all_measurements)
        nm.addSeparator()
        self._act_zoom_range = nm.addAction(
            "Fit &Cursors", self._zoom_to_cursor_range, "Ctrl+R"
        )
        self._act_zoom_range.setEnabled(False)
        nm.addSeparator()
        nm.addAction("Jump to &Start", self._jump_to_trace_start, "Ctrl+Home")
        nm.addAction("Jump to En&d",   self._jump_to_trace_end,   "Ctrl+End")
        nm.addAction("Jump to &Time…", self._on_jump_to_time,     "Ctrl+G")
        nm.addSeparator()
        nm.addAction("&Find", self._focus_find, QKeySequence.Find)
        nm.addAction("Find &Next", self._find_next, QKeySequence.FindNext)
        nm.addAction("Find &Previous", self._find_prev, QKeySequence.FindPrevious)

        # --- Help menu ---
        hm = mb.addMenu("&Help")
        _sc_act = hm.addAction("&Keyboard && Mouse Shortcuts…", self._on_keyboard_shortcuts)
        # "?" opens the shortcuts reference — web parity. F1 too. As a menu-action
        # shortcut Qt auto-suppresses it while a text field has focus. ("?" and
        # "Shift+/" are the same sequence, so only bind one to avoid an ambiguous
        # overload.)
        _sc_act.setShortcuts([QKeySequence("?"), QKeySequence("F1")])
        _ref_act = hm.addAction("&Statistics Reference…", lambda: self._open_stats_reference(""))
        # Shift+F1 is Qt's own long-standing "What's This?" convention —
        # a fitting mnemonic for "detailed reference," one level past F1.
        _ref_act.setShortcuts([QKeySequence("Shift+F1")])
        hm.addSeparator()
        hm.addAction("Open &Guided Demo…", self._on_open_guided_demo)
        hm.addSeparator()
        hm.addAction("&About", self._on_about)

    def _build_toolbar(self) -> None:
        tb = self.addToolBar("Main")
        tb.setObjectName("toolbar_main")
        self._tb = tb
        tb.setMovable(False)
        tb.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonIconOnly)
        tb.setIconSize(QSize(17, 17))

        self._tb_icon_actions = []

        def _ia(text: str, handler, ic_path: str, tooltip: str = ""):
            act = tb.addAction(text, handler)
            act.setIcon(_tool_icon(ic_path, skin_tokens(self._is_dark)))
            if tooltip:
                act.setToolTip(tooltip)
            self._tb_icon_actions.append((act, ic_path))
            return act

        # --- File actions (same cluster as web: Open · SVG · Export).
        #     Snapshot / Heatmap / Analysis / Compare live on the left activity
        #     rail now (shell redesign) — not the toolbar.  Perfetto + Save-BTF
        #     folded into one Export chooser. ---
        self._tb_open_btn = _ia("Open", self._on_open, _IC_OPEN, "Open BTF trace file  (Ctrl+O)")
        self._tb_save_svg_btn = _ia(
            "Save SVG", self._on_save_svg, _IC_SAVE_SVG,
            "Save viewport as SVG  (Ctrl+Shift+S)")
        self._tb_export_btn = _ia(
            "Export", self._on_export, _IC_EXPORT_OUT,
            "Export… — workspace (.btfw), Perfetto JSON, or cursor-range BTF  "
            "(Ctrl+Shift+E)")
        self._tb_save_svg_btn.setEnabled(False)
        self._tb_export_btn.setEnabled(False)
        tb.addSeparator()

        # --- Layout and zoom ---
        self._tb_horiz_btn = _ia("Horizontal", lambda: self._set_orientation(True),  _IC_HORIZ)
        self._tb_vert_btn  = _ia("Vertical",   lambda: self._set_orientation(False), _IC_VERT)
        self._tb_horiz_btn.setCheckable(True)
        self._tb_vert_btn.setCheckable(True)
        self._tb_horiz_btn.setChecked(True)   # default: horizontal
        self._tb_horiz_btn.setToolTip("Horizontal layout — time runs left → right")
        self._tb_vert_btn.setToolTip("Vertical layout — time runs top → bottom")
        tb.addSeparator()
        _ia("Zoom In",  lambda: self._view.zoom_in(),   _IC_ZIN,  "Zoom in  (Ctrl++)")
        self._tb_zoom_out_btn = _ia(
            "Zoom Out", lambda: self._view.zoom_out(),  _IC_ZOUT, "Zoom out  (Ctrl+-)")
        self._tb_zoom_out_btn.setEnabled(False)
        self._act_zoom_1to1 = _ia("1:1", lambda: self._view.zoom_1to1(), _IC_1TO1, "Zoom to 1:1 scale")
        self._tb_fit_btn = _ia("Fit Trace", lambda: self._view.zoom_fit(), _IC_FIT,
                               "Fit Trace \u2014 zoom to show the entire trace  (Ctrl+0)")
        self._tb_zoom_range_btn = _ia("Fit Cursors", self._zoom_to_cursor_range, _IC_EXPAND,
                                      "Fit Cursors \u2014 zoom to the C1\u2013Cn cursor Scope  (Ctrl+R)")
        self._tb_zoom_range_btn.setEnabled(False)

        # Zoom-preset quick-pick combo (labels/values rebuilt per trace unit)
        self._zoom_presets: list = []   # populated by _rebuild_zoom_presets()
        self._zoom_preset_combo = QComboBox()
        # Use a QListView popup instead of macOS native NSMenu - the native
        # popup ignores stylesheets and looks inconsistent with the themed UI.
        self._zoom_preset_combo.setView(QListView())
        self._zoom_preset_combo.setFont(_application_ui_font(
            getattr(self, '_ui_font_size_val', UI_FONT_SIZE)))
        self._zoom_preset_combo.setToolTip("Zoom preset — pick a fixed scale or Fit")
        self._zoom_preset_combo.activated.connect(self._on_zoom_preset_selected)
        tb.addWidget(self._zoom_preset_combo)
        self._rebuild_zoom_presets()   # populate with default ns-based labels

        tb.addSeparator()

        # --- View mode toggle (Task / Core) ---
        self._tb_task_btn = _ia("Task", lambda: self._set_view_mode("task"), _IC_TASK,
                                "Task View — one row per task, merges across cores")
        self._tb_core_btn = _ia("Core", lambda: self._set_view_mode("core"), _IC_CORE,
                                "Core View — one expandable row per CPU core")
        self._tb_task_btn.setCheckable(True)
        self._tb_core_btn.setCheckable(True)
        self._tb_task_btn.setChecked(True)
        # Task/Core are mode toggles - show short text beside icon so the active
        # state is readable at a glance without hovering.
        for _mode_act in (self._tb_task_btn, self._tb_core_btn):
            _mw = tb.widgetForAction(_mode_act)
            if _mw:
                _mw.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
                _mw.setIconSize(QSize(26, 17))   # the room parts it from the text
        self._tb_expand_all_btn = _ia("Expand All", self._toggle_expand_all_cores,
                                      _IC_EXPAND_ALL,
                                      "Expand / collapse all cores  (only in Core View)")
        self._tb_expand_all_btn.setCheckable(True)
        self._tb_expand_all_btn.setChecked(True)   # default: all expanded
        self._tb_expand_all_btn.setEnabled(False)   # only active in core view
        self._tb_cpu_load_btn = _ia("Load", self._toggle_cpu_load_graph, _IC_CPU_LOAD,
                                    "Show / hide CPU load graph")
        self._tb_cpu_load_btn.setCheckable(True)
        self._tb_cpu_load_btn.setChecked(True)
        _clw = tb.widgetForAction(self._tb_cpu_load_btn)
        if _clw:
            _clw.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
            _clw.setIconSize(QSize(26, 17))
        tb.addSeparator()

        # --- Find + the Migration-filter clear affordance.  Heatmap / Analysis /
        #     Compare moved to the left activity rail (shell redesign). ---
        _ia("Find", self._focus_find, _IC_FIND,
            "Find task, annotation, or migration  (Ctrl+F)")
        self._tb_find_btn = self._tb_icon_actions[-1][0]
        # Ctrl+F is bound once, on the Navigate ▸ Find menu action — adding it
        # here as well triggered "Ambiguous shortcut overload: Ctrl+F".
        self._tb_show_all_tasks_btn = tb.addAction(
            "All tasks", self._clear_heatmap_task_filter)
        self._tb_show_all_tasks_btn.setCheckable(True)
        self._tb_show_all_tasks_btn.setChecked(True)
        self._tb_show_all_tasks_btn.setIcon(
            _heatmap_clear_icon(is_dark=getattr(self, "_is_dark", True)))
        self._tb_show_all_tasks_btn.setToolTip(
            "Clear Migration Filter and show all tasks")
        self._tb_show_all_tasks_btn.setVisible(False)
        _saw = tb.widgetForAction(self._tb_show_all_tasks_btn)
        if _saw:
            _saw.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
            _saw.setAutoExclusive(False)
        tb.addSeparator()

        # --- Theme and settings ---
        self._tb_theme_btn = _ia(
            "Theme", self._toggle_theme,
            _IC_THEME_LIGHT if self._is_dark else _IC_THEME_DARK,
            "Switch to light theme" if self._is_dark else "Switch to dark theme"
        )

        # Push C1–Cn status, then Settings / Help, to the right (web toolbar parity).
        spacer = QWidget()
        spacer.setObjectName("toolbar_right_spacer")
        spacer.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
        tb.addWidget(spacer)
        self._tb_limit_badge = QToolButton()
        self._tb_limit_badge.setObjectName("tbLimitBadge")
        self._tb_limit_badge.setText("C1–Cn")
        self._tb_limit_badge.setCheckable(False)
        self._tb_limit_badge.setAutoRaise(True)
        self._tb_limit_badge.setToolButtonStyle(
            Qt.ToolButtonStyle.ToolButtonTextOnly)
        self._tb_limit_badge.setCursor(Qt.CursorShape.PointingHandCursor)
        self._tb_limit_badge.setSizePolicy(
            QSizePolicy.Policy.Maximum, QSizePolicy.Policy.Fixed)
        self._tb_limit_badge.clicked.connect(self._on_limit_badge_clicked)
        # QToolBar controls a child widget's visibility through the QAction that
        # addWidget() returns — QWidget.setVisible() on the button alone is
        # ignored — so keep the action to show/hide the badge later.
        self._tb_limit_badge_act = tb.addWidget(self._tb_limit_badge)
        # Filtered badge — sits right after C1–Cn, shown independently whenever
        # any Filter (task / migration / core) is active (web: .tb-filter-badge).
        self._tb_filter_badge = QToolButton()
        self._tb_filter_badge.setObjectName("tbFilterBadge")
        self._tb_filter_badge.setText("Filtered")
        self._tb_filter_badge.setToolButtonStyle(
            Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        self._tb_filter_badge.setAutoRaise(True)
        self._tb_filter_badge.setCursor(Qt.CursorShape.PointingHandCursor)
        self._tb_filter_badge.setSizePolicy(
            QSizePolicy.Policy.Maximum, QSizePolicy.Policy.Fixed)
        self._tb_filter_badge.clicked.connect(self._clear_all_filters)
        self._tb_filter_badge_act = tb.addWidget(self._tb_filter_badge)
        self._tb_filter_badge_act.setVisible(False)
        # Settings and Help live on the left activity rail now (shell redesign).
        self._update_limit_badge()
        self._update_filter_badge()

    def _update_trace_quality_banner(self, trace: Optional[BtfTrace] = None) -> None:
        """Show BTF quality / version warnings above the timeline (web parity)."""
        banner = getattr(self, "_trace_quality_banner", None)
        summary_lbl = getattr(self, "_trace_quality_summary", None)
        details_lbl = getattr(self, "_trace_quality_details", None)
        if banner is None or summary_lbl is None:
            return
        if trace is None:
            trace = self._trace
        rep = trace_quality_report(trace)
        if not rep.get("ok"):
            summary = str(rep.get("summary") or "").strip()
            groups = rep.get("groups") or []
            parts: List[str] = []
            for grp in groups:
                title = str(grp.get("title") or "").strip()
                lines = [str(x) for x in (grp.get("lines") or []) if str(x).strip()]
                affected = [str(x) for x in (grp.get("affected") or []) if str(x).strip()]
                body = "<br>".join(f"• {ln}" for ln in lines)
                block = f"<b>{title}</b><br>{body}" if title else body
                if affected:
                    block += f"<br>Affects: {', '.join(affected)}"
                if block:
                    parts.append(block)
            if details_lbl is not None:
                details_lbl.setText("<br><br>".join(parts) if parts else summary)
            summary_lbl.setText(status_cue_text(summary, "warning"))
            banner.setVisible(True)
            open_ = bool(getattr(self, "_trace_quality_details_open", False))
            if details_lbl is not None:
                details_lbl.setVisible(open_ and bool(parts))
            btn = getattr(self, "_trace_quality_details_btn", None)
            if btn is not None:
                btn.setText("Hide details" if open_ else "Review details")
                btn.setEnabled(bool(parts))
        else:
            summary_lbl.clear()
            banner.setVisible(False)
            self._trace_quality_details_open = False
            if details_lbl is not None:
                details_lbl.clear()
                details_lbl.setVisible(False)
            btn = getattr(self, "_trace_quality_details_btn", None)
            if btn is not None:
                btn.setText("Review details")
        self._sync_context_strip_visibility()

    def _toggle_trace_quality_details(self) -> None:
        self._trace_quality_details_open = not bool(
            getattr(self, "_trace_quality_details_open", False))
        self._update_trace_quality_banner()

    def _on_trace_quality_continue(self) -> None:
        """Dismiss expanded details (Web Continue with limitations)."""
        self._trace_quality_details_open = False
        details = getattr(self, "_trace_quality_details", None)
        if details is not None:
            details.setVisible(False)
        btn = getattr(self, "_trace_quality_details_btn", None)
        if btn is not None:
            btn.setText("Review details")
        self._sync_context_strip_visibility()

    def _open_stats_reference(self, section_id: str = "") -> None:
        """Open the in-app Statistics Reference viewer (section help icon,
        or the Help menu with no *section_id* for general browsing)."""
        viewer = getattr(self, "_stats_reference_viewer", None)
        if viewer is None:
            from .stats_reference import StatsReferenceViewer
            viewer = StatsReferenceViewer(self)
            self._stats_reference_viewer = viewer
        if section_id:
            viewer.open_section(section_id)
        else:
            viewer.show()
            viewer.raise_()
            viewer.activateWindow()

    def _open_trace_quality_guidance(self) -> None:
        """Open WORKFLOWS.md#trace-quality (Web Open capture guidance)."""
        path = Path(__file__).resolve().parents[1] / "WORKFLOWS.md"
        if path.is_file():
            QDesktopServices.openUrl(QUrl.fromLocalFile(str(path)))
            return
        self.statusBar().showMessage(
            "Open Help → WORKFLOWS for capture guidance", 5000)

    def _update_cursor_scope_banner(self) -> None:
        """Offer Enable Limit to C1–Cn when ≥2 cursors exist and scope is off (Web parity)."""
        from .cursor_scope import (
            format_use_as_scope_prompt,
            multi_cursor_span_warning,
            should_offer_use_as_scope,
        )
        self._update_limit_badge()
        banner = getattr(self, "_cursor_scope_banner", None)
        prompt_lbl = getattr(self, "_cursor_scope_prompt", None)
        warn_lbl = getattr(self, "_cursor_scope_warn", None)
        if banner is None or prompt_lbl is None:
            return
        times: List[int] = []
        if self._trace is not None and hasattr(self, "_view") and self._view is not None:
            try:
                times = list(self._view._scene.cursor_times())
            except Exception:
                times = []
        panel = getattr(self, "_stats_panel", None)
        limited = bool(getattr(panel, "_scope_to_cursors", False)) if panel else False
        offer = (
            self._trace is not None
            and should_offer_use_as_scope(times, limit_to_cursors=limited)
        )
        if not offer:
            # Allow the helper again the next time C1–Cn qualify with Limit off.
            self._cursor_scope_dismissed_count = None
            banner.setVisible(False)
            prompt_lbl.clear()
            if warn_lbl is not None:
                warn_lbl.clear()
                warn_lbl.setToolTip("")
                warn_lbl.setVisible(False)
            self._sync_context_strip_visibility()
            return
        dismissed_n = getattr(self, "_cursor_scope_dismissed_count", None)
        if dismissed_n is not None:
            if len(times) == int(dismissed_n):
                banner.setVisible(False)
                self._sync_context_strip_visibility()
                return
            # Cursor count changed (e.g. C1–C2 dismissed, then C3 added) — show again.
            self._cursor_scope_dismissed_count = None
        prompt_lbl.setText(format_use_as_scope_prompt(times))
        warn = multi_cursor_span_warning(times)
        if warn_lbl is not None:
            if warn:
                warn_lbl.setText(warn)
                warn_lbl.setToolTip(warn)
                warn_lbl.setVisible(True)
            else:
                warn_lbl.clear()
                warn_lbl.setToolTip("")
                warn_lbl.setVisible(False)
        banner.setVisible(True)
        self._sync_context_strip_visibility()

    def _dismiss_cursor_scope_banner(self) -> None:
        """Close the helper without enabling Limit to C1–Cn (no confirmation)."""
        times: List[int] = []
        if hasattr(self, "_view") and self._view is not None:
            try:
                times = list(self._view._scene.cursor_times())
            except Exception:
                times = []
        self._cursor_scope_dismissed_count = len(times)
        banner = getattr(self, "_cursor_scope_banner", None)
        if banner is not None:
            banner.setVisible(False)
        self._sync_context_strip_visibility()

    def _apply_cursors_as_scope(self) -> None:
        """Enable Limit to C1–Cn from the cursor-scope banner (Web applyCursorsAsScope)."""
        self._demo_set_limit(True)
        self._update_cursor_scope_banner()

    def _limit_scope_is_on(self) -> bool:
        """True when Limit to C1–Cn is checked and at least two cursors are placed."""
        panel = getattr(self, "_stats_panel", None)
        if panel is None or not getattr(panel, "_scope_to_cursors", False):
            return False
        return int(getattr(self, "_placed_cursor_count", 0) or 0) >= 2

    def _toolbar_badge_font(self) -> QFont:
        font = _application_ui_font(max(UI_TEXT_MIN_PX, round(_ui_font_px() * 0.92)))
        font.setWeight(QFont.Weight.DemiBold)
        return font

    def _style_toolbar_badge(self, btn: QToolButton, tone: str) -> None:
        """A round button in a wash of the color *tone* of the theme."""
        dark = bool(getattr(self, "_is_dark", True))
        color = str(ui_theme_tokens(dark)[tone])
        bg, line = wash(dark, color), wash_border(dark, color)
        font = self._toolbar_badge_font()
        height = _ctrl_h(_ui_font_px()) - 6
        name = btn.objectName()
        btn.setFont(font)
        btn.setFixedHeight(height)
        btn.setStyleSheet(
            f"QToolButton#{name} {{ color:{readable_on(bg, color, 4.5)}; background:{bg};"
            f" border:1px solid {line}; border-radius:{height // 2}px; padding:0 8px;"
            f" min-width:0; min-height:0; font-size:{font.pixelSize()}px; font-weight:600; }}"
            f"QToolButton#{name}:hover, QToolButton#{name}:pressed {{ background:{line};"
            f" color:{readable_on(line, color, 4.5)}; }}"
            f"QToolButton#{name}::menu-indicator {{ image: none; width: 0; }}")
        w = QFontMetrics(font).horizontalAdvance(btn.text() or "") + 24
        if btn.toolButtonStyle() != Qt.ToolButtonStyle.ToolButtonTextOnly:
            side = max(10, round(font.pixelSize() * 0.92))
            btn.setIcon(_svg_icon(_IC_FILTER, readable_on(bg, color, 4.5), side))
            btn.setIconSize(QSize(side, side))
            w += side + 6
        btn.setFixedWidth(int(w))

    def _update_limit_badge(self) -> None:
        """Toolbar C1–Cn chip — shown only while Limit to C1–Cn is on (web:
        ``v-if="limitOn"``).  Off by default, at the same toolbar location."""
        btn = getattr(self, "_tb_limit_badge", None)
        if btn is None:
            return
        can = (
            self._trace is not None
            and int(getattr(self, "_placed_cursor_count", 0) or 0) >= 2
        )
        on = bool(can and self._limit_scope_is_on())
        act = getattr(self, "_tb_limit_badge_act", None)
        if act is not None:
            act.setVisible(on)
        btn.setVisible(on)
        if not on:
            return
        btn.blockSignals(True)
        btn.setEnabled(True)
        btn.setText("C1–Cn")
        btn.blockSignals(False)
        self._style_toolbar_badge(btn, "accent")
        btn.setToolTip(
            "Limit to C1–Cn is On — Statistics use the cursor range. "
            "Click to turn off.")

    def _update_filter_badge(self) -> None:
        """Toolbar Filtered chip — shown independently whenever any Filter
        (task / migration / core) is active (web: .tb-filter-badge)."""
        btn = getattr(self, "_tb_filter_badge", None)
        if btn is None:
            return
        label = self._active_filter_summary_label()
        act = getattr(self, "_tb_filter_badge_act", None)
        if act is not None:
            act.setVisible(bool(label))
        btn.setVisible(bool(label))
        if not label:
            return
        self._style_toolbar_badge(btn, "warning")
        btn.setToolTip(f"Filtered: {label} — click to clear all filters")

    def _clear_all_filters(self, _checked: bool = False) -> None:
        """Clear every active Filter (web: clearAllActiveFilters)."""
        tab = self._active_tab
        sc = tab.view._scene if tab is not None else None
        if sc is None:
            return
        if sc._heatmap_filter_mks is not None:
            self._clear_heatmap_task_filter()
        if sc._migrated_only_filter:
            self._legend.set_migrated_only_checked(False)
            self._on_legend_migrated_filter(False)
        if sc._core_filter_active():
            self._clear_core_filter()
        self._update_filter_badge()

    def _on_limit_badge_clicked(self, _checked: bool = False) -> None:
        """Toggle Limit to C1–Cn from the toolbar status chip (web parity)."""
        if int(getattr(self, "_placed_cursor_count", 0) or 0) < 2:
            self._update_limit_badge()
            return
        self._demo_set_limit(not self._limit_scope_is_on())
        self._update_limit_badge()
        self._update_filter_badge()

    def _record_evidence_jump(self, entry: dict) -> None:
        """Push an evidence jump into history and refresh the inspector bar."""
        if not isinstance(entry, dict) or entry.get("time") is None:
            return
        self._evidence_history = push_evidence_entry(
            getattr(self, "_evidence_history", None), entry)
        self._update_evidence_inspector_bar()
        self._suspend_report_expansion_for_evidence()

    def _update_evidence_inspector_bar(self) -> None:
        bar = getattr(self, "_evidence_inspector_bar", None)
        text_lbl = getattr(self, "_evidence_inspector_text", None)
        if bar is None or text_lbl is None:
            return
        nav = evidence_nav_state(getattr(self, "_evidence_history", None))
        entry = nav.get("current")
        if isinstance(entry, dict) and self._trace is not None:
            # The entry keeps the task's key and the bare time for Back / Forward.
            entry = dict(entry)
            task = str(entry.get("task") or "")
            if task:
                entry["task"] = _task_display_name(self._trace.task_repr.get(task, task))
            if entry.get("time") is not None:
                entry["time"] = _format_time(
                    int(entry["time"]), self._trace.time_scale,
                    decimals=self._time_decimals_val)
        text = format_evidence_inspector(entry)
        if not text:
            bar.setVisible(False)
            text_lbl.clear()
            self._sync_context_strip_visibility()
            return
        text_lbl.setText(text)
        back = getattr(self, "_evidence_back_btn", None)
        fwd = getattr(self, "_evidence_fwd_btn", None)
        if back is not None:
            back.setEnabled(bool(nav.get("can_back")))
        if fwd is not None:
            fwd.setEnabled(bool(nav.get("can_forward")))
        bar.setVisible(True)
        self._sync_context_strip_visibility()

    def _restore_evidence_jump(self, entry: Optional[dict]) -> None:
        if not isinstance(entry, dict) or entry.get("time") is None:
            return
        ns = int(entry["time"])
        view = getattr(self, "_view", None)
        if view is not None:
            view.scroll_to_ns(ns)
        task = str(entry.get("task") or "").strip()
        if task:
            self._ai_highlight_task(task)
        section = str(entry.get("stats_section") or "").strip()
        if section and hasattr(self, "_stats_panel"):
            self._focus_panel_tab(_PANEL_TAB_STATS, keep_focus_mode=True)
            self._stats_panel.scroll_to_section(section)

    def _step_evidence_back(self) -> None:
        self._evidence_history = step_evidence_history(
            getattr(self, "_evidence_history", None), -1)
        nav = evidence_nav_state(self._evidence_history)
        self._restore_evidence_jump(nav.get("current"))
        self._update_evidence_inspector_bar()

    def _step_evidence_forward(self) -> None:
        self._evidence_history = step_evidence_history(
            getattr(self, "_evidence_history", None), 1)
        nav = evidence_nav_state(self._evidence_history)
        self._restore_evidence_jump(nav.get("current"))
        self._update_evidence_inspector_bar()

    def _build_status_bar(self) -> None:
        sb = self.statusBar()
        sb.setAttribute(Qt.WidgetAttribute.WA_StyledBackground, True)
        sb.setAutoFillBackground(True)

        # --- LEFT: file info (stretches to fill available space) ---
        self._status_file  = _ElidedLabel("No file loaded")
        self._status_file.setContentsMargins(4, 0, 8, 0)
        self._status_inspect = _ElidedLabel("No task selected")
        self._status_inspect.setContentsMargins(4, 0, 8, 0)
        self._status_inspect.setToolTip("Selected task inspector")

        # Structural Trace Health pill (web .status-health). Recomputed on trace
        # load and analysis-scope change; click opens the per-check detail.
        self._trace_health_result = None
        self._status_health_btn = QToolButton()
        self._status_health_btn.setObjectName("statusHealthBtn")
        self._status_health_btn.setText("")
        self._status_health_btn.setToolTip("Structural trace health — click for detail")
        self._status_health_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        # Not auto-raise: the pill's border/background (web .th-badge) must
        # stay visible at rest, not only reveal itself on hover.
        self._status_health_btn.setAutoRaise(False)
        self._status_health_btn.setToolButtonStyle(Qt.ToolButtonStyle.ToolButtonTextBesideIcon)
        self._status_health_btn.setIconSize(QSize(11, 8))
        self._status_health_btn.setVisible(False)
        self._status_health_btn.clicked.connect(self._show_trace_health_detail)

        # Inline load progress (replaces the modal card — web .status-loading).
        self._status_load_lbl = QLabel("")
        self._status_load_lbl.setObjectName("statusLoad")
        self._status_load_lbl.setContentsMargins(4, 0, 8, 0)
        self._status_load_lbl.setVisible(False)
        self._status_load_cancel = QToolButton()
        self._status_load_cancel.setObjectName("statusLoadCancel")
        self._status_load_cancel.setText("Cancel")
        self._status_load_cancel.setAutoRaise(True)
        self._status_load_cancel.setCursor(Qt.CursorShape.PointingHandCursor)
        self._status_load_cancel.setVisible(False)
        self._status_load_cancel.clicked.connect(self._request_active_load_cancel)

        # --- CENTER: cursor badge bar (permanent, but visually central) ---
        self._cursor_bar   = _CursorBarWidget()
        self._cursor_bar.jump_requested.connect(self._view.scroll_to_ns)
        self._cursor_bar.cursor_delete_requested.connect(self._on_cursor_delete)

        # --- Cursor range stats (compact; shown only when >=2 cursors active) ---
        self._status_range = _ElidedLabel("")
        self._status_range.setContentsMargins(6, 0, 6, 0)
        self._status_range.setVisible(False)

        # --- Active Filter chip (Step-1 item 3: visible, removable Filter state) ---
        self._status_filter_btn = QToolButton()
        self._status_filter_btn.setText("")
        self._status_filter_btn.setToolTip("Clear this Migration Filter")
        self._status_filter_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        self._status_filter_btn.setAutoRaise(True)
        self._status_filter_btn.setVisible(False)
        self._status_filter_btn.setMaximumWidth(220)
        self._status_filter_btn.clicked.connect(self._clear_heatmap_task_filter)

        self._status_migrated_filter_btn = QToolButton()
        self._status_migrated_filter_btn.setText("")
        self._status_migrated_filter_btn.setToolTip("Clear this Task Filter")
        self._status_migrated_filter_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        self._status_migrated_filter_btn.setAutoRaise(True)
        self._status_migrated_filter_btn.setVisible(False)
        self._status_migrated_filter_btn.clicked.connect(
            lambda: (self._legend.set_migrated_only_checked(False),
                     self._on_legend_migrated_filter(False)))

        self._status_core_filter_btn = QToolButton()
        self._status_core_filter_btn.setText("")
        self._status_core_filter_btn.setToolTip("Clear this Core Filter")
        self._status_core_filter_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        self._status_core_filter_btn.setAutoRaise(True)
        self._status_core_filter_btn.setVisible(False)
        self._status_core_filter_btn.clicked.connect(self._clear_core_filter)

        # --- Find position "N / M" (mirrors the Find panel counter; visible
        # only while there are matches, so it can be read with the panel shut).
        self._status_find_btn = QToolButton()
        self._status_find_btn.setObjectName("statusFindBtn")
        self._status_find_btn.setText("")
        self._status_find_btn.setToolTip("Find matches — open the Find panel")
        self._status_find_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        self._status_find_btn.setAutoRaise(True)
        self._status_find_btn.setVisible(False)
        self._status_find_btn.clicked.connect(self._focus_find)

        # --- RIGHT permanent zone ---

        # Quick view toggles - compact pill-style checkboxes
        self._sti_toggle_cb = QCheckBox("STI")
        self._sti_toggle_cb.setChecked(self._show_sti)
        self._sti_toggle_cb.setToolTip("Show or hide STI event markers")
        self._sti_toggle_cb.toggled.connect(self._set_show_sti)

        self._grid_toggle_cb = QCheckBox("Grid")
        self._grid_toggle_cb.setChecked(self._show_grid)
        self._grid_toggle_cb.setToolTip("Show or hide the time grid")
        self._grid_toggle_cb.toggled.connect(self._set_show_grid)

        # Zoom scale - e.g. "2.5 us/px"; brighter text via #zoomScaleLabel CSS rule
        self._zoom_scale_label = _SteadyLabel("—", 80)
        self._zoom_scale_label.setObjectName("zoomScaleLabel")
        self._zoom_scale_label.setContentsMargins(8, 0, 2, 0)

        # Visible span - e.g. "*  125.4 us visible"; dimmer sub_text colour
        self._zoom_visible_label = QLabel("")
        self._zoom_visible_label.setContentsMargins(0, 0, 8, 0)

        sb.addWidget(self._status_file)
        sb.addWidget(self._status_load_lbl)
        sb.addWidget(self._status_load_cancel)
        sb.addWidget(self._status_inspect)
        # Two equal expanding spacers straddling the pill approximate web's
        # `.status-bar { justify-content: space-between }`, where the health
        # badge floats roughly mid-row instead of sitting packed against the
        # file-info text on its left (QStatusBar's addWidget() zone has no
        # built-in space-distribution of its own).
        _health_spacer_l = QWidget()
        _health_spacer_l.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
        sb.addWidget(_health_spacer_l, 1)
        sb.addWidget(self._status_health_btn)
        _health_spacer_r = QWidget()
        _health_spacer_r.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Preferred)
        sb.addWidget(_health_spacer_r, 1)
        sb.addPermanentWidget(self._cursor_bar)
        sb.addPermanentWidget(self._status_migrated_filter_btn)
        sb.addPermanentWidget(self._status_core_filter_btn)
        sb.addPermanentWidget(self._status_filter_btn)
        sb.addPermanentWidget(self._status_range)
        sb.addPermanentWidget(self._status_find_btn)
        sb.addPermanentWidget(self._sti_toggle_cb)
        sb.addPermanentWidget(self._grid_toggle_cb)
        sb.addPermanentWidget(self._zoom_scale_label)
        sb.addPermanentWidget(self._zoom_visible_label)
        sb.messageChanged.connect(self._make_room_for_status_message)

        # Show interaction hint as a timed splash once the window is fully shown.
        # Delay avoids the overlap with _status_file that occurs when showMessage()
        # is called before Qt has finished laying out the status bar widgets.
        # Context-bound singleShot: cancelled if MainWindow is destroyed first
        # (offscreen unit tests tear down before 500 ms).
        QTimer.singleShot(500, self, self._show_interaction_status_hint)

    def _make_room_for_status_message(self, text: str = "") -> None:
        """Cut the cursors and the scope while a message needs their place.

        Qt writes a message into what the permanent widgets leave free, which
        is nothing at all with a few cursors placed.
        """
        bar, scope = self._cursor_bar, self._status_range
        for widget in (bar, scope):
            widget.set_width_cap(None)
        sb = self.statusBar()
        if not text or not sb.isVisible():
            return
        gap = 6 + 2   # QStatusBar: between items, and around them
        others = [w for w in (
            self._status_migrated_filter_btn, self._status_core_filter_btn,
            self._status_filter_btn, self._status_find_btn, self._sti_toggle_cb,
            self._grid_toggle_cb, self._zoom_scale_label, self._zoom_visible_label)
            if w.isVisible()]
        room = sb.width() - 24 - gap * (len(others) + 2) - sum(
            max(w.minimumWidth(), w.sizeHint().width()) for w in others)
        message = sb.fontMetrics().horizontalAdvance(text) + 12
        cursors = bar.sizeHint().width()
        range_w = scope.sizeHint().width() if scope.isVisible() else 0
        # The times stay readable as long as the scope can give way.
        times = min(cursors, room - message - min(range_w, scope.least_w()))
        if times < bar.times_width():
            times = _capped_width([message, cursors, range_w], room)
        bar.set_width_cap(times)
        scope.set_width_cap(max(0, room - message - min(times, cursors)))

    def _show_interaction_status_hint(self) -> None:
        """One-shot status splash; no-op if the window was already destroyed."""
        try:
            sb = self.statusBar()
        except RuntimeError:
            return
        if sb is None:
            return
        # Nor in place of a message, which may be the warning of a workspace.
        if not self._status_load_lbl.isHidden() or sb.currentMessage():
            QTimer.singleShot(500, self, self._show_interaction_status_hint)
            return
        try:
            sb.showMessage(
                "Left-click: cursor  |  Ctrl+Wheel: zoom  |  Scroll: pan",
                6000,
            )
        except RuntimeError:
            return

    # ------------------------------------------------------------------
    # Slots / callbacks
    # ------------------------------------------------------------------

    # -- View actions ---------------------------------------------------

    def _set_orientation(self, horizontal: bool) -> None:
        self._act_horiz.setChecked(horizontal)
        self._act_vert.setChecked(not horizontal)
        self._tb_horiz_btn.setChecked(horizontal)
        self._tb_vert_btn.setChecked(not horizontal)
        for view in self._iter_tab_views():
            view.set_horizontal(horizontal)
        self._vm.settings.blockSignals(True)
        try:
            self._vm.settings.horizontal = horizontal
        finally:
            self._vm.settings.blockSignals(False)
        self._refresh_find_marker()

    def _set_show_sti(self, show: bool, persist: bool = True) -> None:
        """Apply STI visibility and keep all STI UI controls in sync."""
        show = bool(show)
        if show == self._show_sti:
            return
        self._show_sti = show
        for view in self._iter_tab_views():
            view.set_show_sti(self._show_sti)
        if self._trace is not None:
            self._legend.rebuild(self._trace, show_sti=self._show_sti)
            self._legend.set_locked_task(self._view._scene._locked_task)
        if hasattr(self, "_sti_toggle_cb"):
            self._sti_toggle_cb.blockSignals(True)
            self._sti_toggle_cb.setChecked(self._show_sti)
            self._sti_toggle_cb.blockSignals(False)
        if persist:
            self._settings.set("view", "show_sti", str(self._show_sti).lower())

    def _set_show_grid(self, show: bool, persist: bool = True) -> None:
        """Apply grid visibility and keep all Grid UI controls in sync."""
        self._show_grid = bool(show)
        for view in self._iter_tab_views():
            view.set_show_grid(self._show_grid)
        if hasattr(self, "_grid_toggle_cb"):
            self._grid_toggle_cb.blockSignals(True)
            self._grid_toggle_cb.setChecked(self._show_grid)
            self._grid_toggle_cb.blockSignals(False)
        if persist:
            self._settings.set("view", "show_grid", str(self._show_grid).lower())

    def _set_colorblind_safe(self, enabled: bool) -> None:
        """Switch the task/core colour palette to/from the Okabe-Ito colorblind-safe set."""
        self._colorblind_val = bool(enabled)
        _set_colorblind_mode(self._colorblind_val)
        if self._view._scene._trace is not None:
            self._view._scene.rebuild()
        # Also refresh legend swatches which cache colors at build time.
        if self._trace is not None:
            self._legend.rebuild(self._trace)
        # CPU Load graph caches its bars into a pixmap keyed on a tuple that
        # does not include the colorblind flag — force every open tab (and
        # the Settings preview graph) to redraw with the new palette.
        for tab in self._tabs:
            tab.cpu_load_graph.invalidate_color_cache()
        if hasattr(self, "_settings_cpu_graph"):
            self._settings_cpu_graph.invalidate_color_cache()

    def _current_time_unit(self) -> str:
        if self._trace is not None and getattr(self._trace, "time_scale", ""):
            return self._trace.time_scale
        return "ns"

    def _rebuild_zoom_presets(self) -> None:
        """Rebuild the zoom-preset combo with percentage-based presets.

        Each percentage represents how much of the total trace is visible:
        Fit = 100%, 50% = half the trace visible (zoomed in 2x), etc.
        The active selection is reset to "Fit" (index 0); _on_zoom_changed()
        will re-sync the combo to the correct slot once the next zoom event fires.
        """
        sc = self._view._scene
        fit_tpp = sc._timescale_per_px_fit if sc else float('inf')
        min_tpp = sc._timescale_per_px_default if sc else 0
        # Each entry: (label, timescale_per_px | None).
        # "Fit" is always first; percentage presets from smallest to largest.
        self._zoom_presets = []
        for pct in _ZOOM_PRESET_PERCENTAGES:
            tpp = fit_tpp * pct / 100.0
            if tpp < min_tpp:
                continue
            self._zoom_presets.append((f"{pct}%", tpp))
        self._zoom_presets.append(("Fit", None))  # Fit is always last (100%)
        self._zoom_preset_combo.blockSignals(True)
        self._zoom_preset_combo.clear()
        for label, _ in self._zoom_presets:
            self._zoom_preset_combo.addItem(label)
        fit_idx = len(self._zoom_presets) - 1
        self._zoom_preset_combo.setCurrentIndex(fit_idx)  # re-synced by next _on_zoom_changed()
        self._zoom_preset_combo.blockSignals(False)

    def _refresh_zoom_ui_unit(self) -> None:
        self._rebuild_zoom_presets()
        _zoom_str = _format_timescale_per_px(self._timescale_per_px_default_val, "ns").replace("/px", "/pixel")
        self._act_zoom_1to1.setToolTip(f"Zoom to {_zoom_str}")
        if self._trace is None:
            self._zoom_scale_label.setText("—")
            self._zoom_visible_label.setText("")
            self._sync_zoom_out_enabled()
            return
        self._on_zoom_changed(self._view._scene.timescale_per_px)

    def _sync_view_mode_toolbar(self) -> None:
        """Refresh Task/Core toolbar toggles from the current view mode."""
        if not hasattr(self, "_act_task_view"):
            return
        mode = self._view_mode
        is_task = (mode == "task")
        self._act_task_view.setChecked(is_task)
        self._act_core_view.setChecked(not is_task)
        self._tb_task_btn.setChecked(is_task)
        self._tb_core_btn.setChecked(not is_task)
        self._tb_expand_all_btn.setEnabled(not is_task)
        if not is_task:
            scene = self._view._scene
            trace = scene._trace
            if trace and trace.core_names:
                all_expanded = all(
                    scene._core_is_expanded(c) for c in trace.core_names)
                self._tb_expand_all_btn.setChecked(all_expanded)

    def _set_view_mode(self, mode: str) -> None:
        if mode == self._view_mode:
            # Task/Core toolbar buttons are independent checkables (not a
            # QActionGroup), so Qt auto-toggles the clicked action's checked
            # state before this handler runs. Re-sync to keep the active
            # mode's button highlighted instead of letting it un-check.
            self._sync_view_mode_toolbar()
            return
        # Update the model without settings_changed — that handler rebuilds the
        # legend via _set_show_sti even though task/core mode does not change it.
        self._vm.settings._model.view_mode = mode
        self._sync_view_mode_toolbar()
        self._legend.set_view_mode(mode)
        for tab in self._tabs:
            tab.view.set_view_mode(mode)
            self._sync_cpu_load_graph(tab)
        if not self._tabs:
            self._view.set_view_mode(mode)
            self._cpu_load_graph.set_view_mode(mode)
        self._refresh_find_marker()
        if self._cpu_splitter_user_sized:
            self._apply_saved_cpu_splitter()
        else:
            self._autofit_cpu_load_height()

    def _set_cpu_splitter_sizes(self, splitter: "_CpuLoadStack", sizes: List[int]) -> None:
        """Apply CPU pane height without treating the move as a user drag."""
        self._cpu_splitter_programmatic = True
        try:
            splitter.setSizes(sizes)
        finally:
            self._cpu_splitter_programmatic = False

    def _remember_cpu_splitter_sizes(self, sizes: List[int]) -> None:
        """Record splitter sizes without triggering settings_changed (see app_settings)."""
        if len(sizes) < 2 or sizes[1] <= 0:
            return
        m = self._vm.settings._model
        m.cpu_splitter_user_sized = True
        m.cpu_splitter_bottom_h = sizes[1]

    def _persist_cpu_splitter_prefs(self) -> None:
        """Write CPU load splitter prefs to rc without re-applying layout."""
        if self._cpu_splitter_bottom_h is None or self._cpu_splitter_bottom_h <= 0:
            return
        self._settings.set_many("view", {
            "cpu_splitter_bottom_h": str(self._cpu_splitter_bottom_h),
            "cpu_splitter_user_sized": str(self._cpu_splitter_user_sized).lower(),
        }, flush=False)

    def _on_cpu_splitter_moved(self, pos: int = 0, index: int = 0) -> None:
        """Remember manual timeline / CPU load split; defer layout until release."""
        if self._cpu_splitter_programmatic or not self._cpu_splitter_user_drag:
            return
        self._cpu_splitter_resizing = True
        self._remember_cpu_splitter_sizes(self._cpu_splitter.sizes())
        self._cpu_splitter_drag_timer.start()

    def _on_cpu_splitter_drag_end(self) -> None:
        """Finish CPU load pane drag — overlay height only, no timeline resize
        in the horizontal layout."""
        self._cpu_splitter_resizing = False
        self._cpu_splitter_user_drag = False
        self._persist_cpu_splitter_prefs()
        if tab := self._active_tab:
            tab.cpu_load_graph._schedule_sync_scroll_size()
            if not tab.view._scene._horizontal:
                # There the timeline ends above the graph and got a new height.
                tab.view._position_virt_trace_bar()
                tab.view._resize_timer.start()

    def _apply_saved_cpu_splitter(
        self, tab: Optional[_TraceTab] = None, *, force: bool = False,
    ) -> None:
        """Restore a user-resized CPU load pane height on *tab*."""
        if not force and getattr(self, "_cpu_splitter_resizing", False):
            return
        tab = tab or self._active_tab
        if tab is None or not self._cpu_splitter_user_sized:
            return
        bottom = self._cpu_splitter_bottom_h
        if bottom is None or bottom <= 0:
            return
        stack = tab.cpu_splitter
        total = stack.height()
        if total <= 0:
            return
        handle = stack.handleWidth()
        avail = max(140, total - handle)
        bottom = max(
            _CpuLoadScrollArea._MIN_PANE_H,
            min(bottom, _cpu_load_cap_for(getattr(tab, "cpu_load_graph", None)),
                avail - 100),
        )
        top = avail - bottom
        cur = stack.sizes()
        if len(cur) >= 2 and abs(cur[0] - top) <= 1 and abs(cur[1] - bottom) <= 1:
            return
        self._set_cpu_splitter_sizes(stack, [top, bottom])

    def _autofit_cpu_load_height(self) -> None:
        """Resize the CPU load overlay; cap height so extra cores scroll inside."""
        if self._cpu_splitter_user_sized:
            return
        if not self._show_cpu_load:
            return
        tab = self._active_tab
        if tab is None or not tab.cpu_splitter.cpu_visible():
            return
        fit_h = self._cpu_load_graph.preferred_pane_height()
        sizes = tab.cpu_splitter.sizes()
        total = sum(sizes) if sizes else tab.cpu_splitter.height()
        if total <= 0:
            total = tab.cpu_splitter.height()
        new_bottom = max(40, min(fit_h, total - 100))
        self._set_cpu_splitter_sizes(
            tab.cpu_splitter, [max(0, total - new_bottom), new_bottom])
        self._cpu_load_graph._schedule_sync_scroll_size()

    def _drain_pending_open_paths(self) -> None:
        """Open files queued while a previous load was still finishing."""
        while self._pending_open_paths and not self._load_in_progress:
            path = self._pending_open_paths.pop(0)
            self._open_file(path)

    def _resume_after_failed_load(self) -> None:
        if self._session_restore_queue or self._session_restore_active_idx >= 0:
            self._continue_session_restore()    # one bad trace, the others still open
        self._drain_pending_open_paths()
        self._start_pending_demo()

    def _finish_load_pipeline(self) -> None:
        """Clear the load guard and resume queued opens / session restore."""
        self._load_in_progress = False
        self._start_pending_workspace()
        self._continue_session_restore()
        self._drain_pending_open_paths()
        self._start_pending_demo()

    def _preferred_demo_voice_lang(self) -> str:
        preferred = preferred_voice_lang()
        if preferred:
            return preferred
        saved = self._settings.get("demo", "voice_lang", "")
        if saved:
            return saved
        try:
            from PySide6.QtCore import QLocale
            return QLocale.system().name()
        except Exception:
            return ""

    def _demo_toast(self, text: str, kind: str = "info") -> None:
        timeout = 6000 if kind == "error" else 4000
        self.statusBar().showMessage(text, timeout)

    def _demo_show_center_message(self, text: str) -> None:
        ov = self._demo_message_overlay
        if ov is None:
            host = getattr(self, "_central_host", None)
            if host is None:
                return
            ov = DemoMessageOverlay(host)
            ov.raise_()
            self._demo_message_overlay = ov
        ov.show_message(text)

    def _demo_clear_center_message(self, *, animate: bool = True) -> None:
        ov = self._demo_message_overlay
        if ov is not None:
            ov.clear_message(animate=animate)

    def _demo_press_escape(self) -> None:
        self._demo_close_settings()
        self._demo_analysis({"close": True})
        for title_prefix in (
            "Keyboard & Mouse Shortcuts",
            "About BTFViewer",
            "Jump to Time",
            "Snapshot Editor",
        ):
            app = QApplication.instance()
            if app is None:
                break
            for w in app.topLevelWidgets():
                try:
                    title = w.windowTitle()
                except RuntimeError:
                    continue
                if title.startswith(title_prefix) and w.isVisible():
                    try:
                        w.reject()
                    except RuntimeError:
                        pass

    def _disarm_demo_nav(self) -> None:
        self._demo_nav_armed = False
        banner = getattr(self, "_demo_status_banner", None)
        if banner is not None:
            banner.set_armed(False)
        timer = self._demo_nav_arm_timer
        if timer is not None:
            timer.stop()

    def _arm_demo_nav(self) -> None:
        self._disarm_demo_nav()
        timer = QTimer(self)
        timer.setSingleShot(True)
        timer.timeout.connect(self._arm_demo_nav_now)
        self._demo_nav_arm_timer = timer
        timer.start(800)

    def _arm_demo_nav_now(self) -> None:
        self._demo_nav_arm_timer = None
        if self._demo_runner is None:
            return
        self._demo_nav_armed = True
        self._demo_status_banner.set_armed(True)

    def _stop_demo_off_its_tab(self) -> None:
        """The steps of a demo act on the trace in front: with another one there
        they would change its cursors and marks."""
        if self._demo_runner is not None and self._active_tab is not self._demo_tab:
            self._stop_inapp_demo()
            self.statusBar().showMessage("Demo stopped: another trace is in front", 4000)

    def _stop_inapp_demo(self) -> None:
        runner = self._demo_runner
        self._demo_runner = None
        self._demo_tab = None
        self._disarm_demo_nav()
        self._demo_esc_at = 0.0
        if runner is not None:
            try:
                runner.stop()
            except Exception:
                pass
        overlay = self._demo_overlay
        if overlay is not None:
            overlay.hide_pointer()
        msg_ov = self._demo_message_overlay
        if msg_ov is not None:
            msg_ov.clear_message(animate=False)
        banner = getattr(self, "_demo_status_banner", None)
        if banner is not None:
            banner.setVisible(False)
            banner.set_status("")
            banner.set_nav(None)
            banner.set_paused(False)

    def _start_pending_demo(self) -> None:
        pending = self._pending_demo
        if pending and (self._load_in_progress or self._pending_open_paths):
            return   # each trace that opens comes to the front: start after the last
        self._pending_demo = None
        if not pending:
            return
        xml_path = pending.get("xml")
        if not xml_path or not os.path.isfile(xml_path):
            return
        idx = self._find_tab_index(pending.get("trace") or "")
        if idx < 0:
            return   # its trace did not open
        self._stop_inapp_demo()
        self._tab_widget.setCurrentIndex(idx)
        self._demo_tab = self._active_tab
        if pending.get("message"):
            self.statusBar().showMessage(*pending["message"])

        # Pre-seed the AI panel with the demo's investigation case, if it
        # ships one (packed under investigation/ai_case.json, or next to a
        # loose demo XML). Same restore path as a .btfw workspace.
        ai_case = pending.get("ai_case")
        if ai_case:
            panel = getattr(self, "_ai_panel", None)
            if panel is not None and hasattr(panel, "restore_workspace_ai_case"):
                try:
                    panel.restore_workspace_ai_case(ai_case)
                except Exception:
                    pass
        old = self._demo_overlay
        self._demo_overlay = None
        if old is not None:
            old.hide_pointer()
            old.deleteLater()
        overlay = DemoPointerOverlay(self)
        overlay.raise_()
        self._demo_overlay = overlay
        msg_ov = DemoMessageOverlay(self._central_host)
        msg_ov.raise_()
        self._demo_message_overlay = msg_ov
        banner = self._demo_status_banner
        voice = self._preferred_demo_voice_lang()
        try:
            runner = InAppDemoRunner(
                self,
                self._demo_handle,
                overlay,
                xml_path=Path(xml_path),
                voice_lang=voice,
                ai_wait_cap_sec=4.0,
                on_status=banner.set_status,
                on_nav=banner.set_nav,
                on_paused=banner.set_paused,
                on_voice=self._persist_demo_voice_lang,
                on_toast=self._demo_toast,
                press_escape=self._demo_press_escape,
            )
        except ValueError as exc:
            self._on_demo_thread_done(None, f"Demo failed: {exc}")
            return
        self._demo_runner = runner
        banner.set_languages(runner.languages["list"], runner.voice_lang)
        banner.set_paused(False)
        banner.setVisible(True)
        self._arm_demo_nav()

        def _work() -> None:
            message = "Demo finished"
            try:
                runner.run()
            except Exception as exc:
                message = f"Demo failed: {exc}"
            # A signal, as a timer started in this thread would never fire.
            try:
                self._demo_thread_ended.emit(runner, "" if runner.aborted else message)
            except RuntimeError:
                pass    # the window is gone

        thread = threading.Thread(target=_work, name="btf-inapp-demo", daemon=True)
        self._demo_thread = thread
        thread.start()

    def _on_demo_thread_done(self, runner: Optional[InAppDemoRunner], message: str = "") -> None:
        if self._demo_runner is not None and self._demo_runner is not runner:
            return
        if message:
            self.statusBar().showMessage(message, 6000)
        if self._demo_runner is runner:
            self._demo_runner = None
        overlay = self._demo_overlay
        self._demo_overlay = None
        if overlay is not None:
            overlay.hide_pointer()
            overlay.deleteLater()
        msg_ov = self._demo_message_overlay
        self._demo_message_overlay = None
        if msg_ov is not None:
            msg_ov.clear_message(animate=False)
            msg_ov.deleteLater()
        banner = getattr(self, "_demo_status_banner", None)
        if banner is not None:
            banner.setVisible(False)
            banner.set_status("")
            banner.set_nav(None)
            banner.set_paused(False)
            banner.set_armed(False)

    def _persist_demo_voice_lang(self, lang_id: str) -> None:
        if lang_id:
            self._settings.set("demo", "voice_lang", lang_id)

    def _on_demo_prev(self) -> None:
        if self._demo_runner is None or not self._demo_nav_armed:
            return
        now = time.monotonic()
        if now - self._demo_skip_at < 0.4:
            return
        self._demo_skip_at = now
        self._demo_runner.skip_prev()

    def _on_demo_next(self) -> None:
        if self._demo_runner is None or not self._demo_nav_armed:
            return
        now = time.monotonic()
        if now - self._demo_skip_at < 0.4:
            return
        self._demo_skip_at = now
        self._demo_runner.skip_next()

    def _on_demo_pause(self) -> None:
        if self._demo_runner is None or not self._demo_nav_armed:
            return
        self._demo_runner.toggle_pause()

    def _on_demo_voice_lang(self, lang_id: str) -> None:
        if self._demo_runner is None or not lang_id:
            return
        self._persist_demo_voice_lang(lang_id)
        self._demo_runner.set_voice_lang(lang_id)

    def _on_demo_escape(self) -> None:
        if self._demo_runner is None:
            return
        now = time.monotonic()
        if now - self._demo_esc_at < 2.5:
            self._stop_inapp_demo()
            self.statusBar().showMessage("Demo stopped", 4000)
            return
        self._demo_esc_at = now
        self.statusBar().showMessage("Esc: press again to stop the demo", 2500)

    def _finalize_tab_deferred_work(self, tab: _TraceTab) -> None:
        """Build per-tab CPU bins and statistics after the timeline is shown."""
        if tab not in self._tabs or tab.trace is None:
            return
        if tab is not self._active_tab:
            tab.cpu_load_graph.set_trace(tab.trace)
            tab.cpu_load_graph.set_font_size(self._font_size_val)
            self._sync_cpu_load_graph(tab)
            tab._stats_built = False
            return
        self.statusBar().showMessage("Building statistics…", 0)
        _process_ui_events_safely()
        try:
            self._sync_panels_stats_and_chrome()
            tab._stats_built = True
        finally:
            self.statusBar().clearMessage()

    def _close_heatmap_dialog(self) -> None:
        if self._heatmap_dlg is not None:
            self._heatmap_dlg.close()
            self._heatmap_dlg = None

    def _sync_inspector_to_cursors(self) -> None:
        dlg, tab = self._heatmap_dlg, self._active_tab
        if (dlg is not None and tab is not None
                and tab.path == getattr(dlg, "_owner_tab_path", None)):
            dlg.refresh_cursor_scope()

    def _sync_heatmap_dialog_to_tab(self) -> None:
        dlg = self._heatmap_dlg
        if dlg is None:
            return
        tab = self._active_tab
        owner = getattr(dlg, "_owner_tab_path", None)
        cur = tab.path if tab else None
        if tab is None or cur != owner:
            self._close_heatmap_dialog()
            return
        dlg.refresh_scope()
        sc = tab.view._scene
        mks = sc._heatmap_filter_mks
        dlg.set_filter_banner(sc._heatmap_filter_label, len(mks) if mks else 0)

    def _close_chord_dialog(self) -> None:
        if self._chord_dlg is not None:
            self._chord_dlg.close()
            self._chord_dlg = None

    def _sync_chord_dialog_to_tab(self) -> None:
        dlg = self._chord_dlg
        if dlg is None:
            return
        tab = self._active_tab
        owner = getattr(dlg, "_owner_tab_path", None)
        cur = tab.path if tab else None
        if tab is None or cur != owner:
            self._close_chord_dialog()
            return
        dlg.refresh_scope()

    def _toggle_show_ai_panel(self) -> None:
        self._show_ai = not getattr(self, "_show_ai", True)
        if hasattr(self, "_act_show_ai"):
            self._act_show_ai.setChecked(self._show_ai)
        self._sync_panel_tab_visibility()
        self._apply_dock_visibility_from_prefs()
        if self._show_ai and self._ai_feature_enabled():
            self._focus_ai_panel()

    def _focus_ai_panel(self) -> None:
        if not self._ai_feature_enabled():
            self._open_settings("AI")
            return
        self._show_ai = True
        if hasattr(self, "_act_show_ai"):
            self._act_show_ai.setChecked(True)
        self._sync_panel_tab_visibility()
        self._apply_dock_visibility_from_prefs()
        self._focus_panel_tab(_PANEL_TAB_AI)
        if hasattr(self, "_panel_dock"):
            self._panel_dock.show()
            self._panel_dock.raise_()

    def _sync_ai_menu(self) -> None:
        """Show/hide View → Show AI Assistant when the feature is enabled."""
        if hasattr(self, "_act_show_ai"):
            enabled_feat = self._ai_feature_enabled()
            self._act_show_ai.setVisible(enabled_feat)
            self._act_show_ai.setEnabled(enabled_feat)
        panel = getattr(self, "_stats_panel", None)
        if panel is not None and hasattr(panel, "set_ai_enabled"):
            panel.set_ai_enabled(self._ai_feature_enabled())
        on = self._ai_feature_enabled()
        for view in self._iter_tab_views():
            if hasattr(view, "set_ai_enabled"):
                view.set_ai_enabled(on)
        self._sync_notebook_context()

    # Keys the pre-preset schema used that no longer exist. ``openai_*`` is not
    # listed: those names now belong to the OpenAI preset, and
    # ``migrate_ai_settings`` decides what they meant.
    _AI_LEGACY_KEYS = ("provider", "openai_preset", "ollama_url")

    @classmethod
    def _ai_setting_keys(cls, extra_ids=()) -> list:
        keys = ["enabled", "preset", "response_language", "mcp_log",
                "user_investigation_templates", "user_historical_knowledge",
                "redact_task_names", "trace_sensitive", "extra_presets",
                "split_bottom", "investigation_session", "context_mode",
                "recent_templates", "template_usage", "baseline_profile",
                "experiment_outcomes", "investigation_memory"]
        pids = [pid for pid, _label, _base, _model in AI_PRESETS]
        for pid in extra_ids:
            if pid and pid not in pids:
                pids.append(pid)
        keys += [
            f"{pid}_{field}"
            for pid in pids
            for field in AI_PRESET_FIELDS
        ]
        return keys

    def _ai_read_settings(self) -> dict:
        """AI section of btf_viewer.rc, migrating pre-preset keys on first read."""
        s = self._settings
        stored = set(s.section_keys("ai"))
        keys = self._ai_setting_keys()
        cfg = {k: s.get("ai", k, "") for k in set(keys) | stored}
        cfg["enabled"] = cfg["enabled"] or "true"
        cfg["response_language"] = (
            cfg["response_language"] or DEFAULT_AI_RESPONSE_LANGUAGE)
        cfg["mcp_log"] = cfg["mcp_log"] or "false"
        cfg["extra_presets"] = cfg.get("extra_presets") or "[]"

        legacy = {k: s.get("ai", k, "") for k in self._AI_LEGACY_KEYS}
        patch = migrate_ai_settings({**cfg, **legacy})
        if not (cfg["preset"] or patch.get("preset")):
            patch["preset"] = DEFAULT_AI_PRESET
        saved = True
        if patch:
            cfg.update(patch)
            saved = s.set_many("ai", patch)
        extra_ids = extra_ai_preset_ids_from_settings(cfg)
        keys = self._ai_setting_keys(extra_ids)
        if saved and any(v for v in legacy.values()):
            # Migration is one-shot: drop the pre-preset keys from the file.
            s.align_section_keys("ai", set(keys))
            s.flush()
        cfg["preset"] = normalize_ai_preset(cfg["preset"])
        set_ai_mcp_log_enabled(parse_ai_mcp_log(cfg.get("mcp_log")))
        return cfg

    def _ai_save_settings_patch(self, patch: dict) -> None:
        """Persist a subset of AI settings (e.g. Language… dialog)."""
        if not patch:
            return
        clean = {str(k): str(v) for k, v in patch.items() if v is not None}
        if not clean:
            return
        self._settings.set_many("ai", clean)

    def _ai_build_context(self) -> dict:
        if not hasattr(self, "_stats_panel") or self._trace is None:
            return {
                "findings_text": "No trace loaded.",
                "scope": "",
                "span": "",
                "cores": "",
                "cursors": [],
                "filters": [],
                "selection": None,
            }
        findings, scope_title = self._stats_panel.build_analysis_findings()
        text = _format_analysis_findings_text(findings, scope_title)
        tr = self._trace
        span = _format_time(tr.time_max - tr.time_min, tr.time_scale)
        cursors: list = []
        sc = None
        try:
            view = getattr(self, "_view", None)
            if view is not None and hasattr(view, "_scene"):
                sc = view._scene
                cursors = list(sc.cursor_times() or [])
        except Exception:
            cursors = []
        # Reserved for Step 2 AI context (item 3/4): same Filter/Selection
        # representation shown in the status bar and Legend.
        filters: list = []
        if sc is not None:
            if sc._heatmap_filter_mks is not None:
                label = sc._heatmap_filter_label or "tasks"
                filters.append(f"Migration: {label} ({len(sc._heatmap_filter_mks)})")
            if sc._migrated_only_filter:
                filters.append("Task: Migrated only")
            if sc._core_filter_active():
                filters.append(
                    f"Core: {len(sc._core_filter_keys)} of {len(tr.core_names)}")
        selection = sc._locked_task if sc is not None else None
        # Step 2.3 standard shared-context field: the finding selected in the
        # open Analysis Findings dialog travels with Scope / Filters / selection
        # (web parity: App.vue `findingsSelectedId`).
        selected_finding = ""
        dlg = getattr(self, "_analysis_findings_dlg", None)
        if dlg is not None:
            try:
                selected_finding = str(
                    (dlg._selected_finding() or {}).get("id") or "")
            except (RuntimeError, AttributeError):
                selected_finding = ""
        return {
            "findings_text": text,
            "findings": findings,
            "tasks": trace_task_names(tr),
            "scope": scope_title or "full trace",
            "span": span,
            "cores": len(tr.core_names or []),
            "cursors": cursors,
            "filters": filters,
            "selection": selection,
            "selected_finding": selected_finding,
            "time_scale": getattr(tr, "time_scale", "") or "",
            "time_min": tr.time_min,
            "time_max": tr.time_max,
        }

    def _ai_active_trace(self) -> tuple:
        """The trace in front, where the AI tools run, and its name."""
        path = self._current_file
        return self._trace, _trace_display_name(path) if path else ""

    def _ai_list_loaded_tabs(self) -> list:
        """Loaded BTF tabs for the Trace Compare AI template."""
        out = []
        for i, tab in enumerate(self._tabs):
            if getattr(tab, "trace", None) is None:
                continue
            path = getattr(tab, "path", "") or ""
            name = _trace_display_name(path) if path else f"Tab {i + 1}"
            out.append({"index": i, "name": name})
        return out

    def _ai_build_compare_context(
        self, idx_a: int, idx_b: int, section: str = "",
    ) -> dict:
        """Build Trace Compare CSV context for AI (cursor scope on, like the dialog).

        *section* is the label of the page selected in the dialog's left rail;
        when it is a real section (not empty / "Summary") the CSV is prefixed
        with a one-line pointer so the model leads with it.
        """
        tabs = self._tabs
        if not (0 <= idx_a < len(tabs) and 0 <= idx_b < len(tabs)):
            raise ValueError("Invalid tab index for Trace Compare")
        tab_a, tab_b = tabs[idx_a], tabs[idx_b]
        tr_a, tr_b = tab_a.trace, tab_b.trace
        if tr_a is None or tr_b is None:
            raise ValueError("Both tabs must have a loaded trace")
        name_a = _trace_display_name(tab_a.path) if tab_a.path else f"Tab {idx_a + 1}"
        name_b = _trace_display_name(tab_b.path) if tab_b.path else f"Tab {idx_b + 1}"
        scope_enabled = True
        lo_a, hi_a = _cursor_range_for_tab(self, idx_a)
        lo_b, hi_b = _cursor_range_for_tab(self, idx_b)
        if not scope_enabled:
            lo_a = hi_a = lo_b = hi_b = None
        panel = getattr(self, "_stats_panel", None)
        deadlines = dict(getattr(panel, "_task_deadlines_ns", None) or {})
        # All rows, so that the Overview counts what the dialog counts.
        tables = _build_trace_compare_rows(
            tr_a, tr_b, lo_a, hi_a, lo_b, hi_b, deadlines=deadlines,
            row_limit=None, top_limit=None)
        try:
            self._remember_trace_compare(
                tr_a, tr_b, lo_a, hi_a, lo_b, hi_b, name_a, name_b,
            )
        except Exception:
            pass
        csv_text = _build_compare_csv(name_a, name_b, scope_enabled, tables, list_limit=15)
        if len(csv_text) > 60000:
            csv_text = csv_text[:60000] + "\n… (truncated for AI context)"
        sec = str(section or "").strip()
        focus_line = (
            f'AI focus: the engineer selected the "{sec}" section — lead your '
            "analysis with it.\n"
            if sec and sec.lower() != "summary" else ""
        )
        findings = (
            f"{focus_line}"
            f"Trace Compare tables (CSV) for {name_a} vs {name_b}.\n"
            f"Cursor scope per tab: yes (when 2+ cursors placed).\n\n"
            f"{csv_text}"
        )
        return {
            "findings_text": findings,
            "tasks": trace_task_names(tr_a, tr_b),
            "scope": f"Trace Compare: {name_a} vs {name_b}",
            "span": "",
            "cores": "",
        }

    def _sync_ai_compare_template(self) -> None:
        panel = getattr(self, "_ai_panel", None)
        if panel is None:
            return
        if hasattr(panel, "refresh_enabled_state"):
            panel.refresh_enabled_state()
        elif hasattr(panel, "refresh_template_availability"):
            panel.refresh_template_availability()

    def _ai_stop_zoom_anim(self) -> None:
        """Invalidate an in-flight range-zoom so late valueChanged ticks
        cannot snap timescale back to the animation's start (Fit) after
        <fit_view/> / <zoom_out/> have already run."""
        self._ai_zoom_gen = getattr(self, "_ai_zoom_gen", 0) + 1
        anim = getattr(self, "_ai_zoom_anim", None)
        self._ai_zoom_anim = None
        if anim is None:
            return
        try:
            anim.stop()
        except RuntimeError:
            pass
        anim.deleteLater()

    def _ai_wait_zoom_anim(self, timeout_ms: int = 400) -> None:
        """Let an in-flight range-zoom animation finish. Do not stop it —
        the next demo op (fit / zoom_out) must run against the completed
        zoom so every XML step applies exactly, in order."""
        anim = getattr(self, "_ai_zoom_anim", None)
        if anim is None:
            return
        loop = QEventLoop(self)

        def _done() -> None:
            if loop.isRunning():
                loop.quit()

        try:
            anim.finished.connect(_done)
        except RuntimeError:
            return
        # The loop is this wait's own: end it only if it still exists.
        QTimer.singleShot(timeout_ms, loop, _done)
        loop.exec()

    def _ai_jump_time_unit(self, value: float) -> None:
        """Jump to *value* (trace time unit) and drop an annotation there."""
        if self._trace is None:
            return
        self._ai_stop_zoom_anim()
        ns = int(float(value))
        note = ai_jump_annotation_note(value)
        self._record_evidence_jump({
            "time": ns,
            "source_metric": "AI evidence",
        })
        self._jump_to_ns(ns)
        for ann in self._annotations:
            if int(ann.ns) == ns and ann.note == note:
                return
        self._add_annotation_with_note(ns, note, show_marks_panel=False)

    def _ai_zoom_range_unit(self, lo: float, hi: float) -> None:
        """Zoom and place C1–C2 on a ``range:LO/HI`` evidence link."""
        self._on_explore_range({
            "lo": int(min(lo, hi)),
            "hi": int(max(lo, hi)),
            "note": f"AI range:{int(lo)}/{int(hi)}",
            "ns": int(min(lo, hi)),
        })

    def _ai_task_candidates(self) -> list:
        tr = self._trace
        if tr is None:
            return []
        names = [str(t) for t in (getattr(tr, "tasks", None) or [])]
        seg_map = getattr(tr, "seg_map_by_merge_key", None) or {}
        names.extend(str(k) for k in seg_map.keys())
        return names

    def _ai_highlight_task(self, name: str) -> None:
        """Lock-highlight *name* (empty clears). Used by tools and diagram clicks.

        Task labels lock-highlight a row. Core aliases (``Core_0``, ``C0``, ``0``)
        switch to Core View, expand that core, and scroll to it.
        """
        if self._trace is None or not hasattr(self, "_view"):
            return
        scene = self._view._scene
        key = (name or "").strip()
        if not key:
            scene.set_highlighted_task(None)
            return
        resolved = resolve_task_key(key, self._ai_task_candidates())
        if resolved:
            mk = _task_merge_key(resolved)
            scene.set_highlighted_task(mk, locked=True)
            self._scroll_view_to_task(mk)
            return
        cores = list(getattr(self._trace, "core_names", None) or [])
        core = resolve_core_key(key, cores)
        if not core:
            return
        if getattr(self, "_view_mode", "task") != "core":
            self._set_view_mode("core")
        scene = self._view._scene
        scene.set_highlighted_task(None)
        scene.set_core_expanded(core, True)
        cpu = getattr(self, "_cpu_load_graph", None)
        if cpu is not None and hasattr(cpu, "set_core_expanded"):
            cpu.set_core_expanded(core, True)
        self._scroll_view_to_task(core)

    def _ai_open_stats_section(self, section_id: str) -> None:
        """AI Evidence link ``btfstats:section/…`` → Statistics section (no Scope change)."""
        sid = str(section_id or "").strip()
        # Accept a header title / loose spelling ("Ready-Gap (Starvation)") too.
        sid = resolve_stats_section_id(sid) or sid
        if not sid:
            return
        tabs = getattr(self, "_panel_tabs", None)
        if tabs is not None:
            for i in range(tabs.count()):
                if tabs.tabText(i).lower().startswith("stat"):
                    tabs.setCurrentIndex(i)
                    break
        panel = getattr(self, "_stats_panel", None)
        if panel is not None and hasattr(panel, "scroll_to_section"):
            QTimer.singleShot(0, lambda s=sid: panel.scroll_to_section(s))

    # ------------------------------------------------------------------
    # Demo HTTP API (opt-in via BTFVIEWER_DEMO_API=1)
    # ------------------------------------------------------------------

    def _demo_handle(self, payload: dict) -> Any:
        """Dispatch ``POST /demo`` JSON ``{"op": ...}`` from the demo runner."""
        op = str(payload.get("op") or "").strip().lower()
        if op in ("ping", "health"):
            return {
                "ready": self._trace is not None,
                "file": str(getattr(self, "_current_file", "") or ""),
            }
        if op == "highlight":
            task = str(payload.get("task") or payload.get("name") or "")
            self._ai_highlight_task(task)
            return {"task": task}
        if op == "clear_highlight":
            self._ai_highlight_task("")
            return {}
        if op == "tab_nav":
            forward = self._demo_truthy(payload.get("forward"), default=True)
            view = getattr(self, "_view", None)
            if view is not None:
                view._cycle_highlighted_task(forward)
            return {}
        if op == "cursors":
            times = self._demo_parse_times_payload(payload)
            view = getattr(self, "_view", None)
            if view is None:
                raise RuntimeError("No timeline view")
            max_c = max(1, int(getattr(self, "_max_cursors_val", 4) or 4))
            times = times[:max_c]
            view.begin_programmatic_viewport()
            try:
                view._scene.clear_cursors()
                for t in times:
                    view._scene.add_cursor(int(t))
                view.cursors_changed.emit(view._scene.cursor_times())
            finally:
                view.end_programmatic_viewport()
            if hasattr(self, "_stats_panel"):
                self._stats_panel.set_cursor_times(
                    view._scene.cursor_times(), refresh_stats=True)
            if "limit" in payload:
                self._demo_set_limit(self._demo_truthy(payload.get("limit")))
            if self._demo_truthy(payload.get("zoom"), default=False) and len(times) >= 2:
                self._ai_zoom_to_range(times[0], times[-1])
                self._ai_wait_zoom_anim()
            return {"cursors": list(view._scene.cursor_times())}
        if op == "clear_cursors":
            view = getattr(self, "_view", None)
            if view is not None:
                view.clear_cursors()
            return {}
        if op == "clear_bookmarks":
            self._clear_all_bookmarks()
            return {}
        if op == "clear_annotations":
            self._clear_all_annotations()
            return {}
        if op == "zoom_range":
            lo, hi = self._demo_parse_range_payload(payload)
            self._ai_zoom_to_range(lo, hi)
            return {"start": lo, "end": hi}
        if op in ("zoom_view", "full_view", "zoom_full"):
            # XML <zoom_view/> = Zoom Full View (toolbar Fit / Ctrl+0).
            self._ai_wait_zoom_anim()
            view = getattr(self, "_view", None)
            if view is not None:
                view.zoom_fit()
            return {}
        if op == "fit":
            self._ai_wait_zoom_anim()
            view = getattr(self, "_view", None)
            if view is not None:
                # <fit_view/> with C1–Cn placed matches toolbar "Zoom fit to
                # C1–Cn" (Ctrl+R), not "Zoom Full View" (Ctrl+0).
                if len(view._scene.cursor_times()) >= 2:
                    view.zoom_to_cursor_range()
                else:
                    view.zoom_fit()
            return {}
        if op in ("zoom_1to1", "1to1"):
            self._ai_wait_zoom_anim()
            view = getattr(self, "_view", None)
            if view is not None and hasattr(view, "zoom_1to1"):
                view.zoom_1to1()
            return {}
        if op == "zoom_in":
            self._ai_wait_zoom_anim()
            view = getattr(self, "_view", None)
            if view is not None:
                view.zoom_in()
                view._flush_zoom()
            return {}
        if op == "zoom_out":
            self._ai_wait_zoom_anim()
            # Drop the finished QVariantAnimation so a late valueChanged
            # (start_tpp = Fit) cannot overwrite the zoom-out scale.
            self._ai_stop_zoom_anim()
            view = getattr(self, "_view", None)
            if view is not None:
                times = view._scene.cursor_times()
                mid = ((min(times) + max(times)) // 2) if len(times) >= 2 else None
                view.zoom_out(center_ns=mid)
                view._flush_zoom()
            return {}
        if op == "limit":
            on = self._demo_truthy(
                payload.get("on", payload.get("enabled", payload.get("limit"))),
                default=True,
            )
            self._demo_set_limit(on)
            return {"limit": on}
        if op == "stats_section":
            return self._demo_stats_section(payload)
        if op == "jump_wcet":
            return self._demo_jump_wcet(
                str(payload.get("task") or payload.get("name") or ""))
        if op in ("move_view", "move_viewport", "pan_view"):
            return self._demo_move_view(payload)
        if op == "show_message":
            text = str(payload.get("text") or payload.get("message") or "").strip()
            self._demo_show_center_message(text)
            return {"shown": bool(text)}
        if op == "clear_message":
            animate = True
            if "animate" in payload:
                animate = self._demo_truthy(payload.get("animate"), default=True)
            self._demo_clear_center_message(animate=animate)
            return {}
        if op == "panel":
            return self._demo_panel(
                str(payload.get("name") or payload.get("tab") or "stats"))
        if op == "target":
            return self._demo_target(str(payload.get("name") or payload.get("target") or ""))
        if op == "focus_widget":
            w = self._demo_resolve_input_widget(
                str(payload.get("target") or payload.get("name") or ""))
            if w is not None:
                w.setFocus(Qt.FocusReason.OtherFocusReason)
            return {}
        if op == "set_text":
            w = self._demo_resolve_input_widget(
                str(payload.get("target") or payload.get("name") or ""))
            if w is not None:
                w.setText(str(payload.get("text") or ""))
            return {}
        if op == "press_enter":
            w = self._demo_resolve_input_widget(
                str(payload.get("target") or payload.get("name") or ""))
            if w is not None and hasattr(w, "returnPressed"):
                w.returnPressed.emit()
            return {}
        if op in ("view_mode", "view"):
            return self._demo_view_mode(
                str(payload.get("mode") or payload.get("name") or "task"))
        if op in ("cpu_load", "load"):
            on = self._demo_truthy(
                payload.get("on", payload.get("enabled", payload.get("show"))),
                default=True,
            )
            return self._demo_cpu_load(on)
        if op == "analysis":
            return self._demo_analysis(payload)
        if op in ("notebook", "investigation_notebook"):
            return self._demo_notebook(payload)
        if op in ("heatmap", "chord", "corridor", "migration_heatmap"):
            return self._demo_heatmap(
                payload, default_mode="chord" if op == "chord" else "heatmap")
        if op in ("tick_dist", "tick_distribution"):
            return self._demo_tick_dist(payload)
        if op == "find":
            return self._demo_find(payload)
        if op == "settings":
            return self._demo_settings(payload)
        if op in ("ui", "command"):
            inner = dict(payload)
            action = str(
                payload.get("action") or payload.get("name") or payload.get("command")
                or ""
            ).strip().lower()
            if not action or action in ("ui", "command"):
                raise ValueError("ui/command requires action=")
            inner["op"] = action
            inner.pop("action", None)
            return self._demo_handle(inner)
        raise ValueError(f"unknown demo op {op!r}")

    @staticmethod
    def _demo_truthy(value: Any, *, default: bool = False) -> bool:
        if value is None:
            return default
        if isinstance(value, bool):
            return value
        if isinstance(value, (int, float)):
            return bool(value)
        return str(value).strip().lower() in ("1", "true", "yes", "on")

    def _demo_parse_time_value(self, raw: Any, unit: str = "") -> int:
        """Parse a demo time into trace time units (same as scene cursors)."""
        if self._trace is None:
            raise RuntimeError("No trace loaded")
        scale = self._current_time_unit()
        unit_l = (unit or "").strip().lower()
        if isinstance(raw, str):
            text = raw.strip()
            if not text:
                raise ValueError("empty time")
            # Bare number with explicit unit attribute, or "3.085 s" style.
            if unit_l in ("", "trace", "tu", "native"):
                parsed = _parse_time_input(text)
                if parsed is not None and any(c.isalpha() or c in "µμ" for c in text):
                    return int(round(_from_ns(parsed, scale)))
                try:
                    return int(round(float(text)))
                except ValueError as exc:
                    raise ValueError(f"bad time {raw!r}") from exc
            parsed = _parse_time_input(
                text if any(c.isalpha() or c in "µμ" for c in text)
                else f"{text} {unit_l}")
            if parsed is None:
                raise ValueError(f"bad time {raw!r}")
            return int(round(_from_ns(parsed, scale)))
        val = float(raw)
        if unit_l in ("", "trace", "tu", "native"):
            return int(round(val))
        if unit_l in ("s", "sec", "secs", "second", "seconds"):
            return int(round(_from_ns(val * 1_000_000_000.0, scale)))
        if unit_l in ("ms", "msec", "millisecond", "milliseconds"):
            return int(round(_from_ns(val * 1_000_000.0, scale)))
        if unit_l in ("us", "µs", "μs", "usec", "microsecond", "microseconds"):
            return int(round(_from_ns(val * 1_000.0, scale)))
        if unit_l in ("ns", "nsec", "nanosecond", "nanoseconds"):
            return int(round(_from_ns(val, scale)))
        raise ValueError(f"unknown time unit {unit!r}")

    def _demo_parse_times_payload(self, payload: dict) -> List[int]:
        unit = str(payload.get("unit") or "")
        raw = payload.get("times", payload.get("timestamps"))
        if raw is None and "time" in payload:
            raw = payload.get("time")
        if isinstance(raw, str):
            parts = [p.strip() for p in raw.replace(";", ",").split(",") if p.strip()]
        elif isinstance(raw, (list, tuple)):
            parts = list(raw)
        elif raw is None:
            parts = []
        else:
            parts = [raw]
        if not parts:
            raise ValueError("cursors requires times=")
        return [self._demo_parse_time_value(p, unit) for p in parts]

    def _demo_parse_range_payload(self, payload: dict) -> Tuple[int, int]:
        unit = str(payload.get("unit") or "")
        if "start" in payload and "end" in payload:
            lo = self._demo_parse_time_value(payload.get("start"), unit)
            hi = self._demo_parse_time_value(payload.get("end"), unit)
        else:
            times = self._demo_parse_times_payload(payload)
            if len(times) < 2:
                raise ValueError("zoom_range needs start/end or two times")
            lo, hi = times[0], times[-1]
        return (lo, hi) if lo <= hi else (hi, lo)

    def _demo_panel(self, name: str) -> dict:
        key = (name or "stats").strip().lower()
        if key in ("stats", "statistics"):
            self._focus_statistics_panel(force=True)
        elif key == "ai":
            self._focus_ai_panel()
        elif key in ("find", "search"):
            self._focus_find()
        elif key in ("marks", "mark"):
            self._show_marks = True
            if hasattr(self, "_act_show_marks"):
                self._act_show_marks.setChecked(True)
            self._sync_panel_tab_visibility()
            self._focus_panel_tab(_PANEL_TAB_MARKS)
        elif key == "legend":
            self._show_legend = True
            if hasattr(self, "_act_show_legend"):
                self._act_show_legend.setChecked(True)
            self._sync_panel_tab_visibility()
            self._focus_panel_tab(_PANEL_TAB_LEGEND)
        else:
            raise ValueError(f"unknown panel {name!r}")
        return {"panel": key}

    def _demo_widget_screen_center(self, widget) -> dict:
        if widget is None:
            raise ValueError("demo target widget missing")
        app = QApplication.instance()
        if app is not None:
            app.processEvents()
        r = widget.rect()
        p = widget.mapToGlobal(r.center())
        return {"x": int(p.x()), "y": int(p.y())}

    def _demo_action_center(self, action) -> dict:
        tb = getattr(self, "_tb", None)
        if tb is None or action is None:
            raise ValueError("demo target toolbar action missing")
        app = QApplication.instance()
        if app is not None:
            app.processEvents()
        geo = tb.actionGeometry(action)
        if geo.isValid() and geo.width() > 0 and geo.height() > 0:
            p = tb.mapToGlobal(geo.center())
            return {"x": int(p.x()), "y": int(p.y())}
        return self._demo_widget_screen_center(tb.widgetForAction(action))

    def _demo_panel_tab_center(self, index: int) -> dict:
        idx = int(index)
        # Right-panel redesign: the QTabBar is hidden and navigation moved to
        # the vertical icon rail.  Point demo <move target="*_tab"/> at the
        # rail button so the pointer lands on the real, visible control
        # (web parity: App.vue .icon-rail).  The hidden tab bar is only a
        # fallback when the rail is somehow unavailable.
        rail = getattr(self, "_icon_rail", None)
        btn = rail.button(idx) if rail is not None else None
        if btn is not None and btn.isVisible():
            return self._demo_widget_screen_center(btn)
        tabs = getattr(self, "_panel_tabs", None)
        if tabs is None:
            raise ValueError("demo target panel tabs missing")
        bar = tabs.tabBar()
        app = QApplication.instance()
        if app is not None:
            app.processEvents()
        r = bar.tabRect(idx)
        p = bar.mapToGlobal(r.center())
        return {"x": int(p.x()), "y": int(p.y())}

    def _demo_resolve_input_widget(self, name: str):
        """Named input widgets reachable by ``<type>``/``<press>`` demo tags."""
        key = (name or "").strip().lower()
        if key in ("stats_find", "stats_section_find"):
            return getattr(getattr(self, "_stats_panel", None), "_section_find", None)
        return None

    def _demo_target(self, name: str) -> dict:
        key = (name or "").strip().lower()
        actions = {
            "toolbar_task": "_tb_task_btn",
            "toolbar_core": "_tb_core_btn",
            "toolbar_load": "_tb_cpu_load_btn",
            "toolbar_fit": "_tb_fit_btn",
            "toolbar_1to1": "_act_zoom_1to1",
            "toolbar_open": "_tb_open_btn",
            "toolbar_horiz": "_tb_horiz_btn",
            "toolbar_vert": "_tb_vert_btn",
        }
        if key in actions:
            return self._demo_action_center(getattr(self, actions[key], None))
        # Heatmap / Analysis moved to the left activity rail (shell redesign);
        # keep the historical demo-target names pointed at the rail buttons.
        rail_keys = {"rail_heatmap": "heatmap", "rail_analysis": "analysis",
                     "rail_notebook": "notebook", "rail_compare": "compare",
                     "rail_snapshot": "snapshot",
                     "rail_help": "help", "rail_settings": "settings",
                     "toolbar_heatmap": "heatmap", "toolbar_analysis": "analysis",
                     "toolbar_settings": "settings"}
        if key in rail_keys:
            rail = getattr(self, "_activity_rail", None)
            btn = rail.button(rail_keys[key]) if rail is not None else None
            return self._demo_widget_screen_center(btn)
        tabs = {
            "stats_tab": _PANEL_TAB_STATS,
            "marks_tab": _PANEL_TAB_MARKS,
            "find_tab": _PANEL_TAB_FIND,
            "legend_tab": _PANEL_TAB_LEGEND,
            "ai_tab": _PANEL_TAB_AI,
        }
        if key in tabs:
            return self._demo_panel_tab_center(tabs[key])
        panel = getattr(self, "_stats_panel", None)
        headers = getattr(panel, "_section_headers", None) or {}
        widgets = {
            # Prefer Span/Tasks summary (statistics status), not panel center
            # (which lands in Core Utilization).
            "stats_summary": (
                getattr(panel, "_stats_summary", None)
                or getattr(panel, "_scope_label", None)
                or panel
            ),
            "stats_panel": (
                getattr(panel, "_stats_summary", None)
                or getattr(panel, "_scope_label", None)
                or panel
            ),
            "stats_export_html": getattr(panel, "_btn_export_html", None),
            "stats_export_csv": getattr(panel, "_btn_export_html", None),  # alias: CSV is in HTML
            "stats_health": headers.get("health") if isinstance(headers, dict) else None,
            "stats_tick_dist": getattr(panel, "_btn_tick_dist", None),
            "toolbar_limit": getattr(self, "_tb_limit_badge", None),
            "stats_find": getattr(panel, "_section_find", None),
        }
        if key in widgets:
            return self._demo_widget_screen_center(widgets[key])
        raise ValueError(f"unknown target {name!r}")

    def _demo_view_mode(self, mode: str) -> dict:
        key = (mode or "task").strip().lower()
        if key not in ("task", "core"):
            raise ValueError(f"view_mode must be task or core, got {mode!r}")
        self._set_view_mode(key)
        app = QApplication.instance()
        if app is not None:
            app.processEvents()
        # Confirm the active timeline scene followed the mode switch.
        scene_mode = None
        view = getattr(self, "_view", None)
        if view is not None and hasattr(view, "_scene"):
            scene_mode = getattr(view._scene, "_view_mode", None)
        return {"view_mode": key, "scene": scene_mode}

    def _demo_cpu_load(self, on: bool) -> dict:
        want = bool(on)
        btn = getattr(self, "_tb_cpu_load_btn", None)
        if btn is not None and btn.isChecked() != want:
            btn.setChecked(want)
            self._toggle_cpu_load_graph()
        elif btn is None:
            self._show_cpu_load = want
        return {"cpu_load": want}

    def _demo_tick_dist(self, payload: dict) -> dict:
        panel = getattr(self, "_stats_panel", None)
        if panel is None:
            raise RuntimeError("No statistics panel")
        action = str(payload.get("action") or "").strip().lower()
        if "close" in payload:
            want_open = not self._demo_truthy(payload.get("close"), default=True)
        elif action in ("close", "hide", "dismiss"):
            want_open = False
        else:
            want_open = True
        if not want_open:
            if hasattr(panel, "clear_plot_session"):
                panel.clear_plot_session()
            return {"tick_dist": "closed"}
        self._focus_statistics_panel(force=True)
        trace = getattr(self, "_trace", None)
        if hasattr(panel, "_ensure_section_body"):
            panel._ensure_section_body("health")
        app = QApplication.instance()
        if app is not None:
            app.processEvents()
        if hasattr(panel, "_open_tick_dist_plot"):
            panel._open_tick_dist_plot(trace)
        return {"tick_dist": "opening"}

    def _demo_analysis(self, payload: dict) -> dict:
        action = str(payload.get("action") or "").strip().lower()
        if "open" in payload:
            want_open = self._demo_truthy(payload.get("open"), default=True)
        elif "close" in payload:
            want_open = not self._demo_truthy(payload.get("close"), default=True)
        elif action in ("close", "hide", "dismiss"):
            want_open = False
        else:
            want_open = True
        if want_open:
            QTimer.singleShot(0, self._open_analysis_findings)
            return {"analysis": "opening"}
        dlg = getattr(self, "_analysis_findings_dlg", None)
        if dlg is None:
            app = QApplication.instance()
            if app is not None:
                for w in app.topLevelWidgets():
                    try:
                        title = w.windowTitle()
                    except RuntimeError:
                        continue
                    if title.startswith("Analysis Findings") and w.isVisible():
                        dlg = w
                        break
        if dlg is not None:
            try:
                dlg.reject()
            except RuntimeError:
                pass
            return {"analysis": "closed", "found": True}
        return {"analysis": "closed", "found": False}

    def _demo_notebook(self, payload: dict) -> dict:
        """Open/close the Investigation Notebook; optionally Scaffold it from the
        current Analysis Findings (demo step)."""
        action = str(payload.get("action") or "").strip().lower()
        scaffold = (self._demo_truthy(payload.get("scaffold"), default=False)
                    or action == "scaffold")
        if "open" in payload:
            want_open = self._demo_truthy(payload.get("open"), default=True)
        elif "close" in payload:
            want_open = not self._demo_truthy(payload.get("close"), default=True)
        elif action in ("close", "hide", "dismiss"):
            want_open = False
        else:
            want_open = True
        if not want_open:
            dlg = getattr(self, "_notebook_dlg", None)
            if dlg is not None:
                try:
                    dlg.reject()
                except RuntimeError:
                    pass
            return {"notebook": "closed", "found": dlg is not None}
        self._open_investigation_notebook()
        dlg = getattr(self, "_notebook_dlg", None)
        scaffolded = False
        if scaffold and dlg is not None:
            try:
                dlg.set_context(
                    findings=self._stats_panel.build_analysis_findings()[0],
                    cursor_range=self._notebook_cursor_range())
                dlg._add_from_findings_bulk()
                scaffolded = True
            except (RuntimeError, AttributeError):
                pass
        return {"notebook": "open", "scaffolded": scaffolded}

    def _demo_heatmap(self, payload: dict, *, default_mode: str = "heatmap") -> dict:
        """Open/close the shared Migration Heatmap / Chord inspector (demo step)."""
        action = str(payload.get("action") or "").strip().lower()
        mode = str(payload.get("mode") or default_mode).strip().lower()
        if mode not in ("heatmap", "chord"):
            mode = default_mode
        if "open" in payload:
            want_open = self._demo_truthy(payload.get("open"), default=True)
        elif "close" in payload:
            want_open = not self._demo_truthy(payload.get("close"), default=True)
        elif action in ("close", "hide", "dismiss"):
            want_open = False
        else:
            want_open = True
        if want_open:
            QTimer.singleShot(0, lambda: self._open_corridor_inspector(mode))
            return {"heatmap": "opening", "mode": mode}
        dlg = self._heatmap_dlg or self._chord_dlg
        self._close_heatmap_dialog()
        self._on_inspector_dlg_closed()
        return {"heatmap": "closed", "found": dlg is not None}

    def _demo_settings(self, payload: dict) -> dict:
        action = str(payload.get("action") or "").strip().lower()
        if "open" in payload:
            want_open = self._demo_truthy(payload.get("open"), default=True)
        elif "close" in payload:
            want_open = not self._demo_truthy(payload.get("close"), default=True)
        elif action in ("close", "hide", "dismiss"):
            want_open = False
        else:
            want_open = True
        if not want_open:
            self._demo_close_settings()
            return {"settings": "closing"}
        page = _normalize_settings_page(
            payload.get("page") or payload.get("name") or "Appearance")
        QTimer.singleShot(0, lambda p=page: self._open_settings(p))
        return {"settings": page}

    def _demo_close_settings(self) -> None:
        app = QApplication.instance()
        if app is None:
            return
        for w in app.topLevelWidgets():
            try:
                title = w.windowTitle()
            except RuntimeError:
                continue
            if title == "Settings" and w.isVisible():
                try:
                    w.reject()
                except RuntimeError:
                    pass
                return

    def _demo_find(self, payload: dict) -> dict:
        clear = self._demo_truthy(payload.get("clear"), default=False)
        query = str(
            payload.get("query") or payload.get("text") or payload.get("q") or ""
        )
        if clear:
            query = ""
        self._focus_find()
        self._find_input.blockSignals(True)
        self._find_input.setText(query)
        self._find_input.blockSignals(False)
        self._recompute_find_hits()
        jumped = False
        if query and self._demo_truthy(payload.get("next"), default=True):
            self._find_next()
            jumped = True
        if not query:
            self._set_find_marker_ns(None)
        return {"query": query, "cleared": not query, "next": jumped}

    def _demo_set_limit(self, on: bool) -> None:
        panel = getattr(self, "_stats_panel", None)
        if panel is None or not hasattr(panel, "_scope_cb"):
            self._update_limit_badge()
            return
        cb = panel._scope_cb
        want = bool(on)
        if cb.isChecked() == want and bool(panel._scope_to_cursors) == want:
            self._update_limit_badge()
            return
        cb.blockSignals(True)
        cb.setChecked(want)
        cb.blockSignals(False)
        panel._on_scope_toggled(want)
        self._update_cursor_scope_banner()
        self._update_limit_badge()

    def _demo_settle_ms(self, ms: int) -> None:
        """Pump the GUI event loop for *ms* (used by demo scroll settle)."""
        app = QApplication.instance()
        if app is None:
            return
        delay = max(0, int(ms))
        if delay <= 0:
            app.processEvents()
            return
        loop = QEventLoop(self)
        QTimer.singleShot(delay, loop.quit)
        loop.exec()

    def _demo_stats_section(self, payload: dict) -> dict:
        panel = getattr(self, "_stats_panel", None)
        if panel is None:
            raise RuntimeError("No statistics panel")
        self._focus_statistics_panel(force=True)
        raw_ids = payload.get("id", payload.get("ids", payload.get("section", "")))
        if isinstance(raw_ids, (list, tuple)):
            ids = [str(x).strip() for x in raw_ids if str(x).strip()]
        else:
            ids = [
                p.strip()
                for p in str(raw_ids or "").replace(";", ",").split(",")
                if p.strip()
            ]
        expand = self._demo_truthy(payload.get("expand"), default=True)
        collapse_others = self._demo_truthy(
            payload.get("collapse_others"), default=bool(ids))
        scroll = str(payload.get("scroll") or "").strip().lower()
        # Default: after expand, pin the first section near the top of the panel.
        if not scroll and expand and ids:
            scroll = "section"

        if collapse_others:
            pinned = set(getattr(panel, "_section_pins", []) or [])
            if pinned:
                panel._section_pins = [
                    p for p in panel._section_pins if p in ids]
                if hasattr(panel, "_sync_pin_buttons"):
                    panel._sync_pin_buttons()
            for key in list(panel._section_headers):
                if key not in ids:
                    panel._set_section_collapsed(key, True)

        for sid in ids:
            if sid not in panel._section_headers:
                continue
            panel._set_section_collapsed(sid, not expand)
            if expand:
                panel._show_section_category(sid)

        app = QApplication.instance()
        if app is not None:
            app.processEvents()
            if hasattr(panel, "_inner") and panel._inner is not None:
                panel._inner.adjustSize()
                panel._inner.updateGeometry()
            if hasattr(panel, "_update_scroll_tail_height"):
                panel._update_scroll_tail_height()
            app.processEvents()

        if scroll in ("top", "0", "start"):
            panel.scroll_stats_to_top()
        elif scroll and expand and ids:
            # Ensure bodies exist, then pin the focus section to the top.
            for sid in ids:
                if sid in panel._section_headers:
                    panel._ensure_section_body(sid)
            if app is not None:
                app.processEvents()
            # scroll="section" → first id; scroll="<id>" → that section when known.
            if scroll in ("section", "focus", "1", "true", "yes"):
                focus = ids[0]
            elif scroll in panel._section_headers:
                focus = scroll
            elif scroll in ids:
                focus = scroll
            else:
                focus = ids[0]
            if focus in panel._section_headers:
                # Settle layout in-process so the HTTP demo API returns only
                # after the section is actually scrolled into view (QTimer
                # fire-and-forget races with the next demo step).
                elapsed = 0
                for mark in (0, 50, 150, 280):
                    self._demo_settle_ms(mark - elapsed)
                    elapsed = mark
                    panel.scroll_section_into_view(focus, prefer_top=True)

        return {
            "ids": ids,
            "expand": expand,
            "collapse_others": collapse_others,
            "scroll": scroll,
        }

    def _demo_jump_wcet(self, task: str) -> dict:
        if self._trace is None:
            raise RuntimeError("No trace loaded")
        key = (task or "").strip()
        if not key:
            raise ValueError("jump_wcet requires task=")
        resolved = resolve_task_key(key, self._ai_task_candidates())
        if not resolved:
            raise ValueError(f"unknown task {key!r}")
        mk = _task_merge_key(resolved)
        self._ai_highlight_task(resolved)
        segs = self._trace.seg_map_by_merge_key.get(mk, [])
        seg = _find_wcet_segment(segs, trace=self._trace)
        if seg is None:
            return {"task": resolved, "found": False}
        self._ai_zoom_to_range(seg.start, seg.end)
        self._scroll_to_segment(seg)
        return {
            "task": resolved,
            "found": True,
            "start": int(seg.start),
            "end": int(seg.end),
        }

    def _demo_move_view(self, payload: dict) -> dict:
        """Pan the timeline to a time and/or center a task row.

        Missing / zero / pre-trace time → leftmost (trace start). With no
        resolved task that also scrolls the task rows to the top. Missing
        time with a task → that task's first segment. A task name always
        centers its row as much as the layout allows.
        """
        if self._trace is None:
            raise RuntimeError("No trace loaded")
        view = getattr(self, "_view", None)
        if view is None:
            return {}
        unit = str(payload.get("unit") or "")
        task_raw = str(payload.get("task") or payload.get("name") or "").strip()
        raw_time = payload.get("time", payload.get("ns", payload.get("at")))
        empty_time = raw_time is None or (
            isinstance(raw_time, str) and not str(raw_time).strip())
        time_omitted = bool(payload.get("time_omitted")) or empty_time
        mk = ""
        resolved = ""
        if task_raw:
            resolved = resolve_task_key(task_raw, self._ai_task_candidates()) or ""
            if resolved:
                mk = _task_merge_key(resolved)
                self._demo_expand_core_for_task(mk)
        align_left = False
        ns = None
        if time_omitted:
            if mk:
                segs = self._trace.seg_map_by_merge_key.get(mk, [])
                if segs:
                    ns = min(int(s.start) for s in segs)
                else:
                    align_left = True
            else:
                align_left = True
        else:
            ns = int(self._demo_parse_time_value(raw_time, unit))
            if ns <= int(self._trace.time_min):
                align_left = True
                ns = None
        if align_left:
            view.align_time_start()
        elif ns is not None:
            view.scroll_to_ns(int(ns))
        if mk:
            self._scroll_view_to_task(mk, center=True)
        elif align_left:
            view.align_row_start()
        return {
            "time": None if align_left else ns,
            "align_left": align_left,
            "task": resolved or task_raw,
        }

    def _demo_expand_core_for_task(self, mk: str) -> None:
        sc = self._view._scene
        if getattr(sc, "_view_mode", "task") != "core":
            return
        order = getattr(self._trace, "core_task_order", None) or {}
        for core, tasks in order.items():
            if any(_task_merge_key(t) == mk for t in (tasks or [])):
                sc.set_core_expanded(core, True)
                cpu = getattr(self, "_cpu_load_graph", None)
                if cpu is not None and hasattr(cpu, "set_core_expanded"):
                    cpu.set_core_expanded(core, True)
                return

    def _ai_capture_gui_snapshot(self) -> dict:
        view = getattr(self, "_view", None)
        scene = view._scene if view is not None else None
        dlg = self._heatmap_dlg or self._chord_dlg
        panel = getattr(self, "_stats_panel", None)
        legend = getattr(self, "_legend", None)
        if legend is not None and scene is not None:
            self._capture_legend_filters_to_scene(scene)
        scope_on = True
        if panel is not None:
            scope_on = bool(getattr(panel, "_scope_to_cursors", True))
        task_q = ""
        migrated = False
        core_keys = None
        heat_label = None
        heat_mks = None
        if scene is not None:
            task_q = str(getattr(scene, "_task_filter_q", "") or "")
            migrated = bool(getattr(scene, "_migrated_only_filter", False))
            cores = getattr(scene, "_core_filter_keys", None)
            if cores:
                core_keys = list(cores)
            heat_mks = getattr(scene, "_heatmap_filter_mks", None)
            if heat_mks is not None:
                heat_mks = list(heat_mks)
            heat_label = getattr(scene, "_heatmap_filter_label", None)
        return {
            "cursors": list(scene.cursor_times()) if scene is not None else [],
            "view_mode": getattr(self, "_view_mode", "task"),
            "horizontal": bool(getattr(scene, "_horizontal", True)) if scene else True,
            "highlight": getattr(scene, "_locked_task", None) if scene else None,
            "tpp": float(scene._timescale_per_px) if scene is not None else None,
            "fit_mode": bool(getattr(view, "_fit_mode", False)) if view is not None else False,
            "center_ns": view.view_center_ns() if view is not None else None,
            "hscroll": view.horizontalScrollBar().value() if view is not None else 0,
            "vscroll": view.verticalScrollBar().value() if view is not None else 0,
            "inspector": bool(dlg is not None and dlg.isVisible()),
            "annotations": [
                (a.id, a.ns, a.note) for a in self._annotations
            ],
            "bookmarks": [
                (b.id, b.ns, b.label) for b in self._bookmarks
            ],
            "measurements": [
                (m.id, m.ns, m.end, m.label, m.row) for m in self._measurements
            ],
            "mark_next_id": int(getattr(self, "_mark_next_id", 1) or 1),
            "scope_to_cursors": scope_on,
            "task_filter_q": task_q,
            "migrated_only_filter": migrated,
            "core_filter_keys": core_keys,
            "heatmap_filter_label": heat_label,
            "heatmap_filter_mks": heat_mks,
        }

    def _ai_gui_state_for_report(self) -> dict:
        """Public GUI fields for export_report (no scroll offsets)."""
        snap = self._ai_capture_gui_snapshot()
        ctx = {}
        if callable(getattr(self, "_ai_build_context", None)):
            try:
                ctx = dict(self._ai_build_context() or {})
            except Exception:
                ctx = {}
        return {
            "file": str(getattr(self, "_current_file", "") or ""),
            "span": ctx.get("span", ""),
            "cores": ctx.get("cores", ""),
            "scope": ctx.get("scope", ""),
            "findings": ctx.get("findings_text", ""),
            "cursors": snap.get("cursors") or [],
            "highlight": snap.get("highlight") or "",
            "view_mode": snap.get("view_mode") or "task",
            "orientation": (
                "horizontal" if snap.get("horizontal", True) else "vertical"
            ),
            "annotations": [
                {"time": a.ns, "note": a.note} for a in self._annotations
            ],
        }

    def _ai_restore_gui_snapshot(self, snap: dict) -> None:
        view = getattr(self, "_view", None)
        if view is None or not snap:
            return
        scene = view._scene
        view.begin_programmatic_viewport()
        try:
            scene.clear_cursors()
            for ns in snap.get("cursors") or []:
                scene.add_cursor(int(ns))
            view.cursors_changed.emit(scene.cursor_times())
        finally:
            view.end_programmatic_viewport()
        mode = snap.get("view_mode")
        if mode in ("task", "core"):
            self._set_view_mode(mode)
        horiz = snap.get("horizontal")
        if horiz is not None:
            self._set_orientation(bool(horiz))
        hl = snap.get("highlight")
        scene.set_highlighted_task(hl, locked=bool(hl))
        if snap.get("fit_mode"):
            view.zoom_fit()
        else:
            tpp = snap.get("tpp")
            if tpp:
                scene._timescale_per_px = float(tpp)
                if snap.get("center_ns") is not None:
                    view.request_page_around(int(snap["center_ns"]))
                scene.rebuild()
                view._fit_mode = False
            view.horizontalScrollBar().setValue(int(snap.get("hscroll") or 0))
            view.verticalScrollBar().setValue(int(snap.get("vscroll") or 0))
            # Zoomed in, the bar of the time axis only covers the loaded part.
            if snap.get("center_ns") is not None:
                view.center_time_on(int(snap["center_ns"]))
        if not snap.get("inspector"):
            dlg = self._heatmap_dlg or self._chord_dlg
            if dlg is not None:
                dlg.close()
        if "annotations" in snap or "bookmarks" in snap or "measurements" in snap:
            if "annotations" in snap:
                self._annotations = [
                    TraceAnnotation(id=int(i), ns=int(ns), note=str(note or ""))
                    for i, ns, note in snap.get("annotations") or []
                ]
                self._rebuild_annotation_list()
            if "bookmarks" in snap:
                self._bookmarks = [
                    TraceBookmark(id=int(i), ns=int(ns), label=str(label or ""))
                    for i, ns, label in snap.get("bookmarks") or []
                ]
                self._rebuild_bookmark_list()
            if "measurements" in snap:
                self._measurements = [
                    TraceMeasurement(*m) for m in snap.get("measurements") or []
                ]
                self._rebuild_marks_list()
            if snap.get("mark_next_id") is not None:
                self._mark_next_id = int(snap["mark_next_id"])
            self._save_current_trace_state()
            if scene is not None:
                scene.set_marks(self._bookmarks, self._annotations)
        if "scope_to_cursors" in snap:
            self._demo_set_limit(bool(snap.get("scope_to_cursors")))
        if scene is not None and (
            "task_filter_q" in snap
            or "core_filter_keys" in snap
            or "heatmap_filter_mks" in snap
            or "migrated_only_filter" in snap
        ):
            heat_mks = snap.get("heatmap_filter_mks")
            scene.apply_tab_filters({
                "taskFilterText": str(snap.get("task_filter_q") or ""),
                "taskFilterKeys": list(heat_mks) if heat_mks else None,
                "heatmapFilterLabel": snap.get("heatmap_filter_label"),
                "migratedOnlyFilter": bool(snap.get("migrated_only_filter")),
                "coreFilterKeys": snap.get("core_filter_keys"),
            }, rebuild=True)
            self._sync_legend_filters_from_scene(scene)
            self._sync_core_filter_chip()
            self._sync_show_all_tasks_btn()
        if hasattr(self, "_stats_panel"):
            self._stats_panel.set_cursor_times(scene.cursor_times(), refresh_stats=True)

    def _ai_zoom_to_range(self, ns_lo: float, ns_hi: float) -> None:
        view = getattr(self, "_view", None)
        if view is None or self._trace is None:
            return
        scene = view._scene
        lo, hi = int(min(ns_lo, ns_hi)), int(max(ns_lo, ns_hi))
        if lo == hi:
            return
        span = max(hi - lo, 1)
        pad = max(1, int(span * 0.05))
        tmin = int(self._trace.time_min)
        tmax = int(self._trace.time_max)
        lo = max(tmin, lo - pad)
        hi = min(tmax, hi + pad)
        if lo >= hi:
            return
        view._fit_mode = False
        vp = view.viewport().rect()
        vp_px = max(vp.width() if scene._horizontal else vp.height(), 100)
        mid = (lo + hi) // 2
        start_tpp = float(scene._timescale_per_px)
        span = max(hi - lo, 1)
        avail = max(vp_px - scene._label_width, 100)
        end_tpp = max(span / avail, float(scene._timescale_per_px_default))

        gen = getattr(self, "_ai_zoom_gen", 0) + 1
        self._ai_zoom_gen = gen
        anim = None

        def _finish() -> None:
            if getattr(self, "_ai_zoom_gen", 0) != gen:
                return
            self._ai_zoom_gen = gen + 1
            if getattr(self, "_ai_zoom_anim", None) is anim:
                self._ai_zoom_anim = None
            view._fit_mode = False
            scene.zoom_to_range(lo, hi, vp_px)
            view.scroll_to_ns(mid)
            # zoom_to_range() mutates scene state directly (unlike zoom_fit/
            # _do_zoom), so the status-bar zoom label, "visible" time label,
            # and zoom-preset combo must be told explicitly or they stay
            # frozen at whatever they showed before this AI-driven zoom.
            view.zoom_changed.emit(scene.timescale_per_px)
            if anim is not None:
                try:
                    anim.stop()
                except RuntimeError:
                    pass
                anim.deleteLater()

        if abs(end_tpp - start_tpp) < 1e-6:
            _finish()
            return
        anim = QVariantAnimation(self)
        anim.setDuration(280)
        anim.setStartValue(0.0)
        anim.setEndValue(1.0)

        def _tick(value) -> None:
            if getattr(self, "_ai_zoom_gen", 0) != gen:
                return
            t = max(0.0, min(1.0, float(value)))
            te = 1.0 - (1.0 - t) * (1.0 - t)
            view._fit_mode = False
            scene._timescale_per_px = start_tpp + (end_tpp - start_tpp) * te
            scene.rebuild()
            view.scroll_to_ns(mid)
            view.zoom_changed.emit(scene.timescale_per_px)

        anim.valueChanged.connect(_tick)
        anim.finished.connect(_finish)
        self._ai_zoom_anim = anim
        anim.start()

    def _ai_execute_tools(self, calls: list) -> list:
        """Apply validated viewer tools."""
        mutating = any(
            tool_mutates_gui(str(c.get("name") or "")) and not c.get("error")
            for c in (calls or []) if isinstance(c, dict)
        )
        undo = next((u for u in self._ai_tool_undo if u[0] is self._active_tab), None)
        before = self._ai_tab_marks(undo[0]) if mutating and undo else None
        if mutating:
            self._push_undo_snapshot()
        results = []
        self._ai_batch_results = results
        for call in calls or []:
            if not isinstance(call, dict):
                continue
            name = str(call.get("name") or "")
            args = call.get("arguments") if isinstance(call.get("arguments"), dict) else {}
            err = str(call.get("error") or "")
            if err:
                results.append(tool_result_payload(False, err))
                continue
            norm, verr = validate_tool_call(name, args)
            if verr:
                results.append(tool_result_payload(False, verr))
                continue
            try:
                out = self._ai_dispatch_one(name, norm or {})
                if isinstance(out, dict) and "ok" in out:
                    results.append(out)
                else:
                    results.append(tool_result_payload(True, str(out)))
            except Exception as exc:
                results.append(tool_result_payload(False, str(exc)))
        if before is not None:
            undo[2].append((before, self._ai_tab_marks(undo[0])))
        return results

    def _ai_current_hypotheses(self) -> list:
        """Hypotheses of the running investigation, with the statuses set so far."""
        # The panel gets the results of a round only when all its calls are done.
        for res in reversed(getattr(self, "_ai_batch_results", None) or []):
            data = res.get("data")
            if res.get("ok") and isinstance(data, dict) and data.get("hypotheses"):
                return list(data["hypotheses"])
        payload = getattr(self._ai_panel, "_evidence_payload", None) or {}
        return list(payload.get("hypotheses_managed") or payload.get("hypotheses") or [])

    def _ai_current_investigation(self) -> dict:
        """``_ai_current_hypotheses`` with the finding that they are about."""
        payload = getattr(self._ai_panel, "_evidence_payload", None) or {}
        finding = payload.get("hypotheses_for")
        for res in getattr(self, "_ai_batch_results", None) or []:
            data = res.get("data")
            if res.get("ok") and isinstance(data, dict) and data.get("hypotheses"):
                finding = data.get("finding") or finding
        return {"finding": finding, "hypotheses": self._ai_current_hypotheses()}

    def _ai_dispatch_one(self, name: str, args: dict) -> str:
        if self._trace is None:
            raise RuntimeError("No trace loaded")
        if name == AI_TOOL_SET_CURSORS:
            times = [int(t) for t in args.get("timestamps") or []]
            max_c = max(1, int(getattr(self, "_max_cursors_val", 4) or 4))
            times = times[:max_c]
            view = self._view
            view.begin_programmatic_viewport()
            try:
                view._scene.clear_cursors()
                for ns in times:
                    view._scene.add_cursor(ns)
                view.cursors_changed.emit(view._scene.cursor_times())
            finally:
                view.end_programmatic_viewport()
            if hasattr(self, "_stats_panel"):
                self._stats_panel.set_cursor_times(
                    view._scene.cursor_times(), refresh_stats=True)
            return f"Placed {len(times)} cursor(s)"
        if name == AI_TOOL_ZOOM_TO_RANGE:
            self._ai_zoom_to_range(args["start_time"], args["end_time"])
            return "Zoomed to range"
        if name == AI_TOOL_HIGHLIGHT_TASK:
            key = str(args.get("task_name_or_id") or "")
            self._ai_highlight_task(key)
            return "Cleared highlight" if not key else f"Highlighted {key}"
        if name == AI_TOOL_SET_VIEW_MODE:
            self._set_view_mode(args["mode"])
            ori = args.get("orientation")
            if ori == "horizontal":
                self._set_orientation(True)
            elif ori == "vertical":
                self._set_orientation(False)
            return f"View mode {args['mode']}"
        if name == AI_TOOL_OPEN_CORRIDOR:
            cores = list(getattr(self._trace, "core_names", None) or [])
            src_raw = str(args.get("core_from") or "")
            dst_raw = str(args.get("core_to") or "")
            src = resolve_core_key(src_raw, cores) or src_raw
            dst = resolve_core_key(dst_raw, cores) or dst_raw
            if src and dst:
                self._on_open_pair_heatmap(src, dst)
            else:
                self._open_corridor_inspector("heatmap")
            return "Opened corridor inspector"
        if name == AI_TOOL_OPEN_STATS_SECTION:
            section = str(args.get("section") or args.get("section_id") or "").strip()
            sid = resolve_stats_section_id(section)
            self._ai_open_stats_section(sid or section)
            if sid:
                return f"Opened Statistics section “{stats_section_title(sid)}”"
            return (f"Opened Statistics (could not match section “{section}”)"
                    if section else "Opened Statistics")
        if name == AI_TOOL_ADD_ANNOTATION:
            ns = int(float(args["time"]))
            note = str(args.get("note") or "")
            self._jump_to_ns(ns)
            for ann in self._annotations:
                if int(ann.ns) == ns and ann.note == note:
                    return f"Annotation already at {ns}"
            self._add_annotation_with_note(
                ns, note, show_marks_panel=False, push_undo=False)
            return f"Annotated {ns}"
        if name == AI_TOOL_QUERY_RAW_METRIC:
            lo = hi = None
            panel = getattr(self, "_stats_panel", None)
            rng = panel._stats_range() if panel is not None and hasattr(panel, "_stats_range") else None
            if rng:
                lo, hi, _n = rng
            findings = ""
            try:
                findings = str((self._ai_build_context() or {}).get("findings_text") or "")
            except Exception:
                findings = ""
            return query_raw_metric(
                self._trace,
                str(args.get("task") or ""),
                str(args.get("metric") or ""),
                lo=lo,
                hi=hi,
                findings_text=findings,
            )
        if name == AI_TOOL_CLEAR_MARKS:
            return self._ai_clear_marks(str(args.get("what") or "all"))
        if name == AI_TOOL_RESET_VIEW:
            self._view.zoom_fit()
            self._ai_highlight_task("")
            return "Reset view to full trace"
        if name == AI_TOOL_SEARCH_TIMELINE:
            return search_timeline_hits(
                self._trace,
                str(args.get("query") or ""),
                str(args.get("mode") or "contains"),
                annotations=list(self._annotations or []),
            )
        if name == AI_TOOL_TRIGGER_COMPARE:
            return self._ai_trigger_compare(
                str(args.get("tab_a") or ""),
                str(args.get("tab_b") or ""),
            )
        if name == AI_TOOL_INVESTIGATE:
            findings: list = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return investigate_finding(
                findings,
                str(args.get("finding_id") or ""),
                depth=int(args.get("depth") or 2),
                current=self._ai_current_investigation(),
            )
        if name == AI_TOOL_DETECT_ANOMALIES:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return detect_anomalies_finding(
                findings, limit=int(args.get("limit") or 10),
            )
        if name == AI_TOOL_CORRELATE_EVENTS:
            panel = getattr(self, "_stats_panel", None)
            rng = panel._stats_range() if panel is not None and hasattr(panel, "_stats_range") else None
            lo, hi = rng[:2] if rng else (None, None)
            return correlate_task_events(
                self._trace,
                str(args.get("task") or ""),
                around_time=args.get("around_time"),
                window=float(args.get("window") or 0),
                lo=lo,
                hi=hi,
                annotations=list(self._annotations or []),
            )
        if name == AI_TOOL_FIND_CRITICAL_PATH:
            panel = getattr(self, "_stats_panel", None)
            rng = panel._stats_range() if panel is not None and hasattr(panel, "_stats_range") else None
            lo, hi = rng[:2] if rng else (None, None)
            return find_critical_path_task(
                self._trace,
                str(args.get("task") or ""),
                timestamp=args.get("timestamp"),
                window=float(args.get("window") or 2000.0),
                lo=lo,
                hi=hi,
                annotations=list(self._annotations or []),
            )
        if name == AI_TOOL_COMPARE_PERFORMANCE:
            payload = self._ai_compare_performance(
                str(args.get("tab_a") or ""),
                str(args.get("tab_b") or ""),
            )
            self._last_ai_compare = payload
            return payload
        if name == AI_TOOL_GENERATE_REPORT:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return generate_report_finding(
                findings,
                report_type=str(args.get("report_type") or "performance"),
                finding_id=str(args.get("finding_id") or ""),
            )
        if name == AI_TOOL_CHECK_BUDGET:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            panel = getattr(self, "_stats_panel", None)
            rng = panel._stats_range() if panel is not None and hasattr(panel, "_stats_range") else None
            lo, hi = rng[:2] if rng else (None, None)
            return check_budget_finding(
                args.get("tasks"),
                args.get("budgets"),
                findings=findings,
                trace=self._trace,
                lo=lo,
                hi=hi,
            )
        if name == AI_TOOL_OPTIMIZE:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return optimize_finding(
                findings, limit=int(args.get("limit") or 5),
            )
        if name == AI_TOOL_REGRESSION_EXPLAIN:
            return self._ai_regression_explain(
                str(args.get("tab_a") or ""),
                str(args.get("tab_b") or ""),
            )
        if name == AI_TOOL_BOOKMARK_FINDING:
            ns = int(float(args["time"]))
            note = format_bookmark_label(
                str(args.get("kind") or "evidence"),
                str(args.get("note") or ""),
            )
            self._jump_to_ns(ns)
            for ann in self._annotations:
                if int(ann.ns) == ns and ann.note == note:
                    return f"Annotation already at {ns}"
            self._add_annotation_with_note(
                ns, note, show_marks_panel=False, push_undo=False)
            return f"Bookmarked {ns}: {note}"
        if name == AI_TOOL_INVESTIGATION_REPLAY:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return investigation_replay_finding(
                findings,
                str(args.get("finding_id") or ""),
                conclusion=str(args.get("conclusion") or ""),
                tools_run=list(args.get("tools_run") or []),
                evidence_times=list(args.get("evidence_times") or []),
            )
        if name == AI_TOOL_WHAT_IF:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            task = str(args.get("task") or "").strip()
            change = str(args.get("change") or "")
            if not task:
                # Bundle-safe: fall back to the monolith's already-defined globals.
                try:
                    from .ai_investigation import parse_what_if_change
                except ImportError:
                    parse_what_if_change = globals().get("parse_what_if_change")
                if parse_what_if_change is not None:
                    task = str(parse_what_if_change(change).get("task") or "").strip()
            lo = hi = None
            panel = getattr(self, "_stats_panel", None)
            rng = panel._stats_range() if panel is not None and hasattr(panel, "_stats_range") else None
            if rng:
                lo, hi, _n = rng
            findings_text = ""
            try:
                findings_text = str((self._ai_build_context() or {}).get("findings_text") or "")
            except Exception:
                findings_text = ""
            sim_in = gather_simulation_inputs(
                self._trace, task, lo=lo, hi=hi, findings_text=findings_text,
            )
            return what_if_estimate(
                change,
                task=sim_in.get("task") or task,
                findings=findings,
                slices=sim_in.get("slices"),
                migrations=sim_in.get("migrations"),
                blocking_gaps=sim_in.get("blocking_gaps"),
                core_utils=sim_in.get("core_utils"),
            )
        if name == AI_TOOL_OPTIMIZE_EXPERIMENT:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            task = str(args.get("task") or "").strip()
            if not task:
                # Bundle-safe: fall back to the monolith's already-defined globals.
                try:
                    from .ai_investigation import detect_anomalies, _guess_task_name
                except ImportError:
                    detect_anomalies = globals().get("detect_anomalies")
                    _guess_task_name = globals().get("_guess_task_name")
                if detect_anomalies is not None:
                    for a in (detect_anomalies(findings, limit=3).get("anomalies") or []):
                        guessed = _guess_task_name(str(a.get("text") or "")) if _guess_task_name else ""
                        task = str(a.get("task") or guessed or "").strip()
                        if task:
                            break
            lo = hi = None
            panel = getattr(self, "_stats_panel", None)
            rng = panel._stats_range() if panel is not None and hasattr(panel, "_stats_range") else None
            if rng:
                lo, hi, _n = rng
            findings_text = ""
            try:
                findings_text = str((self._ai_build_context() or {}).get("findings_text") or "")
            except Exception:
                findings_text = ""
            sim_in = gather_simulation_inputs(
                self._trace, task, lo=lo, hi=hi, findings_text=findings_text,
            )
            return optimize_experiment_finding(
                task=sim_in.get("task") or task,
                findings=findings,
                slices=sim_in.get("slices"),
                migrations=sim_in.get("migrations"),
                blocking_gaps=sim_in.get("blocking_gaps"),
                core_utils=sim_in.get("core_utils"),
                limit=int(args.get("limit") or 5),
            )
        if name == AI_TOOL_ANALYZE_TRACES:
            return self._ai_analyze_traces()
        if name == AI_TOOL_BASELINE_SCORE:
            task = str(args.get("task") or "").strip()
            profile = args.get("baseline")
            if not isinstance(profile, dict):
                profile = self._ai_load_baseline_profile()
            snapshot = args.get("snapshot")
            if not isinstance(snapshot, dict):
                snapshot = self._ai_current_task_metrics_snapshot(task)
            return baseline_score_finding(snapshot, profile=profile, task=task)
        if name == AI_TOOL_RECOMMEND_EXPERIMENTS:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return recommend_experiments_finding(
                findings,
                finding_id=str(args.get("finding_id") or ""),
                task=str(args.get("task") or ""),
                limit=int(args.get("limit") or 5),
            )
        if name == AI_TOOL_DETECT_PRIORITY_INVERSION:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            lo = hi = None
            panel = getattr(self, "_stats_panel", None)
            rng = panel._stats_range() if panel is not None and hasattr(panel, "_stats_range") else None
            if rng:
                lo, hi, _n = rng
            return detect_priority_inversion_host(
                self._trace,
                findings,
                task=str(args.get("task") or ""),
                window=args.get("window"),
                lo=lo,
                hi=hi,
            )
        if name == AI_TOOL_FIND_RELATED_FINDINGS:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return find_related_findings_finding(
                findings,
                finding_id=str(args.get("finding_id") or ""),
                task=str(args.get("task") or ""),
                metric=str(args.get("metric") or ""),
                window=args.get("window"),
                limit=int(args.get("limit") or 10),
                time_scale=self._trace.time_scale or "ns",
            )
        if name == AI_TOOL_COMPARE_TASKS:
            lo = hi = None
            panel = getattr(self, "_stats_panel", None)
            rng = panel._stats_range() if panel is not None and hasattr(panel, "_stats_range") else None
            if rng:
                lo, hi, _n = rng
            findings_text = ""
            try:
                findings_text = str((self._ai_build_context() or {}).get("findings_text") or "")
            except Exception:
                findings_text = ""
            return compare_tasks_host(
                self._trace,
                str(args.get("task_a") or ""),
                str(args.get("task_b") or ""),
                metrics=args.get("metrics"),
                lo=lo,
                hi=hi,
                findings_text=findings_text,
            )
        if name == AI_TOOL_EXPLAIN_FINDING:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return explain_finding_tool(
                findings,
                str(args.get("finding_id") or ""),
                level=str(args.get("level") or "technical"),
                current=self._ai_current_investigation(),
            )
        if name == AI_TOOL_INTERPRET_QUERY:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            lo = hi = None
            view = getattr(self, "_view", None)
            times = []
            if view is not None and hasattr(view, "_scene"):
                times = list(view._scene.cursor_times() or [])
            if len(times) >= 2:
                lo, hi = min(times), max(times)
            return interpret_query_tool(
                str(args.get("question") or ""),
                findings,
                cursor_lo=lo,
                cursor_hi=hi,
            )
        if name == AI_TOOL_VALIDATE_EXPERIMENT:
            actual = args.get("actual") or {}
            if not actual:
                actual = experiment_percents_from_compare(
                    getattr(self, "_last_ai_compare", None)
                )
            return validate_experiment_tool(
                args.get("expected") or {},
                actual,
            )
        if name == AI_TOOL_MANAGE_HYPOTHESES:
            findings = []
            try:
                panel = getattr(self, "_stats_panel", None)
                if panel is not None and hasattr(panel, "build_analysis_findings"):
                    findings, _scope = panel.build_analysis_findings()
            except Exception:
                findings = []
            return manage_hypotheses_tool(
                findings,
                str(args.get("hypothesis_id") or ""),
                str(args.get("status") or ""),
                reason=str(args.get("reason") or ""),
                finding_id=str(args.get("finding_id") or ""),
                current=self._ai_current_hypotheses(),
            )
        findings = []
        try:
            panel = getattr(self, "_stats_panel", None)
            if panel is not None and hasattr(panel, "build_analysis_findings"):
                findings, _scope = panel.build_analysis_findings()
        except Exception:
            findings = []
        if name == AI_TOOL_PLAN_INVESTIGATION:
            return plan_investigation_tool(
                findings,
                question=str(args.get("question") or ""),
                finding_id=str(args.get("finding_id") or ""),
            )
        if name == AI_TOOL_SUGGEST_SCOPE:
            lo = hi = None
            view = getattr(self, "_view", None)
            times = []
            if view is not None and hasattr(view, "_scene"):
                times = list(view._scene.cursor_times() or [])
            if len(times) >= 2:
                lo, hi = min(times), max(times)
            return suggest_scope_tool(
                str(args.get("question") or ""),
                findings,
                cursor_lo=lo,
                cursor_hi=hi,
            )
        if name == AI_TOOL_DETECT_CONTRADICTIONS:
            return detect_contradictions_tool(
                findings,
                hypothesis=str(args.get("hypothesis") or ""),
                metrics=args.get("metrics") if isinstance(args.get("metrics"), dict) else {},
            )
        if name == AI_TOOL_ASSESS_EVIDENCE_SUFFICIENCY:
            return assess_evidence_sufficiency_tool(
                findings, tools_run=args.get("tools_run") or [])
        if name == AI_TOOL_CLUSTER_FINDINGS:
            return cluster_findings_tool(findings)
        if name == AI_TOOL_GENERATE_FINGERPRINT:
            return generate_fingerprint_tool(findings)
        if name == AI_TOOL_FIND_SIMILAR_INVESTIGATIONS:
            from .ai_planner import load_experiment_outcomes
            load_experiment_outcomes(
                self._settings.get("ai", "experiment_outcomes", ""))
            return find_similar_investigations_tool(
                findings, limit=int(args.get("limit") or 5))
        if name == AI_TOOL_REGRESSION_LOCALIZE:
            norm = normalize_compare_payload(getattr(self, "_last_ai_compare", None))
            return regression_localize_tool(
                norm.get("candidate_b") or {},
                norm.get("baseline_a") or {},
                findings=findings,
                label_a=str(args.get("label_a") or norm.get("label_a") or "A"),
                label_b=str(args.get("label_b") or norm.get("label_b") or "B"),
            )
        if name == AI_TOOL_BUILD_CAUSAL_CHAIN:
            return build_causal_chain_tool(findings)
        if name == AI_TOOL_GENERATE_EXPERIMENT_PLAN:
            return generate_experiment_plan_tool(
                findings,
                task=str(args.get("task") or ""),
                limit=int(args.get("limit") or 3),
            )
        if name == AI_TOOL_RECORD_EXPERIMENT_OUTCOME:
            from .ai_planner import experiment_outcomes, load_experiment_outcomes
            load_experiment_outcomes(
                self._settings.get("ai", "experiment_outcomes", ""))
            payload = record_experiment_outcome_tool(
                change=str(args.get("change") or ""),
                predicted=str(args.get("predicted") or ""),
                actual=str(args.get("actual") or ""),
                quality=str(args.get("quality") or ""),
                findings=findings,
            )
            try:
                self._settings.set(
                    "ai", "experiment_outcomes",
                    json.dumps(experiment_outcomes(), ensure_ascii=True),
                    flush=False,
                )
            except Exception:
                pass
            return payload
        if name == AI_TOOL_SCORE_INVESTIGATION:
            elapsed = args.get("elapsed_s")
            try:
                elapsed = float(elapsed) if elapsed not in (None, "") else None
            except (TypeError, ValueError):
                elapsed = None
            return score_investigation_metrics_tool(
                findings,
                tools_run=args.get("tools_run") or [],
                elapsed_s=elapsed,
                conclusion=str(args.get("conclusion") or ""),
                confidence=str(args.get("confidence") or ""),
            )
        if name == AI_TOOL_ANALYZE_TEMPORAL_CAUSALITY:
            return analyze_temporal_causality_tool(
                findings, task=str(args.get("task") or ""))
        if name == AI_TOOL_BUILD_TASK_DEPENDENCY_GRAPH:
            lo = hi = None
            view = getattr(self, "_view", None)
            times = []
            if view is not None and hasattr(view, "_scene"):
                times = list(view._scene.cursor_times() or [])
            if len(times) >= 2:
                lo, hi = min(times), max(times)
            ctx = dependency_trace_context(self._trace, lo, hi)
            return build_task_dependency_graph_tool(
                findings,
                task=str(args.get("task") or ""),
                sync_holds=ctx.get("sync_holds") or [],
                preemptions=ctx.get("preemptions") or [],
                migrations=ctx.get("migrations") or [],
                priority_episodes=ctx.get("priority_episodes") or [],
            )
        if name == AI_TOOL_DECOMPOSE_RESPONSE_TIME:
            return decompose_response_time_tool(
                findings, task=str(args.get("task") or ""))
        if name == AI_TOOL_RANK_ROOT_CAUSES:
            hyps = args.get("hypotheses") if isinstance(
                args.get("hypotheses"), list) else []
            return rank_root_causes_tool(findings, hypotheses=hyps)
        if name == AI_TOOL_VERIFY_CLAIM:
            lo = hi = None
            view = getattr(self, "_view", None)
            times = []
            if view is not None and hasattr(view, "_scene"):
                times = list(view._scene.cursor_times() or [])
            if len(times) >= 2:
                lo, hi = min(times), max(times)
            return verify_claim_tool(
                str(args.get("claim") or ""),
                claim_type=str(args.get("claim_type") or "causal"),
                subject=str(args.get("subject") or ""),
                object=str(args.get("object") or ""),
                evidence=args.get("evidence") or [],
                findings=findings,
                cursor_lo=lo,
                cursor_hi=hi,
            )
        if name == AI_TOOL_CHALLENGE_CONCLUSION:
            return challenge_conclusion_tool(
                str(args.get("conclusion") or ""), findings=findings)
        if name == AI_TOOL_INVESTIGATION_MEMORY:
            from .ai_causal import set_investigation_memory, investigation_memory_store
            raw = self._settings.get("ai", "investigation_memory", "")
            hist = []
            if raw:
                try:
                    hist = json.loads(raw)
                except (TypeError, ValueError):
                    hist = []
            if isinstance(hist, list):
                set_investigation_memory(hist)
            payload = investigation_memory_tool(
                str(args.get("action") or "recall"),
                record=args.get("record") if isinstance(
                    args.get("record"), dict) else None,
                findings=findings,
                limit=int(args.get("limit") or 5),
            )
            try:
                self._settings.set(
                    "ai", "investigation_memory",
                    json.dumps(investigation_memory_store(), ensure_ascii=True),
                    flush=False,
                )
            except Exception:
                pass
            return payload
        if name == AI_TOOL_CLUSTER_INCIDENTS:
            return cluster_incidents_tool(
                findings, window_ns=float(args.get("window_ns") or 1e6),
                time_scale=self._trace.time_scale or "ns")
        if name == AI_TOOL_CLOSE_INVESTIGATION:
            return close_investigation_tool(
                str(args.get("conclusion") or ""),
                findings=findings,
                confidence=str(args.get("confidence") or ""),
            )
        if name == AI_TOOL_ANALYZE_DISTRIBUTION:
            lo = hi = None
            view = getattr(self, "_view", None)
            times = []
            if view is not None and hasattr(view, "_scene"):
                times = list(view._scene.cursor_times() or [])
            if len(times) >= 2:
                lo, hi = min(times), max(times)
            values = list(args.get("values") or [])
            metric = str(args.get("metric") or "")
            task = str(args.get("task") or "")
            source = ""
            truncated = False
            if not values:
                ctx = distribution_trace_context(
                    self._trace, task, metric, lo, hi)
                if ctx.get("error"):
                    return tool_result_payload(False, str(ctx.get("error")))
                harvested = list(ctx.get("values") or [])
                if harvested:
                    values = harvested
                    metric = str(ctx.get("metric") or metric)
                    source = "btf"
                    truncated = bool(ctx.get("truncated"))
                    if not task:
                        task = str(ctx.get("task") or "")
            return analyze_distribution_tool(
                values,
                findings=findings,
                metric=metric,
                source=source,
                task=task,
                truncated=truncated,
            )
        if name == AI_TOOL_ANALYZE_PERIODICITY:
            lo = hi = None
            view = getattr(self, "_view", None)
            times = []
            if view is not None and hasattr(view, "_scene"):
                times = list(view._scene.cursor_times() or [])
            if len(times) >= 2:
                lo, hi = min(times), max(times)
            ctx = periodicity_trace_context(
                self._trace, str(args.get("task") or ""))
            return analyze_periodicity_tool(
                args.get("times") or [],
                findings=findings,
                expected=args.get("expected"),
                source=str(args.get("source") or "auto"),
                durations=args.get("durations") or [],
                tick_times=ctx.get("tick_times") or [],
                sti_events=ctx.get("sti_events") or [],
                release_times=ctx.get("release_times") or [],
                lo=lo,
                hi=hi,
                task=str(ctx.get("task") or ""),
            )
        if name == AI_TOOL_SUMMARIZE_INVESTIGATION_CONTEXT:
            return summarize_investigation_context_tool(
                findings,
                tools_run=args.get("tools_run") or [],
                conclusion=str(args.get("conclusion") or ""),
            )
        raise RuntimeError(f"unknown tool {name}")

    def _ai_load_baseline_profile(self) -> Dict[str, Any]:
        """Historical per-task baseline profile (``[ai] baseline_profile`` JSON)."""
        raw = self._settings.get("ai", "baseline_profile", "")
        if not raw:
            return {}
        try:
            data = json.loads(raw)
        except (TypeError, ValueError):
            return {}
        return upgrade_baseline_profile(data) if isinstance(data, dict) else {}

    def _ai_save_baseline_profile(self, profile: Dict[str, Any]) -> None:
        try:
            self._settings.set(
                "ai", "baseline_profile",
                json.dumps(profile, ensure_ascii=True), flush=False,
            )
        except Exception:
            pass

    def _ai_current_task_metrics_snapshot(
        self, task_filter: str = "", *, trace: Any = None,
    ) -> Dict[str, Any]:
        """Lightweight {task: {wcet_us, blocking_us, migrations}} snapshot.

        Used by ``baseline_score`` when the model does not supply its own
        ``snapshot`` argument; also used to update the stored baseline
        profile after analyze/compare runs.
        """
        tr = trace if trace is not None else self._trace
        tasks: Dict[str, Any] = {}
        if tr is None:
            return {"tasks": tasks}
        findings: list = []
        try:
            panel = getattr(self, "_stats_panel", None)
            if trace is not None and hasattr(panel, "_analysis_findings"):
                # Its own findings: another trace may be the one in front.
                findings, _scope = panel._analysis_findings(trace, None)
            elif panel is not None and hasattr(panel, "build_analysis_findings"):
                findings, _scope = panel.build_analysis_findings()
        except Exception:
            findings = []
        # query_raw_metric gives durations in the unit of the trace.
        us_per_unit = _to_ns(1, getattr(tr, "time_scale", "")) / 1000.0
        task_filter = str(task_filter or "").strip()
        if task_filter:
            task_names = [task_filter]
        else:
            seen: set = set()
            task_names = []
            for row in budget_task_rows_from_findings(findings):
                t = str(row.get("task") or "").strip()
                if t and t not in seen:
                    seen.add(t)
                    task_names.append(t)
        for t in task_names[:12]:
            metrics: Dict[str, Any] = {}
            label = t
            exec_res = query_raw_metric(tr, t, "execution")
            if exec_res.get("ok"):
                d = exec_res.get("data") or {}
                if d.get("max") is not None:
                    metrics["wcet_us"] = float(d["max"]) * us_per_unit
                label = _task_display_name(str(d.get("task") or label))
            block_res = query_raw_metric(tr, t, "blocking")
            if block_res.get("ok"):
                d = block_res.get("data") or {}
                if d.get("max") is not None:
                    metrics["blocking_us"] = float(d["max"]) * us_per_unit
            mig_res = query_raw_metric(tr, t, "migrations")
            if mig_res.get("ok"):
                d = mig_res.get("data") or {}
                if d.get("count") is not None:
                    metrics["migrations"] = float(d["count"])
            if metrics:
                tasks[label] = metrics
        return {"tasks": tasks}

    def _ai_update_baseline_from_trace(self, trace: Any) -> bool:
        """Merge *trace*'s current per-task metrics into the stored baseline.
        False when there was nothing to store."""
        try:
            snapshot = self._ai_current_task_metrics_snapshot(trace=trace)
            if not snapshot.get("tasks"):
                return False
            profile = update_baseline_profile(
                self._ai_load_baseline_profile(), snapshot,
            )
            self._ai_save_baseline_profile(profile)
            return True
        except Exception:
            return False

    def _remember_trace_compare(
        self,
        ta: Any,
        tb: Any,
        lo_a: Any,
        hi_a: Any,
        lo_b: Any,
        hi_b: Any,
        name_a: str = "A",
        name_b: str = "B",
    ) -> None:
        """Stash Trace Compare dialog deltas for validate_experiment.

        ``ta`` / ``tb`` are Trace A (Baseline A) and Trace B (Candidate B); the
        helper takes Baseline A first, Candidate B second.
        """
        snap_a = _trace_summary_snapshot(ta, lo_a, hi_a)
        snap_b = _trace_summary_snapshot(tb, lo_b, hi_b)
        self._last_ai_compare = compare_performance_tabs(
            snap_a, snap_b, label_a=str(name_a or "A"), label_b=str(name_b or "B"),
        )

    def _ai_compare_performance(self, tab_a: str, tab_b: str) -> dict:
        idx_a = self._ai_resolve_tab_ref(tab_a, 0)
        idx_b = self._ai_resolve_tab_ref(tab_b, 1)
        if idx_a == idx_b:
            raise RuntimeError("tab_a and tab_b must name different traces")
        tab_a_obj, tab_b_obj = self._tabs[idx_a], self._tabs[idx_b]
        tr_a, tr_b = tab_a_obj.trace, tab_b_obj.trace
        if tr_a is None or tr_b is None:
            raise RuntimeError("Both tabs must have a loaded trace")
        lo_a, hi_a = _cursor_range_for_tab(self, idx_a)
        lo_b, hi_b = _cursor_range_for_tab(self, idx_b)
        name_a = _trace_display_name(tab_a_obj.path) if tab_a_obj.path else f"Tab {idx_a + 1}"
        name_b = _trace_display_name(tab_b_obj.path) if tab_b_obj.path else f"Tab {idx_b + 1}"
        snap_a = _trace_summary_snapshot(tr_a, lo_a, hi_a)
        snap_b = _trace_summary_snapshot(tr_b, lo_b, hi_b)
        self._ai_update_baseline_from_trace(tr_a)
        self._ai_update_baseline_from_trace(tr_b)
        return compare_performance_tabs(
            snap_a, snap_b, label_a=name_a, label_b=name_b,
        )

    def _ai_regression_explain(self, tab_a: str, tab_b: str) -> dict:
        cmp_payload = self._ai_compare_performance(tab_a, tab_b)
        compare = dict(cmp_payload.get("data") or {})
        if "message" not in compare:
            compare["message"] = cmp_payload.get("message")
        if "failed" not in compare and "failed" in cmp_payload:
            compare["failed"] = cmp_payload.get("failed")
        # Those of the candidate, not of the trace in front.
        findings = []
        try:
            idx_b = self._ai_resolve_tab_ref(tab_b, 1)
            lo, hi = _cursor_range_for_tab(self, idx_b)
            rng = (lo, hi, 2) if lo is not None and hi is not None else None
            findings, _scope = self._stats_panel._analysis_findings(
                self._tabs[idx_b].trace, rng)
        except Exception:
            findings = []
        return regression_explain_from_compare(compare, findings=findings)

    def _ai_analyze_traces(self) -> dict:
        loaded = self._ai_list_loaded_tabs()
        if not loaded:
            raise RuntimeError("No loaded traces")
        snaps = []
        for tab_info in loaded:
            idx = int(tab_info["index"])
            tab = self._tabs[idx]
            tr = getattr(tab, "trace", None)
            if tr is None:
                continue
            lo, hi = _cursor_range_for_tab(self, idx)
            name = str(tab_info.get("name") or f"Tab {idx + 1}")
            snaps.append(snapshot_from_summary(
                _trace_summary_snapshot(tr, lo, hi) or {},
                name=name,
            ))
            self._ai_update_baseline_from_trace(tr)
        if not snaps:
            raise RuntimeError("No loaded traces")
        return analyze_traces_snapshots(snaps)

    def _ai_clear_marks(self, what: str) -> str:
        what = (what or "all").strip().lower()
        cleared: List[str] = []
        if what in ("cursors", "all", "everything"):
            self._view._scene.clear_cursors()
            self._view.cursors_changed.emit(self._view._scene.cursor_times())
            if hasattr(self, "_stats_panel"):
                self._stats_panel.set_cursor_times(
                    self._view._scene.cursor_times(), refresh_stats=True)
            cleared.append("cursors")
        if what in ("annotations", "all", "everything"):
            self._annotations.clear()
            self._rebuild_annotation_list()
            cleared.append("annotations")
        if what in ("bookmarks", "everything"):
            self._bookmarks.clear()
            self._rebuild_bookmark_list()
            cleared.append("bookmarks")
        if what in ("measurements", "everything"):
            self._measurements.clear()
            self._rebuild_marks_list()
            cleared.append("measurements")
        self._save_current_trace_state()
        return "Cleared " + (", ".join(cleared) if cleared else what)

    def _ai_resolve_tab_ref(self, ref: str, default: int) -> int:
        loaded = self._ai_list_loaded_tabs()
        if len(loaded) < 2:
            raise RuntimeError("Open at least two trace tabs to compare")
        token = str(ref or "").strip()
        if not token:
            if 0 <= default < len(self._tabs) and getattr(self._tabs[default], "trace", None):
                return default
            return loaded[min(default, len(loaded) - 1)]["index"]
        try:
            idx = int(token)
            if 0 <= idx < len(self._tabs) and getattr(self._tabs[idx], "trace", None):
                return idx
        except ValueError:
            pass
        want = token.lower()
        names = [(str(tab.get("name") or "").lower(), int(tab["index"])) for tab in loaded]
        # "trace.btf" is also a part of "new_trace.btf".
        for name, idx in names:
            if want == name:
                return idx
        for name, idx in names:
            if want in name:
                return idx
        raise RuntimeError(f"No loaded tab matching {token!r}")

    def _ai_show_trace_compare(self, idx_a: int, idx_b: int) -> None:
        old = getattr(self, "_ai_compare_dlg", None)
        if old is not None:
            try:
                old.close()
                old.deleteLater()
            except Exception:
                pass
        self._ai_compare_dlg = None
        dlg = _TraceCompareDialog(
            self, parent=self, idx_a=idx_a, idx_b=idx_b,
            ai_enabled=self._ai_feature_enabled(),
            on_query_ai=self._query_compare_with_ai,
            on_validate_experiment=self._validate_compare_with_ai,
            on_compare=self._remember_trace_compare,
        )
        dlg.setModal(False)
        self._ai_compare_dlg = dlg
        dlg.show()
        dlg.raise_()
        dlg.activateWindow()

    def _ai_trigger_compare(self, tab_a: str, tab_b: str) -> dict:
        idx_a = self._ai_resolve_tab_ref(tab_a, 0)
        idx_b = self._ai_resolve_tab_ref(tab_b, 1)
        if idx_a == idx_b:
            raise RuntimeError("tab_a and tab_b must name different traces")
        ctx = self._ai_build_compare_context(idx_a, idx_b)
        try:
            self._ai_show_trace_compare(idx_a, idx_b)
        except Exception:
            pass
        return tool_result_payload(
            True,
            str(ctx.get("scope") or "Trace Compare"),
            data={"csv": str(ctx.get("findings_text") or "")},
        )

    def _on_export_btf_slice(self, *, anonymize: bool = False) -> None:
        if self._trace is None:
            return
        times = sorted(int(t) for t in self._view._scene.cursor_times())
        if len(times) < 2:
            QMessageBox.information(
                self, "Save selection as BTF",
                "Place at least two cursors (C1–Cn) to export that time range.")
            return
        lo, hi = times[0], times[-1]
        if lo >= hi:
            QMessageBox.information(
                self, "Save selection as BTF",
                "Earliest and latest cursors must differ.")
            return
        default_name = "selection.btf"
        src = str(getattr(self._active_tab, "path", "") or self._current_file or "")
        if src:
            base = os.path.basename(src.split("#", 1)[0])
            stem = base.split(".btf", 1)[0] or "selection"
            default_name = f"{stem}_{lo}-{hi}.btf"
        path, _ = QFileDialog.getSaveFileName(
            self, "Save selection as BTF", default_name,
            "BTF files (*.btf *.btf.gz);;All files (*)",
        )
        if not path:
            return
        try:
            text, kept = "", 0
            if src:
                try:
                    text, kept = filter_btf_file_to_range(src, lo, hi, self._trace)
                except Exception:
                    text, kept = "", 0
            if not str(text).strip():
                text, kept = reconstruct_btf_slice(self._trace, lo, hi)
            if anonymize:
                amap = self._export_task_alias_map()
                if amap:
                    text = anonymize_btf_text(text, amap)
            write_btf_text(text, path)
        except Exception as exc:
            QMessageBox.critical(
                self, "Export Error", f"Could not save BTF slice:\n{exc}")
            return
        self.statusBar().showMessage(
            f"Saved {kept} event(s) {lo}–{hi} → {os.path.basename(path)}", 4000)

    def _ai_keep_undo(self, same_answer: bool) -> None:
        """Before an AI answer changes the window: remember it for Undo, once
        per answer and tab."""
        if not same_answer:
            self._ai_tool_undo = []
        tab = self._active_tab
        if tab is not None and all(u[0] is not tab for u in self._ai_tool_undo):
            self._ai_tool_undo.append((tab, self._ai_capture_gui_snapshot(), []))

    def _ai_tab_marks(self, tab: _TraceTab) -> dict:
        """The cursors and marks of *tab*, as in ``_ai_capture_gui_snapshot``."""
        return {
            "cursors": list(tab.view._scene.cursor_times()),
            "annotations": [(a.id, a.ns, a.note) for a in tab.annotations],
            "bookmarks": [(b.id, b.ns, b.label) for b in tab.bookmarks],
            "measurements": [(m.id, m.ns, m.end, m.label, m.row) for m in tab.measurements],
        }

    def _ai_undo_tools(self) -> None:
        """Put the window back as it was before the last answer that changed it,
        but keep the cursors and marks the user set since."""
        self._ai_stop_zoom_anim()
        undo, self._ai_tool_undo = self._ai_tool_undo, []
        for tab, snap, steps in reversed(undo):
            self._tab_widget.setCurrentIndex(self._tabs.index(tab))
            # Edit ▸ Undo brings back what was there until now.
            self._push_undo_snapshot()
            for key, now in self._ai_tab_marks(tab).items():
                snap[key] = take_back(now, [(b[key], a[key]) for b, a in steps])
            marks = snap["annotations"], snap["bookmarks"], snap["measurements"]
            for kind in marks:
                kind.sort(key=lambda m: m[1])
            snap["mark_next_id"] = max(
                snap["mark_next_id"], *(m[0] + 1 for kind in marks for m in kind), 1)
            self._ai_restore_gui_snapshot(snap)

    def _scope_ux_events(self) -> List[dict]:
        """The events in the scope of Statistics."""
        lo = hi = None
        panel = getattr(self, "_stats_panel", None)
        if panel is not None and getattr(panel, "_scope_to_cursors", False):
            times = list(getattr(panel, "_cursor_times", None) or [])
            if len(times) >= 2:
                lo, hi = min(times), max(times)
        return harvest_ux_events(self._trace, lo, hi)

    def _finding_events(self) -> List[dict]:
        """The events in the scope the listed findings were computed for.

        Not the scope of now: "Apply cursors" on one finding narrows it, and the
        next finding would no longer find its task there.
        """
        dlg = getattr(self, "_analysis_findings_dlg", None)
        return dlg._ux_events if dlg is not None else self._scope_ux_events()

    def _apply_finding_scope(self, finding: dict) -> bool:
        """Place C1–C2 on the recommended window for a selected Analysis finding."""
        if self._trace is None or not isinstance(finding, dict):
            return False
        scope = best_finding_scope(
            finding, self._finding_events(), self._trace.time_min, self._trace.time_max)
        if not scope:
            self.statusBar().showMessage("No cursor window for this finding", 5000)
            return False
        self._on_explore_range(scope)
        return True

    def _open_finding_statistics(self, finding: dict, section_id: str) -> None:
        """Step 1.2 — open the finding's Statistics section only.

        No AI Assistant required, and (unlike the old "Investigate" action) no
        Scope / Filter / Limit-to-cursors change. The recommended cursor window
        stays a suggestion the user applies explicitly via "Apply cursors".
        """
        self._focus_statistics_panel(force=True)
        panel = getattr(self, "_stats_panel", None)
        if panel is not None and hasattr(panel, "scroll_to_section"):
            QTimer.singleShot(0, lambda: panel.scroll_to_section(section_id))

    def _investigate_compare_side(
        self,
        tab_index: int,
        *,
        section_id: str = "response",
        task: str = "",
        section_label: str = "",
        tab_name: str = "",
    ) -> None:
        """Compare Investigate: switch tab, open Statistics section, optional highlight."""
        tabs = getattr(self, "_tabs", None) or []
        if not (0 <= int(tab_index) < len(tabs)):
            return
        tab_widget = getattr(self, "_tab_widget", None)
        if tab_widget is not None and hasattr(tab_widget, "setCurrentIndex"):
            tab_widget.setCurrentIndex(int(tab_index))
        sid = str(section_id or "response").strip() or "response"
        self._focus_statistics_panel(force=True)
        panel = getattr(self, "_stats_panel", None)
        if panel is not None and hasattr(panel, "scroll_to_section"):
            QTimer.singleShot(0, lambda s=sid: panel.scroll_to_section(s))
        task_name = str(task or "").strip()
        if task_name:
            QTimer.singleShot(0, lambda t=task_name: self._ai_highlight_task(t))
        label = str(section_label or "").strip() or sid
        name = str(tab_name or "").strip() or "trace"
        self.statusBar().showMessage(f"Opened {label} on {name}", 4000)

    def _show_finding_evidence(self, finding: dict) -> None:
        """Step-2 Show Evidence — Timeline jump without changing Scope/Filters."""
        if self._trace is None or not isinstance(finding, dict):
            return
        panel = getattr(self, "_stats_panel", None)
        target = resolve_finding_evidence(
            finding, self._finding_events(), self._trace.time_min, self._trace.time_max)
        if not target.get("ok"):
            self.statusBar().showMessage(
                target.get("reason") or "No Timeline Evidence for this finding",
                5000)
            return
        ns = int(target["ns"])
        # Navigation only (Step 1.3): never change Scope / Filters / Limit.
        # Only drop an Evidence marker in a free cursor slot when the current
        # cursors are NOT limiting Statistics — otherwise a new cursor would
        # silently widen/alter the measured Scope.
        view = getattr(self, "_view", None)
        if view is not None:
            scene = getattr(view, "_scene", None)
            scope_limiting = (
                panel is not None
                and getattr(panel, "_scope_to_cursors", False)
                and len(list(getattr(panel, "_cursor_times", None) or [])) >= 2
            )
            if scene is not None and hasattr(scene, "add_cursor") and not scope_limiting:
                existing = list(scene.cursor_times()) if hasattr(scene, "cursor_times") else []
                near = any(abs(int(t) - ns) <= 1 for t in existing)
                max_c = max(2, int(getattr(self, "_max_cursors_val", 4) or 4))
                if not near and len(existing) < max_c:
                    try:
                        scene.add_cursor(ns)
                        if hasattr(view, "cursors_changed"):
                            view.cursors_changed.emit(scene.cursor_times())
                    except Exception:
                        pass
            self._jump_to_ns(ns)
        task = str(target.get("task") or finding.get("task") or "").strip()
        mk = str(target.get("mk") or "").strip()
        if mk or task:
            self._ai_highlight_task(mk or task)
        note = str(target.get("note") or "Evidence")
        multi = " (one of several)" if target.get("multi") else ""
        self.statusBar().showMessage(
            f"Evidence{multi}: {note} @ "
            f"{_format_time(ns, self._trace.time_scale, decimals=self._time_decimals_val)}"
            " — Scope/Filters unchanged",
            6000)
        self._record_evidence_jump({
            "time": ns,
            "task": mk or task,
            "source_metric": str(finding.get("title") or "Finding"),
        })

    def _palette_load_recent(self) -> List[str]:
        raw = self._settings.get("palette", "recent_json", "[]")
        try:
            data = json.loads(raw or "[]")
        except (TypeError, ValueError, json.JSONDecodeError):
            return []
        if not isinstance(data, list):
            return []
        out: List[str] = []
        for x in data:
            s = str(x or "")
            if s and s not in out:
                out.append(s)
            if len(out) >= COMMAND_PALETTE_RECENT_MAX:
                break
        return out

    def _palette_load_frequent(self) -> Dict[str, int]:
        raw = self._settings.get("palette", "frequent_json", "{}")
        try:
            data = json.loads(raw or "{}")
        except (TypeError, ValueError, json.JSONDecodeError):
            return {}
        if not isinstance(data, dict):
            return {}
        out: Dict[str, int] = {}
        for k, v in data.items():
            try:
                out[str(k)] = int(v)
            except (TypeError, ValueError):
                continue
        return out

    def _palette_bump_usage(self, action_id: str) -> None:
        aid = str(action_id or "")
        if not aid:
            return
        recent = [aid] + [x for x in self._palette_load_recent() if x != aid]
        recent = recent[:COMMAND_PALETTE_RECENT_MAX]
        freq = self._palette_load_frequent()
        freq[aid] = int(freq.get(aid, 0) or 0) + 1
        self._settings.set_many("palette", {
            "recent_json": json.dumps(recent, ensure_ascii=True),
            "frequent_json": json.dumps(freq, ensure_ascii=True),
        })

    def _palette_is_available(self, action_id: str) -> Tuple[bool, str]:
        aid = str(action_id or "")
        if aid.startswith("stats-section:"):
            if self._trace is None:
                return False, "Open a trace first"
            return True, ""
        meta = COMMAND_PALETTE_META.get(aid) or {}
        req = str(meta.get("requires") or "none")
        disabled = str(meta.get("disabled") or "Unavailable")
        if req in ("", "none"):
            return True, ""
        if req == "trace":
            if self._trace is None:
                return False, disabled or "Open a trace first"
            return True, ""
        if req == "two_traces":
            if len(self._tabs) < 2:
                return False, disabled or "Open at least two traces"
            return True, ""
        if req == "cursors2":
            if not self._has_cursor_range():
                return False, disabled or "Place at least two cursors (C1–Cn)"
            return True, ""
        return True, ""

    def _open_command_palette(self) -> None:
        dlg = _CommandPaletteDialog(
            self,
            recent=self._palette_load_recent(),
            frequent=self._palette_load_frequent(),
            is_available=self._palette_is_available,
        )
        if dlg.exec() != QDialog.DialogCode.Accepted:
            return
        self._run_command_palette_action(dlg.chosen)

    def _run_command_palette_action(self, action_id: str) -> None:
        aid = str(action_id or "")
        if not aid:
            return
        ok, reason = self._palette_is_available(aid)
        if not ok:
            self.statusBar().showMessage(reason or "Unavailable", 4000)
            return
        self._palette_bump_usage(aid)
        if aid == "analysis":
            self._open_analysis_findings()
        elif aid == "notebook":
            self._open_investigation_notebook()
        elif aid == "statistics":
            self._focus_statistics_panel(force=True)
        elif aid == "find":
            self._focus_find()
        elif aid == "marks":
            self._focus_panel_tab(_PANEL_TAB_MARKS)
        elif aid == "ai":
            self._focus_ai_panel()
        elif aid == "compare":
            self._open_trace_compare()
        elif aid == "heatmap":
            self._open_migration_heatmap()
        elif aid == "focus":
            self._toggle_focus_mode()
        elif aid == "settings":
            self._open_settings()
        elif aid == "limit-scope":
            panel = getattr(self, "_stats_panel", None)
            cb = getattr(panel, "_scope_cb", None)
            if cb is not None:
                cb.setChecked(True)
        elif aid == "fit":
            view = getattr(self, "_view", None)
            if view is not None and hasattr(view, "zoom_fit"):
                view.zoom_fit()
        elif str(aid).startswith("preset-"):
            self._apply_workspace_preset(aid)
        elif aid.startswith("stats-section:"):
            sid = aid[len("stats-section:"):].strip()
            self._focus_statistics_panel(force=True)
            panel = getattr(self, "_stats_panel", None)
            if panel is not None and hasattr(panel, "scroll_to_section"):
                QTimer.singleShot(0, lambda s=sid: panel.scroll_to_section(s))

    def _apply_workspace_preset(self, preset_id: str) -> None:
        panel = getattr(self, "_stats_panel", None)
        if panel is not None:
            panel.set_section_collapsed_map(
                workspace_preset_collapsed(preset_id), emit=True)
        self._focus_statistics_panel(force=True)

    def _refresh_task_inspector(self) -> None:
        if not hasattr(self, "_status_inspect"):
            return
        sc = getattr(getattr(self, "_view", None), "_scene", None)
        task = getattr(sc, "_locked_task", None) or ""
        qs = collect_trace_quality_warnings(self._trace) if self._trace is not None else []
        self._status_inspect.setText(task_inspector_line(task, qs))

    def _refresh_finding_overlays(self) -> None:
        view = getattr(self, "_view", None)
        scene = getattr(view, "_scene", None) if view is not None else None
        panel = getattr(self, "_stats_panel", None)
        if scene is None:
            return
        if not getattr(self, "_show_incident_overlay", False):
            scene.set_finding_overlays([])
            return
        # Letting go of a dragged cursor rebuilds Statistics once more.
        dragging = self._view._dragging_cursor_idx >= 0
        if panel is not None and panel._trace is scene._trace and not dragging:
            scene.set_finding_overlays(panel.incident_times())

    # -- Investigation notebook -----------------------------------------
    def _notebook_cursor_range(self):
        if self._trace is None or not self._has_cursor_range():
            return None
        try:
            times = sorted(int(t) for t in self._view._scene.cursor_times())
            return times[0], times[-1]
        except (AttributeError, TypeError, ValueError):
            return None

    def _current_investigation(self):
        tab = self._active_tab
        return getattr(tab, "_investigation", None) if tab is not None else None

    def _ensure_investigation(self):
        tab = self._active_tab
        if tab is None or self._trace is None:
            return None
        if tab._investigation is None:
            ident = trace_identity(self._trace, os.path.basename(tab.path or ""))
            rng = self._notebook_cursor_range()
            inv = new_investigation(
                title=os.path.basename(tab.path or "") or "Investigation",
                trace_identity=ident,
                analysis_range={"start": rng[0], "end": rng[1]} if rng else None,
            )
            tab._investigation = inv
            tab._notebook_history = push_notebook_state(empty_notebook_history(), inv)
            self._stats_panel._export_investigation = inv
        return tab._investigation

    def _on_investigation_changed(self, inv: dict, tab=None) -> None:
        """*tab* is the trace the notebook was opened for (default: in front)."""
        tab = tab or self._active_tab
        if tab is not None:
            tab._investigation = inv
        if self._stats_panel is not None and tab is self._active_tab:
            self._stats_panel._export_investigation = inv

    def _notebook_follow_tab(self) -> None:
        """An open notebook shows the trace in front, like the web app."""
        tab = self._active_tab
        inv = getattr(tab, "_investigation", None)
        if self._stats_panel is not None:
            self._stats_panel._export_investigation = inv
        if self._notebook_collab_tab is not None and self._notebook_collab_tab is not tab:
            # An answer still on its way belongs to the trace that was left,
            # whether or not its notebook is still open.
            self._notebook_collab_tab = None
            panel = getattr(self, "_ai_panel", None)
            if panel is not None and hasattr(panel, "set_notebook_collab"):
                panel.set_notebook_collab(None)
        dlg = getattr(self, "_notebook_dlg", None)
        wanted = getattr(self, "_notebook_wanted", False)
        geometry = None
        if dlg is not None:
            if dlg.owner_tab is tab:
                self._sync_notebook_context()
                return
            geometry = dlg.geometry()
            dlg.close()
        # Comes back with the first trace that has a notebook.
        self._notebook_wanted = wanted
        if wanted and inv is not None:
            self._open_investigation_notebook()
            if geometry is not None and self._notebook_dlg is not None:
                self._notebook_dlg.setGeometry(geometry)

    def _sync_notebook_context(self) -> None:
        """Tell an open notebook what changed around it: it does not block the
        timeline, Statistics or Settings."""
        dlg = getattr(self, "_notebook_dlg", None)
        panel = getattr(self, "_stats_panel", None)
        if (dlg is None or panel is None or self._trace is None
                or dlg.owner_tab is not self._active_tab or panel._trace is not self._trace):
            return
        if self._view._dragging_cursor_idx >= 0:
            self._notebook_context_timer.start()  # again, until it is let go
            return
        try:
            dlg.set_context(
                findings=panel.build_analysis_findings()[0],
                cursor_range=self._notebook_cursor_range(),
                ai_enabled=self._ai_feature_enabled(),
                has_second_trace=sum(1 for t in self._tabs if getattr(t, "trace", None)) > 1)
        except RuntimeError:
            pass  # closed meanwhile

    def _open_investigation_notebook(self) -> None:
        if self._trace is None:
            self.statusBar().showMessage(
                "Open a trace before starting an investigation.", 3000)
            return
        self._ensure_investigation()
        tab = self._active_tab
        dlg = getattr(self, "_notebook_dlg", None)
        if dlg is not None:
            try:
                if dlg.isVisible():
                    self._sync_notebook_context()
                    dlg.raise_()
                    dlg.activateWindow()
                    return
            except RuntimeError:
                self._notebook_dlg = None
        findings = self._stats_panel.build_analysis_findings()[0]
        _n_traces = sum(1 for t in self._tabs if getattr(t, "trace", None))
        dlg = _InvestigationNotebookDialog(
            self,
            investigation=tab._investigation,
            history=tab._notebook_history,
            question_draft=tab._question_draft,
            findings=findings,
            cursor_range=self._notebook_cursor_range(),
            format_ns=lambda ns: _format_time(
                int(ns), self._trace.time_scale, decimals=self._time_decimals_val),
            trace=self._trace,
            trace_name=os.path.basename(tab.path or ""),
            ai_enabled=self._ai_feature_enabled(),
            has_second_trace=_n_traces > 1,
            ai_panel=getattr(self, "_ai_panel", None),
            filters=self._active_filter_summary_label(),
            ui_font_size=getattr(self, "_ui_font_size_val", UI_FONT_SIZE),
            on_change=lambda new, t=tab: self._on_investigation_changed(new, t),
            on_status=lambda msg: self.statusBar().showMessage(msg, 3000),
            on_ref_jump=self._notebook_jump_to_range,
            on_open_stats=self._ai_open_stats_section,
            on_evidence_package=self._notebook_evidence_package,
            on_collaborate=self._notebook_collaborate,
            on_restore_scope=self._notebook_restore_evidence_scope,
            on_undo_restore_scope=self._notebook_undo_scope_restore,
        )
        dlg.owner_tab = tab
        self._notebook_dlg = dlg
        self._notebook_wanted = True

        def _on_closed(*_a) -> None:
            if getattr(self, "_notebook_dlg", None) is dlg:
                self._notebook_wanted = False
                try:
                    tab._notebook_history = dlg.history()
                    tab._question_draft = dlg.question_draft()
                except RuntimeError:
                    pass
                self._notebook_dlg = None
            # The closed dialog stays a child of the window: not the trace with it.
            dlg._trace = None

        dlg.finished.connect(_on_closed)
        dlg.show()
        dlg.raise_()
        dlg.activateWindow()

    def _notebook_jump_to_range(self, lo: int, hi: int) -> None:
        """Notebook range/evidence chip → move the timeline there."""
        view = getattr(self, "_view", None)
        if view is not None and hasattr(view, "scroll_to_ns"):
            view.scroll_to_ns(int(lo))

    def _notebook_restore_evidence_scope(self, lo: int, hi: int) -> None:
        """§P1 — the ONE Notebook action that changes Scope (confirmed in the
        dialog first). Captures the prior cursor/scope state so it is undoable."""
        view = getattr(self, "_view", None)
        panel = getattr(self, "_stats_panel", None)
        if view is None:
            return
        self._scope_restore_undo = {
            "cursors": list(view._scene.cursor_times()),
            "scope_to_cursors": bool(getattr(panel, "_scope_to_cursors", False)),
        }
        self._on_explore_range({"lo": int(lo), "hi": int(hi)})

    def _notebook_undo_scope_restore(self) -> None:
        prev = getattr(self, "_scope_restore_undo", None)
        if not prev:
            return
        view = getattr(self, "_view", None)
        panel = getattr(self, "_stats_panel", None)
        if view is None:
            return
        view.begin_programmatic_viewport()
        try:
            view._scene.clear_cursors()
            for t in prev.get("cursors") or []:
                view._scene.add_cursor(int(t))
            view.cursors_changed.emit(view._scene.cursor_times())
        finally:
            view.end_programmatic_viewport()
        if panel is not None:
            panel._scope_to_cursors = bool(prev.get("scope_to_cursors"))
            if getattr(panel, "_scope_cb", None) is not None:
                panel._scope_cb.setChecked(bool(prev.get("scope_to_cursors")))
            panel.set_cursor_times(view._scene.cursor_times(), refresh_stats=True)
        self._scope_restore_undo = None

    def _notebook_collaborate(
        self, action_id: str, context: dict, source_step: str = "",
    ) -> None:
        """§9 — one Collaborate-with-AI entry point: open the AI Assistant with
        a compact Notebook context banner and the focused action's prompt. No
        chat history / other trace is sent; nothing writes to the Notebook
        until the user accepts a reviewed proposal (§10). ``source_step`` (new)
        is the Notebook step that asked — the plain-text reply is routed back
        to that step's AI assistance card via ``set_last_ai_reply`` so it is
        visible without switching to this (separate) panel."""
        panel = getattr(self, "_ai_panel", None)
        if panel is None or not self._ai_feature_enabled():
            return
        self._focus_ai_panel()
        header = (context or {}).get("header") or collaborate_header(
            self._active_tab._investigation)
        digest = collaborate_digest(context or {})
        self._notebook_collab_tab = self._active_tab
        if hasattr(panel, "set_notebook_collab"):
            panel.set_notebook_collab(header, digest=digest)
        if hasattr(panel, "set_notebook_proposal_sink"):
            # E1 / H1 in the answer count the cards as they were sent; the
            # Notebook may have changed by the time it arrives.
            sent = ((context or {}).get("investigation") or {}).get("sections")
            panel.set_notebook_proposal_sink(
                lambda p, s=sent: self._notebook_open_proposal(
                    proposal_with_bookmark_ids(p, s)))
        if hasattr(panel, "set_notebook_reply_sink"):
            panel.set_notebook_reply_sink(
                lambda text, s=source_step: self._notebook_reply(s, text))
        # The visible question is just the focused action; the readable
        # investigation digest goes to the model only (web askNotebook).
        action_prompt = (context or {}).get("prompt") or "Help with this investigation."
        if hasattr(panel, "ask_notebook"):
            QTimer.singleShot(
                0, lambda p=action_prompt, d=digest: panel.ask_notebook(p, d))
        elif hasattr(panel, "ask"):
            QTimer.singleShot(0, lambda p=action_prompt: panel.ask(p))
        # Return focus to the Notebook so the user can act on the reply.
        dlg = getattr(self, "_notebook_dlg", None)
        if dlg is not None:
            try:
                dlg.raise_()
                dlg.activateWindow()
            except RuntimeError:
                pass

    def _ai_redact_task_names_enabled(self) -> bool:
        try:
            cfg = self._ai_read_settings() or {}
        except Exception:
            return False
        return str(cfg.get("redact_task_names", "false")).lower() in (
            "1", "true", "yes", "on")

    def _notebook_reply(self, source_step: str, text: str) -> None:
        """§9 fix — show the plain-text collaborate reply inline on the
        Notebook step that asked for it, not only in the AI Assistant panel
        this full-screen dialog covers."""
        # A local model can run out of context mid-answer and hand back a
        # btf-viewer-nb-proposal JSON that never closes — extraction then
        # silently yields nothing. Show an actionable hint instead of the
        # garbled partial JSON.
        if looks_like_truncated_proposal(text):
            text = NB_PROPOSAL_TRUNCATED_HINT
            self.statusBar().showMessage(NB_PROPOSAL_TRUNCATED_HINT, 8000)
        dlg = getattr(self, "_notebook_dlg", None)
        if dlg is not None and hasattr(dlg, "set_last_ai_reply"):
            try:
                dlg.set_last_ai_reply(source_step, text)
            except RuntimeError:
                pass

    def _notebook_open_proposal(self, proposal: dict) -> None:
        """§10 — the AI answered a Notebook collaboration with a structured
        proposal. Never applied automatically: it is reviewed inline in the
        Notebook's right panel (mirrors the web dialog — there is no modal)."""
        tab = self._active_tab
        if tab is None or getattr(tab, "_investigation", None) is None:
            return
        dlg = getattr(self, "_notebook_dlg", None)
        if dlg is None:
            self._open_investigation_notebook()
            dlg = getattr(self, "_notebook_dlg", None)
        if dlg is not None and hasattr(dlg, "set_ai_proposal"):
            try:
                dlg.set_ai_proposal(proposal)
                dlg.raise_()
                dlg.activateWindow()
            except RuntimeError:
                pass

    def _notebook_evidence_package(self, question: str) -> None:
        """Notebook 'Evidence pack…' → build + save a compact AI evidence
        package (mirror of the web onExportAiEvidencePackage)."""
        if self._trace is None:
            return
        tab = self._active_tab
        base = os.path.splitext(self._current_file or "trace")[0]
        path, _ = QFileDialog.getSaveFileName(
            self, "Save AI evidence package", base + "-evidence.json",
            "JSON (*.json);;All files (*)")
        if not path:
            return
        # The scope of the findings: the cursors only with "Limit to C1–Cn".
        rng = self._stats_panel._stats_range()
        lo, hi, n_cursors = rng or (None, None, 0)
        try:
            raw_findings = self._stats_panel.build_analysis_findings()[0]
            pkg_findings = [investigation_finding_export(x)
                            for x in build_investigation_findings(raw_findings)]
        except Exception:
            pkg_findings = []
        try:
            health = build_trace_health_result(self._trace, lo, hi)
        except Exception:
            health = None
        package = build_evidence_package(
            question=str(question or ""),
            scope=f"C1–C{n_cursors}" if rng else "Full trace",
            analysis_range={"start": lo, "end": hi} if rng else None,
            trace_name=os.path.basename(self._current_file or "trace.btf"),
            trace_summary=snapshot_in_ns(
                _trace_summary_snapshot(self._trace, lo, hi), self._trace.time_scale),
            health=health,
            findings=pkg_findings,
            investigation=getattr(tab, "_investigation", None),
            entities=[_task_display_name(self._trace.task_repr.get(mk, mk))
                      for mk in self._trace.tasks[:40]],
            cores=[str(c) for c in getattr(self._trace, "core_names", [])],
            # Settings → AI "redact task names" (web passes redactNames too).
            redact_names=self._ai_redact_task_names_enabled(),
            task_names=trace_task_names(self._trace),
        )
        try:
            with open(path, "w", encoding="utf-8") as fh:
                json.dump(package, fh, ensure_ascii=False, indent=2, sort_keys=True)
        except OSError as exc:
            QMessageBox.warning(self, "Evidence pack", f"Could not write file:\n{exc}")
            return
        self.statusBar().showMessage(
            f"AI evidence package saved — ~{estimate_tokens(package)} tokens", 4000)

    def _add_finding_to_investigation(self, finding: dict) -> None:
        if not finding or self._trace is None:
            return
        self._ensure_investigation()
        tab = self._active_tab
        refs = [{"kind": "finding",
                 "rule_id": str(finding.get("rule_id") or finding.get("id") or "")}]
        rng = self._notebook_cursor_range()
        if rng:
            refs.append({"kind": "range",
                         "range": {"start": rng[0], "end": rng[1]}})
        inv = add_bookmark(
            tab._investigation, type="observation",
            title=finding.get("title") or finding.get("rule_id") or "Finding",
            note=finding.get("text") or finding.get("impact") or "",
            refs=refs)
        self._notebook_apply(inv, "Added to investigation notebook")

    def _notebook_apply(self, inv: dict, message: str) -> None:
        """Take *inv* as the tab's investigation and show it in the notebook.

        An open notebook gets it as well: it would otherwise go on with its own
        copy and lose the addition at the next edit.
        """
        tab = self._active_tab
        tab._investigation = inv
        dlg = getattr(self, "_notebook_dlg", None)
        # The tab gets the undo steps of an open notebook only when it closes.
        history = dlg.history() if dlg is not None else tab._notebook_history
        tab._notebook_history = push_notebook_state(
            history or empty_notebook_history(), inv)
        self._on_investigation_changed(inv)
        self.statusBar().showMessage(message, 3000)
        if dlg is not None:
            try:
                if dlg.isVisible():
                    dlg._inv = load_investigation(inv)
                    dlg._history = tab._notebook_history
                    dlg._render()
                    dlg.raise_()
                    return
            except RuntimeError:
                self._notebook_dlg = None
        self._open_investigation_notebook()

    def _open_analysis_findings(self) -> None:
        """Show Analysis Findings dialog for the active tab / cursor scope."""
        if self._trace is None or self._stats_panel is None:
            return
        existing = getattr(self, "_analysis_findings_dlg", None)
        if existing is not None:
            try:
                if existing.isVisible():
                    existing.raise_()
                    existing.activateWindow()
                    return
            except RuntimeError:
                self._analysis_findings_dlg = None
        findings, scope_title = self._stats_panel.build_analysis_findings()
        self._finding_overlay_timer.start()
        evs = self._scope_ux_events()

        def _on_ai_query(
            template_id: str, finding_id: str, level: str, needs_settings: bool,
        ) -> None:
            """Ask AI while Findings stays open (Web non-modal inbox parity)."""
            if needs_settings:
                self._open_settings("AI")
                return
            self._focus_ai_panel()
            if self._ai_busy_notice():
                return
            panel = getattr(self, "_ai_panel", None)
            tid = template_id or "findings"
            extra = f"level={level}" if level else ""
            if panel is not None and hasattr(panel, "query_template"):
                QTimer.singleShot(
                    0,
                    lambda t=tid, fid=finding_id, ex=extra: panel.query_template(
                        t, finding_id=fid, extra=ex),
                )

        def _on_triage_change(state: dict) -> None:
            self._findings_triage_state = dict(state or {})

        triage = getattr(self, "_findings_triage_state", None) or {}

        # Context strip (web `<AnalysisContextStrip>`): trace · scope · filters.
        from .analysis_context import build_analysis_context

        def _build_findings_ctx() -> dict:
            _tab = getattr(self, "_active_tab", None)
            _flabel = self._active_filter_summary_label()
            _p = self._stats_panel
            _cur = list(getattr(_p, "_cursor_times", None) or []) if _p is not None else []
            _lim = bool(_p is not None and getattr(_p, "_scope_to_cursors", False)
                        and len(_cur) >= 2)
            _lo = min(_cur) if _lim else None
            _hi = max(_cur) if _lim else None
            return build_analysis_context(
                trace_name=os.path.basename(getattr(_tab, "path", "") or "") if _tab else "",
                scope_label=(f"C1–C{len(_cur)}" if _lim else "Full Trace"),
                scope_duration=(
                    _format_time(int(_hi - _lo), self._trace.time_scale)
                    if _lim else ""),
                filter_labels=[_flabel] if _flabel else [],
                sample_count=len(getattr(self._trace, "segments", []) or []),
                cursor_count=len(_cur),
                limit_to_cursors=_lim,
                panel="analysis",
            )

        _findings_ctx = _build_findings_ctx()

        def _recompute_findings():
            """Re-run analysis for the current cursor Scope (Recalculate button)."""
            if self._trace is None or self._stats_panel is None:
                return None
            f2, st2 = self._stats_panel.build_analysis_findings()
            dlg._ux_events = self._scope_ux_events()
            self._finding_overlay_timer.start()
            return f2, st2, _build_findings_ctx()

        dlg = _AnalysisFindingsDialog(
            findings, scope_title, parent=self,
            ai_enabled=self._ai_feature_enabled(),
            ui_font_size=getattr(self, "_ui_font_size_val", UI_FONT_SIZE),
            on_apply_scope=self._apply_finding_scope,
            on_open_statistics=self._open_finding_statistics,
            on_show_evidence=self._show_finding_evidence,
            on_ai_query=_on_ai_query,
            triage_state=triage,
            on_triage_change=_on_triage_change,
            on_add_to_investigation=self._add_finding_to_investigation,
            ux_events=evs,
            time_min=self._trace.time_min,
            time_max=self._trace.time_max,
            quality_warnings=collect_trace_quality_warnings(self._trace),
            analysis_context=_findings_ctx,
            on_recalculate=_recompute_findings,
            is_dark=self._is_dark,
        )
        self._analysis_findings_dlg = dlg

        def _on_closed(*_args) -> None:
            if getattr(self, "_analysis_findings_dlg", None) is dlg:
                self._analysis_findings_dlg = None
            try:
                self._findings_triage_state = dlg.triage_state()
                # A closed dialog stays a child of the window, with all its events.
                dlg.deleteLater()
            except RuntimeError:
                pass

        dlg.finished.connect(_on_closed)
        dlg.show()
        dlg.raise_()
        dlg.activateWindow()

    def _on_explain_region_with_ai(self) -> None:
        """Timeline context menu → Explain this region with AI."""
        if not self._ai_feature_enabled():
            self._open_settings("AI")
            return
        self._focus_ai_panel()
        if self._ai_busy_notice():
            return
        panel = getattr(self, "_ai_panel", None)
        if panel is not None and hasattr(panel, "query_template"):
            QTimer.singleShot(0, lambda: panel.query_template("explain_region"))

    def _on_add_region_to_investigation(self) -> None:
        """Timeline context menu → Add region to investigation (C1–Cn range)."""
        rng = self._notebook_cursor_range()
        if rng is None or self._trace is None:
            return
        self._ensure_investigation()
        tab = self._active_tab
        lo, hi = rng
        label = (f"{_format_time(lo, self._trace.time_scale, decimals=self._time_decimals_val)}"
                 f" – {_format_time(hi, self._trace.time_scale, decimals=self._time_decimals_val)}")
        inv = add_bookmark(
            tab._investigation, type="observation", title=f"Region {label}",
            refs=[{"kind": "range", "range": {"start": int(lo), "end": int(hi)}}])
        self._notebook_apply(inv, "Region added to investigation notebook")

    def _on_ask_ai_event(self, event: dict) -> None:
        """Timeline context menu → Ask AI about this event."""
        if not self._ai_feature_enabled():
            self._open_settings("AI")
            return
        self._focus_ai_panel()
        if self._ai_busy_notice():
            return
        panel = getattr(self, "_ai_panel", None)
        if panel is not None and hasattr(panel, "ask_event"):
            QTimer.singleShot(0, lambda e=dict(event or {}): panel.ask_event(e))

    def _capture_heatmap_view_snapshot(self, tab: _TraceTab) -> None:
        """Remember timeline zoom/pan/cursors before heatmap drill-down."""
        view = tab.view
        sc = view._scene
        center = view.mapToScene(view.time_area_center())
        is_horiz = sc._horizontal
        center_ns = sc.scene_to_ns(center.x() if is_horiz else center.y())
        orth = center.y() if is_horiz else center.x()
        tab.heatmap_view_snapshot = {
            "fit_mode": bool(view._fit_mode),
            "timescale_per_px": sc.timescale_per_px,
            "cursors": list(sc.cursor_times()),
            "center_ns": center_ns,
            "orth": orth,
            "horizontal": is_horiz,
        }

    def _center_view_on_heatmap_snapshot(self, tab: _TraceTab, snap: dict) -> None:
        if snap.get("fit_mode"):
            return
        view = tab.view
        # The place on the task axis belongs to the layout of that time.
        same = snap["horizontal"] == view._scene._horizontal
        view.center_time_on(int(snap["center_ns"]), float(snap["orth"]) if same else None)

    def _clear_heatmap_task_filter(self) -> None:
        had_filter = self._heatmap_filter_active()
        tab = self._active_tab
        if tab is None:
            self._legend.set_heatmap_filter(None, None)
            if self._heatmap_dlg is not None:
                self._heatmap_dlg.set_filter_banner(None, 0)
            return

        view = tab.view
        sc = view._scene
        snap = tab.heatmap_view_snapshot
        restored = snap is not None
        had_highlight = sc._locked_task is not None or sc._hovered_task is not None
        if snap and list(snap.get("cursors", [])) != sc.cursor_times():
            self._push_undo_snapshot()

        with sc.suspend_rebuild():
            sc._heatmap_filter_mks = None
            sc._heatmap_filter_label = None
            sc._remove_hover_overlay()
            sc._locked_task = None
            sc._locked_core = None
            sc._locked_ns = None
            sc._locked_segment_key = None
            sc._hovered_task = None

            self._legend.set_heatmap_filter(None, None)
            self._legend.set_locked_task(None)

            if snap:
                view._fit_mode = bool(snap["fit_mode"])
                sc._ns_range_hint = None
                if view._fit_mode:
                    avail = view._fit_viewport_size()
                    tr = sc._trace
                    time_span = max(tr.time_max - tr.time_min, 1)
                    sc._timescale_per_px = time_span / max(
                        avail - sc._label_width, 100)
                    sc._timescale_per_px_fit = sc._timescale_per_px
                    view.resetTransform()
                else:
                    sc._timescale_per_px = max(
                        sc._timescale_per_px_default,
                        float(snap["timescale_per_px"]))
                    view.request_page_around(int(snap["center_ns"]))
                sc._cursor_times = []
                for ns in snap.get("cursors", []):
                    try:
                        sc._cursor_times.append(int(ns))
                    except (ValueError, TypeError):
                        pass

        if snap:
            self._center_view_on_heatmap_snapshot(tab, snap)

        _process_ui_events_safely()

        self._defer_stats_refresh = True
        try:
            view.cursors_changed.emit(sc.cursor_times())
            view.zoom_changed.emit(sc.timescale_per_px)
        finally:
            self._defer_stats_refresh = False

        if had_highlight:
            sc.highlight_changed.emit(None, False)
        self._sync_show_all_tasks_btn()
        if self._heatmap_dlg is not None:
            dlg = self._heatmap_dlg
            QTimer.singleShot(0, lambda d=dlg: self._finish_heatmap_clear_ui(d))
        if (
            self._stats_panel._scope_to_cursors
            and len(sc.cursor_times()) >= 2
        ):
            times_copy = list(sc.cursor_times())
            QTimer.singleShot(
                0, lambda: self._stats_panel.set_cursor_times(
                    times_copy, refresh_stats=True))
        if had_filter or restored:
            self.statusBar().showMessage("Showing all tasks", 3000)
        tab.heatmap_view_snapshot = None

    def _finish_heatmap_clear_ui(self, dlg: _CorridorInspectorDialog) -> None:
        if dlg is not self._heatmap_dlg:
            return   # closed meanwhile
        dlg.refresh_scope()
        dlg.set_filter_banner(None, 0)

    def _open_corridor_inspector(self, initial_mode: str = "heatmap") -> None:
        trace = self._trace
        if trace is None or not _trace_is_multi_core(trace):
            return
        # Single shared inspector instance (heatmap + chord entry points).
        dlg = self._heatmap_dlg or self._chord_dlg
        if dlg is not None:
            if hasattr(dlg, "set_ai_enabled"):
                dlg.set_ai_enabled(self._ai_feature_enabled())
            if initial_mode == "chord" and hasattr(dlg, "_show_topology"):
                dlg._show_topology(True)
            dlg.raise_()
            dlg.activateWindow()
            self._heatmap_dlg = dlg
            self._chord_dlg = dlg
            return
        tab = self._active_tab
        # With the filter still on, the view from before it is what counts.
        if tab is not None and not (
                self._heatmap_filter_active() and tab.heatmap_view_snapshot):
            self._capture_heatmap_view_snapshot(tab)
        dlg = _CorridorInspectorDialog(
            trace, parent=self,
            on_spotlight=self._on_corridor_spotlight,
            on_clear=self._clear_heatmap_task_filter,
            on_jump=self._on_corridor_jump,
            initial_mode=initial_mode,
            ai_enabled=self._ai_feature_enabled(),
            on_query_ai=self._query_corridor_with_ai)
        dlg._owner_tab_path = (
            self._active_tab.path if self._active_tab else None)
        dlg.finished.connect(self._on_inspector_dlg_closed)
        self._heatmap_dlg = dlg
        self._chord_dlg = dlg
        tab = self._active_tab
        sc = tab.view._scene if tab else None
        mks = sc._heatmap_filter_mks if sc else None
        dlg.set_filter_banner(
            sc._heatmap_filter_label if sc else None,
            len(mks) if mks else 0)
        dlg.show()

    def _query_corridor_with_ai(self, ai_enabled: bool = True, extra: str = "") -> None:
        """Inspector Investigate with AI → Migration thrash template."""
        if not ai_enabled:
            self._open_settings("AI")
            return
        self._focus_ai_panel()
        if self._ai_busy_notice():
            return
        panel = getattr(self, "_ai_panel", None)
        if panel is not None and hasattr(panel, "query_migration_thrash"):
            QTimer.singleShot(0, lambda: panel.query_migration_thrash(extra))

    def _query_compare_with_ai(
        self,
        ai_enabled: bool = True,
        idx_a: Optional[int] = None,
        idx_b: Optional[int] = None,
        section: str = "",
    ) -> None:
        """Trace Compare → Ask AI about this uses the dialog's Trace A / B and
        focuses the prompt on the section selected in the left rail."""
        if not ai_enabled:
            self._open_settings("AI")
            return
        if idx_a is None or idx_b is None or int(idx_a) == int(idx_b):
            QMessageBox.information(
                self, "Trace Compare",
                "Choose two different traces to compare.")
            return
        self._focus_ai_panel()
        if self._ai_busy_notice():
            return
        panel = getattr(self, "_ai_panel", None)
        if panel is not None and hasattr(panel, "query_trace_compare"):
            a, b, sec = int(idx_a), int(idx_b), str(section or "")
            QTimer.singleShot(0, lambda: panel.query_trace_compare(a, b, sec))

    def _validate_compare_with_ai(
        self,
        ai_enabled: bool = True,
        idx_a: Optional[int] = None,
        idx_b: Optional[int] = None,
    ) -> None:
        """Trace Compare → Validate experiment… uses last compare actuals."""
        if not ai_enabled:
            self._open_settings("AI")
            return
        if idx_a is None or idx_b is None or int(idx_a) == int(idx_b):
            QMessageBox.information(
                self, "Trace Compare",
                "Choose two different traces to compare.")
            return
        self._focus_ai_panel()
        if self._ai_busy_notice():
            return
        panel = getattr(self, "_ai_panel", None)
        if panel is not None and hasattr(panel, "query_validate_experiment"):
            a, b = int(idx_a), int(idx_b)
            QTimer.singleShot(0, lambda: panel.query_validate_experiment(a, b))

    def _open_migration_heatmap(self) -> None:
        self._open_corridor_inspector("heatmap")

    def _open_chord_diagram(self) -> None:
        self._open_corridor_inspector("chord")

    def _on_inspector_dlg_closed(self, _result: int = 0) -> None:
        dlg = self._heatmap_dlg or self._chord_dlg
        self._heatmap_dlg = None
        self._chord_dlg = None
        if dlg is not None:
            # A closed dialog stays a child of the window, and it holds the trace.
            dlg.deleteLater()

    def _on_heatmap_dlg_closed(self, _result: int = 0) -> None:
        self._on_inspector_dlg_closed(_result)

    def _on_chord_dlg_closed(self, _result: int = 0) -> None:
        self._on_inspector_dlg_closed(_result)

    def _on_corridor_spotlight(self, from_core: str, to_core: str, label: str,
                               bin_lo: int, bin_hi: int, merge_keys: set,
                               lock_task_key: Optional[str] = None) -> None:
        self._on_heatmap_drill(from_core, to_core, label, bin_lo, bin_hi,
                               merge_keys, lock_task_key=lock_task_key,
                               enable_cpu_load=True)

    def _on_corridor_jump(self, payload) -> None:
        """Show events: place C1–C2 and zoom to the selected bin (web onCorridorJump)."""
        if not isinstance(payload, dict):
            return
        try:
            bin_lo = int(payload.get("binLo"))
            bin_hi = int(payload.get("binHi"))
        except (TypeError, ValueError):
            return
        lock_task_key = payload.get("lockTaskKey")
        tab = self._active_tab
        if tab is None or self._trace is None:
            return
        view = tab.view
        view.begin_programmatic_viewport()
        try:
            view._fit_mode = False
            view.clear_cursors()
            view._scene.add_cursor(int(bin_lo))
            view._scene.add_cursor(int(bin_hi))
            view.cursors_changed.emit(view._scene.cursor_times())
            view._scene.zoom_to_range(int(bin_lo), int(bin_hi), view._time_axis_viewport_px())
            view.scroll_to_ns((int(bin_lo) + int(bin_hi)) // 2)
            view.zoom_changed.emit(view._scene.timescale_per_px)
        finally:
            view.end_programmatic_viewport()
        if hasattr(self, "_tb_cpu_load_btn") and not self._tb_cpu_load_btn.isChecked():
            self._tb_cpu_load_btn.setChecked(True)
            self._toggle_cpu_load_graph()
        if lock_task_key:
            self._select_task(lock_task_key)
        if hasattr(self, "_stats_panel"):
            panel = self._stats_panel
            panel._scope_to_cursors = True
            cb = getattr(panel, "_scope_cb", None)
            if cb is not None:
                cb.blockSignals(True)
                cb.setChecked(True)
                cb.blockSignals(False)
            panel.set_cursor_times(
                view._scene.cursor_times(), refresh_stats=True)
            self._focus_statistics_panel(force=True)
            panel.scroll_to_section("core_pairs")
        self.statusBar().showMessage(
            f"Jumped to hotspot "
            f"{_format_time(bin_lo, self._trace.time_scale)}–"
            f"{_format_time(bin_hi, self._trace.time_scale)}",
            5000)

    def _on_open_pair_heatmap(self, from_core: str, to_core: str,
                              bounce_only: bool = False) -> None:
        """Core-Pair chart footer: open heatmap focused on From→To."""
        self._open_migration_heatmap()
        dlg = self._heatmap_dlg
        if dlg is None:
            return
        if not dlg.focus_pair(from_core, to_core, bounce_only=bounce_only):
            self.statusBar().showMessage(
                f"No heatmap data for {from_core}→{to_core} in scope", 4000)
        else:
            dlg.raise_()
            dlg.activateWindow()

    def _on_open_pair_chord(self, from_core: str, to_core: str,
                            bounce_only: bool = False) -> None:
        """Core-Pair chart footer: open chord with source core highlighted."""
        self._open_chord_diagram()
        dlg = self._chord_dlg
        if dlg is None:
            return
        if not dlg.focus_pair(from_core, to_core, bounce_only=bounce_only):
            self.statusBar().showMessage(
                f"No chord data for {from_core}→{to_core} in scope", 4000)
        else:
            dlg.raise_()
            dlg.activateWindow()

    def _heatmap_filter_active(self) -> bool:
        tab = self._active_tab
        if tab is None:
            return False
        return tab.view._scene._heatmap_filter_mks is not None

    def _sync_show_all_tasks_btn(self) -> None:
        if not hasattr(self, "_tb_show_all_tasks_btn"):
            return
        active = self._heatmap_filter_active()
        self._tb_show_all_tasks_btn.setVisible(active)
        self._tb_show_all_tasks_btn.setChecked(active)
        if hasattr(self, "_status_filter_btn"):
            tab = self._active_tab
            sc = tab.view._scene if tab is not None else None
            if active and sc is not None:
                mks = sc._heatmap_filter_mks or ()
                label = sc._heatmap_filter_label or "tasks"
                filter_label = f"{label} ({len(mks)})"
                _chip_text = f"Migration: {filter_label} ×"
                _fm = self._status_filter_btn.fontMetrics()
                self._status_filter_btn.setText(
                    _fm.elidedText(_chip_text, Qt.TextElideMode.ElideMiddle, 200))
                self._status_filter_btn.setToolTip(f"Clear this Migration Filter: {filter_label}")
            self._status_filter_btn.setVisible(active)
        self._sync_migrated_filter_chip()

    def _active_filter_summary_label(self) -> Optional[str]:
        """Combined Filtered: label for Statistics — mirrors web's activeFilterSummaryLabel."""
        tab = self._active_tab
        sc = tab.view._scene if tab is not None else None
        if sc is None:
            return None
        parts: list = []
        if sc._heatmap_filter_mks is not None:
            label = sc._heatmap_filter_label or "tasks"
            parts.append(f"Migration: {label} ({len(sc._heatmap_filter_mks)})")
        if sc._migrated_only_filter:
            parts.append("Task: Migrated only")
        if sc._core_filter_active():
            parts.append(
                f"Core: {len(sc._core_filter_keys)} of {len(sc._trace.core_names)}")
        return ", ".join(parts) if parts else None

    def _sync_active_filter_label(self) -> None:
        if hasattr(self, "_stats_panel") and self._stats_panel is not None:
            self._stats_panel.set_active_filter_label(self._active_filter_summary_label())
        dlg = getattr(self, "_notebook_dlg", None)
        if dlg is not None and dlg.owner_tab is self._active_tab:
            try:
                dlg.set_filters(self._active_filter_summary_label())
            except RuntimeError:
                pass
        self._update_filter_badge()

    def _sync_migrated_filter_chip(self) -> None:
        """Step-1 item 3: reflect the "Migrated tasks only" Task Filter as a chip."""
        if not hasattr(self, "_status_migrated_filter_btn"):
            return
        tab = self._active_tab
        sc = tab.view._scene if tab is not None else None
        active = bool(sc is not None and sc._migrated_only_filter)
        self._status_migrated_filter_btn.setVisible(active)
        if active:
            self._status_migrated_filter_btn.setText("Task: Migrated only ×")
        self._sync_active_filter_label()

    def _on_legend_core_filter(self, keys: list) -> None:
        """Core Filter (Legend "Cores" list) — narrows Scope to some cores."""
        tab = self._active_tab
        if tab is None:
            return
        tab.view._scene.set_core_filter(keys or None)
        self._sync_core_filter_chip()
        self._rebuild_cursor_table()
        if not self._cpu_splitter_user_sized:
            self._autofit_cpu_load_height()

    def _on_cursor_core_filter(self, keys: list) -> None:
        """Core Filter driven from the Cursors panel chips — shares the Legend's
        selection (web: CursorPanel emits `core-filter-change` -> App
        `onCoreFilterChange`)."""
        tab = self._active_tab
        if tab is None:
            return
        tab.view._scene.set_core_filter(keys or None)
        self._legend.set_core_filter(keys or None)
        self._sync_core_filter_chip()
        self._rebuild_cursor_table()
        if not self._cpu_splitter_user_sized:
            self._autofit_cpu_load_height()

    def _clear_core_filter(self) -> None:
        tab = self._active_tab
        if tab is None:
            return
        self._legend.set_core_filter(None)
        tab.view._scene.set_core_filter(None)
        self._sync_core_filter_chip()
        self._rebuild_cursor_table()
        if not self._cpu_splitter_user_sized:
            self._autofit_cpu_load_height()

    def _sync_core_filter_chip(self) -> None:
        """Core Filter status-bar chip — mirrors the Task Filter chip pattern."""
        if not hasattr(self, "_status_core_filter_btn"):
            return
        tab = self._active_tab
        sc = tab.view._scene if tab is not None else None
        active = bool(sc is not None and sc._core_filter_active())
        self._status_core_filter_btn.setVisible(active)
        if active:
            total = len(sc._trace.core_names) if sc._trace else 0
            n = len(sc._core_filter_keys or ())
            self._status_core_filter_btn.setText(f"Core: {n} of {total} ×")
        # Keep the Cursors-panel core chips in lockstep with the shared filter.
        if hasattr(self, "_cursor_core_chips") and sc is not None:
            self._cursor_core_chips.set_core_filter(
                list(sc._core_filter_keys) if sc._core_filter_keys else None)
        self._sync_active_filter_label()

    def _on_heatmap_drill(self, from_core: str, to_core: str, label: str,
                          bin_lo: int, bin_hi: int, merge_keys: set,
                          lock_task_key: Optional[str] = None,
                          enable_cpu_load: bool = False) -> None:
        if not merge_keys:
            return
        tab = self._active_tab
        if tab is None:
            return
        dlg = self._heatmap_dlg or self._chord_dlg
        owner = getattr(dlg, "_owner_tab_path", None) if dlg else None
        if owner is not None and tab.path != owner:
            return
        if tab.heatmap_view_snapshot is None:
            # Filtered again after "All tasks", or the filter came from elsewhere.
            self._capture_heatmap_view_snapshot(tab)
        self._set_view_mode("task")
        self._legend.set_migrated_only_checked(False)
        tab.view._scene.set_heatmap_task_filter(set(merge_keys), label=label)
        self._legend.set_heatmap_filter(label, merge_keys)
        self._sync_show_all_tasks_btn()
        if dlg is not None:
            dlg.set_filter_banner(label, len(merge_keys))
        if enable_cpu_load and not self._tb_cpu_load_btn.isChecked():
            self._tb_cpu_load_btn.setChecked(True)
            self._toggle_cpu_load_graph()
        view = tab.view
        view.begin_programmatic_viewport()
        try:
            view._fit_mode = False
            view.clear_cursors()
            view._scene.add_cursor(bin_lo)
            view._scene.add_cursor(bin_hi)
            view.cursors_changed.emit(view._scene.cursor_times())
            view._scene.zoom_to_range(bin_lo, bin_hi, view._time_axis_viewport_px())
            view.scroll_to_ns((bin_lo + bin_hi) // 2)
            view.zoom_changed.emit(view._scene.timescale_per_px)
        finally:
            view.end_programmatic_viewport()
        lock_mk = lock_task_key or (next(iter(merge_keys)) if len(merge_keys) == 1 else None)
        if lock_mk:
            self._select_task(lock_mk)
        else:
            view._scene.set_highlighted_task(None)
        self._stats_panel.set_cursor_times(
            view._scene.cursor_times(), refresh_stats=False)
        n = len(merge_keys)
        self.statusBar().showMessage(
            f"Spotlight {label}: showing {n} task(s) · "
            f"{_format_time(bin_lo, self._trace.time_scale)}–"
            f"{_format_time(bin_hi, self._trace.time_scale)}. "
            f"Toolbar All tasks or Legend Clear to show all.",
            8000)

    def _toggle_expand_all_cores(self) -> None:
        """Expand or collapse all timeline core rows (CPU load pane is independent)."""
        expanded = self._tb_expand_all_btn.isChecked()
        self._view.set_all_cores_expanded(expanded)

    def _toggle_cpu_load_graph(self) -> None:
        """Show or hide the CPU load graph panel.

        Overlay layout: the timeline widget is never resized.  Update the
        settings model quietly — assigning ``_show_cpu_load`` emits
        ``settings_changed`` and re-applies every view setting (a dozen scene
        rebuilds), which is what made Load feel slower than the web.
        """
        visible = self._tb_cpu_load_btn.isChecked()
        if self._vm.settings._model.show_cpu_load != visible:
            self._vm.settings._model.show_cpu_load = visible
            self._settings.set(
                "view", "show_cpu_load", str(visible).lower(), flush=False)
        for tab in self._tabs:
            tab.cpu_splitter.set_cpu_visible(visible)
        if visible and self._active_tab is not None:
            if self._cpu_splitter_user_sized:
                self._apply_saved_cpu_splitter(self._active_tab, force=True)
            else:
                self._autofit_cpu_load_height()

    def _sync_toolbar_to_active_tab(self) -> None:
        """Refresh toolbar toggles that reflect per-tab view state."""
        # Heatmap / Analysis / Compare availability is the activity rail's job now.
        self._sync_activity_rail()
        if hasattr(self, "_tb_cpu_load_btn"):
            self._tb_cpu_load_btn.blockSignals(True)
            self._tb_cpu_load_btn.setChecked(self._show_cpu_load)
            self._tb_cpu_load_btn.blockSignals(False)
        if hasattr(self, "_tb_expand_all_btn") and self._view_mode == "core":
            scene = self._view._scene
            trace = scene._trace
            if trace and trace.core_names:
                all_expanded = all(
                    scene._core_is_expanded(c) for c in trace.core_names)
                self._tb_expand_all_btn.blockSignals(True)
                self._tb_expand_all_btn.setChecked(all_expanded)
                self._tb_expand_all_btn.blockSignals(False)

    # -- File actions ---------------------------------------------------

    @_dialog_guard
    def _on_open(self) -> None:
        last_dir = self._settings.get("files", "last_dir", os.path.expanduser("~"))
        path, _ = QFileDialog.getOpenFileName(
            self, "Open BTF trace or demo pack", last_dir,
            _BTF_OPEN_FILTER
        )
        if path:
            self._open_file(path)

    def _stage_demo_tree(self, demo: dict, dest_dir: str) -> Optional[str]:
        """Write a ``.btfw`` demo subtree (``demo/*``) under *dest_dir*.

        Returns the path to the staged demo script, or None when there is none.
        """
        script_path = None
        script_name = str((demo or {}).get("script_name") or "script.xml")
        for rel, blob in ((demo or {}).get("files") or {}).items():
            rel = str(rel or "").replace("\\", "/").lstrip("/")
            if not rel or ".." in rel.split("/"):
                continue
            target = os.path.join(dest_dir, *rel.split("/"))
            os.makedirs(os.path.dirname(target) or dest_dir, exist_ok=True)
            with open(target, "wb") as fh:
                fh.write(blob if isinstance(blob, (bytes, bytearray))
                         else str(blob).encode("utf-8"))
            if rel == script_name:
                script_path = target
        return script_path

    def _open_workspace_file(self, path: str) -> None:
        """Open a ``.btfw`` package. A ``kind == "workspace"`` package restores
        the investigation onto its tab; a ``kind == "demo"`` package stages the
        guided tour and (optionally) pre-loads its AI investigation case."""
        if self._load_in_progress:
            if path not in self._pending_open_paths:
                self._pending_open_paths.append(path)
            return
        try:
            ws = open_workspace(path)
        except (OSError, ValueError, zipfile.BadZipFile) as exc:
            QMessageBox.warning(self, "Open Error", f"Not a readable .btfw package:\n{exc}")
            return
        trace_bytes = ws.get("trace_bytes")
        demo = ws.get("demo")
        is_demo = ws.get("kind") == "demo" or bool(demo)
        tmp = None
        if not trace_bytes:
            if ws.get("trace_embedded") or is_demo:
                QMessageBox.warning(
                    self, "Open Error", "Package trace is missing or corrupt.")
                return
            ref = ws.get("trace_ref") or ""
            archive, member = _split_zip_member_path(ref)
            if archive:
                archive = os.path.join(os.path.dirname(os.path.abspath(path)), archive)
            if not os.path.isfile(archive) or archive.lower().endswith((WORKSPACE_EXT, ".xml")):
                QMessageBox.warning(
                    self, "Open Error",
                    f"Package references an unavailable trace:\n{ref or 'unknown'}")
                return
            btf_path = f"{archive}{_ZIP_MEMBER_SEP}{member}" if member else archive
            try:
                expanded = _expand_open_paths(btf_path)
                if len(expanded) != 1:
                    raise ValueError("The workspace must reference one trace in the ZIP archive.")
                btf_path = expanded[0]
            except (OSError, ValueError, zipfile.BadZipFile) as exc:
                QMessageBox.warning(self, "Open Error", f"Cannot open package trace:\n{exc}")
                return
        else:
            try:
                tmp = new_stage(self._settings.RC_PATH, path)
            except OSError as exc:
                QMessageBox.warning(self, "Open Error", f"Cannot stage package trace:\n{exc}")
                return
            raw_name = os.path.basename(
                (ws.get("manifest") or {}).get("trace", {}).get("name")
                or os.path.basename(path).replace(WORKSPACE_EXT, ".btf"))
            stem = os.path.basename(_export_base_name(raw_name, "trace"))
            btf_path = os.path.join(tmp, stem + _staged_trace_ext(trace_bytes))
            try:
                with open(btf_path, "wb") as fh:
                    fh.write(trace_bytes)
            except OSError as exc:
                leave_stage(btf_path, self._settings.RC_PATH)
                QMessageBox.warning(self, "Open Error", f"Cannot stage package trace:\n{exc}")
                return
        if is_demo:
            script_path = self._stage_demo_tree(demo or {}, tmp) if demo else None
            if not script_path or not os.path.isfile(script_path):
                QMessageBox.warning(
                    self, "Open Error",
                    "Demo package has no demo/script.xml.")
                return
            msg = (f"Opened demo pack {os.path.basename(path)} — loaded trace "
                   f"{os.path.basename(btf_path)}")
            warnings = list(ws.get("warnings") or [])
            if warnings:
                msg = f"Warning: {'; '.join(warnings)}. {msg}"
            message = (msg, 12000 if warnings else 5000)
            self.statusBar().showMessage(*message)
            # Once more when the demo starts: loading its trace replaces it.
            self._pending_demo = {"xml": script_path, "ai_case": ws.get("ai_case"),
                                  "message": message}
            self._open_file(btf_path)
            return

        self._pending_workspace = ws
        self._pending_workspace_path = _normalize_open_path(btf_path)
        self._open_file(btf_path)

    def _start_pending_workspace(self) -> None:
        ws = self._pending_workspace
        if not ws:
            return
        tab = self._active_tab
        if tab is None:
            return
        if self._pending_workspace_path is not None and tab.path != self._pending_workspace_path:
            return
        self._pending_workspace = None
        self._pending_workspace_path = None
        notes = []
        inv = ws.get("investigation")
        if isinstance(inv, dict):
            tab._investigation = load_investigation(inv)
            tab._notebook_history = push_notebook_state(
                empty_notebook_history(), tab._investigation)
            tab._question_draft = None
            if self._stats_panel is not None:
                self._stats_panel._export_investigation = tab._investigation
            n = len(tab._investigation.get("bookmarks") or [])
            notes.append(f"investigation notebook ({n} bookmark{'' if n == 1 else 's'})")
        view = ws.get("view_state")
        if isinstance(view, dict) and _workspace_has_portable_view_state(view):
            # Modern portable schema (Desktop or Web) — restore through the
            # same path as standalone Session import, so cursors, marks,
            # view mode, orientation, filters, Find, highlight, Statistics
            # scope/collapsed state, and the open plot all come back.
            try:
                self._apply_portable_session_payload(view)
            except ValueError:
                pass
            else:
                cursors = view.get("cursors") or []
                n_cursors = sum(1 for c in cursors if isinstance(c, (int, float)))
                if n_cursors:
                    notes.append(f"{n_cursors} cursor{'' if n_cursors == 1 else 's'}")
                if self._bookmarks or self._annotations:
                    notes.append(f"{len(self._bookmarks)} bookmark(s), "
                                 f"{len(self._annotations)} annotation(s)")
                if self._measurements:
                    notes.append(f"{len(self._measurements)} measurement(s)")
        elif isinstance(view, dict):
            # Legacy Desktop workspace (pre-unification): reduced schema —
            # cursors, marks, scope, and a Desktop-only serialized viewport.
            cursors = view.get("cursors") or view.get("cursor_times") or []
            times = [int(t) for t in cursors if isinstance(t, (int, float))]
            if len(times) >= 1 and hasattr(self._view, "_scene"):
                self._view.begin_programmatic_viewport()
                try:
                    self._view._scene.clear_cursors()
                    for t in times:
                        self._view._scene.add_cursor(int(t))
                    self._view.cursors_changed.emit(self._view._scene.cursor_times())
                finally:
                    self._view.end_programmatic_viewport()
                notes.append(f"{len(times)} cursor{'' if len(times) == 1 else 's'}")

            bms, anns, max_id = [], [], 1
            for m in view.get("marks") or []:
                if not isinstance(m, dict):
                    continue
                try:
                    mid, ns = int(m.get("id")), int(m.get("ns"))
                except (TypeError, ValueError):
                    continue
                max_id = max(max_id, mid + 1)
                if str(m.get("type")) == "annotation":
                    anns.append(TraceAnnotation(id=mid, ns=ns, note=str(m.get("label") or "")))
                else:
                    bms.append(TraceBookmark(id=mid, ns=ns, label=str(m.get("label") or "")))
            if bms or anns:
                bms.sort(key=lambda b: b.ns)
                anns.sort(key=lambda a: a.ns)
                self._bookmarks = bms
                self._annotations = anns
                self._mark_next_id = max(int(view.get("markNextId") or 1), max_id)
                try:
                    self._rebuild_marks_list()
                except Exception:
                    pass
                notes.append(
                    f"{len(bms)} bookmark(s), {len(anns)} annotation(s)")

            if "scopeToCursors" in view and hasattr(self._stats_panel, "_scope_cb"):
                want_scope = bool(view.get("scopeToCursors", True))
                self._stats_panel._scope_cb.blockSignals(True)
                self._stats_panel._scope_cb.setChecked(want_scope)
                self._stats_panel._scope_cb.blockSignals(False)
                self._stats_panel._on_scope_toggled(want_scope)
                self._update_cursor_scope_banner()

            vp_raw = view.get("viewport_desktop")
            if isinstance(vp_raw, str) and vp_raw:
                vp = viewport_from_json(vp_raw)
                if vp is not None and hasattr(tab, "vm"):
                    tab.vm.viewport = vp
                    apply_viewport(tab.view, vp)

        if ws.get("ai_case"):
            panel = getattr(self, "_ai_panel", None)
            if panel is not None and hasattr(panel, "restore_workspace_ai_case"):
                try:
                    if panel.restore_workspace_ai_case(ws["ai_case"]):
                        notes.append("AI investigation")
                except Exception:
                    pass

        # The status bar has one message: the warnings go in front of it.
        warnings = list(ws.get("warnings") or [])
        if ws.get("read_only"):
            warnings.append("workspace written by a newer BTFViewer — opened read-only")
        extras = []
        if ws.get("health"):
            extras.append("trace health")
        if ws.get("findings"):
            extras.append(f"{len(ws['findings'])} finding(s)")
        if ws.get("report_html"):
            extras.append("HTML report")
        msg = f"Workspace opened — restored {', '.join(notes) or 'trace only'}"
        if extras:
            msg += f"; also carries {', '.join(extras)}"
        if warnings:
            msg = f"Warning: {'; '.join(warnings)}. {msg}"
        self.statusBar().showMessage(msg, 12000 if warnings else 6000)

    def _save_recent_files(self, path: str) -> None:
        # (The trace of a package is a temporary copy: list the package.)
        norm = _normalize_open_path(stage_package(path) or path)
        # Load existing JSON list
        self._settings.refresh("files", "recent_json")
        raw_json = self._settings.get("files", "recent_json", "")
        try:
            entries = json.loads(raw_json) if raw_json.strip() else []
        except (json.JSONDecodeError, ValueError):
            entries = []
        # Remove any existing entry for this path
        entries = [e for e in entries if e.get("path") != norm]
        # Build new entry with metadata (zip::member → size the archive)
        try:
            size_path, _member = _split_zip_member_path(norm)
            size  = os.path.getsize(size_path)
            mtime = int(os.path.getmtime(size_path))
        except OSError:
            size, mtime = 0, 0
        entries.insert(0, {"path": norm, "size": size, "mtime": mtime})
        self._settings.set("files", "recent_json", json.dumps(entries[:8], ensure_ascii=True), flush=False)
        # Keep legacy key for backwards compatibility
        self._settings.set("files", "recent", "|".join(e["path"] for e in entries[:8]), flush=False)

    def _recent_entries(self) -> List[dict]:
        """The last opened files, the latest first."""
        raw_json = self._settings.get("files", "recent_json", "")
        try:
            entries = json.loads(raw_json) if raw_json.strip() else []
        except (json.JSONDecodeError, ValueError):
            entries = []
        # Fall back to legacy pipe-separated list
        if not entries:
            raw = self._settings.get("files", "recent", "")
            entries = [{"path": p} for p in raw.split("|") if p.strip()]
        return [e for e in entries if e.get("path")]

    @staticmethod
    def _recent_label(entry: dict) -> str:
        parts = entry["path"].replace("\\", "/").split("/")
        label = "/".join(parts[-2:]) if len(parts) >= 2 else parts[-1]
        size = entry.get("size", 0)
        mtime = entry.get("mtime", 0)
        meta_parts = []
        if size > 0:
            if size >= 1_048_576:
                meta_parts.append(f"{size / 1_048_576:.1f} MB")
            elif size >= 1024:
                meta_parts.append(f"{size // 1024} KB")
            else:
                meta_parts.append(f"{size} B")
        if mtime > 0:
            dt = datetime.datetime.fromtimestamp(mtime)
            meta_parts.append(dt.strftime("%Y-%m-%d"))
        return f"{label}  [{', '.join(meta_parts)}]" if meta_parts else label

    def _rebuild_recent_menu(self) -> None:
        self._recent_menu.clear()
        entries = self._recent_entries()
        self._rebuild_welcome_recent(entries)
        if not entries:
            act = self._recent_menu.addAction("No recent files")
            act.setEnabled(False)
            return
        for entry in entries:
            p = entry["path"]
            self._recent_menu.addAction(
                self._recent_label(entry), lambda checked=False, _p=p: self._open_file(_p)) \
                .setToolTip(p)

    def _rebuild_welcome_recent(self, entries: List[dict]) -> None:
        """The same files on the page shown while no trace is open."""
        lay = self._welcome_recent_lay
        while lay.count():
            old = lay.takeAt(0).widget()
            if old is not None:
                old.hide()
                old.deleteLater()
        self._welcome_recent.setVisible(bool(entries))
        if not entries:
            return
        head = QLabel("Recent")
        head.setObjectName("welcome_recent_hdr")
        head.setContentsMargins(10, 0, 0, 8)
        lay.addWidget(head)
        icon = _svg_icon(_IC_OPEN, str(_palette_ui_tokens()["fg_dim"]), 16)
        for entry in entries[:6]:
            p = entry["path"]
            btn = QPushButton()
            btn.setText(btn.fontMetrics().elidedText(
                self._recent_label(entry), Qt.TextElideMode.ElideMiddle, 420))
            btn.setObjectName("welcome_recent")
            btn.setIcon(icon)
            btn.setToolTip(p)
            btn.setCursor(Qt.CursorShape.PointingHandCursor)
            btn.clicked.connect(lambda checked=False, _p=p: self._open_file(_p))
            lay.addWidget(btn)

    def _trace_state_key(self, path: str) -> str:
        norm = os.path.abspath(path)
        digest = hashlib.sha256(norm.encode("utf-8")).hexdigest()[:16]
        return f"trace_{digest}"

    def _save_current_trace_state(self) -> None:
        if not self._current_file:
            return
        self._persist_trace_state(
            self._current_file, self._bookmarks, self._annotations, self._measurements,
            self._mark_next_id)

    def _persist_trace_state(self, path: str, bookmarks, annotations, measurements,
                             mark_next_id: int) -> None:
        if not path:
            return
        payload = None
        if bookmarks or annotations or measurements:
            payload = json.dumps({
                "next_id": mark_next_id,
                "bookmarks": [{"id": b.id, "ns": b.ns, "label": b.label} for b in bookmarks],
                "annotations": [{"id": a.id, "ns": a.ns, "note": a.note} for a in annotations],
                "measurements": [m.to_mark() for m in measurements],
            }, ensure_ascii=True)
        # A trace without marks takes no entry, so that it pushes out no other's.
        self._settings.remember("trace_state", self._trace_state_key(path), payload, 8)
        self._settings.flush()

    def _load_trace_state(self, path: str) -> None:
        self._bookmarks = []
        self._annotations = []
        self._measurements = []
        self._mark_next_id = 1
        key = self._trace_state_key(path)
        self._settings.refresh("trace_state", key)
        self._settings.touch("trace_state", key)  # in use again: the last to go
        raw = self._settings.get("trace_state", key, "")
        if raw.strip():
            try:
                payload = json.loads(raw)
                max_id = 0
                for entry in payload.get("bookmarks", []):
                    bid = int(entry.get("id", 0))
                    if bid <= 0:
                        bid = max_id + 1
                    b = TraceBookmark(bid, int(entry.get("ns", 0)), str(entry.get("label", "")).strip())
                    if self._trace is not None:
                        b = TraceBookmark(bid, max(0, min(b.ns, self._trace.time_max)), b.label)
                    self._bookmarks.append(b)
                    max_id = max(max_id, b.id)
                for entry in payload.get("annotations", []):
                    note = str(entry.get("note", "")).strip()
                    aid = int(entry.get("id", 0))
                    if aid <= 0:
                        aid = max_id + 1
                    a = TraceAnnotation(aid, int(entry.get("ns", 0)), note)
                    if self._trace is not None:
                        a = TraceAnnotation(aid, max(0, min(a.ns, self._trace.time_max)), a.note)
                    self._annotations.append(a)
                    max_id = max(max_id, a.id)
                for entry in payload.get("measurements", []):
                    try:
                        m = TraceMeasurement.from_mark(entry, max_id + 1)
                    except (KeyError, TypeError, ValueError):
                        continue
                    self._measurements.append(m)
                    max_id = max(max_id, m.id)
                self._mark_next_id = max(int(payload.get("next_id", 0)), max_id + 1)
            except (ValueError, TypeError):
                pass
        if self._mark_next_id < 1:
            self._mark_next_id = 1
        self._rebuild_bookmark_list()
        self._rebuild_annotation_list()

    def _jump_to_ns(self, ns: int) -> None:
        if self._trace is None:
            return
        self._view.scroll_to_ns(ns)

    def _scroll_to_segment(self, seg) -> None:
        """Scroll to and highlight *seg* without placing a cursor."""
        if self._trace is None or seg is None:
            return
        self._view.scroll_to_ns(seg.start)
        sc = self._view._scene
        mk = _task_merge_key(seg.task)
        core_name = seg.core if sc._view_mode == "core" else None
        span = sc.task_orth_scene_span(mk, core_name=core_name)
        if span is not None:
            orth = (span[0] + span[1]) / 2
            time_coord = sc.ns_to_scene_coord(seg.start)
            if sc._horizontal:
                self._view.centerOn(time_coord, orth)
            else:
                self._view.centerOn(orth, time_coord)
            self._view.viewport().update()
        sc.set_highlighted_segment(seg)

    def _scroll_to_interval(self, inst: "IntervalInstance", mark_ns: int) -> None:
        """Zoom to and scroll vertically to an interval instance (statistics plot drill-down)."""
        if self._trace is None or inst is None:
            return
        sc = self._view._scene
        vp = self._view.viewport().rect()
        is_horiz = sc._horizontal
        vp_px = max(vp.width() if is_horiz else vp.height(), 100)
        margin = max(1, (inst.stop_ns - inst.start_ns) // 10)
        ns_lo = max(self._trace.time_min, inst.start_ns - margin)
        ns_hi = min(self._trace.time_max, inst.stop_ns + margin)
        self._view._fit_mode = False
        sc.zoom_to_range(ns_lo, ns_hi, vp_px)
        sc.set_highlighted_interval(inst, mark_ns)
        center_ns = mark_ns if mark_ns is not None else (inst.start_ns + inst.stop_ns) // 2
        span = sc.interval_orth_scene_span(inst.id)
        self._view.center_time_on(
            center_ns, (span[0] + span[1]) / 2 if span is not None else None)
        self._view.zoom_changed.emit(sc.timescale_per_px)
        self._view.viewport().update()

    def _scroll_to_tag_sample(self, sample: "TagSample", mark_ns: int) -> None:
        """Zoom to and scroll vertically to a tag STI sample."""
        if self._trace is None or sample is None:
            return
        sc = self._view._scene
        vp = self._view.viewport().rect()
        is_horiz = sc._horizontal
        vp_px = max(vp.width() if is_horiz else vp.height(), 100)
        center_ns = mark_ns if mark_ns is not None else sample.time_ns
        span = max(1000, (self._trace.time_max - self._trace.time_min) // 200)
        ns_lo = max(self._trace.time_min, center_ns - span)
        ns_hi = min(self._trace.time_max, center_ns + span)
        self._view._fit_mode = False
        sc.zoom_to_range(ns_lo, ns_hi, vp_px)
        orth_span = sc.sti_channel_orth_scene_span(sample.channel)
        self._view.center_time_on(
            center_ns,
            (orth_span[0] + orth_span[1]) / 2 if orth_span is not None else None)
        self._view.zoom_changed.emit(sc.timescale_per_px)
        self._view.viewport().update()

    def _scroll_to_sync_issue(self, iss: "SyncIssueRef", mark_ns: int) -> None:
        """Zoom to and highlight a mutex/sem pairing issue."""
        if self._trace is None or iss is None:
            return
        sc = self._view._scene
        vp = self._view.viewport().rect()
        is_horiz = sc._horizontal
        vp_px = max(vp.width() if is_horiz else vp.height(), 100)
        seg = _segment_at_core_time(self._trace.core_segs, iss.core, iss.time_ns,
                                    self._trace.core_seg_starts)
        center_ns = mark_ns if mark_ns is not None else iss.time_ns
        if seg is not None:
            margin = max(1, (seg.end - seg.start) // 10)
            ns_lo = max(self._trace.time_min, seg.start - margin)
            ns_hi = min(self._trace.time_max, seg.end + margin)
            sc.set_highlighted_segment(seg)
        else:
            span = max(1000, (self._trace.time_max - self._trace.time_min) // 200)
            ns_lo = max(self._trace.time_min, iss.time_ns - span)
            ns_hi = min(self._trace.time_max, iss.time_ns + span)
            sc.set_highlighted_segment(None)
        self._view._fit_mode = False
        sc.zoom_to_range(ns_lo, ns_hi, vp_px)
        span = None
        if seg is not None:
            mk = _task_merge_key(seg.task)
            core_name = seg.core if sc._view_mode == "core" else None
            span = sc.task_orth_scene_span(mk, core_name=core_name)
        self._view.center_time_on(
            center_ns, (span[0] + span[1]) / 2 if span is not None else None)
        self._view.zoom_changed.emit(sc.timescale_per_px)
        self._view.viewport().update()

    def _scroll_to_priority_episode(self, ep: "PriorityEpisode", mark_ns: int) -> None:
        """Zoom to a priority boost episode and highlight the task row."""
        if self._trace is None or ep is None:
            return
        sc = self._view._scene
        vp = self._view.viewport().rect()
        is_horiz = sc._horizontal
        vp_px = max(vp.width() if is_horiz else vp.height(), 100)
        margin = max(1, (ep.stop_ns - ep.start_ns) // 10)
        ns_lo = max(self._trace.time_min, ep.start_ns - margin)
        ns_hi = min(self._trace.time_max, ep.stop_ns + margin)
        self._view._fit_mode = False
        sc.zoom_to_range(ns_lo, ns_hi, vp_px)
        sc.set_highlighted_task(ep.mk, locked=True)
        center_ns = mark_ns if mark_ns is not None else (ep.start_ns + ep.stop_ns) // 2
        span = sc.task_orth_scene_span(ep.mk)
        self._view.center_time_on(
            center_ns, (span[0] + span[1]) / 2 if span is not None else None)
        self._view.zoom_changed.emit(sc.timescale_per_px)
        self._view.viewport().update()

    def _on_segment_jump(self, ns: int) -> None:
        """Scroll the timeline to *ns* (non-annotation stats jumps, e.g. TICK gaps)."""
        if self._trace is None:
            return
        self._record_evidence_jump({
            "time": int(ns),
            "source_metric": SHOW_ON_TIMELINE_LABEL,
        })
        self._view.scroll_to_ns(ns)

    def _on_stats_core_clicked(self, core: str) -> None:
        """Core Time Breakdown row click: Core View + expand + scroll (web parity)."""
        if self._trace is None or not core:
            return
        self._ai_highlight_task(str(core))

    def _on_explore_range(self, spec) -> None:
        """Zoom, place C1–C2, highlight, and scroll the matching Statistics section."""
        if self._trace is None or not isinstance(spec, dict):
            return
        try:
            lo = int(spec.get("lo"))
            hi = int(spec.get("hi"))
        except (TypeError, ValueError):
            return
        if hi <= lo:
            hi = lo + 1
        view = getattr(self, "_view", None)
        if view is None:
            return
        if view._scene.cursor_times() != [lo, hi]:
            self._push_undo_snapshot()
        defer_refresh = self._defer_stats_refresh
        self._defer_stats_refresh = True
        view.begin_programmatic_viewport()
        try:
            view._scene.clear_cursors()
            view._scene.add_cursor(lo)
            view._scene.add_cursor(hi)
            view.cursors_changed.emit(view._scene.cursor_times())
        finally:
            self._defer_stats_refresh = defer_refresh
            view.end_programmatic_viewport()
        if hasattr(self, "_stats_panel"):
            self._stats_panel._scope_to_cursors = True
            self._stats_panel.set_cursor_times(
                view._scene.cursor_times(), refresh_stats=True)
            self._update_cursor_scope_banner()
            self._refresh_trace_health()
        self._ai_zoom_to_range(lo, hi)
        mk = str(spec.get("mk") or "")
        if mk:
            self._ai_highlight_task(mk)
        ns = spec.get("ns")
        if ns is not None:
            try:
                self._view.scroll_to_ns(int(ns))
            except (TypeError, ValueError):
                pass
        section = str(spec.get("section") or "")
        if section and hasattr(self, "_stats_panel"):
            self._stats_panel.scroll_to_section(section)

    def _on_stats_plot_point_clicked(self, payload, mark_ns: int, note: str) -> None:
        """Metrics plot / table click: jump/highlight and add an annotation with *note*."""
        if self._trace is None:
            return
        stay_tab = self._panel_tabs.currentIndex() if hasattr(self, "_panel_tabs") else None
        if isinstance(payload, TaskSegment):
            self._scroll_to_segment(payload)
        elif isinstance(payload, IntervalInstance):
            self._scroll_to_interval(payload, mark_ns)
        elif isinstance(payload, TagSample):
            self._scroll_to_tag_sample(payload, mark_ns)
        elif isinstance(payload, PriorityEpisode):
            self._scroll_to_priority_episode(payload, mark_ns)
        elif isinstance(payload, SyncIssueRef):
            self._scroll_to_sync_issue(payload, mark_ns)
        elif _plot_point_endpoints(payload) is not None:
            a, b = _plot_point_endpoints(payload)
            sc = self._view._scene
            vp = self._view.viewport().rect()
            vp_px = max(vp.width() if sc._horizontal else vp.height(), 100)
            margin = max(1, (b - a) // 10)
            self._view._fit_mode = False
            sc.zoom_to_range(max(self._trace.time_min, a - margin),
                             min(self._trace.time_max, b + margin), vp_px)
            self._view.scroll_to_ns((a + b) // 2)
        else:
            seg = _plot_point_segment(self._trace, payload)
            if seg is not None:
                self._scroll_to_segment(seg)
            else:
                self._view.scroll_to_ns(mark_ns)
        ends = _plot_point_endpoints(payload)
        if ends is not None and ends[1] > ends[0]:
            start_note, end_note = _plot_point_endpoint_notes(note)
            self._ensure_stats_plot_annotation(ends[0], start_note)
            self._ensure_stats_plot_annotation(ends[1], end_note)
        else:
            self._ensure_stats_plot_annotation(mark_ns, note)
        # Annotation list rebuild can steal focus onto the Marks tab (Qt).
        if stay_tab is not None and self._panel_tabs.currentIndex() != stay_tab:
            self._panel_tabs.setCurrentIndex(stay_tab)

    def _ensure_stats_plot_annotation(self, mark_ns: int, note: str) -> None:
        """Add a stats-plot annotation unless one already exists at the same point."""
        note = note or ""
        for ann in self._annotations:
            if ann.ns == mark_ns and ann.note == note:
                return
        self._add_annotation_with_note(mark_ns, note, show_marks_panel=False)

    def _toggle_mark_near_ns(self, kind: str, ns: int) -> bool:
        """Remove a bookmark/annotation already near *ns* instead of stacking a
        duplicate — matches the cursor 'C' toggle (press again to clear).
        Returns True if an existing mark was removed."""
        marks = self._bookmarks if kind == "bookmark" else self._annotations
        if not marks:
            return False
        coord = self._view._scene.ns_to_scene_coord(ns)
        th = self._view._cursor_drag_threshold
        for m in marks:
            if abs(self._view._scene.ns_to_scene_coord(m.ns) - coord) <= th:
                self._push_undo_snapshot()
                marks.remove(m)
                self._rebuild_marks_list()
                self._save_current_trace_state()
                return True
        return False

    def _add_bookmark_at_center(self) -> None:
        if self._trace is None:
            return
        # Priority: hover position -> first placed cursor -> viewport centre
        hover_ns   = self._view._scene._hover_ns
        cursor_times = self._view._scene.cursor_times()
        ns = (hover_ns if hover_ns is not None
              else cursor_times[0] if cursor_times
              else self._view.view_center_ns())
        if self._toggle_mark_near_ns("bookmark", ns):
            return
        self._push_undo_snapshot()
        unit = self._current_time_unit()
        label = f"Bookmark @{_format_time_web(ns, unit, decimals=self._time_decimals_val)}"
        self._bookmarks.append(TraceBookmark(id=self._mark_next_id, ns=ns, label=label))
        self._mark_next_id += 1
        self._bookmarks.sort(key=lambda b: b.ns)
        self._rebuild_bookmark_list()
        self._save_current_trace_state()

    def _add_measurement(self, ns_a: int, ns_b: int, row: str) -> None:
        """Keep the time between two points measured with Ctrl+drag (undoable)."""
        if self._trace is None:
            return
        self._push_undo_snapshot()
        self._measurements.append(TraceMeasurement(
            id=self._mark_next_id, ns=min(ns_a, ns_b), end=max(ns_a, ns_b), row=row))
        self._mark_next_id += 1
        self._measurements.sort(key=lambda m: m.ns)
        self._rebuild_marks_list()
        self._save_current_trace_state()

    def _on_measurement_dragging(self, mark_id: int, ns: int, end: int, row: str) -> None:
        """A kept measurement follows the pointer; it is stored once let go."""
        m = next((m for m in self._measurements if m.id == mark_id), None)
        if m is None or (m.ns, m.end, m.row) == (ns, end, row):
            return
        m.ns, m.end, m.row = ns, end, row
        self._measurements.sort(key=lambda m: m.ns)
        self._rebuild_marks_list()

    def _delete_selected_mark(self) -> None:
        """Delete the currently-selected row in the flattened Marks list."""
        item = self._marks_list.currentItem()
        if item is None:
            return
        kind = str(item.data(Qt.ItemDataRole.UserRole + 2))
        mid = int(item.data(Qt.ItemDataRole.UserRole))
        self._on_mark_row_delete(kind, mid)

    def _on_mark_row_delete(self, kind: str, mark_id: int) -> None:
        self._push_undo_snapshot()
        if kind == "annotation":
            self._annotations[:] = [a for a in self._annotations if a.id != mark_id]
        elif kind == "measurement":
            self._measurements[:] = [m for m in self._measurements if m.id != mark_id]
        else:
            self._bookmarks[:] = [b for b in self._bookmarks if b.id != mark_id]
        self._rebuild_marks_list()
        self._save_current_trace_state()

    def _on_mark_row_jump(self, item: QListWidgetItem, ns: int) -> None:
        self._marks_list.setCurrentItem(item)
        if str(item.data(Qt.ItemDataRole.UserRole + 2)) == "measurement":
            mid = int(item.data(Qt.ItemDataRole.UserRole))
            m = next((m for m in self._measurements if m.id == mid), None)
            if m is not None:
                self._view.show_measurement(m)
            return
        self._jump_to_ns(int(ns))

    def _on_mark_label_edited(self, mark_id: int, kind: str, new_text: str) -> None:
        if kind == "annotation":
            for a in self._annotations:
                if a.id == mark_id:
                    a.note = new_text
                    break
        elif kind == "measurement":
            for m in self._measurements:
                if m.id == mark_id:
                    m.label = new_text
                    break
            self._view._scene.set_measurements(self._measurements)
        else:
            unit = self._current_time_unit()
            for b in self._bookmarks:
                if b.id == mark_id:
                    b.label = new_text or f"Bookmark @{_format_time_web(b.ns, unit, decimals=self._time_decimals_val)}"
                    break
        self._recompute_find_hits()
        self._save_current_trace_state()

    def _add_annotation_at_center(self) -> None:
        if self._trace is None:
            return
        # Priority: hover position -> first placed cursor -> viewport centre
        # (same priority as _add_bookmark_at_center, for consistency).
        hover_ns   = self._view._scene._hover_ns
        cursor_times = self._view._scene.cursor_times()
        ns = (hover_ns if hover_ns is not None
              else cursor_times[0] if cursor_times
              else self._view.view_center_ns())
        if self._toggle_mark_near_ns("annotation", ns):
            return
        self._push_undo_snapshot()
        self._annotations.append(TraceAnnotation(id=self._mark_next_id, ns=ns, note=""))
        self._mark_next_id += 1
        self._annotations.sort(key=lambda a: a.ns)
        self._rebuild_marks_list()
        self._save_current_trace_state()

    def _add_bookmark_at_ns(self, ns: int) -> None:
        """Add a bookmark at an explicit timestamp (e.g. from right-click)."""
        if self._trace is None:
            return
        self._push_undo_snapshot()
        unit = self._current_time_unit()
        label = f"Bookmark @{_format_time_web(ns, unit, decimals=self._time_decimals_val)}"
        self._bookmarks.append(TraceBookmark(id=self._mark_next_id, ns=ns, label=label))
        self._mark_next_id += 1
        self._bookmarks.sort(key=lambda b: b.ns)
        self._rebuild_marks_list()
        self._save_current_trace_state()
        self._focus_panel_tab(_PANEL_TAB_MARKS, keep_focus_mode=True)

    def _add_annotation_at_ns(self, ns: int) -> None:
        """Add an annotation at timestamp with an empty note."""
        self._add_annotation_with_note(ns, "")

    def _add_annotation_with_note(
        self, ns: int, note: str, *, focus_annotation_tab: bool = False,
        show_marks_panel: bool = False, push_undo: bool = True,
    ) -> None:
        """Add an annotation at *ns* with the given note text."""
        if self._trace is None:
            return
        tmin = int(self._trace.time_min)
        tmax = int(self._trace.time_max)
        if tmax < tmin:
            tmax = tmin
        ns = max(tmin, min(tmax, int(ns)))
        if push_undo:
            self._push_undo_snapshot()
        ann_id = self._mark_next_id
        self._annotations.append(TraceAnnotation(id=ann_id, ns=ns, note=note or ""))
        self._mark_next_id += 1
        self._annotations.sort(key=lambda a: a.ns)
        self._rebuild_marks_list()
        self._save_current_trace_state()
        if focus_annotation_tab:
            self._focus_marks_annotation_panel(ann_id)
        elif show_marks_panel:
            self._focus_panel_tab(_PANEL_TAB_MARKS, keep_focus_mode=True)

    def _clear_all_bookmarks(self) -> None:
        """Remove every bookmark (undoable)."""
        if not self._bookmarks:
            return
        self._push_undo_snapshot()
        self._bookmarks.clear()
        self._rebuild_marks_list()
        self._save_current_trace_state()

    def _clear_all_annotations(self) -> None:
        """Remove every annotation (undoable)."""
        if not self._annotations:
            return
        self._push_undo_snapshot()
        self._annotations.clear()
        self._rebuild_marks_list()
        self._save_current_trace_state()

    def _clear_all_measurements(self) -> None:
        """Remove every measurement (undoable)."""
        if not self._measurements:
            return
        self._push_undo_snapshot()
        self._measurements.clear()
        self._rebuild_marks_list()
        self._save_current_trace_state()

    def _clear_all_marks(self) -> None:
        """Clear cursors, bookmarks, annotations, and measurements in one undo step."""
        has_cursors = bool(self._view._scene.cursor_times())
        has_bm = bool(self._bookmarks)
        has_an = bool(self._annotations)
        has_ms = bool(self._measurements)
        if not (has_cursors or has_bm or has_an or has_ms):
            return
        self._push_undo_snapshot()
        if has_cursors:
            self._view._scene.clear_cursors()
            self._view.cursors_changed.emit([])
        if has_bm:
            self._bookmarks.clear()
        if has_an:
            self._annotations.clear()
        if has_ms:
            self._measurements.clear()
        if has_bm or has_an or has_ms:
            self._rebuild_marks_list()
            self._save_current_trace_state()

    def _rebuild_bookmark_list(self) -> None:
        self._rebuild_marks_list()

    def _rebuild_annotation_list(self) -> None:
        self._rebuild_marks_list()

    def _rebuild_marks_list(self) -> None:
        """Repopulate the flattened Marks list (every kind of mark, by time)."""
        stay_tab = self._panel_tabs.currentIndex() if hasattr(self, "_panel_tabs") else None
        lst = self._marks_list
        lst.clear()
        if self._trace is not None:
            unit = self._current_time_unit()
            rows = []
            for b in self._bookmarks:
                label = b.label or f"Bookmark @{_format_time_web(b.ns, unit, decimals=self._time_decimals_val)}"
                rows.append(("bookmark", b.id, b.ns, label))
            for a in self._annotations:
                rows.append(("annotation", a.id, a.ns, a.note or ""))
            for m in self._measurements:
                rows.append(("measurement", m.id, m.ns, m.label))
            ends = {m.id: m.end for m in self._measurements}
            rows.sort(key=lambda r: r[2])
            for kind, mid, ns, text in rows:
                time_str = _format_time_web(ns, unit, decimals=self._time_decimals_val)
                tooltip = f"{kind.capitalize()} @ {time_str}"
                if kind == "measurement":
                    end_str = _format_time_web(ends[mid], unit, decimals=self._time_decimals_val)
                    tooltip = f"Measurement: {time_str} → {end_str}"
                    time_str = "Δ " + _format_time_web(
                        ends[mid] - ns, unit, decimals=self._time_decimals_val)
                item = QListWidgetItem()
                item.setData(Qt.ItemDataRole.UserRole, int(mid))
                item.setData(Qt.ItemDataRole.UserRole + 1, int(ns))
                item.setData(Qt.ItemDataRole.UserRole + 2, kind)
                item.setSizeHint(QSize(0, max(30, _row_h() + 4)))
                lst.addItem(item)
                row_w = _MarkRowWidget(kind, mid, ns, text, time_str, tooltip)
                row_w.labelEdited.connect(self._on_mark_label_edited)
                row_w.deleteRequested.connect(self._on_mark_row_delete)
                row_w.jumpRequested.connect(
                    lambda ns=ns, it=item: self._on_mark_row_jump(it, ns))
                lst.setItemWidget(item, row_w)
            self._view._scene.set_marks(self._bookmarks, self._annotations)
            self._view._scene.set_measurements(self._measurements)
            self._view._has_bookmarks = bool(self._bookmarks)
            self._view._has_annotations = bool(self._annotations)
            self._view._has_measurements = bool(self._measurements)
        n = len(self._bookmarks) + len(self._annotations) + len(self._measurements)
        if hasattr(self, "_marks_card_marks"):
            self._marks_card_marks.set_count(str(n) if n else None)
        # Web swaps the list out for the hint when there are no marks.
        _has_marks = n > 0 and self._trace is not None
        self._marks_list.setVisible(_has_marks)
        self._marks_empty_hint.setVisible(n == 0 and self._trace is not None)
        if hasattr(self, "_marks_export_btn"):
            self._marks_export_btn.setEnabled(_has_marks)
        if hasattr(self, "_marks_clear_b_btn"):
            self._marks_clear_b_btn.setEnabled(bool(self._bookmarks))
        if hasattr(self, "_marks_clear_a_btn"):
            self._marks_clear_a_btn.setEnabled(bool(self._annotations))
            self._marks_clear_m_btn.setEnabled(bool(self._measurements))
        # Updating the list on a hidden tab can make QTabWidget switch to
        # Marks; keep the user on Statistics / Find / AI / …
        if stay_tab is not None and self._panel_tabs.currentIndex() != stay_tab:
            self._panel_tabs.setCurrentIndex(stay_tab)

    def _focus_marks_annotation_panel(self, annotation_id: Optional[int] = None) -> None:
        """Show the Marks panel, optionally selecting/scrolling to a mark row."""
        self._show_marks = True
        self._sync_panel_tab_visibility()
        self._focus_panel_tab(_PANEL_TAB_MARKS)
        if annotation_id is not None:
            for row in range(self._marks_list.count()):
                item = self._marks_list.item(row)
                if item is not None and int(item.data(Qt.ItemDataRole.UserRole)) == annotation_id:
                    self._marks_list.setCurrentItem(item)
                    self._marks_list.scrollToItem(item)
                    break

    def _typing_focus_active(self) -> bool:
        fw = QApplication.focusWidget()
        return fw is not None and isinstance(
            fw, (QLineEdit, QSpinBox, QDoubleSpinBox, QComboBox))

    def _pan_timeline_arrow(self, key: Qt.Key) -> None:
        """Application-level arrow pan when focus is not in a text/spin field."""
        if self._typing_focus_active():
            return
        view = self._view
        sc = view._scene
        if sc._trace is None:
            return
        horiz = sc._horizontal
        if horiz:
            time_fwd, time_back = Qt.Key.Key_Right, Qt.Key.Key_Left
            row_fwd, row_back = Qt.Key.Key_Down, Qt.Key.Key_Up
        else:
            time_fwd, time_back = Qt.Key.Key_Down, Qt.Key.Key_Up
            row_fwd, row_back = Qt.Key.Key_Right, Qt.Key.Key_Left
        if key in (time_fwd, time_back):
            view._pan_time_axis_px(
                view._time_axis_step_px() if key == time_fwd
                else -view._time_axis_step_px())
        elif key in (row_fwd, row_back):
            view._pan_orth_axis_px(
                view._orth_axis_step_px() if key == row_fwd
                else -view._orth_axis_step_px())

    def _focus_find(self) -> None:
        """Show the Find tab and focus the search field."""
        self._show_find = True
        self._act_show_find.setChecked(True)
        self._sync_panel_tab_visibility()
        self._focus_panel_tab(_PANEL_TAB_FIND)
        self._find_input.setFocus()
        self._find_input.selectAll()
        self._recompute_find_hits()

    def _set_find_ui_state(self, has_query: bool, n_hits: int,
                           note: Optional[str] = None) -> None:
        """Toggle the browser-style Find chrome: \u2039 \u203a steppers, empty state,
        and the "no matches" note (web: FindPanel disabled steppers /
        <div class="find-empty"> / <p class="find-note">)."""
        if hasattr(self, "_find_prev_btn"):
            self._find_prev_btn.setEnabled(n_hits > 0)
            self._find_next_btn.setEnabled(n_hits > 0)
        if hasattr(self, "_find_empty"):
            self._find_empty.setVisible(not has_query)
        if hasattr(self, "_find_note"):
            self._find_note.setText(note or "")
            self._find_note.setVisible(bool(note))

    def _sync_find_icons(self, c: dict) -> None:
        """The magnifiers and the ‹ › of the Find page in the colors *c*."""
        if not hasattr(self, "_find_lens"):
            return
        self._find_lens.setIcon(_svg_icon(_IC_FIND, c["fg_dim"], 15))
        self._find_empty_icon.setPixmap(
            _svg_icon(_IC_FIND, c["disabled"], 28).pixmap(28, 28))
        for btn, glyph in ((self._find_prev_btn, "left"), (self._find_next_btn, "right")):
            icon = _glyph_icon(glyph, c["text"], 16)
            icon.addPixmap(_glyph_icon(glyph, c["disabled"], 16).pixmap(16, 16),
                           QIcon.Mode.Disabled)
            btn.setIcon(icon)

    def _apply_find_example(self, query: str) -> None:
        """Example-chip click in the Find empty state."""
        self._find_input.setText(query)
        self._find_input.setFocus()

    def _set_find_counter(self, text: str) -> None:
        """Update both the Find-panel counter and the status-bar Find pill."""
        if hasattr(self, "_find_status"):
            self._find_status.setText(text)
        btn = getattr(self, "_status_find_btn", None)
        if btn is not None:
            btn.setText(f" Find {text} " if text else "")
            btn.setVisible(bool(text))

    def _recompute_find_hits(self) -> None:
        vm = self._active_tab_vm
        q = self._find_input.text() if hasattr(self, "_find_input") else ""
        has_q = bool(str(q).strip())
        if vm is None or self._trace is None:
            self._set_find_counter("")
            self._set_find_ui_state(has_q, 0, None)
            self._view._scene.set_find_hits([])
            return
        vm.find_query = q
        mode = self._find_mode_combo.currentData()
        vm.find_mode = str(mode) if mode else normalize_find_mode(
            self._find_mode_combo.currentText())
        vm.recompute_find_hits()
        n = len(vm.find_hits)
        self._view._scene.set_find_hits(vm.find_hits)
        if not vm.find_hits:
            self._set_find_marker_ns(None)
        # Inline "N / M" counter (web: FindPanel counterText).
        if n:
            pos = self._find_hit_idx + 1 if self._find_hit_idx >= 0 else 1
            self._set_find_counter(f"{pos} / {n}")
        else:
            self._set_find_counter("")
        note = "" if (not has_q or n) else (
            f"{empty_state_message('no_find_hits')} "
            "Try a different Match mode.")
        self._set_find_ui_state(has_q, n, note)

    def _on_find_mode_changed(self, _index: int = 0) -> None:
        self._update_find_mode_help()
        self._recompute_find_hits()

    def _update_find_mode_help(self) -> None:
        help_lbl = getattr(self, "_find_mode_help", None)
        if help_lbl is None:
            return
        mode = self._find_mode_combo.currentData()
        if not mode:
            mode = self._find_mode_combo.currentText()
        help_lbl.setText(find_mode_help(str(mode or "contains")))
        tip = find_mode_help(str(mode or "contains"))
        self._find_mode_combo.setToolTip(tip)

    def _find_next(self) -> None:
        self._step_find_hit(forward=True)

    def _find_prev(self) -> None:
        self._step_find_hit(forward=False)

    def _step_find_hit(self, forward: bool) -> None:
        if not self._find_hits:
            return
        n = len(self._find_hits)
        if self._find_hit_idx < 0:
            # No previous jump - seed from viewport position.
            now = self._view.view_center_ns()
            if forward:
                idx = bisect_right(self._find_hits, now) % n
            else:
                idx = (bisect_left(self._find_hits, now) - 1) % n
        else:
            if forward:
                idx = (self._find_hit_idx + 1) % n
            else:
                idx = (self._find_hit_idx - 1) % n
        self._find_hit_idx = idx
        self._jump_to_ns(self._find_hits[idx])
        self._set_find_marker_ns(self._find_hits[idx])
        self._set_find_counter(f"{idx + 1} / {n}")

    def _set_find_marker_ns(self, ns: Optional[int]) -> None:
        self._find_marker_ns = ns
        self._refresh_find_marker()

    def _clear_find_marker_items(self) -> None:
        sc = self._view._scene
        for item in self._find_marker_items:
            try:
                sc.removeItem(item)
            except RuntimeError:
                pass
        self._find_marker_items = []

    def _refresh_find_marker(self) -> None:
        self._clear_find_marker_items()
        if self._find_marker_ns is None or self._trace is None:
            return
        sc = self._view._scene
        coord = sc.ns_to_scene_coord(self._find_marker_ns)
        scene_r = sc.sceneRect()
        color = QColor(str(self._theme_tokens(self._is_dark)["warning"]))
        pen = QPen(color, 1.5, Qt.PenStyle.DotLine)
        if sc._horizontal:
            line = QGraphicsLineItem(coord, 0, coord, scene_r.height())
            line.setPen(pen)
            line.setZValue(33)
            sc.addItem(line)
            lbl = sc.addSimpleText("Find", _timeline_font(max(8, self._font_size_val - 1), QFont.Bold))
            lbl.setBrush(QBrush(color))
            lbl.setZValue(34)
            lbl.setPos(min(coord + 4, scene_r.width() - 36), 2)
            self._find_marker_items = [line, lbl]
        else:
            line = QGraphicsLineItem(0, coord, scene_r.width(), coord)
            line.setPen(pen)
            line.setZValue(33)
            sc.addItem(line)
            lbl = sc.addSimpleText("Find", _timeline_font(max(8, self._font_size_val - 1), QFont.Bold))
            lbl.setBrush(QBrush(color))
            lbl.setZValue(34)
            lbl.setPos(2, min(coord + 2, scene_r.height() - 14))
            self._find_marker_items = [line, lbl]

    def _on_view_scrolled(self, view: TimelineView) -> None:
        if view is not self._view:
            return
        if self._find_marker_ns is not None:
            self._refresh_find_marker()

    def _disconnect_parse_signals(self) -> None:
        """Safely disconnect all signals on the current parse thread.

        Calling this before ``_parse_thread = None`` ensures that any
        PyQtSlotProxy objects are destroyed in a controlled order so that
        stale posted events are purged before the proxy QObjects are freed,
        preventing SIGBUS / EXC_BAD_ACCESS crashes on the next load.
        """
        if self._parse_thread is None:
            return
        for sig in (self._parse_thread.done,
                    self._parse_thread.errored,
                    self._parse_thread.cancelled,
                    self._parse_thread.progress):
            try:
                sig.disconnect()
            except (TypeError, RuntimeError):
                pass

    def _open_file(self, path: str) -> None:
        if str(path or "").lower().endswith(WORKSPACE_EXT):
            self._stop_inapp_demo()
            self._open_workspace_file(path)
            return
        pack = None
        lowered = (path or "").lower()
        if lowered.endswith(".xml") or os.path.isdir(path):
            pack = discover_demo_pack(path)
            if pack:
                xml, btf = pack
                self._stop_inapp_demo()
                self._pending_demo = {
                    "xml": xml, "ai_case": discover_demo_ai_case(xml)}
                if os.path.abspath(btf) != os.path.abspath(path):
                    self._open_file(btf)
                    return
                path = btf
            elif lowered.endswith(".xml"):
                QMessageBox.warning(
                    self, "Open Error",
                    "Not a demo pack XML, or no BTF trace was found next to it.")
                return
        elif self._pending_demo is None:
            self._stop_inapp_demo()
        path = _normalize_open_path(path)

        try:
            expanded = _expand_open_paths(path)
        except (OSError, ValueError, zipfile.BadZipFile) as exc:
            if self._pending_demo is not None and "trace" not in self._pending_demo:
                self._pending_demo = None
            QMessageBox.warning(self, "Open Error", str(exc))
            if self._session_restore_queue or self._session_restore_active_idx >= 0:
                self._continue_session_restore()
            return

        if len(expanded) > 1:
            # Multi-BTF zip: open the first member, queue the rest as tabs.
            path = expanded[0]
            for extra in expanded[1:]:
                if extra not in self._pending_open_paths:
                    self._pending_open_paths.append(extra)
            self.statusBar().showMessage(
                f"Opening {len(expanded)} traces from ZIP…", 4000)

        # The trace of a demo is what is opened right after the demo was found.
        if self._pending_demo is not None and "trace" not in self._pending_demo:
            self._pending_demo["trace"] = path

        existing = self._find_tab_index(path)
        if existing >= 0:
            self._tab_widget.setCurrentIndex(existing)
            self._start_pending_workspace()
            self._focus_statistics_panel(force=True, keep_focus_mode=True)
            QTimer.singleShot(0, lambda: self._focus_statistics_panel(
                force=True, keep_focus_mode=True))
            if self._session_restore_queue or self._session_restore_active_idx >= 0:
                self._continue_session_restore()
            self._drain_pending_open_paths()
            # A demo whose trace is already open has no load to wait for.
            self._start_pending_demo()
            return

        if self._load_in_progress:
            if path not in self._pending_open_paths:
                self._pending_open_paths.append(path)
            self._status_file.setText("  Queued — finishing current load…")
            return
        self._load_in_progress = True

        self._stash_active_tab_state()

        if self._progress_dialog is not None:
            self._progress_dialog.deleteLater()
            self._progress_dialog = None

        # Abort any in-progress load before starting a new one.
        # _stop_parse_thread() preserves the required shutdown ordering.
        if not self._stop_parse_thread(wait_ms=2000):
            self._status_file.setText("  Previous load is still stopping…")
            self._load_in_progress = False
            if self._pending_workspace_path == path:
                self._pending_workspace = None
                self._pending_workspace_path = None
            return

        # Show a wait cursor and status message while parsing
        _HoverCursor.hide()
        QApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)
        load_label = _trace_display_name(path)
        self._status_file.setText(f"  Loading {load_label}…")
        # Reset dynamic render state so new traces never inherit stale colors.
        _reset_render_state_for_new_trace()
        _process_ui_events_safely()

        # Progress bridge - created before closures so progress_dialog is defined.
        progress_dialog = _LoadProgressBridge(self)
        self._progress_dialog = progress_dialog
        # Inline progress + timeline skeleton replace the modal card.
        progress_dialog.progressed.connect(self._on_load_progress)
        self._begin_inline_load(load_label)

        def _request_load_cancel() -> None:
            thread = getattr(self, "_parse_thread", None)
            if thread is not None:
                thread.requestInterruption()

        progress_dialog.cancel_requested.connect(_request_load_cancel)

        def _teardown_loading_dialog(*, clear_load_flag: bool = True) -> None:
            try:
                progress_dialog.deleteLater()
            except RuntimeError:
                pass
            if self._progress_dialog is progress_dialog:
                self._progress_dialog = None
            self._end_inline_load()
            if clear_load_flag:
                self._load_in_progress = False
                if self._pending_workspace_path == path:
                    self._pending_workspace = None
                    self._pending_workspace_path = None
                QTimer.singleShot(0, self._resume_after_failed_load)
            if QApplication.overrideCursor() is not None:
                QApplication.restoreOverrideCursor()

        def _on_done(trace):
            load_ok = False
            try:
                progress_dialog.update_progress(100, "Building scene…")
                _process_ui_events_safely()   # let the dialog repaint before heavy build
                try:
                    self._finalize_loaded_trace(trace, path, progress_dialog)
                    load_ok = True
                except (ValueError, RuntimeError, KeyError, OSError) as exc:
                    self._update_status_for_active_tab()
                    _critical_with_detail(
                        self, "Render Error",
                        f"Failed to display:\n{path}\n\n"
                        "Check that the file is a valid BTF/XML trace, then try again.",
                        str(exc))
            finally:
                if self._progress_dialog is progress_dialog:
                    _teardown_loading_dialog(clear_load_flag=not load_ok)
                self._finish_parse_thread()

        def _on_error(msg):
            try:
                self._update_status_for_active_tab()
                err = format_parse_error(msg, load_label)
                _critical_with_detail(
                    self, err["title"],
                    err["message"],
                    err.get("detail") or str(msg))
            finally:
                _teardown_loading_dialog()
                self._finish_parse_thread()

        def _on_cancelled():
            try:
                # The trace before this one is still in front.
                self._update_status_for_active_tab()
                self.statusBar().showMessage("Load cancelled", 3000)
            finally:
                _teardown_loading_dialog()
                self._finish_parse_thread()

        thread = _ParseThread(path, self)
        thread.done.connect(_on_done)
        thread.errored.connect(_on_error)
        thread.cancelled.connect(_on_cancelled)
        thread.progress.connect(progress_dialog.update_progress)
        # Keep a reference so the thread is not garbage-collected
        self._parse_thread = thread
        try:
            thread.start()
        except Exception as exc:
            _teardown_loading_dialog()
            self._finish_parse_thread()
            self._update_status_for_active_tab()
            _critical_with_detail(
                self, "Load Error",
                f"Failed to start parser thread:\n{path}\n\n"
                "Try reopening the file. If the problem persists, restart the app.",
                str(exc))

    def _finalize_loaded_trace(self, trace: BtfTrace, path: str,
                               progress_dialog: "_LoadProgressBridge") -> None:
        """Complete all post-parse UI/state updates for a successful load."""
        self._settings.set(
            "files", "last_dir",
            os.path.dirname(_split_zip_member_path(path)[0]),
            flush=False)

        self._close_findings_dialog()
        tab = self._add_trace_tab(path, trace)
        _process_ui_events_safely()
        tab.view.load_trace(trace)
        self._refresh_zoom_ui_unit()
        self._load_trace_state(path)
        self._recompute_find_hits()
        self._load_tab_view_state(tab)
        self._close_heatmap_dialog()
        self._close_chord_dialog()
        tab.view._scene.set_heatmap_task_filter(None)

        progress_dialog.update_progress(100, "Building legend…")
        _process_ui_events_safely()
        self._sync_panels_light()
        self._dismiss_load_progress(progress_dialog)

        def _deferred_stats_sync() -> None:
            try:
                self._finalize_tab_deferred_work(tab)
            finally:
                self._finish_load_pipeline()

        QTimer.singleShot(0, _deferred_stats_sync)

        self._undo_stack.clear()
        self._redo_stack.clear()
        self._act_undo.setEnabled(False)
        self._act_redo.setEnabled(False)
        self._focus_statistics_panel(force=True, keep_focus_mode=True)
        if self._show_cpu_load and self._active_tab is not None:
            self._active_tab.cpu_splitter.set_cpu_visible(True)
            if self._cpu_splitter_user_sized:
                self._apply_saved_cpu_splitter(self._active_tab, force=True)
            else:
                self._autofit_cpu_load_height()

        self._save_recent_files(path)
        self._rebuild_recent_menu()
        self._settings.flush()
        self._report_settings_io_failure(prefix="Settings save warning")
        self._update_trace_quality_banner(trace)

    def _capture_viewport_pixmap(self) -> Tuple[QPixmap, float]:
        """Capture the active tab's timeline viewport, optionally with CPU load graph."""
        tl_pix, dpr = self._view._capture_pixmap()
        if self._show_cpu_load and self._cpu_load_scroll.isVisible():
            cpu_pix, cpu_dpr = _normalize_grab_pixmap(self._cpu_load_graph.grab())
            return _stack_pixmaps_vertically(tl_pix, cpu_pix), max(dpr, cpu_dpr)
        return tl_pix, dpr

    @_dialog_guard
    def _open_snapshot_editor(self) -> None:
        """Capture the viewport and open the annotation editor (web Shot parity)."""
        if self._trace is None:
            return
        pixmap, capture_dpr = self._capture_viewport_pixmap()
        if pixmap.isNull():
            QMessageBox.warning(self, "Snapshot", "Unable to capture the viewport.")
            return
        dlg = SnapshotEditorDialog(pixmap, self, capture_dpr=capture_dpr)
        _exec_centred(dlg, self)

    def _on_save_image(self) -> None:
        self._open_snapshot_editor()

    @_dialog_guard
    def _on_save_svg(self) -> None:
        if self._trace is None:
            return
        base = _export_base_name(self._current_file, "trace")
        path, _ = QFileDialog.getSaveFileName(
            self, "Save SVG", base + ".svg",
            "SVG files (*.svg);;All files (*)"
        )
        if not path:
            return
        try:
            view = self._view
            scene = view._scene
            vp_rect = view.viewport().rect()
            scene_rect = QRectF(
                view.mapToScene(vp_rect.topLeft()),
                view.mapToScene(vp_rect.bottomRight()),
            )
            w = vp_rect.width()
            h = vp_rect.height()
            include_cpu = (self._show_cpu_load and self._cpu_load_scroll.isVisible())
            cpu_h = self._cpu_load_graph.height() if include_cpu else 0
            total_h = h + cpu_h
            gen = _svg_file(path, QSize(int(w), int(total_h)), "BTF Timeline")
            with _svg_safe_app_style():
                painter = QPainter(gen)
                try:
                    scene.render(painter, QRectF(0, 0, w, h), scene_rect)
                    if include_cpu:
                        painter.translate(0, h)
                        self._cpu_load_graph.render(painter, QPoint(0, 0))
                        painter.translate(0, -h)
                finally:
                    painter.end()
            self.statusBar().showMessage(f"Saved: {path}", 4000)
        except (OSError, RuntimeError) as exc:
            _critical_with_detail(
                self, "Save Error",
                "Could not save SVG.\n\nCheck the destination path is writable, then try again.",
                str(exc))

    @_dialog_guard
    def _on_copy_image(self) -> None:
        if self._trace is None:
            return
        pixmap, capture_dpr = self._capture_viewport_pixmap()
        _copy_pixmap_to_clipboard(pixmap, capture_dpr)
        self.statusBar().showMessage("Copied to clipboard!", 4000)

    @_dialog_guard
    def _on_export(self) -> None:
        """Unified Export chooser (toolbar + File ▸ Export…, Ctrl+Shift+E)."""
        if self._trace is None:
            return
        has_range = self._has_cursor_range()
        rng = self._notebook_cursor_range()
        # Web: hasFindings = findings in scope; hasInvestigation = bookmarks or
        # a conclusion in the active tab's notebook.
        try:
            has_findings = bool(self._stats_panel.build_analysis_findings()[0])
        except Exception:
            has_findings = True
        inv = getattr(self._active_tab, "_investigation", None) or {}
        has_investigation = bool(
            (inv.get("bookmarks") if isinstance(inv, dict) else None)
            or (str(inv.get("conclusion") or "").strip() if isinstance(inv, dict) else ""))
        dlg = _ExportDialog(
            self, has_range=has_range,
            format_ns=lambda ns: _format_time(
                int(ns), self._trace.time_scale, decimals=self._time_decimals_val),
            cursor_range=rng, has_findings=has_findings,
            has_investigation=has_investigation)
        if dlg.exec() != QDialog.DialogCode.Accepted:
            return
        choice = dlg.result_choice() or {}
        target = choice.get("target")
        anon = bool(choice.get("anonymize", False))
        if target == "perfetto":
            self._run_perfetto_export(choice.get("perfetto_scope", "full"),
                                      anonymize=anon)
        elif target == "btf-slice":
            self._on_export_btf_slice(anonymize=anon)
        elif target == "workspace":
            self._run_workspace_export(bool(choice.get("embed_trace", True)),
                                       anonymize=anon)

    def _export_task_alias_map(self) -> dict:
        """``{bare_task_name: "Task-N"}`` for the Export dialog's Anonymize option."""
        return trace_task_alias_map(self._trace)

    def _workspace_view_state(self, tab) -> dict:
        """Portable ``state/view.json`` — shares the canonical Session
        builder with the standalone Session export, so Desktop and Web
        ``.btfw`` files carry one view-state schema instead of two."""
        return self._build_portable_session_payload()

    def _run_workspace_export(self, embed: bool, *, anonymize: bool = False) -> None:
        """Write a portable .btfw for the active trace + investigation state.

        When *anonymize* is set every task name in the embedded trace, findings,
        health, notebook, AI case and report is replaced with a stable
        ``Task-N`` alias (see :mod:`btf_viewer_pkg.anonymize_export`).
        """
        if self._trace is None:
            return
        base = _export_base_name(self._current_file, "workspace")
        path, _ = QFileDialog.getSaveFileName(
            self, "Save workspace", base + ".btfw",
            "BTFViewer workspace (*.btfw);;All files (*)")
        if not path:
            return
        amap = self._export_task_alias_map() if anonymize else {}

        def _anon(obj):
            return anonymize_json_strings(obj, amap) if amap else obj

        try:
            trace_raw = b""
            archive, member = _split_zip_member_path(self._current_file)
            trace_name = os.path.basename(member or archive or "trace.btf")
            trace_size = 0
            if embed:
                if amap:
                    with _open_btf_text(self._current_file) as fh:
                        trace_raw = anonymize_btf_text(fh.read(), amap).encode("utf-8")
                    trace_name = "trace.btf"
                elif member:
                    with zipfile.ZipFile(archive) as zf:
                        trace_raw = zf.read(member)
                else:
                    with open(archive, "rb") as fh:
                        trace_raw = fh.read()
                if not trace_raw:
                    raise ValueError("The trace is empty and cannot be embedded.")
                trace_size = len(trace_raw)
            elif member:
                with zipfile.ZipFile(archive) as zf:
                    trace_size = zf.getinfo(member).file_size
            elif archive and os.path.isfile(archive):
                trace_size = os.path.getsize(archive)

            def _hf(ns):
                return _format_time(int(ns), self._trace.time_scale,
                                    decimals=self._time_decimals_val)

            health = findings = None
            try:
                health = _anon(build_trace_health_result(self._trace, format_ns=_hf))
            except Exception:
                health = None
            try:
                raw_findings = self._stats_panel.build_analysis_findings()[0]
                findings = [_anon(investigation_finding_export(x))
                            for x in build_investigation_findings(raw_findings)]
            except Exception:
                findings = None
            report_html = None
            try:
                report_html = self._stats_panel.build_statistics_html(
                    full_labels=bool(amap))
                if amap and report_html:
                    # Post-process with the *same* bare-name map used for the
                    # trace / findings / health, so every Task-N in the .btfw
                    # lines up (the stats panel's own anonymiser keys on the
                    # decorated "Name[id]" form and would number differently).
                    report_html = anonymize_report_html(report_html, amap)
            except Exception:
                report_html = None
            tab = self._active_tab
            if tab is not None:
                self._capture_legend_filters_to_scene(tab.view._scene)
            investigation = getattr(tab, "_investigation", None)
            if amap and investigation is not None:
                investigation = load_investigation(investigation)
                # Without a question it is named after the trace (_ensure_investigation).
                unnamed = str(investigation.get("title") or "").strip() in (
                    os.path.basename(tab.path or ""),
                    str((investigation.get("trace_identity") or {}).get("file") or "").strip())
                investigation = _anon(investigation)
                if embed:
                    if unnamed:
                        investigation["title"] = trace_name
                    investigation["trace_identity"] = renamed_trace_identity(
                        investigation.get("trace_identity"), self._trace,
                        _anon([str(t) for t in getattr(self._trace, "tasks", None) or []]),
                        trace_name)
            ai_case = None
            try:
                panel = getattr(self, "_ai_panel", None)
                if panel is not None and hasattr(panel, "workspace_ai_case"):
                    ai_case = _anon(panel.workspace_ai_case(anonymize=bool(amap)))
            except Exception:
                ai_case = None
            view_state = _anon(self._workspace_view_state(tab))
            if amap and embed:
                view_state["traceName"] = trace_name
            save_workspace(
                path,
                trace_bytes=trace_raw if embed else None,
                trace_ref="" if embed else (self._current_file or ""),
                trace_name=trace_name,
                trace_size=trace_size,
                embed_trace=embed,
                view_state=view_state,
                health=health,
                findings=findings,
                investigation=investigation,
                ai_case=ai_case,
                report_html=report_html,
                analysis_settings={"anonymized": True} if amap else None,
                locale="",
                btfviewer_version=str(globals().get("_APP_VERSION", "") or ""),
            )
            self.statusBar().showMessage(
                f"Workspace saved ({'embedded' if embed else 'referenced'} trace"
                f"{', anonymized' if amap else ''}) → {os.path.basename(path)}", 4000)
        except (OSError, ValueError, TypeError, KeyError, EOFError, zipfile.BadZipFile) as exc:
            _critical_with_detail(
                self, "Export Error",
                "Could not write the workspace file.", str(exc))

    def _run_perfetto_export(self, scope: str = "full", *,
                             anonymize: bool = False) -> None:
        """Export the loaded trace as Chrome Trace JSON for ui.perfetto.dev."""
        if self._trace is None:
            return
        lo = hi = None
        if scope == "viewport":
            scene = getattr(self._view, "_scene", None)
            if scene is None:
                QMessageBox.warning(
                    self, "Export Perfetto",
                    "Timeline is not ready; cannot read the current viewport.")
                return
            lo, hi = self._view._visible_time_ns_range()
            if hi <= lo:
                QMessageBox.warning(
                    self, "Export Perfetto",
                    "Current viewport is empty; choose Full trace instead.")
                return
        base = _export_base_name(self._current_file, "trace")
        path, _ = QFileDialog.getSaveFileName(
            self, "Export Perfetto",
            base + ".json",
            "Perfetto / Chrome Trace (*.json);;All files (*)",
        )
        if not path:
            return
        try:
            names = {"alias_map": self._export_task_alias_map()} if anonymize else {}
            export_perfetto(self._trace, path, lo=lo, hi=hi, **names)
            scope = (
                f"viewport [{lo}, {hi})" if lo is not None
                else "full trace"
            )
            self.statusBar().showMessage(
                f"Perfetto exported ({scope}{', anonymized' if anonymize else ''})"
                f" → {os.path.basename(path)}", 4000)
        except (OSError, TypeError, ValueError, AttributeError, RuntimeError) as exc:
            _critical_with_detail(
                self, "Export Error",
                "Could not export Perfetto file.\n\nTry again, or export a Statistics report instead.",
                str(exc))

    # -- Settings actions -----------------------------------------------

    def _apply_settings_preview(self, vals: dict) -> None:
        """Apply *vals* dict to the live UI without writing to disk.

        Used for both live preview (called on every dialog change) and
        cancel-revert (called with the pre-dialog snapshot). Without the
        cursor limit: a lower one removes cursors, so it waits for OK.
        """
        # Batch theme rebuilds: both is_dark and ui_font_size trigger
        # _apply_theme; accumulate and call once to avoid double-flicker.
        _need_theme = False
        _ui_font_changed = False
        _old_ui_pt = self._ui_font_size_val
        _px_before = (_snapshot_px_stylesheets()
                      if vals["ui_font_size"] != _old_ui_pt else None)
        self._follow_system = bool(vals.get("follow_system", self._follow_system))
        _set_color_scheme(None if self._follow_system else vals["is_dark"])
        if vals["is_dark"] != self._is_dark:
            self._is_dark = vals["is_dark"]
            _need_theme = True
        if vals["ui_font_size"] != self._ui_font_size_val:
            self._vm.settings.set_ui_font_size_only(vals["ui_font_size"])
            _ui_font_changed = True
            _need_theme = True
            if hasattr(self, "_stats_panel"):
                self._stats_panel.clear_for_text_size()
        if _need_theme:
            self._apply_theme_if_changed()
        if _ui_font_changed and hasattr(self, "_stats_panel"):
            with self._app_filter_off():
                self._stats_panel.apply_ui_font_size(self._ui_font_size_val)
        if _ui_font_changed and hasattr(self, "_cursor_bar"):
            self._cursor_bar.update_theme(self._is_dark, self._ui_font_size_val)
        if _ui_font_changed:
            _rescale_stale_px_stylesheets(
                _px_before, int(_old_ui_pt or UI_FONT_SIZE),
                int(self._ui_font_size_val or UI_FONT_SIZE))
        if vals["font_size"] != self._font_size_val:
            self._font_size_val = vals["font_size"]
            self._view.set_font_size(self._font_size_val)
            self._cpu_load_graph.set_font_size(self._font_size_val)
        if vals["show_sti"] != self._show_sti:
            self._set_show_sti(vals["show_sti"], persist=False)
        if vals["show_grid"] != self._show_grid:
            self._set_show_grid(vals["show_grid"], persist=False)
        if vals["show_legend"] != self._show_legend:
            self._show_legend = vals["show_legend"]
            if hasattr(self, "_act_show_legend"):
                self._act_show_legend.setChecked(self._show_legend)
            self._sync_panel_tab_visibility()
            if self._show_legend:
                self._focus_panel_tab(_PANEL_TAB_LEGEND, keep_focus_mode=True)
        if vals["show_stats"] != self._show_stats:
            self._show_stats = vals["show_stats"]
            self._sync_panel_tab_visibility()
        if vals["show_marks"] != self._show_marks:
            self._show_marks = vals["show_marks"]
            self._sync_panel_tab_visibility()
        if vals.get("show_find", self._show_find) != self._show_find:
            self._show_find = vals["show_find"]
            self._act_show_find.setChecked(self._show_find)
            self._sync_panel_tab_visibility()
        if vals.get("show_ai", getattr(self, "_show_ai", True)) != getattr(self, "_show_ai", True):
            self._show_ai = vals["show_ai"]
            if hasattr(self, "_act_show_ai"):
                self._act_show_ai.setChecked(self._show_ai)
            self._sync_panel_tab_visibility()
        if vals.get("show_cpu_load", self._show_cpu_load) != self._show_cpu_load:
            # Quiet model update — avoid settings_changed → full view rebuild.
            self._vm.settings._model.show_cpu_load = bool(vals["show_cpu_load"])
            for tab in self._tabs:
                tab.cpu_splitter.set_cpu_visible(self._show_cpu_load)
            self._tb_cpu_load_btn.setChecked(self._show_cpu_load)
            if self._show_cpu_load and self._active_tab is not None:
                if self._cpu_splitter_user_sized:
                    self._apply_saved_cpu_splitter(self._active_tab, force=True)
                else:
                    self._autofit_cpu_load_height()
        if vals.get("show_incident_overlay", getattr(self, "_show_incident_overlay", False)) != getattr(self, "_show_incident_overlay", False):
            self._vm.settings._model.show_incident_overlay = bool(vals["show_incident_overlay"])
            self._finding_overlay_timer.start()
        if vals.get("link_compare_viewports", getattr(self, "_link_compare_viewports", False)) != getattr(self, "_link_compare_viewports", False):
            self._vm.settings._model.link_compare_viewports = bool(vals["link_compare_viewports"])
        if vals["show_hover_highlight"] != self._hover_highlight_val:
            self._hover_highlight_val = vals["show_hover_highlight"]
            self._view._scene.set_hover_highlight(self._hover_highlight_val)
        if vals.get("time_decimals", self._time_decimals_val) != self._time_decimals_val:
            self._time_decimals_val = vals["time_decimals"]
            self._view._scene.set_time_decimals(self._time_decimals_val)
            self._cpu_load_graph.set_time_decimals(self._time_decimals_val)
            self._cursor_bar.rebuild(self._view._scene.cursor_times(), self._trace,
                                     time_decimals=self._time_decimals_val)
            self._update_status_for_active_tab()
            self._update_evidence_inspector_bar()
            self._rebuild_bookmark_list()
            self._rebuild_annotation_list()
            self._rebuild_cursor_table()
        if vals["colorblind_safe"] != self._colorblind_val:
            self._colorblind_val = vals["colorblind_safe"]
            self._set_colorblind_safe(self._colorblind_val)
        if vals["label_width"] != self._label_width_val:
            self._label_width_val = vals["label_width"]
            self._view.set_label_width(self._label_width_val)
            self._cpu_load_graph.update()
        if vals["row_height"] != self._row_height_val:
            self._row_height_val = vals["row_height"]
            self._view._scene.set_row_height(self._row_height_val)
        if vals["row_gap"] != self._row_gap_val:
            self._row_gap_val = vals["row_gap"]
            self._view._scene.set_row_gap(self._row_gap_val)
        if vals["sti_row_h"] != self._sti_row_h_val:
            self._sti_row_h_val = vals["sti_row_h"]
            self._view.set_sti_row_h(self._sti_row_h_val)
        if vals["sti_waveform_h"] != self._sti_waveform_h_val:
            self._sti_waveform_h_val = vals["sti_waveform_h"]
            self._view.set_sti_waveform_h(self._sti_waveform_h_val)
        if vals["sti_line_style"] != self._sti_line_style_val:
            self._sti_line_style_val = vals["sti_line_style"]
            self._view.set_sti_line_style(self._sti_line_style_val)
        if vals["timescale_per_px_default"] != self._timescale_per_px_default_val:
            self._timescale_per_px_default_val = vals["timescale_per_px_default"]
            self._view._scene.set_timescale_per_px_default(self._timescale_per_px_default_val)
            self._refresh_zoom_ui_unit()
        if vals.get("cpu_load_row_h", self._cpu_load_row_h_val) != self._cpu_load_row_h_val:
            self._cpu_load_row_h_val = vals["cpu_load_row_h"]
            self._cpu_load_graph.set_row_h(self._cpu_load_row_h_val)

    def _set_cursor_limit(self, limit: int) -> None:
        """The oldest cursors over the limit are removed (undoable for the
        trace in front)."""
        if limit == self._max_cursors_val:
            return
        view = self._view
        if len(view._scene.cursor_times()) > limit:
            self._push_undo_snapshot()
        self._max_cursors_val = limit       # settings_changed: in every tab
        view.set_max_cursors(limit)
        view.cursors_changed.emit(view._scene.cursor_times())

    def _persist_settings_after_dlg(self, snap: dict) -> None:
        """Write to disk any settings that differ from the pre-dialog snapshot."""
        updates: Dict[str, str] = {}
        if snap["is_dark"] != self._is_dark:
            updates["theme"] = "dark" if self._is_dark else "light"
        if snap.get("follow_system", self._follow_system) != self._follow_system:
            updates["follow_system"] = str(self._follow_system).lower()
        if snap["font_size"] != self._font_size_val:
            updates["timeline_font_px"] = str(self._font_size_val)
        if snap["ui_font_size"] != self._ui_font_size_val:
            updates["interface_font_px"] = str(self._ui_font_size_val)
        if snap["max_cursors"] != self._max_cursors_val:
            updates["max_cursors"] = str(self._max_cursors_val)
        if snap["show_sti"] != self._show_sti:
            updates["show_sti"] = str(self._show_sti).lower()
        if snap["show_grid"] != self._show_grid:
            updates["show_grid"] = str(self._show_grid).lower()
        if snap["show_legend"] != self._show_legend:
            updates["show_legend"] = str(self._show_legend).lower()
        if snap["show_stats"] != self._show_stats:
            updates["show_stats"] = str(self._show_stats).lower()
        if snap["show_marks"] != self._show_marks:
            updates["show_marks"] = str(self._show_marks).lower()
        if snap.get("show_find", self._show_find) != self._show_find:
            updates["show_find"] = str(self._show_find).lower()
        if snap.get("show_ai", getattr(self, "_show_ai", True)) != getattr(self, "_show_ai", True):
            updates["show_ai"] = str(self._show_ai).lower()
        if snap.get("show_cpu_load", self._show_cpu_load) != self._show_cpu_load:
            updates["show_cpu_load"] = str(self._show_cpu_load).lower()
        if snap.get("show_incident_overlay", getattr(self, "_show_incident_overlay", False)) != getattr(self, "_show_incident_overlay", False):
            updates["show_incident_overlay"] = str(self._show_incident_overlay).lower()
        if snap.get("link_compare_viewports", getattr(self, "_link_compare_viewports", False)) != getattr(self, "_link_compare_viewports", False):
            updates["link_compare_viewports"] = str(self._link_compare_viewports).lower()
        if snap["show_hover_highlight"] != self._hover_highlight_val:
            updates["hover_highlight"] = str(self._hover_highlight_val).lower()
        if snap.get("time_decimals", self._time_decimals_val) != self._time_decimals_val:
            updates["time_decimals"] = str(self._time_decimals_val)
        if snap["colorblind_safe"] != self._colorblind_val:
            updates["colorblind_safe"] = str(self._colorblind_val).lower()
        if snap["label_width"] != self._label_width_val:
            updates["label_width"] = str(self._label_width_val)
            self._persist_label_width(self._label_width_val, flush=False)
        if snap["row_height"] != self._row_height_val:
            updates["row_height"] = str(self._row_height_val)
        if snap["row_gap"] != self._row_gap_val:
            updates["row_gap"] = str(self._row_gap_val)
        if snap["sti_row_h"] != self._sti_row_h_val:
            updates["sti_row_h"] = str(self._sti_row_h_val)
        if snap["sti_waveform_h"] != self._sti_waveform_h_val:
            updates["sti_waveform_h"] = str(self._sti_waveform_h_val)
        if snap["sti_line_style"] != self._sti_line_style_val:
            updates["sti_line_style"] = self._sti_line_style_val
        if snap["timescale_per_px_default"] != self._timescale_per_px_default_val:
            updates["timescale_per_px_default"] = str(self._timescale_per_px_default_val)
        if snap.get("cpu_load_row_h", self._cpu_load_row_h_val) != self._cpu_load_row_h_val:
            updates["cpu_load_row_h"] = str(self._cpu_load_row_h_val)
        if updates:
            self._settings.set_many("view", updates)
            self._report_settings_io_failure(prefix="Settings save warning")

    def _snapshot_stats_layout(self) -> dict:
        """Capture Statistics pins, order, collapse, and table heights."""
        panel = getattr(self, "_stats_panel", None)
        if panel is None:
            return {}
        return {
            "pins": list(panel.section_pins()),
            "order": list(panel.section_order()),
            "collapsed": dict(panel._section_collapsed),
            "heights": dict(panel.section_table_heights()),
        }

    def _apply_stats_layout_defaults(self, *, persist: bool) -> None:
        """Restore Statistics layout defaults; persist to .rc only when requested."""
        panel = getattr(self, "_stats_panel", None)
        if panel is not None:
            panel.set_section_order("", emit=False)
            if hasattr(panel, "apply_presentation_defaults"):
                panel.apply_presentation_defaults(emit=False)
            else:
                pins, collapsed = default_stats_presentation(
                    getattr(panel, "_trace", None))
                panel.set_section_pins(pins, emit=False)
                panel.set_section_collapsed_map(collapsed, emit=False)
            panel.apply_section_table_heights(default_section_table_heights())
        if not persist:
            return
        try:
            self._settings.clear_section("stats", flush=True)
        except Exception:
            pass
        self._report_settings_io_failure(prefix="Settings save warning")

    def _restore_stats_layout_snapshot(self, snap: dict) -> None:
        """Revert a live Reset-to-Defaults preview of Statistics layout."""
        panel = getattr(self, "_stats_panel", None)
        if panel is None or not snap:
            return
        panel.set_section_pins(snap.get("pins") or [], emit=False)
        panel.set_section_order(snap.get("order") or [], emit=False)
        panel.set_section_collapsed_map(
            snap.get("collapsed") or default_section_collapsed(), emit=False)
        panel.apply_section_table_heights(
            snap.get("heights") or default_section_table_heights())

    def _reset_stats_layout_to_defaults(self) -> None:
        """Clear Statistics pins, order, collapse, and table heights in .rc."""
        self._apply_stats_layout_defaults(persist=True)

    @_dialog_guard
    def _open_settings(self, page: str = "Appearance") -> None:
        """Open the Settings dialog with live preview; reverts on Cancel.

        *page* selects the sidebar page: ``Appearance``, ``Display``, ``Layout``, or ``AI``.
        """
        page = _normalize_settings_page(page if isinstance(page, str) else "Appearance")
        _snap = {
            "is_dark":                  self._is_dark,
            "follow_system":            self._follow_system,
            "font_size":                self._font_size_val,
            "ui_font_size":             self._ui_font_size_val,
            "max_cursors":              self._max_cursors_val,
            "show_sti":                 self._show_sti,
            "show_grid":                self._show_grid,
            "show_legend":              self._show_legend,
            "show_stats":               self._show_stats,
            "show_marks":               self._show_marks,
            "show_find":                self._show_find,
            "show_ai":                  getattr(self, "_show_ai", True),
            "show_cpu_load":            self._show_cpu_load,
            "show_hover_highlight":     self._hover_highlight_val,
            "show_incident_overlay":    getattr(self, "_show_incident_overlay", False),
            "link_compare_viewports":   getattr(self, "_link_compare_viewports", False),
            "colorblind_safe":          self._colorblind_val,
            "label_width":              self._label_width_val,
            "row_height":               self._row_height_val,
            "row_gap":                  self._row_gap_val,
            "sti_row_h":                self._sti_row_h_val,
            "sti_waveform_h":           self._sti_waveform_h_val,
            "sti_line_style":           self._sti_line_style_val,
            "timescale_per_px_default": self._timescale_per_px_default_val,
            "cpu_load_row_h":           self._cpu_load_row_h_val,
            "cpu_budget_pct":           self._settings.get_float("analysis", "cpu_budget_pct", 0.0),
            "task_deadlines_text":      self._settings.get("analysis", "task_deadlines", ""),
            "time_decimals":            self._time_decimals_val,
        }
        _ai_cfg = self._ai_read_settings()
        dlg = _SettingsDialog(
            self,
            font_size=self._font_size_val,
            ui_font_size=self._ui_font_size_val,
            max_cursors=self._max_cursors_val,
            show_sti=self._show_sti,
            show_grid=self._show_grid,
            show_legend=self._show_legend,
            show_stats=self._show_stats,
            show_marks=self._show_marks,
            show_find=self._show_find,
            show_ai=getattr(self, "_show_ai", True),
            cpu_load=self._show_cpu_load,
            show_incident_overlay=getattr(self, "_show_incident_overlay", False),
            link_compare_viewports=getattr(self, "_link_compare_viewports", False),
            label_width=self._label_width_val,
            row_height=self._row_height_val,
            row_gap=self._row_gap_val,
            sti_row_h=self._sti_row_h_val,
            sti_waveform_h=self._sti_waveform_h_val,
            sti_line_style=self._sti_line_style_val,
            timescale_per_px_default=self._timescale_per_px_default_val,
            is_dark=self._is_dark,
            follow_system=self._follow_system,
            show_hover_highlight=self._hover_highlight_val,
            colorblind_safe=self._colorblind_val,
            cpu_load_row_h=self._cpu_load_row_h_val,
            cpu_budget_pct=_snap["cpu_budget_pct"],
            task_deadlines_text=_snap["task_deadlines_text"],
            time_decimals=self._time_decimals_val,
            ai_enabled=self._settings.get_bool("ai", "enabled", True),
            ai_preset=_ai_cfg["preset"],
            ai_preset_settings={
                pid: {
                    field: _ai_cfg.get(f"{pid}_{field}", "")
                    for field in AI_PRESET_FIELDS
                }
                for pid in (
                    [p[0] for p in AI_PRESETS]
                    + extra_ai_preset_ids_from_settings(_ai_cfg)
                )
            },
            ai_extra_presets=parse_extra_ai_presets(_ai_cfg.get("extra_presets")),
            response_language=_ai_cfg["response_language"],
            ai_mcp_log=str(_ai_cfg.get("mcp_log", "false")).lower()
            in ("1", "true", "yes", "on"),
            ai_redact_task_names=str(_ai_cfg.get("redact_task_names", "false")).lower()
            in ("1", "true", "yes", "on"),
            ai_trace_sensitive=str(_ai_cfg.get("trace_sensitive", "false")).lower()
            in ("1", "true", "yes", "on"),
            ai_context_mode=_ai_cfg.get("context_mode") or "",
            initial_page=page if isinstance(page, str) else "Appearance",
        )
        dlg.live_preview.connect(lambda: self._apply_settings_preview({
            "is_dark":                  dlg.is_dark,
            "follow_system":            dlg.follow_system,
            "font_size":                dlg.font_size,
            "ui_font_size":             dlg.ui_font_size,
            "show_sti":                 dlg.show_sti,
            "show_grid":                dlg.show_grid,
            "show_legend":              dlg.show_legend,
            "show_stats":               dlg.show_stats,
            "show_marks":               dlg.show_marks,
            "show_find":                dlg.show_find,
            "show_ai":                  dlg.show_ai,
            "show_cpu_load":            dlg.cpu_load,
            "show_hover_highlight":     dlg.show_hover_highlight,
            "show_incident_overlay":    dlg.show_incident_overlay,
            "link_compare_viewports":   dlg.link_compare_viewports,
            "colorblind_safe":          dlg.colorblind_safe,
            "label_width":              dlg.label_width,
            "row_height":               dlg.row_height,
            "row_gap":                  dlg.row_gap,
            "sti_row_h":                dlg.sti_row_h,
            "sti_waveform_h":           dlg.sti_waveform_h,
            "sti_line_style":           dlg.sti_line_style,
            "timescale_per_px_default": dlg.timescale_per_px_default,
            "cpu_load_row_h":           dlg.cpu_load_row_h,
            "time_decimals":            dlg.time_decimals,
        }))
        # The parts of the dialog that are not styled by the app's stylesheet.
        dlg.live_preview.connect(dlg.restyle)
        _stats_layout_snap = self._snapshot_stats_layout()
        dlg.stats_layout_reset.connect(
            lambda: self._apply_stats_layout_defaults(persist=False))
        if _exec_centred(dlg, self) == QDialog.Accepted:
            self._set_cursor_limit(dlg.max_cursors)
            self._persist_settings_after_dlg(_snap)
            _ai_reset = bool(dlg.reset_requested)
            if _ai_reset:
                self._reset_stats_layout_to_defaults()
                # Factory reset: wipe the whole [ai] section in one call
                # (connection settings, imported presets, and personalization/
                # history/baseline state alike) instead of growing an
                # allow-list of exceptions. Canonical connection defaults are
                # rewritten by the normal _ai_upd save below; per-cache
                # runtime state (chat, template MRU/usage, split position) is
                # rebuilt from the now-empty settings right after.
                self._settings.clear_section("ai", flush=False)
                _ai_panel = getattr(self, "_ai_panel", None)
                _clear_chat = getattr(_ai_panel, "clear_conversation", None)
                if callable(_clear_chat):
                    _clear_chat()
                _clear_tpl_hist = getattr(_ai_panel, "_clear_template_history", None)
                if callable(_clear_tpl_hist):
                    _clear_tpl_hist()
                _restore_split = getattr(_ai_panel, "_restore_ai_split", None)
                if callable(_restore_split):
                    _restore_split()
            _new_budget = dlg.cpu_budget_pct
            _new_dl_text = dlg.task_deadlines_text
            if (_snap["cpu_budget_pct"] != _new_budget
                    or _snap["task_deadlines_text"] != _new_dl_text):
                self._settings.set_many("analysis", {
                    "cpu_budget_pct": str(_new_budget),
                    "task_deadlines": _new_dl_text,
                })
                if hasattr(self, "_stats_panel"):
                    self._stats_panel.set_analysis_settings(
                        _new_budget, _parse_task_deadlines_text(_new_dl_text))
            _ai_upd = {
                "enabled": str(dlg.ai_enabled).lower(),
                "preset": dlg.ai_preset or DEFAULT_AI_PRESET,
                "response_language": dlg.response_language or DEFAULT_AI_RESPONSE_LANGUAGE,
                "mcp_log": str(dlg.ai_mcp_log).lower(),
                "redact_task_names": str(dlg.ai_redact_task_names).lower(),
                "trace_sensitive": str(dlg.ai_trace_sensitive).lower(),
                "context_mode": dlg.ai_context_mode,
                "extra_presets": dump_extra_ai_presets(dlg.ai_extra_presets),
            }
            for _pid, _vals in dlg.ai_preset_settings.items():
                for _field in AI_PRESET_FIELDS:
                    _ai_upd[f"{_pid}_{_field}"] = _vals.get(_field, "")
            _ai_changed = any(
                str(_ai_cfg.get(_key, "")) != _val for _key, _val in _ai_upd.items()
            )
            if (_ai_changed or _ai_reset) and self._settings.set_many("ai", _ai_upd):
                extra_ids = [row["id"] for row in dlg.ai_extra_presets]
                self._settings.align_section_keys(
                    "ai", set(self._ai_setting_keys(extra_ids)))
                # align_section_keys() only marks the store dirty; without an
                # explicit flush, stale <pid>_* keys from a removed import or
                # Reset to Defaults stay in memory but never reach the .rc
                # file until something unrelated happens to flush later.
                self._settings.flush()
                panel = getattr(self, "_ai_panel", None)
                refresh = getattr(panel, "_refresh_localized_chrome", None)
                if callable(refresh):
                    refresh(_ai_upd.get("response_language"))
                usage = getattr(panel, "_refresh_usage", None)
                if callable(usage):
                    usage()
            self._report_settings_io_failure()
            set_ai_mcp_log_enabled(bool(dlg.ai_mcp_log))
            # Tab visibility follows Enable AI even when only that flag changed.
            self._sync_panel_tab_visibility()
            self._apply_dock_visibility_from_prefs()
            self._sync_ai_menu()
            self._sync_ai_compare_template()
        else:
            self._apply_settings_preview(_snap)
            self._restore_stats_layout_snapshot(_stats_layout_snap)

    # -- Status / legend callbacks -------------------------------------

    def _on_font_size_changed(self, size: int) -> None:
        self._font_size_val = size
        self._view.set_font_size(size)
        self._settings.set("view", "timeline_font_px", str(size))

    def _on_max_cursors_changed(self, n: int) -> None:
        self._max_cursors_val = n
        self._view.set_max_cursors(n)
        self._settings.set("view", "max_cursors", str(n))
        # If cursors were evicted, update the status-bar cursor badge strip.
        self._view.cursors_changed.emit(self._view._scene.cursor_times())

    def _on_zoom_preset_selected(self, index: int) -> None:
        """Apply the zoom level chosen in the presets combo."""
        if index < 0 or index >= len(self._zoom_presets):
            return
        label, tpp = self._zoom_presets[index]
        if tpp is None:
            self._view.zoom_fit()
        else:
            if self._view._scene._trace is None:
                return
            center_ns = self._view.view_center_ns()
            self._view._cancel_pending_zoom()
            self._view._fit_mode = False
            sc = self._view._scene
            sc._timescale_per_px = max(sc._timescale_per_px_default,
                                       min(tpp, sc._timescale_per_px_fit))
            self._view.scroll_to_ns(center_ns)      # rebuilds
            self._view.zoom_changed.emit(sc.timescale_per_px)

    def _persist_label_width(self, width: int, *, flush: bool = True) -> None:
        """Write label-column width to btf_viewer.rc (view + per-window profile)."""
        w = max(60, min(int(width), 600))
        self._label_width_val = w
        self._settings.set("view", "label_width", str(w), flush=False)
        _profile_key = self._dock_profile_key(self.width(), self.height())
        self._settings.set("dock_profile_label_width", _profile_key, str(w), flush=flush)

    def _on_label_width_changed(self, width: int,
                                view: Optional[TimelineView] = None) -> None:
        """Persist label-column width after drag-resize or auto-fit."""
        v = view if view is not None else self._view
        if v is not self._view:
            return
        self._persist_label_width(width)

    def _sync_zoom_out_enabled(self) -> None:
        """Gray Zoom Out at Fit-to-window; enable it when zoomed in."""
        view = getattr(self, "_view", None)
        can = (
            self._trace is not None
            and view is not None
            and not view._at_fit_zoom()
        )
        tip = "Zoom out  (Ctrl+-)" if can else "Already fitted to window"
        for act in (
            getattr(self, "_tb_zoom_out_btn", None),
            getattr(self, "_act_zoom_out", None),
        ):
            if act is None:
                continue
            act.setEnabled(can)
            act.setToolTip(tip)

    def _on_zoom_changed(self, timescale_per_px: float,
                         view: TimelineView = None) -> None:
        if view is not None and view is not self._view:
            return
        # Rebuild percentage presets if the fit level changed (resize / new trace).
        sc = self._view._scene
        cur_fit = sc._timescale_per_px_fit if sc else float('inf')
        if cur_fit != getattr(self, '_last_fit_tpp', None):
            self._last_fit_tpp = cur_fit
            self._rebuild_zoom_presets()
        unit = self._current_time_unit()
        scale_str = _format_timescale_per_px(timescale_per_px, unit)
        self._zoom_scale_label.setText(scale_str)
        if self._trace is not None:
            vis_str = _format_time(
                self._view._visible_time_span_ns(), unit, decimals=1)
            self._zoom_visible_label.setText(f"{vis_str} visible")
            self._zoom_scale_label.setToolTip(f"Zoom: {scale_str}\nVisible: {vis_str}")
        else:
            self._zoom_visible_label.setText("")
            self._zoom_scale_label.setToolTip("Current zoom level (time per pixel)")
        # Sync zoom-preset combo
        fit_idx = len(self._zoom_presets) - 1  # "Fit" is always last
        if self._view._at_fit_zoom():
            self._zoom_preset_combo.setCurrentIndex(fit_idx)
        else:
            matched = False
            for idx, (_, tpp) in enumerate(self._zoom_presets):
                if tpp is not None and abs(timescale_per_px - tpp) / max(tpp, 1e-12) < 0.01:
                    self._zoom_preset_combo.setCurrentIndex(idx)
                    matched = True
                    break
            if not matched:
                self._zoom_preset_combo.setCurrentIndex(-1)  # no preset matches
        self._sync_zoom_out_enabled()
        self._refresh_find_marker()
        self._on_timeline_viewport_changed(self._view)

    def _on_timeline_viewport_changed(self, view: TimelineView = None) -> None:
        if view is not None and view is not self._view:
            return
        active = view if view is not None else self._view
        if active is not None and getattr(active, "_programmatic_viewport", 0):
            return
        if self._heatmap_dlg is None:
            return
        dlg = self._heatmap_dlg
        if hasattr(dlg, "follow_scope"):
            dlg.follow_scope()
        timer = getattr(self, "_inspector_vp_timer", None)
        if timer is None:
            timer = QTimer(self)
            timer.setSingleShot(True)
            timer.timeout.connect(self._sync_heatmap_dialog_to_tab)
            self._inspector_vp_timer = timer
        timer.start(120)

    def _on_cursor_delete(self, ns: int) -> None:
        """Remove the cursor whose timestamp matches *ns* (from a badge drag-out)."""
        self._push_undo_snapshot()
        self._view._scene.remove_nearest_cursor(ns)
        self._view.cursors_changed.emit(self._view._scene.cursor_times())

    def _on_cursors_changed(self, times: list, view: TimelineView = None) -> None:
        if view is not None and view is not self._view:
            return
        if getattr(self, "_heatmap_dlg", None) is not None:
            timer = getattr(self, "_inspector_cursor_timer", None)
            if timer is None:
                timer = QTimer(self)
                timer.setSingleShot(True)
                timer.timeout.connect(self._sync_inspector_to_cursors)
                self._inspector_cursor_timer = timer
            timer.start(120)
        placed_n = len(times)
        prev_n = getattr(self, "_placed_cursor_count", 0)
        refresh_stats = False
        if hasattr(self, "_stats_panel") and not self._defer_stats_refresh:
            panel = self._stats_panel
            if panel._scope_to_cursors and (placed_n >= 2 or prev_n >= 2):
                refresh_stats = True
        self._placed_cursor_count = placed_n
        if hasattr(self, "_marks_card_cursors"):
            self._marks_card_cursors.set_count(
                str(placed_n) if placed_n else None)
        if hasattr(self, "_stats_panel"):
            self._stats_panel.set_cursor_times(times, refresh_stats=refresh_stats)
        self._cursor_bar.rebuild(times, self._trace, time_decimals=self._time_decimals_val)
        if hasattr(self, "_cursors_clear_all_btn"):
            self._cursors_clear_all_btn.setEnabled(placed_n > 0)
        has_range = len(times) >= 2
        if getattr(self, "_notebook_dlg", None) is not None:
            self._notebook_context_timer.start()
        self._act_zoom_range.setEnabled(has_range)
        self._tb_zoom_range_btn.setEnabled(has_range)
        self._sync_file_export_actions(has_range=has_range)
        if refresh_stats:
            self._refresh_trace_health()
        if hasattr(self, "_marks_card_range"):
            self._marks_card_range.set_count("A–B" if has_range else None)
        if self._trace is None or not has_range:
            self._cursor_range_body.setVisible(False)
            self._cursor_range_hint.setVisible(True)
            self._status_range.setText("Scope: Full Trace")
            self._status_range.setToolTip("Scope: Full Trace")
            self._status_range.setVisible(True)
            self._rebuild_cursor_table()
            self._update_cursor_scope_banner()
            return
        t_sorted = sorted(times)
        lo = t_sorted[0]
        hi = t_sorted[-1]
        dt = max(0, hi - lo)
        unit = self._current_time_unit()
        switches, task_acc, durations = _range_stats_over_segments(
            self._trace, lo, hi)
        top_task = "-"
        top_ns = 0
        if task_acc:
            top_task, top_ns = max(task_acc.items(), key=lambda kv: kv[1])
        top_pct = (100.0 * top_ns / dt) if dt > 0 else 0.0
        # Structured "Cursor Range" section in the Marks panel (matches web).
        self._cursor_range_hint.setVisible(False)
        self._cursor_range_body.setVisible(True)
        # Web `rangeStats.js` formats every value with the app's timeDecimals
        # (Seg avg is rounded to whole ns first, like `Math.round`).
        _rd = self._time_decimals_val
        self._cr_span_val.setText(_format_time_web(dt, unit, decimals=_rd))
        self._cr_slices_val.setText(str(switches))
        self._cr_top_row.setVisible(bool(task_acc))
        if task_acc:
            self._cr_top_val.setText(f"{top_task} ({top_pct:.1f}%)")
        has_durations = bool(durations)
        self._cr_min_row.setVisible(has_durations)
        self._cr_avg_row.setVisible(has_durations)
        self._cr_max_row.setVisible(has_durations)
        if has_durations:
            self._cr_min_val.setText(_format_time_web(min(durations), unit, decimals=_rd))
            self._cr_avg_val.setText(_format_time_web(round(sum(durations) / len(durations)), unit, decimals=_rd))
            self._cr_max_val.setText(_format_time_web(max(durations), unit, decimals=_rd))
        # Compact status-bar version: span + segment min/max/avg
        if durations:
            d_min = _format_time(min(durations), unit, decimals=1)
            d_max = _format_time(max(durations), unit, decimals=1)
            d_avg = _format_time(sum(durations) / len(durations), unit, decimals=1)
            range_text = (
                f"Scope C1-C{len(times)}: {_format_time(dt, unit, decimals=1)}  "
                f"min {d_min}  max {d_max}  avg {d_avg}"
            )
        else:
            range_text = f"Scope C1-C{len(times)}: {_format_time(dt, unit, decimals=1)}  (no segments)"
        self._status_range.setText(range_text)
        self._status_range.setToolTip(range_text)
        self._status_range.setVisible(True)
        self._rebuild_cursor_table()
        self._update_cursor_scope_banner()

    def _on_mark_dragging(self, kind: str, mark_id: int, new_ns: int) -> None:
        """Live-update the bookmark/annotation panel while dragging on the timeline."""
        unit = self._current_time_unit()
        if kind == "bookmark":
            for b in self._bookmarks:
                if b.id == mark_id:
                    b.ns = new_ns
                    if b.label.startswith("Bookmark @"):
                        b.label = f"Bookmark @{_format_time_web(new_ns, unit, decimals=self._time_decimals_val)}"
                    break
            self._rebuild_bookmark_list()
        else:
            for a in self._annotations:
                if a.id == mark_id:
                    a.ns = new_ns
                    break
            self._rebuild_annotation_list()
        # No _save_current_trace_state - only persist on final drop

    def _on_mark_moved(self, kind: str, mark_id: int, new_ns: int) -> None:
        """Finalise a mark drag: persist state (data already updated by _on_mark_dragging)."""
        self._save_current_trace_state()

    # ------------------------------------------------------------------
    # Cursor comparison table
    # ------------------------------------------------------------------

    def _task_at_time(self, ns: int) -> str:
        """Return the display name(s) of tasks running at *ns* (nanoseconds).

        Honours the shared Core Filter: tasks whose active segment at *ns* is on
        a deselected core are dropped (web: cursorAnalysis ``tasksAtTime`` +
        the CursorPanel core chips).
        """
        if self._trace is None:
            return "—"
        import bisect
        sc = getattr(self._view, "_scene", None) if hasattr(self, "_view") else None
        core_keys = getattr(sc, "_core_filter_keys", None) if sc is not None else None
        active = bool(core_keys) and len(core_keys) < len(self._trace.core_names)
        found: list = []
        for mk, segs in self._trace.seg_map_by_merge_key.items():
            starts = self._trace.seg_start_by_merge_key.get(mk)
            if not starts:
                continue
            pos = bisect.bisect_right(starts, ns) - 1
            if pos >= 0 and segs[pos].end >= ns:
                if active and segs[pos].core not in core_keys:
                    continue
                raw = self._trace.task_repr.get(mk, mk)
                found.append(_task_display_name(raw))
        return ", ".join(dict.fromkeys(found)) if found else "—"

    def _apply_cursor_table_columns(self) -> None:
        """Column sizing for the "Task at cursor" table.

        ``#``, ``Time`` and ``Δ C1`` hug their content; ``Task`` takes the slack
        so it grows/shrinks with the panel width (web: the table is ``width:100%``
        and the task cell is the flexible one).  ``Δ C1`` stays pinned to the
        right edge.
        """
        hdr = self._cursor_table.horizontalHeader()
        hdr.setStretchLastSection(False)
        hdr.setSectionResizeMode(0, QHeaderView.ResizeMode.ResizeToContents)
        hdr.setSectionResizeMode(1, QHeaderView.ResizeMode.ResizeToContents)
        hdr.setSectionResizeMode(2, QHeaderView.ResizeMode.Stretch)
        hdr.setSectionResizeMode(3, QHeaderView.ResizeMode.ResizeToContents)
        self._cursor_table.setHorizontalScrollBarPolicy(
            Qt.ScrollBarPolicy.ScrollBarAsNeeded)
        self._cursor_table.setMinimumWidth(0)

    def _rebuild_cursor_table(self) -> None:
        """Repopulate the Cursors section (per-cursor list + "Task at cursor" table)."""
        if not hasattr(self, "_cursor_table"):
            return
        times = self._view._scene.cursor_times()
        if hasattr(self, "_cursor_list"):
            self._cursor_list.rebuild(
                times, self._trace,
                decimals=self._time_decimals_val,
                is_dark=self._is_dark,
                ui_font_size=getattr(self, "_ui_font_size_val", None),
            )
        # Web shows the "Task at cursor" block only when a cursor is placed.
        _has_cursor = bool(times) and self._trace is not None
        if hasattr(self, "_cursor_task_header"):
            self._cursor_task_header.setVisible(_has_cursor)
        self._cursor_table.setVisible(_has_cursor)
        if hasattr(self, "_cursor_core_chips"):
            sc = self._view._scene
            multi = _has_cursor and len(getattr(self._trace, "core_names", ())) > 1
            if multi:
                self._cursor_core_chips.set_cores(
                    self._trace.core_names,
                    list(sc._core_filter_keys) if sc._core_filter_keys else None)
            self._cursor_core_chips.setVisible(bool(multi))
        if not _has_cursor:
            self._cursor_table.setRowCount(0)
            return
        unit = self._current_time_unit()
        # In time order, but named as on the timeline (by order of placement).
        placed = sorted((ns, slot) for slot, ns in enumerate(times, 1))
        c1, first_slot = placed[0]
        delta_hdr = self._cursor_table.horizontalHeaderItem(3)
        if delta_hdr is not None:
            delta_hdr.setText(f"Δ C{first_slot}")
        self._cursor_table.setRowCount(len(placed))
        for row, (ns, slot) in enumerate(placed):
            ci = QTableWidgetItem(f"C{slot}")
            ci.setData(Qt.ItemDataRole.UserRole, ns)
            ti = QTableWidgetItem(_format_time_web(ns, unit, decimals=self._time_decimals_val))
            task_text = self._task_at_time(ns)
            task_item = QTableWidgetItem(task_text)
            # Full list on hover; the cell itself stays compact (elided) like
            # the web app's `.task-cell` (max-width + ellipsis) so a busy
            # timestamp with many simultaneous tasks doesn't blow up the
            # column width.
            task_item.setToolTip(task_text)
            if row == 0:
                delta_item = QTableWidgetItem("—")
            else:
                dt = ns - c1
                sign = "+" if dt >= 0 else "-"
                delta_item = QTableWidgetItem(f"{sign}{_format_time_web(abs(dt), unit, decimals=self._time_decimals_val)}")
            delta_item.setTextAlignment(
                Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
            for it in (ci, ti, task_item, delta_item):
                it.setFlags(it.flags() & ~Qt.ItemFlag.ItemIsEditable)
            self._cursor_table.setItem(row, 0, ci)
            self._cursor_table.setItem(row, 1, ti)
            self._cursor_table.setItem(row, 2, task_item)
            self._cursor_table.setItem(row, 3, delta_item)
        # Column widths are governed by _apply_cursor_table_columns() (Task
        # stretches, the rest hug content) — no manual sizing here.
        _StatsPanel._enforce_stats_table_row_geometry(self._cursor_table)
        self._fit_cursor_table_height()

    def _fit_cursor_table_height(self, *_range) -> None:
        """Fit cursor rows and reserve room for the scrollbar when it appears."""
        table = self._cursor_table
        height = table.horizontalHeader().height() + 2 * table.frameWidth()
        height += sum(table.rowHeight(r) for r in range(table.rowCount()))
        scroll = table.horizontalScrollBar()
        if scroll.maximum() > scroll.minimum():
            height += scroll.sizeHint().height()
        if height != table.minimumHeight():
            table.setFixedHeight(height)

    def _on_cursor_table_clicked(self, row: int, _col: int) -> None:
        """Jump the timeline to the cursor selected in the comparison table."""
        item = self._cursor_table.item(row, 0)
        if item is not None:
            ns = item.data(Qt.ItemDataRole.UserRole)
            if ns is not None:
                self._jump_to_ns(int(ns))

    # ------------------------------------------------------------------
    # Undo / Redo
    # ------------------------------------------------------------------

    def _undo_snapshot(self) -> tuple:
        """Copies of the cursors and every kind of mark, for the undo stack."""
        return (
            list(self._view._scene._cursor_times),
            [TraceBookmark(b.id, b.ns, b.label) for b in self._bookmarks],
            [TraceAnnotation(a.id, a.ns, a.note) for a in self._annotations],
            [TraceMeasurement(m.id, m.ns, m.end, m.label, m.row) for m in self._measurements],
            self._mark_next_id,
        )

    def _push_undo_snapshot(self) -> None:
        """Capture the current cursor + mark state onto the undo stack."""
        if self._undo_suppress:
            return
        snap = self._undo_snapshot()
        stack = list(self._undo_stack)
        stack.append(snap)
        if len(stack) > 50:
            stack.pop(0)
        self._undo_stack = stack
        self._redo_stack = []

    def _restore_snapshot(self, snap: tuple) -> None:
        """Restore cursor + mark state from a snapshot tuple."""
        cursor_times, bookmarks, annotations, measurements, next_id = snap
        self._undo_suppress = True
        # Restore cursors
        self._view._scene._cursor_times[:] = cursor_times
        self._view._scene._draw_cursors()
        self._view._reposition_frozen_top()
        self._view.cursors_changed.emit(list(cursor_times))
        # Restore marks
        self._bookmarks    = bookmarks
        self._annotations  = annotations
        self._measurements = measurements
        self._mark_next_id = next_id
        self._rebuild_bookmark_list()
        self._rebuild_annotation_list()
        self._save_current_trace_state()
        self._undo_suppress = False

    def _cmd_undo(self) -> None:
        """Undo the last cursor/mark mutation (Ctrl+Z)."""
        if not self._undo_stack:
            return
        # Push current state to redo stack
        snap = self._undo_snapshot()
        redo = list(self._redo_stack)
        redo.append(snap)
        self._redo_stack = redo
        undo = list(self._undo_stack)
        snap = undo.pop()
        self._undo_stack = undo
        self._restore_snapshot(snap)

    def _cmd_redo(self) -> None:
        """Redo the last undone cursor/mark mutation (Ctrl+Y)."""
        if not self._redo_stack:
            return
        snap = self._undo_snapshot()
        undo = list(self._undo_stack)
        undo.append(snap)
        self._undo_stack = undo
        redo = list(self._redo_stack)
        snap = redo.pop()
        self._redo_stack = redo
        self._restore_snapshot(snap)

    def _on_legend_task_clicked(self, task: str) -> None:
        """Toggle click-locked highlight for *task* from the Legend panel."""
        sc = self._view._scene
        if sc._locked_task == task:
            sc.set_highlighted_task(None)          # second click on same -> cancel
        else:
            self._select_task(task)

    def _select_task(self, task: str) -> None:
        """Select *task* and show its row, also when it is selected already."""
        self._view._scene.set_highlighted_task(task, locked=True)
        self._scroll_view_to_task(task)

    def _on_stats_filter_timeline(self, merge_keys: list, label: str) -> None:
        """Task × Core Filter Timeline — reuse heatmap task-filter APIs."""
        keys = [str(k) for k in (merge_keys or []) if k]
        if not keys:
            return
        tab = self._active_tab
        if tab is None:
            return
        if not self._heatmap_filter_active():
            # This filter moves neither view nor cursors: nothing to go back to.
            tab.heatmap_view_snapshot = None
        self._set_view_mode("task")
        self._legend.set_migrated_only_checked(False)
        lab = str(label or keys[0])
        tab.view._scene.set_heatmap_task_filter(set(keys), label=lab)
        self._legend.set_heatmap_filter(lab, keys)
        self._sync_show_all_tasks_btn()
        self._sync_active_filter_label()

    def _on_legend_task_hovered(self, task: Optional[str]) -> None:
        """Transient Legend hover -> timeline Highlight; never changes Selection."""
        sc = self._view._scene
        if task:
            sc.set_highlighted_task(task, locked=False)
        else:
            sc.clear_hover()

    def _on_legend_migrated_filter(self, enabled: bool) -> None:
        tab = self._active_tab
        if tab is None:
            return
        tab.view._scene.set_migrated_only_filter(enabled)
        if enabled:
            self._legend.set_heatmap_filter(None, None)
            self._sync_show_all_tasks_btn()
        self._sync_migrated_filter_chip()
        if not self._cpu_splitter_user_sized:
            self._autofit_cpu_load_height()

    @_dialog_guard
    def _open_trace_compare(self, _checked: bool = False) -> None:
        if len(self._tabs) < 2:
            QMessageBox.information(
                self, "Trace Compare",
                "Open at least two trace tabs to compare traces.")
            return
        dlg = _TraceCompareDialog(
            self, parent=self,
            ai_enabled=self._ai_feature_enabled(),
            on_query_ai=self._query_compare_with_ai,
            on_validate_experiment=self._validate_compare_with_ai,
            on_compare=self._remember_trace_compare,
        )
        try:
            _exec_centred(dlg, self)
        finally:
            # Tear the widget tree down deterministically via Qt instead of
            # leaving a wrapper cycle for a later cyclic-GC pass to collect
            # (which has crashed mid-teardown of the QLabel children).
            dlg.deleteLater()

    def _scroll_view_to_task(self, task: str, *, center: bool = False) -> None:
        """Scroll the orthogonal axis to bring *task*'s row/column fully into view.

        The time-axis scroll position is preserved; only the row (horizontal
        mode) or column (vertical mode) axis is adjusted.  Scrolls whenever
        the row/column is partially or fully outside the current viewport.
        With *center* True (demo ``<move_view task=…/>``), always center the
        row as much as the layout allows.
        """
        sc = self._view._scene
        orth = sc.task_orth_scene_coord(task)
        if orth is None:
            return
        # Compute the full extent of the row (horizontal) or column (vertical).
        if sc._horizontal:
            half = sc._row_height / 2
        else:
            half = max(sc._row_height + sc._row_gap, 26) / 2
        row_lo = orth - half
        row_hi = orth + half

        # The ruler and the CPU load graph cover parts of the viewport.
        vis_lo, vis_hi = self._view.orth_range_in_sight()
        if not center and row_lo >= vis_lo - 1 and row_hi <= vis_hi + 1:
            return                          # row/column fully visible - nothing to do
        cur = self._view.mapToScene(self._view.time_area_center())
        target = self._view.orth_center_for(orth)
        if sc._horizontal:
            self._view.centerOn(cur.x(), target)
        else:
            self._view.centerOn(target, cur.y())

    def _zoom_to_cursor_range(self) -> None:
        """Fit the view tightly between the earliest and latest cursor."""
        if self._trace is None:
            return
        if not self._view.zoom_to_cursor_range():
            self.statusBar().showMessage("Place at least 2 cursors to zoom to range", 3000)
            return
        self._refresh_find_marker()

    # -- Navigation helpers ---------------------------------------------

    def _jump_to_trace_start(self) -> None:
        """Scroll the viewport to the very beginning of the trace."""
        if self._trace is None:
            return
        self._view.scroll_to_ns(self._trace.time_min)

    def _jump_to_trace_end(self) -> None:
        """Scroll the viewport to the very end of the trace."""
        if self._trace is None:
            return
        self._view.scroll_to_ns(self._trace.time_max)

    @_dialog_guard
    def _on_jump_to_time(self) -> None:
        """Open the Jump-to-Time dialog (Ctrl+G)."""
        dlg = _JumpToTimeDialog(self._trace, parent=self)
        if _exec_centred(dlg, self) == QDialog.Accepted:
            ns = dlg.result_ns()
            if ns is not None:
                self._jump_to_ns(ns)

    def _prompt_annotation_at_center(self) -> None:
        """Add annotation at the hover/cursor/viewport-centre position (Navigate menu, 'A').

        Delegates to `_add_annotation_at_center()` so the 'A' shortcut gets the
        same toggle-off-if-already-there behavior as the +A button and 'B'/'C'.
        """
        self._add_annotation_at_center()

    # -- Marks export ---------------------------------------------------

    def _cycle_trace_tab(self, forward: bool = True) -> None:
        """Switch to next/previous trace tab (Ctrl+Tab / Ctrl+Shift+Tab)."""
        n = len(self._tabs)
        if n < 2:
            return
        cur = self._tab_widget.currentIndex()
        if cur < 0:
            cur = 0
        nxt = (cur + 1) % n if forward else (cur - 1) % n
        self._tab_widget.setCurrentIndex(nxt)

    def _build_portable_session_payload(self) -> dict:
        """Build portable session dict (format shared with Web viewer)."""
        if self._trace is None:
            raise ValueError("No trace loaded")
        tab = self._active_tab
        sc = self._view._scene
        view = self._view
        ns_lo, ns_hi = self._cpu_load_graph._visible_time_ns_range(sc)
        vp_rect = view.viewport().rect()
        times = sc.cursor_times()
        max_c = max(self._max_cursors_val, len(times))
        cursors = [times[i] if i < len(times) else None for i in range(max_c)]
        marks = []
        for b in self._bookmarks:
            marks.append({
                "id": b.id, "ns": b.ns, "label": b.label or "", "type": "bookmark",
            })
        for a in self._annotations:
            marks.append({
                "id": a.id, "ns": a.ns, "label": a.note or "", "type": "annotation",
            })
        marks.extend(m.to_mark() for m in self._measurements)
        marks.sort(key=lambda m: m["ns"])
        find_idx = self._find_mode_combo.currentIndex()
        find_mode = (_PORTABLE_FIND_MODES[find_idx]
                     if 0 <= find_idx < len(_PORTABLE_FIND_MODES) else "contains")
        (mk, kind, plot_open, preemptor, interval_id,
         mutex_object) = self._stats_panel.capture_plot_session()
        plot_payload = None
        if plot_open and kind:
            plot_payload = {
                "mk": mk,
                "kind": kind,
                "preemptor": preemptor,
                "intervalId": interval_id,
            }
            if mutex_object:
                plot_payload["object"] = mutex_object  # as the web app names it
        return {
            "version": SESSION_PORTABLE_VERSION,
            "traceName": os.path.basename(tab.path if tab else self._current_file or "trace.btf"),
            "exportedAt": datetime.datetime.now(datetime.timezone.utc).strftime(
                "%Y-%m-%dT%H:%M:%SZ"),
            "cursors": cursors,
            "marks": marks,
            "markNextId": self._mark_next_id,
            "timelineViewport": {
                "timeStart": ns_lo,
                "timeEnd": ns_hi,
                "scrollY": view.verticalScrollBar().value() if sc._horizontal else 0,
                "scrollX": view.horizontalScrollBar().value() if not sc._horizontal else 0,
                "canvasW": vp_rect.width(),
                "canvasH": vp_rect.height(),
            },
            "timelineOptions": {
                "viewMode": sc._view_mode,
                "orientation": "h" if sc._horizontal else "v",
                "showGrid": self._show_grid,
                "showSti": self._show_sti,
                "showCpuLoad": self._show_cpu_load,
                "darkMode": self._is_dark,
            },
            "tabFilters": _snapshot_tab_filters(sc),
            "findQuery": self._find_input.text().strip(),
            "findMode": find_mode,
            "pinnedHighlightKey": sc._locked_task,
            "scopeToCursors": bool(getattr(self._stats_panel, "_scope_to_cursors", True)),
            "openPlot": plot_payload,
            "statsSectionCollapsed": dict(self._stats_panel._section_collapsed),
        }

    def _apply_portable_session_payload(self, data: dict) -> None:
        """Restore cursors, marks, viewport, and UI state from portable session JSON."""
        if not isinstance(data, dict):
            raise ValueError("Invalid session file")
        if data.get("version") not in (1, 2, SESSION_PORTABLE_VERSION):
            raise ValueError(f"Unsupported session version: {data.get('version')}")

        self._push_undo_snapshot()
        sc = self._view._scene
        view = self._view

        opts = data.get("timelineOptions") or {}
        if opts.get("viewMode") in ("task", "core"):
            self._set_view_mode(opts["viewMode"])
        want_horiz = opts.get("orientation", "h") != "v"
        if sc._horizontal != want_horiz:
            self._set_orientation(want_horiz)
        if "showGrid" in opts:
            self._set_show_grid(bool(opts["showGrid"]), persist=False)
        if "showSti" in opts:
            self._set_show_sti(bool(opts["showSti"]), persist=False)
        if "showCpuLoad" in opts:
            want_cpu = bool(opts["showCpuLoad"])
            # Quiet model update — avoid settings_changed → full view rebuild.
            self._vm.settings._model.show_cpu_load = want_cpu
            for tab in self._tabs:
                tab.cpu_splitter.set_cpu_visible(want_cpu)
            if hasattr(self, "_tb_cpu_load_btn"):
                self._tb_cpu_load_btn.blockSignals(True)
                self._tb_cpu_load_btn.setChecked(want_cpu)
                self._tb_cpu_load_btn.blockSignals(False)
            if want_cpu and self._active_tab is not None:
                if self._cpu_splitter_user_sized:
                    self._apply_saved_cpu_splitter(self._active_tab, force=True)
                else:
                    self._autofit_cpu_load_height()
        if "darkMode" in opts:
            want_dark = bool(opts["darkMode"])
            if self._is_dark != want_dark:
                self._is_dark = want_dark
                self._theme_op_id += 1
                self._apply_theme(want_dark, op=self._theme_op_id)

        filters = _sanitize_tab_filters(data.get("tabFilters"))
        if filters is None:
            filters = _sanitize_tab_filters({
                "migratedOnlyFilter": opts.get("migratedOnlyFilter", False),
            })
        if filters:
            sc.apply_tab_filters(filters)
            if self._active_tab is not None:
                self._active_tab.heatmap_view_snapshot = None   # of the view before
            self._sync_legend_filters_from_scene(sc)
            self._sync_show_all_tasks_btn()
            self._sync_core_filter_chip()

        tvp = data.get("timelineViewport")
        if isinstance(tvp, dict) and self._trace is not None:
            try:
                t0 = int(tvp.get("timeStart", 0))
                t1 = int(tvp.get("timeEnd", 0))
            except (TypeError, ValueError):
                t0 = t1 = 0
            if t1 > t0:
                vp_rect = view.viewport().rect()
                is_horiz = sc._horizontal
                vp_px = max(vp_rect.width() if is_horiz else vp_rect.height(), 100)
                view._fit_mode = False
                sc.zoom_to_range(t0, t1, vp_px)
                view.scroll_to_ns((t0 + t1) // 2)     # zoom_to_range only sets the scale
                view.zoom_changed.emit(sc.timescale_per_px)
                if is_horiz and "scrollY" in tvp:
                    view.verticalScrollBar().setValue(int(tvp["scrollY"]))
                if not is_horiz and "scrollX" in tvp:
                    view.horizontalScrollBar().setValue(int(tvp["scrollX"]))

        curs = data.get("cursors") or []
        placed = sum(1 for c in curs if c is not None)
        if placed:
            needed = min(_MAX_CURSORS, max(self._max_cursors_val, len(curs)))
            if needed != self._max_cursors_val:
                self._max_cursors_val = needed
                view.set_max_cursors(needed)
        sc.clear_cursors()
        for ns in curs:
            if ns is not None:
                sc.add_cursor(int(ns))
        view.cursors_changed.emit(sc.cursor_times())

        self._bookmarks.clear()
        self._annotations.clear()
        self._measurements.clear()
        max_id = self._mark_next_id
        for m in data.get("marks") or []:
            try:
                mid = int(m.get("id", max_id))
                ns = int(m["ns"])
            except (TypeError, ValueError, KeyError):
                continue
            label = m.get("label") or ""
            max_id = max(max_id, mid + 1)
            if m.get("type") == "annotation":
                self._annotations.append(TraceAnnotation(id=mid, ns=ns, note=label))
            elif m.get("type") == "measurement":
                try:
                    self._measurements.append(TraceMeasurement.from_mark(m, mid))
                except (TypeError, ValueError, KeyError):
                    continue
            else:
                self._bookmarks.append(TraceBookmark(id=mid, ns=ns, label=label))
        if data.get("markNextId") is not None:
            self._mark_next_id = int(data["markNextId"])
        else:
            self._mark_next_id = max_id
        self._rebuild_bookmark_list()
        self._rebuild_annotation_list()

        self._find_input.blockSignals(True)
        self._find_input.setText(data.get("findQuery") or "")
        self._find_input.blockSignals(False)
        mode = (data.get("findMode") or "contains").lower()
        try:
            self._find_mode_combo.setCurrentIndex(_PORTABLE_FIND_MODES.index(mode))
        except ValueError:
            self._find_mode_combo.setCurrentIndex(0)
        self._recompute_find_hits()

        mk = data.get("pinnedHighlightKey")
        if mk:
            sc.set_highlighted_task(mk, locked=True)
        else:
            sc.set_highlighted_task(None)

        if "scopeToCursors" in data and hasattr(self._stats_panel, "_scope_cb"):
            self._stats_panel._scope_cb.blockSignals(True)
            self._stats_panel._scope_cb.setChecked(bool(data.get("scopeToCursors", True)))
            self._stats_panel._scope_cb.blockSignals(False)
            self._stats_panel._on_scope_toggled(bool(data.get("scopeToCursors", True)))
            self._update_cursor_scope_banner()

        plot = data.get("openPlot")
        if isinstance(plot, dict) and self._trace is not None:
            self._stats_panel.restore_plot_session(
                self._trace,
                plot.get("mk"),
                plot.get("kind"),
                True,
                plot.get("preemptor"),
                plot.get("intervalId"),
                plot.get("object"),
            )

        collapsed = data.get("statsSectionCollapsed")
        if collapsed is not None:
            self._stats_panel.set_section_collapsed_map(collapsed, emit=True)

        if tab := self._active_tab:
            self._stash_tab_state(tab)

    def _export_portable_session(self) -> None:
        """Export portable session JSON (Web-compatible)."""
        try:
            if tab := self._active_tab:
                self._capture_legend_filters_to_scene(tab.view._scene)
            payload = self._build_portable_session_payload()
        except ValueError as exc:
            QMessageBox.information(self, "Export Session", str(exc))
            return
        base = os.path.splitext(os.path.basename(self._current_file or "trace"))[0]
        path, _ = QFileDialog.getSaveFileName(
            self, "Export Session",
            os.path.join(os.path.dirname(self._current_file or ""), f"{base}-session.json"),
            "JSON files (*.json);;All files (*)",
        )
        if not path:
            return
        try:
            with open(path, "w", encoding="utf-8") as fh:
                json.dump(payload, fh, indent=2, ensure_ascii=True)
                fh.write("\n")
            self.statusBar().showMessage(
                f"Session exported → {os.path.basename(path)}", 4000)
        except OSError as exc:
            _critical_with_detail(
                self, "Export Error",
                "Check the destination path is writable, then try again.", str(exc))

    def _import_portable_session(self) -> None:
        """Import portable session JSON."""
        if self._trace is None:
            QMessageBox.information(self, "Import Session", "Open a trace first.")
            return
        path, _ = QFileDialog.getOpenFileName(
            self, "Import Session",
            os.path.dirname(self._current_file or ""),
            "JSON files (*.json);;All files (*)",
        )
        if not path:
            return
        try:
            with open(path, encoding="utf-8") as fh:
                data = json.load(fh)
            self._apply_portable_session_payload(data)
            exp_name = data.get("traceName") or ""
            cur_name = os.path.basename(self._current_file or "")
            other = (f" — it is for \"{exp_name}\" (current: {cur_name})"
                     if exp_name and cur_name and exp_name != cur_name else "")
            self.statusBar().showMessage(
                f"Session imported from {os.path.basename(path)}{other}",
                8000 if other else 4000)
        except (OSError, json.JSONDecodeError, ValueError, TypeError) as exc:
            _critical_with_detail(
                self, "Import Session",
                "Check the file is a portable session JSON exported from BTFViewer, "
                "then try again.", str(exc))

    def _export_marks_csv(self) -> None:
        """Export all bookmarks, annotations and measurements to a CSV file."""
        if self._trace is None:
            return

        def _csv_time_text(ns: int, unit: str) -> str:
            # Same rendering as the Marks panel / web CSV (_format_time_web +
            # timeDecimals); micro-sign folded to "us" for locale-safe files.
            return _format_time_web(
                ns, unit, decimals=self._time_decimals_val
            ).replace("µs", "us").replace("μs", "us")

        unit = self._current_time_unit()
        time_scale = self._trace.time_scale
        rows = []
        for b in self._bookmarks:
            rows.append(("bookmark",   _csv_time_text(b.ns, unit), b.ns, b.label, "", "", ""))
        for a in self._annotations:
            rows.append(("annotation", _csv_time_text(a.ns, unit), a.ns, a.note, "", "", ""))
        for m in self._measurements:
            rows.append(("measurement", _csv_time_text(m.ns, unit), m.ns, m.label,
                         m.end, _csv_time_text(m.end - m.ns, unit), m.row))
        rows.sort(key=lambda r: r[2])
        if not rows:
            QMessageBox.information(self, "No Marks", "No bookmarks, annotations or measurements to export.")
            return
        base = os.path.splitext(os.path.basename(self._current_file or "trace"))[0]
        path, _ = QFileDialog.getSaveFileName(
            self, "Export Marks",
            os.path.join(os.path.dirname(self._current_file or ""), f"{base}_marks.csv"),
            "CSV files (*.csv);;All files (*)",
        )
        if not path:
            return
        try:
            import csv
            # utf-8-sig prepends BOM for Excel compatibility on non-UTF8 locales.
            with open(path, "w", newline="", encoding="utf-8-sig") as fh:
                writer = _SafeCsvWriter(fh, quoting=csv.QUOTE_ALL)
                # end, duration, row: of measurements ("end" counts like column 3).
                writer.writerow(["type", "time", time_scale, "label", "end", "duration", "row"])
                writer.writerows(rows)
            self.statusBar().showMessage(f"Marks exported → {os.path.basename(path)}", 4000)
        except OSError as exc:
            _critical_with_detail(
                self, "Export Error",
                "Check the destination path is writable, then try again.", str(exc))

    def _import_marks_csv(self) -> None:
        """Import bookmarks, annotations and measurements from a CSV file."""
        path, _ = QFileDialog.getOpenFileName(
            self, "Import Marks",
            os.path.dirname(self._current_file or ""),
            "CSV files (*.csv);;All files (*)",
        )
        if not path:
            return
        # Timescale conversion: value * from_mult / to_mult  (both relative to ns)
        trace_scale = self._trace.time_scale if self._trace else "ns"
        def _convert_scale(value: float, from_scale: str, to_scale: str) -> int:
            if from_scale == to_scale:
                return int(value)
            return int(_from_ns(_to_ns(value, from_scale), to_scale))
        _MAX_CSV_ROWS = 100_000   # guard against memory exhaustion from huge files
        try:
            imported = 0
            # The export writes a BOM; read as plain UTF-8 it hides the header row.
            with open(path, "r", newline="", encoding="utf-8-sig") as fh:
                reader = csv.reader(fh)
                rows = list(itertools.islice(reader, _MAX_CSV_ROWS))
            if not rows:
                return
            # Header row: col[0]="type", col[1]="time", col[2]=timescale (e.g. "us"), col[3]="label",
            # then (measurements) col[4]="end" in that timescale, col[5]="duration", col[6]="row"
            header = rows[0]
            has_header = len(header) > 0 and header[0].strip().lower() == "type"
            if has_header:
                csv_scale = header[2].strip().lower() if len(header) > 2 else trace_scale
                if csv_scale not in _NS_MULTIPLIERS:
                    csv_scale = trace_scale
                data_rows = rows[1:]
            else:
                csv_scale = trace_scale
                data_rows = rows
            for cols in data_rows:
                if len(cols) < 3:
                    continue
                kind = cols[0].strip().lower()
                try:
                    raw = float(cols[2])
                    if not math.isfinite(raw):
                        continue
                except (ValueError, IndexError):
                    continue
                ns = _convert_scale(raw, csv_scale, trace_scale)
                label = _csv_restore_cell(cols[3].strip()) if len(cols) > 3 else ""
                if kind == "bookmark":
                    if not any(b.ns == ns for b in self._bookmarks):
                        if not imported:
                            self._push_undo_snapshot()  # one step for the whole file
                        self._bookmarks.append(TraceBookmark(id=self._mark_next_id, ns=ns, label=label))
                        self._mark_next_id += 1
                        imported += 1
                elif kind == "annotation":
                    if not any(a.ns == ns for a in self._annotations):
                        if not imported:
                            self._push_undo_snapshot()
                        self._annotations.append(TraceAnnotation(id=self._mark_next_id, ns=ns, note=label))
                        self._mark_next_id += 1
                        imported += 1
                elif kind == "measurement":
                    try:
                        raw_end = float(cols[4])
                    except (ValueError, IndexError):
                        continue
                    if not math.isfinite(raw_end):
                        continue
                    row = _csv_restore_cell(cols[6].strip()) if len(cols) > 6 else ""
                    end = _convert_scale(raw_end, csv_scale, trace_scale)
                    ns, end = min(ns, end), max(ns, end)
                    if not any((m.ns, m.end, m.row) == (ns, end, row) for m in self._measurements):
                        if not imported:
                            self._push_undo_snapshot()
                        self._measurements.append(TraceMeasurement(
                            id=self._mark_next_id, ns=ns, end=end, label=label, row=row))
                        self._mark_next_id += 1
                        imported += 1
            self._rebuild_bookmark_list()
            self._rebuild_annotation_list()
            self._save_current_trace_state()
            self.statusBar().showMessage(f"Imported {imported} mark(s) from {os.path.basename(path)}", 4000)
        except (OSError, OverflowError, ValueError, TypeError) as exc:
            _critical_with_detail(
                self, "Import Error",
                "Check the file is a Marks CSV exported from BTFViewer, then try again.",
                str(exc))

    # -- Right panel / Find ------------------------------------------------

    def _on_panel_dock_visibility_changed(self, visible: bool) -> None:
        """Clear find overlays when the entire right panel is hidden."""
        self._sync_panel_seam_resizers()
        if not visible:
            self._recompute_find_hits()

    # -- Help -----------------------------------------------------------

    @_dialog_guard
    def _on_welcome_demo(self) -> None:
        """Welcome-page CTA: bundled example trace, else the guided demo pack."""
        root = Path(__file__).resolve().parents[1]
        for cand in (
            root / "web" / "example-2cores.btf.gz",
            root.parent / "tracedata" / "example-8cores.btf.gz",
        ):
            if cand.is_file():
                self._open_file(str(cand))
                return
        self._on_open_guided_demo()

    def _on_open_guided_demo(self) -> None:
        """Help ▸ Open Guided Demo — launch the bundled investigation-workflow
        tour (demos/demo_8cores). Uses the same demo runner as a dropped .btfw
        demo package; every step is skippable and the tour can be restarted
        from here."""
        root = Path(__file__).resolve().parents[1]
        demo_dir = root / "demos" / "demo_8cores"
        for cand in (
            demo_dir / "demo" / "script.xml",   # package-mirror folder
            demo_dir / "demo_8cores.xml",       # legacy flat folder
            root / "builds" / "demo_8cores.btfw",
        ):
            if cand.is_file():
                self._stop_inapp_demo()
                self._open_file(str(cand))
                return
        QMessageBox.information(
            self, "Guided Demo",
            "The guided demo pack was not found next to this build.\n\n"
            "Get it by dropping demos/demo_8cores/ (or a packed demo_8cores.btfw) "
            "onto the window, or run:  make -C BTFViewer demo")

    def _on_keyboard_shortcuts(self) -> None:
        """Show a reference dialog listing all keyboard shortcuts."""
        sections = [
            ("File", [
                ("Ctrl+O",       "Open .btf trace file"),
                ("Ctrl+W",       "Close active tab"),
                ("Ctrl+Tab",     "Next trace tab"),
                ("Ctrl+Shift+Tab", "Previous trace tab"),
                ("S / Ctrl+S",   "Open Snapshot Editor"),
                ("Ctrl+Shift+S", "Save viewport as SVG"),
                ("Ctrl+Shift+C", "Copy viewport to clipboard"),
                ("Ctrl+Shift+E", "Export… (workspace · Perfetto · BTF slice)"),
                ("Ctrl+Q",       "Quit  (Alt+F4 also works on Windows)"),
            ]),
            ("Edit", [
                ("Ctrl+Z",    "Undo last cursor / mark change"),
                ("Ctrl+Y / Ctrl+Shift+Z", "Redo"),
            ]),
            ("View / Zoom", [
                ("+ / = / Ctrl++",       "Zoom in"),
                ("- / _ / Ctrl+-",       "Zoom out (until Fit)"),
                ("Ctrl+0 / F",           "Fit entire trace to window"),
                ("Ctrl+R",               "Zoom to earliest–latest cursor"),
                ("Ctrl+,",               "Open Settings"),
                ("Ctrl+K",               "Command palette"),
                ("? / F1",               "Keyboard & Mouse Shortcuts (this dialog)"),
                ("Shift+F",              "Toggle Focus Mode"),
                ("Esc",                  "Exit Focus Mode (or stop guided demo)"),
                ("G",                    "Toggle grid lines on/off"),
                ("I",                    "Toggle STI event rows on/off"),
                ("D",                    "Toggle dark / light theme"),
                ("1",                    "Task View"),
                ("2",                    "Core View"),
                ("H",                    "Horizontal layout"),
                ("V",                    "Vertical layout"),
                ("Dbl-click ruler",       "Fit entire trace"),
                ("Dbl-click segment",     "Zoom to segment; repeat to restore previous zoom"),
                ("Dbl-click label edge",  "Auto-fit label column width"),
            ]),
            ("Navigation", [
                ("Ctrl+Home",         "Jump to trace start"),
                ("Ctrl+End",          "Jump to trace end"),
                ("Ctrl+G",            "Jump to specific time"),
                ("← / →",            "Scroll time / row axis"),
                ("↑ / ↓",            "Scroll row / time axis"),
                ("Shift+← / →",      "Prev/next boundary (horiz)"),
                ("Shift+↑ / ↓",      "Prev/next boundary (vert)"),
                ("Tab",               "Next task segment"),
                ("Shift+Tab",         "Previous task segment"),
            ]),
            ("Cursors", [
                ("Left-click (near cursor)", "Remove that cursor"),
                ("Left-click (elsewhere)",   "Place cursor (Shift = snap to segment boundary)"),
                ("Right-click",            "Context menu (Remove nearest cursor)"),
                ("Right-click on segment", "Context menu"),
                ("Shift+Right-click",      "Clear all cursors"),
                ("C",                      "Place cursor at pointer (falls back to centre)"),
                ("Shift+C",                "Clear all cursors"),
                ("× in status bar",        "Delete that cursor"),
            ]),
            ("Find", [
                ("Ctrl+F",    "Open Find bar"),
                ("F3",        "Find next"),
                ("Shift+F3",  "Find previous"),
            ]),
            ("Marks", [
                ("B / Ctrl+B",          "Add bookmark at current cursor"),
                ("Shift+B",             "Clear all bookmarks"),
                ("A / Ctrl+Shift+B",    "Add annotation at current cursor"),
                ("Shift+A",             "Clear all annotations"),
                ("Gold ▼ on ruler",     "Bookmark flag"),
                ("Orange ◆ on ruler",   "Annotation flag"),
                ("Amber ↔ on a row",    "Measurement (Ctrl+Left-drag); delete it in the Marks panel"),
            ]),
            ("Mouse / Trackpad", [
                ("Scroll wheel",                  "Pan vertically (rows)"),
                ("Shift+Scroll",                  "Pan horizontally (time)"),
                ("Ctrl+Scroll",                   "Zoom in/out around cursor"),
                ("Two-finger pinch  (macOS)",     "Zoom in/out"),
                ("Left-drag  (on background)",    "Pan timeline"),
                ("Middle-click-drag",             "Draw time-range selection band → zoom"),
                ("Ctrl+Left-drag",                "Measure time between two points; stays until deleted (release Ctrl first to discard)"),
                ("Left-click  (timeline)",        "Place cursor at click position"),
                ("Shift+Left-click",              "Snap cursor to nearest segment boundary"),
                ("Right-click  (timeline)",       "Context menu (Remove nearest cursor)"),
                ("Shift+Right-click",             "Clear all cursors"),
                ("Double-click  (ruler)",         "Fit entire trace"),
                ("Double-click  (segment)",       "Zoom to that segment; repeat to restore previous zoom"),
                ("Left-drag  (label edge)",       "Resize label column"),
                ("Double-click  (label edge)",    "Auto-fit label column width"),
                ("Left-drag  (cursor line)",      "Drag cursor to new position"),
                ("Left-drag  (mark flag)",        "Move bookmark / annotation"),
                ("Left-drag  (measurement)",      "Move it, also to another row; an end moves only that end (Shift snaps)"),
            ]),
        ]

        px = _ui_font_px()
        skin = _UiSkin(self._is_dark, px)
        c = skin_tokens(self._is_dark)
        accent = str(c["accent_ui"])
        fill = wash(self._is_dark, accent)

        dlg = QDialog(self)
        dlg.setWindowTitle("Keyboard & Mouse Shortcuts")
        root = QVBoxLayout(dlg)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)
        page = QWidget()
        layout = QVBoxLayout(page)
        layout.setContentsMargins(20, 16, 20, 6)
        layout.setSpacing(10)

        # Full-width Statistics Reference banner — lockstep with the web Help
        # dialog's ``.help-reference-link`` (App.vue).
        _ref_btn = QPushButton(
            "Statistics Reference — full documentation for every stat →")
        _ref_btn.setCursor(Qt.CursorShape.PointingHandCursor)
        _ref_btn.setAutoDefault(False)
        _ref_btn.setStyleSheet(
            f"QPushButton {{ text-align:left; padding:10px 15px; font-weight:600;"
            f" border:1px solid {wash_border(self._is_dark, accent)}; border-radius:{UI_RADIUS_LG}px;"
            f" color:{readable_on(fill, accent, 4.5)}; background:{fill}; }}"
            f"QPushButton:hover {{ background:{mix_hex(fill, accent, 0.1)}; }}"
            f"QPushButton:focus {{ border-color:{c['focus']}; }}")

        def _open_stats_reference_from_help():
            dlg.accept()
            self._open_stats_reference("")

        _ref_btn.clicked.connect(_open_stats_reference_from_help)
        layout.addWidget(_ref_btn)

        cols = QHBoxLayout()
        cols.setSpacing(36)
        mid = (len(sections) + 1) // 2
        for side in (sections[:mid], sections[mid:]):
            grid = QGridLayout()
            grid.setHorizontalSpacing(14)
            grid.setVerticalSpacing(0)
            grid.setColumnStretch(1, 1)
            row = 0
            for title, items in side:
                head = _dialog_label(title, strong=True, wrap=False)
                head.setContentsMargins(0, 7, 0, 5)
                grid.addWidget(head, row, 0, 1, 2)
                grid.addWidget(_dialog_line(), row + 1, 0, 1, 2)
                grid.setRowMinimumHeight(row + 2, 2)
                row += 3
                for key, desc in items:
                    grid.addWidget(_KeyCaps(" ".join(key.split()), skin), row, 0)
                    grid.addWidget(_dialog_label(" ".join(desc.split()), wrap=False), row, 1)
                    row += 1
                grid.setRowMinimumHeight(row, 10)
                row += 1
            grid.setRowStretch(row, 1)
            cols.addLayout(grid)
        layout.addLayout(cols, 1)

        area = QScrollArea()
        area.setFrameShape(QFrame.Shape.NoFrame)
        area.setWidgetResizable(True)
        area.setWidget(page)
        ok = QPushButton("OK")
        ok.setProperty("role", "primary")
        ok.setDefault(True)
        ok.clicked.connect(dlg.accept)
        foot = _dialog_foot(ok)
        root.addWidget(area, 1)
        root.addWidget(foot)
        dlg.setMinimumSize(420, 260)
        page.ensurePolished()
        need = page.sizeHint()
        room = self.screen().availableGeometry().size()
        dlg.resize(min(max(780, need.width() + 14), room.width() - 40),
                   min(need.height() + foot.sizeHint().height(), room.height() - 80))
        ok.setFocus()
        _exec_centred(dlg, self)

    @_dialog_guard
    def _on_about(self) -> None:
        _exec_centred(
            _AboutDialog(
                self, is_dark=self._is_dark,
                ui_font_size=getattr(self, "_ui_font_size_val", UI_FONT_SIZE)),
            self)
