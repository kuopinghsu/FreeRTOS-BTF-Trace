"""Mermaid subset → SVG for AI chat diagrams."""
from __future__ import annotations

import os
import re
import sys
import unittest
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from PySide6.QtWidgets import QApplication  # noqa: E402

from btf_viewer_pkg.ai_assistant import (  # noqa: E402
    format_ai_conversation_html,
    markdown_to_safe_html,
)
from btf_viewer_pkg.ai_mermaid import (  # noqa: E402
    decode_mermaid_zoom_token,
    hit_test_mermaid,
    mermaid_block_html,
    mermaid_hit_regions,
    mermaid_link_targets,
    mermaid_to_svg,
    mermaid_zoom_token,
)
from btf_viewer_pkg.ai_tools import (  # noqa: E402
    AI_MERMAID_MIGRATION_EXAMPLE,
    AI_MERMAID_SEQUENCE_EXAMPLE,
)


class AiMermaidTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        if QApplication.instance() is None:
            QApplication([])

    def test_sequence_svg(self) -> None:
        src = (
            "sequenceDiagram\n"
            "  participant L as Low[266] (Core 0)\n"
            "  participant H as High[268] (Core 0)\n"
            "  L->>H: take\n"
            "  Note over L: boost\n"
        )
        svg = mermaid_to_svg(src)
        self.assertIn("<svg", svg)
        self.assertIn("Low[266]", svg)
        self.assertIn("take", svg)
        self.assertTrue(any(k == "highlight" for k, _v in mermaid_link_targets(src)))

    def test_flowchart_svg(self) -> None:
        src = "graph LR\n  C0[Core_0] -->|12| C1[Core_1]\n"
        svg = mermaid_to_svg(src)
        self.assertIn("<svg", svg)
        self.assertIn("Core_0", svg)
        self.assertIn("btfhighlight:task/", svg)
        self.assertIn("12", svg)
        labels = [v for k, v in mermaid_link_targets(src) if k == "highlight"]
        self.assertIn("Core_0", labels)
        self.assertIn("Core_1", labels)
        self.assertNotIn("C0", labels)

    def test_evidence_graph_link_row_skips_prose(self) -> None:
        from btf_viewer_pkg.ai_case import evidence_graph_mermaid
        from btf_viewer_pkg.ai_mermaid import actionable_diagram_highlight

        self.assertIsNone(actionable_diagram_highlight("Excessive bouncing / core thrashing"))
        self.assertIsNone(actionable_diagram_highlight("F"))
        self.assertIsNone(actionable_diagram_highlight("C0"))
        self.assertEqual(actionable_diagram_highlight("Core_0"), "Core_0")
        self.assertEqual(actionable_diagram_highlight("Low[266] (Core 0)"), "Low[266] (Core 0)")
        self.assertEqual(actionable_diagram_highlight("CS20"), "CS20")

        src = evidence_graph_mermaid(
            [
                {"id": "F", "kind": "finding", "label": "Excessive bouncing / core thrashing"},
                {"id": "C0", "kind": "step", "label": "Focus task CS20"},
                {"id": "C1", "kind": "step", "label": "Core migration / thrash"},
                {"id": "H0", "kind": "hypothesis", "label": "Likely affinity / lock bounce"},
            ],
            [
                {"from": "F", "to": "C0", "rel": "chain"},
                {"from": "C0", "to": "C1", "rel": "chain"},
                {"from": "F", "to": "H0", "rel": "hypothesizes"},
            ],
        )
        targets = mermaid_link_targets(src)
        self.assertEqual(targets, [])
        html = mermaid_block_html(src, as_img=True)
        self.assertIn("ai-mermaid", html)
        self.assertNotIn("ai-mermaid-links", html)

    def test_flowchart_dashed_text_edge_label(self) -> None:
        """Models often emit ``A -- count --> B`` instead of ``A -->|count| B``."""
        src = (
            "graph LR\n"
            "    Core_X[Core X] -- 595 migrations --> Core_Y[Core Y]\n"
            "    style CS[20] fill:#f9f,stroke:#333,stroke-width:2px\n"
        )
        svg = mermaid_to_svg(src)
        self.assertIn("<svg", svg)
        self.assertIn("Core X", svg)
        self.assertIn("Core Y", svg)
        self.assertIn("595 migrations", svg)
        html = mermaid_block_html(src, as_img=True)
        self.assertIn("ai-mermaid", html)
        self.assertNotIn("language-mermaid", html)

    def test_flowchart_labels_and_chains_models_write(self) -> None:
        from btf_viewer_pkg.ai_mermaid import _parse_flowchart

        for src, nodes, edges in (
            ('A["SM[46]"] -->|"waits for"| B["SM[47]<br/>holds it"]',
             {"A": "SM[46]", "B": "SM[47] holds it"}, [("A", "B", "waits for")]),
            ("A[SM[46]] --> B[Core_1]", {"A": "SM[46]", "B": "Core_1"}, [("A", "B", "")]),
            ('A("Low (idle)") --> B{Late?}', {"A": "Low (idle)", "B": "Late?"}, [("A", "B", "")]),
            ("B{Late?} -->|yes| C{{SM[46]}}", {"B": "Late?", "C": "SM[46]"}, [("B", "C", "yes")]),
            ("A --> B -.-> C ==> D", dict(zip("ABCD", "ABCD")),
             [("A", "B", ""), ("B", "C", ""), ("C", "D", "")]),
            ("subgraph one\nA[x]\nend", {"A": "x"}, []),
        ):
            got_nodes, _order, got_edges = _parse_flowchart("flowchart TD\n" + src)
            self.assertEqual((got_nodes, got_edges), (nodes, edges), src)
        self.assertEqual(
            mermaid_link_targets('graph TD\nA["SM[46]"] --> B{Core_1}'),
            [("highlight", "SM[46]"), ("highlight", "Core_1")])

    def test_flowchart_shapes_classes_and_groups(self) -> None:
        from btf_viewer_pkg.ai_mermaid import _parse_flowchart

        for src, nodes, edges in (
            ("A((Start)) --> B[Take lock]\nB --> C[Blocked]",
             {"A": "Start", "B": "Take lock", "C": "Blocked"}, [("A", "B", ""), ("B", "C", "")]),
            ("A(((Low (idle)))) --> B([SM[46]]) --> C[(Trace)]",
             {"A": "Low (idle)", "B": "SM[46]", "C": "Trace"}, [("A", "B", ""), ("B", "C", "")]),
            ("A[x] --> B[y]:::hot-red\nB:::hot-->C[z]", {"A": "x", "B": "y", "C": "z"},
             [("A", "B", ""), ("B", "C", "")]),
            ("A & B[y] -->|n| C & D", {"A": "A", "B": "y", "C": "C", "D": "D"},
             [("A", "C", "n"), ("B", "C", "n"), ("A", "D", "n"), ("B", "D", "n")]),
            ('subgraph S["a --> b"]\nA --> B\nend\nclassDef hot fill:#f00\nclass A hot',
             {"A": "A", "B": "B"}, [("A", "B", "")]),
        ):
            got_nodes, _order, got_edges = _parse_flowchart("flowchart TD\n" + src)
            self.assertEqual(got_nodes, nodes, src)
            self.assertEqual(sorted(got_edges), sorted(edges), src)

    def test_flowchart_with_an_unreadable_link_shows_its_source(self) -> None:
        for line in ("A@{ shape: cyl } --> B", "A <--> B", "A ---> B", "A --x B"):
            src = "graph TD\nX[one] --> Y[two]\n" + line
            self.assertEqual(mermaid_to_svg(src), "", line)
            self.assertEqual(mermaid_hit_regions(src), [], line)
            self.assertIn("language-mermaid", mermaid_block_html(src), line)

    def test_prose_is_no_diagram(self) -> None:
        for text in ("Graph shows the load rises.", "Graph TDMA slots\nnext", "Flowchart of the boot"):
            html = markdown_to_safe_html(text, as_img=False)
            self.assertNotIn("<pre", html, text)
            self.assertIn(text.split("\n")[0], html)
        for text in ("graph LR\nA --> B", "Flowchart TD\nA --> B", "sequenceDiagram\nA->>B: x"):
            self.assertIn("<svg", markdown_to_safe_html(text, as_img=False), text)

    def test_sequence_arrows_without_spaces(self) -> None:
        from btf_viewer_pkg.ai_mermaid import _parse_sequence

        parts, _index, rows = _parse_sequence(
            "sequenceDiagram\nactor L as SM[46]\nL->>+H: take\nH-->>-L: give\n"
            "Idle-x->>H: run\nNote over , H: nobody\n")
        self.assertEqual(parts, [("L", "SM[46]"), ("H", "H"), ("Idle-x", "Idle-x")])
        self.assertEqual(rows, [
            ("arrow", "L", "H", "->>", "take"),
            ("arrow", "H", "L", "-->>", "give"),
            ("arrow", "Idle-x", "H", "->>", "run"),
        ])

    def test_markdown_unfenced_mermaid(self) -> None:
        from btf_viewer_pkg.ai_assistant import markdown_to_safe_html

        md = (
            "任務遷移流向圖\n\n"
            "graph LR\n"
            "  Core_X[Core X] -- 595 migrations --> Core_Y[Core Y]\n"
        )
        html = markdown_to_safe_html(md)
        self.assertIn("ai-mermaid", html)
        self.assertIn("任務遷移流向圖", html)
        self.assertNotIn("graph LR<br>", html)

    def test_flowchart_node_wraps_long_labels(self) -> None:
        from btf_viewer_pkg.ai_mermaid import wrap_node_label

        label = (
            "Mutex contention on the shared queue blocks the high priority worker"
        )
        lines = wrap_node_label(label)
        self.assertGreater(len(lines), 1)
        self.assertEqual(" ".join(lines), label)
        self.assertTrue(all(len(ln) <= 22 for ln in lines))
        src = f"graph TD\n  S0[{label}]\n"
        svg = mermaid_to_svg(src)
        for word in ("Mutex", "contention", "priority", "worker"):
            self.assertIn(word, svg)
        self.assertNotIn("<tspan", svg)
        hs = [float(h) for h in re.findall(r'height="([\d.]+)" rx="6"', svg)]
        self.assertTrue(any(h > 32 for h in hs), hs)
        hits = mermaid_hit_regions(src)
        self.assertEqual(hits[0]["value"], label)
        self.assertGreater(hits[0]["h"], 32)

    def test_flowchart_bidirectional_counts_stay_on_their_arrows(self) -> None:
        src = (
            "graph LR\n"
            "  C0[Core_0] -->|12| C1[Core_1]\n"
            "  C1 -->|3| C0\n"
        )
        svg = mermaid_to_svg(src)
        m12 = re.search(r'<text x="([-\d.]+)" y="([-\d.]+)"[^>]*>12</text>', svg)
        m3 = re.search(r'<text x="([-\d.]+)" y="([-\d.]+)"[^>]*>3</text>', svg)
        self.assertIsNotNone(m12)
        self.assertIsNotNone(m3)
        y12, y3 = float(m12.group(2)), float(m3.group(2))
        self.assertGreater(abs(y12 - y3), 8.0)
        self.assertGreater(y12, y3)

    def test_markdown_renders_mermaid(self) -> None:
        html = markdown_to_safe_html(AI_MERMAID_SEQUENCE_EXAMPLE)
        self.assertIn("ai-mermaid", html)
        self.assertIn("data:image/png", html)
        self.assertIn("btfhighlight:", html)
        self.assertIn("btfmermaid:zoom/", html)
        self.assertIn("ai-mermaid-zoom", html)

    def test_zoom_token_roundtrip(self) -> None:
        src = "graph LR\n  C0[Core_0] --> C1[Core_1]\n"
        token = mermaid_zoom_token(src)
        self.assertNotIn(":", token)
        self.assertEqual(decode_mermaid_zoom_token(token), src)
        html = mermaid_block_html(src, as_img=True)
        self.assertIn(f"btfmermaid:zoom/{token}", html)

    def test_html_export_keeps_clickable_svg(self) -> None:
        chat = markdown_to_safe_html(AI_MERMAID_SEQUENCE_EXAMPLE, as_img=True)
        self.assertIn("data:image/png", chat)
        exported = markdown_to_safe_html(AI_MERMAID_SEQUENCE_EXAMPLE, as_img=False)
        self.assertIn("<svg", exported)
        self.assertNotIn("data:image/svg+xml", exported)
        self.assertNotIn("btfmermaid:", exported)
        doc = format_ai_conversation_html([
            {"role": "assistant", "text": AI_MERMAID_SEQUENCE_EXAMPLE},
        ])
        self.assertIn("<svg", doc)
        self.assertIn("btfhighlight:", doc)
        self.assertNotIn("data:image/svg+xml", doc)
        self.assertNotIn("btfmermaid:", doc)

    def test_hit_regions_match_sequence_boxes(self) -> None:
        src = (
            "sequenceDiagram\n"
            "  participant L as Low[266] (Core 0)\n"
            "  participant H as High[268] (Core 0)\n"
            "  L->>H: take\n"
        )
        hits = mermaid_hit_regions(src)
        self.assertEqual(len(hits), 2)
        self.assertEqual(hits[0]["value"], "Low[266] (Core 0)")
        cx = hits[0]["x"] + hits[0]["w"] / 2
        cy = hits[0]["y"] + hits[0]["h"] / 2
        self.assertEqual(hit_test_mermaid(src, cx, cy), ("highlight", "Low[266] (Core 0)"))
        self.assertIsNone(hit_test_mermaid(src, 2, 2))
        html = mermaid_block_html(src, as_img=True)
        self.assertRegex(html, r'width="\d+')
        # With a height, Qt squeezes a wide diagram instead of scaling it.
        self.assertNotRegex(html, r'height="\d+')

    def test_svg_has_no_marker_blob_and_boxes_stay_in_view(self) -> None:
        seq_src = AI_MERMAID_SEQUENCE_EXAMPLE.replace("```mermaid", "").replace("```", "").strip()
        flow_src = AI_MERMAID_MIGRATION_EXAMPLE.replace("```mermaid", "").replace("```", "").strip()
        for src in (seq_src, flow_src):
            svg = mermaid_to_svg(src)
            self.assertNotIn("<marker", svg.lower())
            self.assertNotIn("marker-end", svg)
            self.assertNotIn("system-ui", svg)
            self.assertNotIn("sans-serif", svg.lower())
            xs = [float(x) for x in re.findall(r'<rect[^>]*\bx="(-?[\d.]+)"', svg)]
            self.assertTrue(xs, src)
            self.assertTrue(all(x >= 0 for x in xs), xs)
            for hit in mermaid_hit_regions(src):
                self.assertGreaterEqual(hit["x"], 0)
                self.assertGreaterEqual(hit["y"], 0)

    def test_block_fallback(self) -> None:
        html = mermaid_block_html("not a diagram", as_img=True)
        self.assertIn("language-mermaid", html)

    def test_rasterize_svg_caps_long_edge(self) -> None:
        from btf_viewer_pkg.config import _SVG_RASTER_MAX_EDGE, rasterize_svg_pixmap

        svg = (
            '<svg xmlns="http://www.w3.org/2000/svg" width="20000" height="80" '
            'viewBox="0 0 20000 80">'
            '<rect width="20000" height="80" fill="#224466"/></svg>'
        )
        pm, user_scale = rasterize_svg_pixmap(svg, scale=2.0)
        self.assertFalse(pm.isNull())
        self.assertLessEqual(max(pm.width(), pm.height()), _SVG_RASTER_MAX_EDGE)
        self.assertLess(user_scale, 2.0)

    def test_mermaid_png_paints_on_qimage(self) -> None:
        """QPainter(QPixmap) flashes a dummy HWND on Windows during AI log refresh."""
        cfg = (BTF_ROOT / "btf_viewer_pkg" / "config.py").read_text(encoding="utf-8")
        mermaid = (BTF_ROOT / "btf_viewer_pkg" / "ai_mermaid.py").read_text(
            encoding="utf-8")
        self.assertIn("def rasterize_svg_image", cfg)
        raster = cfg.split("def rasterize_svg_image")[1].split(
            "def rasterize_svg_pixmap")[0]
        self.assertIn("QPainter(img)", raster)
        self.assertNotIn("QPainter(pm)", raster)
        self.assertIn("rasterize_svg_image", mermaid)
        self.assertIn('img.save(buf, "PNG")', mermaid)
        from btf_viewer_pkg.config import rasterize_svg_image

        svg = (
            '<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8" '
            'viewBox="0 0 8 8"><rect width="8" height="8" fill="#224466"/></svg>'
        )
        img, _ = rasterize_svg_image(svg, dest_w=8, dest_h=8)
        self.assertFalse(img.isNull())
        self.assertEqual(img.width(), 8)
        self.assertEqual(img.height(), 8)

    def test_hexagon_nodes_and_jump_clicks(self) -> None:
        src = (
            "graph TD\n"
            "  F[Finding]\n"
            "  E0{{preempt Low jump:12345}}\n"
            "  F --> E0\n"
        )
        svg = mermaid_to_svg(src)
        self.assertIn("preempt Low", svg)
        self.assertIn("btfjump:time/12345", svg)
        hits = mermaid_hit_regions(src)
        ev = next(h for h in hits if "preempt" in str(h["value"]) or h["kind"] == "jump")
        self.assertEqual(ev["kind"], "jump")
        self.assertEqual(ev["value"], "12345")
        cx, cy = ev["x"] + ev["w"] / 2, ev["y"] + ev["h"] / 2
        self.assertEqual(hit_test_mermaid(src, cx, cy), ("jump", "12345"))

    def test_light_theme_flowchart_uses_readable_ink(self) -> None:
        from btf_viewer_pkg.ai_mermaid import mermaid_palette

        src = "graph TD\n  F[Finding]\n  E0[evidence]\n  F --> E0\n"
        dark = mermaid_to_svg(src, is_dark=True)
        light = mermaid_to_svg(src, is_dark=False)
        pal = mermaid_palette(False)
        self.assertIn(mermaid_palette(True)["bg"], dark)
        self.assertIn(pal["bg"], light)
        self.assertIn(pal["node_text"], light)
        self.assertNotIn("#12161d", light)
        self.assertNotIn("#dbe2ea", light)
        html = markdown_to_safe_html(
            "```mermaid\n" + src + "```", as_img=False, is_dark=False)
        self.assertIn(pal["bg"], html)


if __name__ == "__main__":
    unittest.main()
