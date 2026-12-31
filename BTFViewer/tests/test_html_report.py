"""HTML report chrome: TOC expand/collapse used by Statistics and Trace Compare."""
from __future__ import annotations

import json
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

from btf_viewer_pkg import _bootstrap  # noqa: E402

_bootstrap.install()

from btf_viewer_pkg.html_report import (  # noqa: E402
    HTML_REPORT_INTERACTIVE_SCRIPT,
    HTML_REPORT_TOC_SCRIPT,
    html_apply_collapsible_toc,
    html_section_slug,
)
from btf_viewer_pkg.stats_html import STATS_TOC_GROUPS  # noqa: E402


class HtmlReportTocTests(unittest.TestCase):
    def test_interactive_report_has_modern_navigation_controls(self):
        script = HTML_REPORT_INTERACTIVE_SCRIPT
        for marker in (
                "report-command-bar", "Search report sections", "report-match-count",
                "data-report-expand", "data-report-reset", "data-report-print",
                "section-link", "back-to-top", "e.key === '/'", "e.key === 'Escape'",
                "aria-label=\"Search table rows\"", "th.setAttribute('role', 'button')",
                "scroll-progress", "IntersectionObserver", "motion-ready", "animateMetrics",
                "hydrateStatisticsCharts", "addLineChart", "addDonutChart",
                "Core utilization trend", "Task CPU share", "Migration flow share",
                "sec-core-pair-migration-summary", "chart-active",
        ):
            self.assertIn(marker, script)

    def test_print_shows_what_waits_for_its_animation(self):
        from btf_viewer_pkg.html_report import _BTF_HTML_REPORT_CSS

        printed = _BTF_HTML_REPORT_CSS.split("@media print {")[-1].split("\n}\n")[0]
        for rule in (
                "animation: none !important",
                ".report-card.motion-ready, .kpi.kpi-animate { opacity: 1 !important;",
                ".metric-animate { opacity: 1 !important;",
                ".auto-chart .auto-donut { opacity: 1;",
                ".lb-value-red { opacity: 1 !important;",
        ):
            self.assertIn(rule, printed)

    def test_search_hides_entries_of_the_contents_list(self):
        from btf_viewer_pkg.html_report import HTML_REPORT_TOC_CSS

        # ``display: flex`` of the entries beats the browser's rule for ``hidden``.
        self.assertIn("li.hidden = !hit", HTML_REPORT_INTERACTIVE_SCRIPT)
        self.assertIn(".report-toc li[hidden] { display: none; }", HTML_REPORT_TOC_CSS)

    @unittest.skipUnless(shutil.which("node"), "node not installed")
    def test_table_columns_sort_by_the_value_of_the_cell(self):
        script = HTML_REPORT_INTERACTIVE_SCRIPT
        parse_val = "function parseVal(s) {" + script.split(
            "function parseVal(s) {")[1].split("function compactVal")[0]
        columns = [
            ["0.5%", "12.6%", "1,024%"],
            ["0/s", "0.40/s", "112.08/s", "1007.15/s · 1.462/tick", "1013.16/s"],
            ["−1560", "−683", "-11", "−8", "0", "+3"],
            ["−1.008 ms", "−264 µs", "0 ns", "+900 ns", "+101 µs", "+1.127 ms", "+2 s"],
            ["−3.9 pp", "0.0 pp", "+2.0 pp", "+14.5 pp"],
            ["−5.261 ms/s", "+4.856 s/s"],
            ["−1.758 s / -69.7%", "+12 / +3.0%", "+179.407 ms"],
            ["0/0", "2/2", "4/3", "12/12", "100/99"],
        ]
        texts = ["—", "-", "", "2→4", "15 wakeups within 1 ms", "3× response", "Task 1"]
        out = subprocess.run(
            ["node", "-e", parse_val + (
                "const [columns, texts] = JSON.parse(process.argv[1]);"
                "console.log(JSON.stringify([columns.map(c => c.map(parseVal)), texts.map(parseVal)]))"),
             json.dumps([columns, texts])],
            stdout=subprocess.PIPE, check=True).stdout
        values, no_values = json.loads(out.decode("utf-8"))
        for column, numbers in zip(columns, values):
            self.assertNotIn(None, numbers, column)  # NaN
            self.assertEqual(numbers, sorted(numbers), column)
            self.assertEqual(len(set(numbers)), len(numbers), column)
        self.assertEqual(no_values, [None] * len(texts))

    def test_csv_file_name_comes_from_the_heading_only(self):
        # The summary also holds the "Copy link" button.
        self.assertIn("card.querySelector('summary h2')", HTML_REPORT_INTERACTIVE_SCRIPT)
        html = html_apply_collapsible_toc(
            '<!--TOC-->\n<section class="report-card"><h2>Response Time</h2><p>x</p></section>')
        self.assertIn("<summary><h2>Response Time</h2></summary>", html)

    def test_statistics_html_toc_has_expand_collapse_all(self):
        body = (
            "<!--TOC-->\n"
            '<section class="report-card analysis-findings">'
            "<h2>Analysis Findings</h2><p>x</p></section>\n"
            '<section class="report-card notes">'
            "<h2>Statistics Notes</h2><p>y</p></section>\n"
            '<section class="report-card">'
            "<h2>Core Migrations</h2><p>z</p></section>\n"
            + HTML_REPORT_TOC_SCRIPT
        )
        html = html_apply_collapsible_toc(
            body,
            default_expanded=(
                "Analysis Findings",
                "Statistics Notes",
                "Core Utilization (excl. IDLE/TICK)",
                "Top Tasks by CPU (excl. IDLE/TICK)",
                "Trace Health (TICK)",
            ),
        )
        self.assertIn("Expand all", html)
        self.assertIn("Collapse all", html)
        self.assertIn('data-toc="expand"', html)
        self.assertIn('data-toc="collapse"', html)
        self.assertIn("setAllOpen", html)
        self.assertIn("toc-count", html)
        self.assertIn("report-toc-lead", html)
        self.assertIn(f'id="sec-{html_section_slug("Analysis Findings")}" open', html)
        self.assertIn("Core Migrations", html)
        self.assertNotIn(f'id="sec-{html_section_slug("Core Migrations")}" open', html)

    def test_a_card_ends_at_its_own_closing_tag(self):
        chat = "".join(
            f'<section class="msg user">m{i}</section>' for i in range(3))
        html = html_apply_collapsible_toc(
            "<!--TOC-->"
            f'<section class="report-card"><h2>Appendix</h2>{chat}<p>note</p></section>'
            '<section class="report-card"><h2>Last</h2><p>z</p></section>')
        self.assertIn(
            f"<summary><h2>Appendix</h2></summary>{chat}<p>note</p></details>"
            '<details class="report-card" id="sec-last">', html)
        self.assertIn("2 sections", html)
        self.assertEqual(html.count("</section>"), 3)
        # A card that is never closed stays as it is.
        broken = '<section class="report-card"><h2>A</h2><section>x</section>'
        self.assertEqual(html_apply_collapsible_toc(broken), broken)

    def test_grouped_toc_uses_stable_slugs(self):
        body = (
            "<!--TOC-->\n"
            '<section class="report-card"><h2>Analysis Scope</h2><p>s</p></section>\n'
            '<section class="report-card analysis-findings">'
            "<h2>Analysis Findings</h2><p>x</p></section>\n"
            '<section class="report-card"><h2>Core Migration Count</h2><p>z</p></section>\n'
            + HTML_REPORT_TOC_SCRIPT
        )
        html = html_apply_collapsible_toc(
            body,
            default_expanded=("Analysis Findings",),
            toc_groups=STATS_TOC_GROUPS,
        )
        self.assertIn("Overview and Findings", html)
        self.assertIn("Migrations and Core Affinity", html)
        self.assertIn("toc-groups", html)
        self.assertIn('id="sec-analysis-findings" open', html)
        self.assertIn('href="#sec-core-migration-count"', html)


if __name__ == "__main__":
    unittest.main()
