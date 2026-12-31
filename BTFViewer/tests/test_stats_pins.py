"""Tests for statistics section pin and order helpers."""
from __future__ import annotations

import unittest

from btf_viewer_pkg import _bootstrap

_bootstrap.install()

from btf_viewer_pkg.config import (  # noqa: E402
    STATS_PINNABLE_SECTIONS,
    STATS_SECTION_TITLES,
    command_palette_stats_section_actions,
    STATS_SECTION_ORDER_VERSION,
    find_stats_sections,
    move_stats_section,
    normalize_stats_pins,
    normalize_stats_section_order,
    resolve_stats_section_id,
    stats_pins_to_rc,
    stats_section_order_from_rc,
    stats_section_order_to_rc,
    stats_section_title,
)


class StatsPinsTest(unittest.TestCase):
    def test_normalize_dedupes_and_filters(self) -> None:
        self.assertEqual(normalize_stats_pins("cores,bogus,tasks,cores"), ["cores", "tasks"])
        self.assertEqual(normalize_stats_pins(["tags", "tags", ""]), ["tags"])
        self.assertEqual(normalize_stats_pins(None), [])

    def test_rc_roundtrip(self) -> None:
        pins = ["migrations", "exec"]
        self.assertEqual(normalize_stats_pins(stats_pins_to_rc(pins)), pins)

    def test_catalogue_includes_common_sections(self) -> None:
        for sid in ("cores", "tasks", "tags", "migrations",
                    "period", "task_core", "wait_owner", "task_health",
                    "response", "crit_path", "jitter", "distrib", "patterns",
                    "preempt_matrix", "mutex_block", "core_time"):
            self.assertIn(sid, STATS_PINNABLE_SECTIONS)

    def test_section_titles_cover_catalogue(self) -> None:
        self.assertEqual(set(STATS_SECTION_TITLES), set(STATS_PINNABLE_SECTIONS))
        self.assertEqual(
            STATS_SECTION_TITLES["ready_gap"], "Ready-Gap (Starvation)")
        self.assertEqual(
            STATS_SECTION_TITLES["sync_level"],
            "Queue Backlog / Semaphore Level")
        hits = find_stats_sections("starvation")
        self.assertTrue(any(sid == "ready_gap" for sid, _ in hits))
        actions = command_palette_stats_section_actions()
        self.assertEqual(len(actions), len(STATS_PINNABLE_SECTIONS))
        self.assertTrue(all(a[0].startswith("stats-section:") for a in actions))
        self.assertEqual(stats_section_title("exec"), "Execution Time Per Slice")

    def test_resolve_stats_section_id_accepts_titles_and_hrefs(self) -> None:
        # The AI passes the header title or a loose spelling; it must resolve to
        # the canonical id so `scroll_to_section` actually expands it.
        for raw, want in (
            ("ready_gap", "ready_gap"),
            ("Ready-Gap (Starvation)", "ready_gap"),
            ("ready-gap", "ready_gap"),
            ("ready gap", "ready_gap"),
            ("Starvation", "ready_gap"),
            ("btfstats:section/ready_gap", "ready_gap"),
            ("stats-section:activation", "activation"),
            ("Fitted Periodic Deviation", "activation"),
            ("Mutex Blocking", "mutex_block"),
            ("no such section", ""),
            ("TIMING", ""),   # a category label is not a section
            ("", ""),
        ):
            self.assertEqual(resolve_stats_section_id(raw), want, raw)


class StatsSectionOrderTest(unittest.TestCase):
    def test_normalize_fills_catalogue(self) -> None:
        order = normalize_stats_section_order("tags,cores")
        self.assertEqual(order[:2], ["tags", "cores"])
        self.assertEqual(len(order), len(STATS_PINNABLE_SECTIONS))
        self.assertEqual(set(order), set(STATS_PINNABLE_SECTIONS))

    def test_loading_heals_appended_sections(self) -> None:
        """An order that is the catalogue with a couple of IDs tacked on at the
        end (what older builds wrote when the catalogue grew) snaps back to the
        catalogue so the new sections sit in their own group, not at the bottom.
        One saved by this version is what the user chose."""
        cat = list(STATS_PINNABLE_SECTIONS)
        stale = cat[:22] + cat[24:] + cat[22:24]  # two mid catalogue IDs tacked on last
        self.assertNotEqual(stale, cat)
        self.assertEqual(stats_section_order_from_rc(",".join(stale)), cat)
        self.assertEqual(
            stats_section_order_from_rc(",".join(stale), STATS_SECTION_ORDER_VERSION), stale)
        far = [cat[7]] + [s for s in cat if s != cat[7]]
        self.assertEqual(stats_section_order_from_rc(",".join(far)), far)
        self.assertEqual(stats_section_order_from_rc(""), cat)

    def test_normalize_splices_missing_sections_into_group(self) -> None:
        """A catalogue-ordered order that simply predates a newer section gets
        that section spliced into its catalogue slot, not appended last."""
        cat = list(STATS_PINNABLE_SECTIONS)
        missing = cat[10]
        older = [s for s in cat if s != missing]
        self.assertEqual(normalize_stats_section_order(older), cat)

    def test_normalize_keeps_deliberate_reorder(self) -> None:
        """A hand-dragged order (not catalogue-ordered) is left as-is."""
        cat = list(STATS_PINNABLE_SECTIONS)
        dragged = [cat[7]] + [s for s in cat if s != cat[7]]
        self.assertEqual(normalize_stats_section_order(dragged), dragged)

    def test_move_section(self) -> None:
        base = list(STATS_PINNABLE_SECTIONS)
        moved = move_stats_section(base, "tags", "cores")
        self.assertEqual(moved.index("tags") + 1, moved.index("cores"))
        self.assertEqual(len(moved), len(base))

    def test_a_dropped_section_takes_the_place_of_the_target(self) -> None:
        base = list(STATS_PINNABLE_SECTIONS)
        for i, src in enumerate(base):
            for j, dst in enumerate(base):
                moved = move_stats_section(base, src, dst)
                self.assertEqual(moved.index(src), j, (src, dst))
                self.assertEqual(normalize_stats_section_order(moved), moved)
                self.assertEqual([s for s in moved if s != src], base[:i] + base[i + 1:])

    def test_rc_roundtrip(self) -> None:
        order = ["tags", "intervals", "cores"]
        self.assertEqual(
            normalize_stats_section_order(stats_section_order_to_rc(order))[:3],
            ["tags", "intervals", "cores"],
        )

    def test_default_order_helpers(self) -> None:
        from btf_viewer_pkg.config import (
            default_stats_section_order,
            is_default_stats_section_order,
        )
        self.assertTrue(is_default_stats_section_order(None))
        self.assertTrue(is_default_stats_section_order(default_stats_section_order()))
        self.assertFalse(is_default_stats_section_order(["tags", "cores"]))
        # Matches OVERVIEW → TRIAGE → TIMING … catalogue default (Step 1.1).
        self.assertEqual(
            default_stats_section_order()[:9],
            [
                "cores", "health", "task_health",
                "anomalies", "worst", "patterns",
                "response", "exec", "dispatch",
            ],
        )




class StatsPresentationTest(unittest.TestCase):
    def test_non_smp_all_collapsed(self) -> None:
        from btf_viewer_pkg.config import default_stats_presentation

        class _T:
            core_names = ["Core_0", "Core_1"]
            core_util_pct = {"Core_0": 55.0, "Core_1": 0.0}

        pins, collapsed = default_stats_presentation(_T())
        self.assertEqual(pins, [])
        self.assertTrue(all(collapsed.values()))

    def test_smp_pins_cores(self) -> None:
        from btf_viewer_pkg.config import default_stats_presentation

        class _T:
            core_names = ["Core_0", "Core_1"]
            core_util_pct = {"Core_0": 40.0, "Core_1": 25.0}

        pins, collapsed = default_stats_presentation(_T())
        self.assertEqual(pins, ["cores"])
        self.assertFalse(collapsed["cores"])
        self.assertTrue(all(v for sid, v in collapsed.items() if sid != "cores"))


class StatsCategoryBadgeColorTest(unittest.TestCase):
    def test_palette_covers_all_categories(self) -> None:
        from btf_viewer_pkg.config import (
            STATS_CATEGORY_BADGE_COLORS,
            STATS_SECTION_CATEGORIES,
            stats_category_badge_colors,
            stats_category_badge_stylesheet,
        )

        self.assertEqual(
            set(STATS_CATEGORY_BADGE_COLORS), set(STATS_SECTION_CATEGORIES))
        for cat in STATS_SECTION_CATEGORIES:
            for dark in (True, False):
                bg, fg, _border = stats_category_badge_colors(cat, dark=dark)
                self.assertTrue(bg.startswith("#") and len(bg) == 7, cat)
                self.assertTrue(fg.startswith("#") and len(fg) == 7, cat)
                # Soft tint: background must differ from text (not a solid fill).
                self.assertNotEqual(bg.upper(), fg.upper(), cat)
                css = stats_category_badge_stylesheet(cat, dark=dark)
                self.assertIn(bg, css)
                self.assertIn(fg, css)

    def test_hue_identity_matches_recommended_palette(self) -> None:
        from btf_viewer_pkg.config import STATS_CATEGORY_BADGE_COLORS

        # Exact Step 1.1-color table (light bg/fg/border, dark bg/fg/border).
        expected = {
            "OVERVIEW": (
                ("#E8EDF2", "#536475", "#B8C4CF"),
                ("#26313B", "#C3CED8", "#4A5966"),
            ),
            "TRIAGE": (
                ("#F7EDD7", "#8A641F", "#DFC68E"),
                ("#3A3020", "#E2C27C", "#675630"),
            ),
            "TIMING": (
                ("#E3EDF9", "#426A9E", "#AFC7E5"),
                ("#243449", "#A9C5E8", "#47658A"),
            ),
            "SCHED": (
                ("#ECE8F7", "#665A98", "#C5BCE0"),
                ("#302C44", "#C1B7E3", "#5D557B"),
            ),
            "SYNC": (
                ("#E2F1EF", "#39746F", "#ADD2CD"),
                ("#203A38", "#9DD0CA", "#426C68"),
            ),
            "DETAIL": (
                ("#ECEDEF", "#656B72", "#C8CBD0"),
                ("#303337", "#C0C4C9", "#565B61"),
            ),
        }
        for cat, (light, dark) in expected.items():
            self.assertEqual(STATS_CATEGORY_BADGE_COLORS[cat]["light"], light, cat)
            self.assertEqual(STATS_CATEGORY_BADGE_COLORS[cat]["dark"], dark, cat)


class StatsMetaChipStyleTest(unittest.TestCase):
    def test_meta_chip_stylesheet_uses_hex_not_css_rgba(self) -> None:
        from btf_viewer_pkg.config import (
            stats_meta_chip_colors,
            stats_meta_chip_stylesheet,
            UI_RADIUS_SM,
        )

        for kind in ("scope", "filter"):
            for dark in (True, False):
                fg, bg, border = stats_meta_chip_colors(kind, dark=dark)
                for c in (fg, bg, border):
                    self.assertTrue(c.startswith("#") and len(c) == 7, c)
                css = stats_meta_chip_stylesheet(kind, dark=dark)
                self.assertIn(fg, css)
                self.assertIn(bg, css)
                self.assertIn(f"border-radius:{UI_RADIUS_SM}px", css)
                self.assertNotIn("rgba(", css)
                self.assertNotIn("letter-spacing", css)

    def test_section_header_meta_order_matches_web(self) -> None:
        """Desktop header chips: Scope → Filtered → category → pin (Web order)."""
        from pathlib import Path

        stats = (Path(__file__).resolve().parents[1] / "btf_viewer_pkg/stats.py").read_text(
            encoding="utf-8")
        web = (
            Path(__file__).resolve().parents[1]
            / "web/src/components/StatsSectionHeader.vue"
        ).read_text(encoding="utf-8")
        web_cfg = (
            Path(__file__).resolve().parents[1] / "web/src/config.js"
        ).read_text(encoding="utf-8")
        stats_cfg = (
            Path(__file__).resolve().parents[1] / "btf_viewer_pkg/config.py"
        ).read_text(encoding="utf-8")
        # Desktop: scope chip before category badge in section header mount.
        add = stats.split("def _mount_collapsible_section", 1)[1].split(
            "\n    def ", 1)[0]
        scope_i = add.find('kind="scope"')
        filter_i = add.find('kind="filter"')
        cat_i = add.find('setObjectName("stats_section_category")')
        pin_i = add.find("row_lay.addWidget(\n            pin_slot")
        self.assertGreater(scope_i, 0)
        self.assertGreater(filter_i, scope_i)
        self.assertGreater(cat_i, filter_i)
        self.assertGreater(pin_i, cat_i)
        # Web template order.
        scope_w = web.find('class="stats-meta-chip scope"')
        filt_w = web.find('class="stats-meta-chip filtered"')
        cat_w = web.find('class="stats-category-badge"')
        pin_w = web.find('class="stats-pin-btn"')
        self.assertGreater(filt_w, scope_w)
        self.assertGreater(cat_w, filt_w)
        self.assertGreater(pin_w, cat_w)
        self.assertIn("border-radius: var(--app-r-lg)", web)
        self.assertIn("stats-pin-slot", web)
        self.assertIn("STATS_PIN_SLOT_W", web_cfg)
        self.assertIn("STATS_PIN_SLOT_W = 14", stats_cfg)
        self.assertNotIn("border-radius: 999px", web)


if __name__ == "__main__":
    unittest.main()
