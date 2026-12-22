#!/usr/bin/env python3
"""Investigation Notebook parity: generate a corpus and run it through the
real Python modules (see tools/notebook_parity.sh).

    python3 tools/notebook_dump.py --synthetic --corpus C.json -o PY.json
    python3 tools/notebook_dump.py --trace TRACE --corpus C.json -o PY.json
    python3 tools/notebook_dump.py --run C.json -o PY.json      # replay only

A corpus is a list of *programs*; a program is a list of *steps*
``{"fn", "args"[, "set"[, "pick"]]}``. ``fn`` names a public function of
``investigation_notebook`` / ``investigation_ai`` (plus the helpers
``_findings`` / ``_rule_ids`` in trace mode); ``args`` are its keyword
arguments, where ``{"$ref": REG[, "path": [...]]}`` reads a register (a
previous step's result stored with ``"set"``; ``"pick"`` takes one element of
a tuple result) and ``{"$trace": true}`` is the parsed trace. Every step's
result is recorded as ``{"ok": json.dumps(result, ensure_ascii=False)}`` or
``{"err": ExceptionClassName}``; btf-notebook-dump replays the same corpus
and must record the same bytes.

The generator builds the programs by simulating them with the same Python
functions (so edits target real bookmark ids): seeded random edit sequences
over the whole model, malformed / old-schema loads, AI text corpora and
generated proposals; trace mode adds trace identity, broken-reference
detection against real tasks / cores / span and the real Analysis Findings.
"""
import argparse
import copy
import json
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "BTFViewer"))

from btf_viewer_pkg import investigation_ai as nai  # noqa: E402
from btf_viewer_pkg import investigation_notebook as nb  # noqa: E402

FMTS = {"angle": lambda v: f"<{v}>", "us": lambda v: f"{v} us"}


# ---------------------------------------------------------------------------
# Runner
# ---------------------------------------------------------------------------

class Env:
    def __init__(self, trace=None):
        self.trace = trace
        self._findings = {}

    def findings_for(self, scope):
        """Analysis Findings of the trace (``[lo, hi]`` = Statistics cursor scope)."""
        key = tuple(scope) if scope else None
        if key not in self._findings:
            import ai_dump  # noqa: E402  (see trace_env)
            lo, hi = key if key else (None, None)
            self._findings[key] = ai_dump.build_context(self.trace, lo, hi)["findings"]
        return self._findings[key]


def resolve(x, regs, env):
    if isinstance(x, dict):
        if "$ref" in x and set(x) <= {"$ref", "path"}:
            v = regs.get(x["$ref"])
            for p in x.get("path") or []:
                if isinstance(v, dict) and isinstance(p, str):
                    v = v.get(p)
                elif isinstance(v, list) and isinstance(p, int) and -len(v) <= p < len(v):
                    v = v[p]
                else:
                    v = None
                    break
            return copy.deepcopy(v)
        if x == {"$trace": True}:
            return env.trace
        return {k: resolve(v, regs, env) for k, v in x.items()}
    if isinstance(x, list):
        return [resolve(v, regs, env) for v in x]
    return x


def rule_ids_of(findings):
    """``_InvestigationNotebookDialog._finding_options`` rule ids."""
    seen, out = set(), []
    for f in findings or []:
        rid = str(f.get("rule_id") or f.get("id") or "").strip()
        if not rid or rid in seen:
            continue
        seen.add(rid)
        out.append(rid)
    return out


def public_constants():
    """Every public constant of both modules (``ai`` = the ones it defines)."""
    def consts(m):
        return {k: getattr(m, k) for k in dir(m) if k.isupper() and not k.startswith("_")}
    nbc = consts(nb)
    return {"nb": nbc, "ai": {k: v for k, v in consts(nai).items() if k not in nbc}}


def call(fn, a, env):
    if fn == "_constants":
        return public_constants()
    if fn == "_findings":
        return env.findings_for(a.get("scope"))
    if fn == "_rule_ids":
        return rule_ids_of(a.get("findings"))
    if fn == "update_bookmark":
        return nb.update_bookmark(a["inv"], a["bookmark_id"], **(a.get("changes") or {}))
    if fn == "evidence_scope_restore_plan":
        return nb.evidence_scope_restore_plan(
            a.get("card"), current_scope=a.get("current_scope"), fmt=FMTS.get(a.get("fmt")))
    f = getattr(nb, fn, None) or getattr(nai, fn)
    return f(**a)


def run_program(prog, env):
    regs = {}
    out = []
    for st in prog["steps"]:
        try:
            res = call(st["fn"], resolve(st.get("args") or {}, regs, env), env)
            out.append({"ok": json.dumps(res, ensure_ascii=False)})
            if st.get("set"):
                regs[st["set"]] = res if st.get("pick") is None else res[st["pick"]]
        except Exception as exc:  # noqa: BLE001 - the class is the result
            out.append({"err": type(exc).__name__})
    return out


def run_corpus(corpus, env):
    return {"programs": [{"name": p["name"], "out": run_program(p, env)} for p in corpus["programs"]]}


# ---------------------------------------------------------------------------
# Generator helpers
# ---------------------------------------------------------------------------

def ref(name, *path):
    return {"$ref": name, "path": list(path)} if path else {"$ref": name}


TRACE = {"$trace": True}


class Prog:
    def __init__(self, name, env):
        self.name, self.env, self.steps, self.regs = name, env, [], {}

    def step(self, fn, args=None, set=None, pick=None):  # noqa: A002
        st = {"fn": fn, "args": args or {}}
        if set:
            st["set"] = set
        if pick is not None:
            st["pick"] = pick
        self.steps.append(st)
        try:
            res = call(fn, resolve(st["args"], self.regs, self.env), self.env)
        except Exception:  # noqa: BLE001
            return None
        if set:
            self.regs[set] = res if pick is None else res[pick]
        return res

    def inv(self):
        v = self.regs.get("inv")
        return v if isinstance(v, dict) else {}

    def bm_ids(self):
        return [str(b.get("id")) for b in (self.inv().get("bookmarks") or []) if isinstance(b, dict)]

    def dump(self):
        return {"name": self.name, "steps": self.steps}


LONG = ("Long text " + "abcdefghij" * 40 + " end")
TITLES = [
    "CPU spike on Core 1", "Mutex contention", "互斥鎖競爭 — 核心 2", "🔥 hot path 🚀 [ISR]",
    "Ünïcödé Straße ΣΑΣ", "İstanbul ǅ ﬁ", "  padded title  ", "", "   ", "Duplicate", "Duplicate",
    "a/b\\c\"quote'", "tab\tnew\nline", "x" * 120, "Worker[8] (0x9)", "--leading-dashes--",
    "ALL CAPS 123", "  Observation  ", "observation", "日本語のタイトル", "emoji 👩‍👩‍👧 family", LONG,
    "Kelvin K sign", "\u2028sep\u00a0nbsp\x1cfs",
]
NOTES = ["", "note", "multi\nline\nnote", LONG, "說明：等待互斥鎖 5 ms", "  spaced  ", "tool: query_raw_metric → 12.5 ms"]
BTYPES = list(nb.BOOKMARK_TYPES) + ["HYPOTHESIS", " Supporting ", "bogus", "", "Conclusion"]
RULES = ["blocking", "thrashing", "exec_max", "load_imbalance", "deadlines", "missing_rule", "互斥"]
METRICS = ["Execution time", "Blocking latency", "CPU load", "指標"]
ENTITIES = ["Worker", "Worker[8]", "Worker(0x9)", "[0/1]Worker", "\x001\x00Worker", "IDLE", "Missing",
            "Timer[3]", "Core_0", "", "Worker[8]\n", "[2]", "(x)", "[a]b[c]", "Svc (sub) [9]"]
KNOWN_ENTS = ["Worker[8]", "[0/1]IDLE", "Core_0", "\x001\x00Timer", "Svc(1)"]
IDENT = {"file": "trace-a.btf", "hash": "abc123", "time_scale": "ns", "event_count": 10,
         "span": {"start": 0, "end": 1000}}
IDENT_OTHER = dict(IDENT, hash="zzz999")
IDENT_NOSPAN = {"file": "t.btf", "hash": "abc123", "span": [0, 5]}
TIMES = ["2024-01-01T00:00:00Z", "", "t+1", "2025-12-31 23:59"]
VALUES = [None, 1, 2.5, -3, 0, "12", "1e3", " 3.5 ", "abc", True, False, [], {}, "", "1_000", 12345678901, 0.1, "-0"]
SCOPES = [None, {"start": 1, "end": 2}, {"start": 1.9, "end": "7"}, {"start": None, "end": 3}, {"start": 1},
          "str", {"start": 100, "end": 900}, {"start": 0, "end": 1000}, {"start": True, "end": 5}]
SOURCES = list(nb.EVIDENCE_SOURCES) + ["bogus", "", " Timeline ", "ai suggestion"]
KINDS = list(nb.EVIDENCE_KINDS) + ["MEASURED", "bogus", "", " measured "]
AUTHORS = list(nb.EVIDENCE_AUTHORS) + ["AI", "bogus", "", " User "]


def rand_ref(rng, risky=False):
    r = rng.random()
    span_pt = rng.choice([5, 500, 999, 1000, 1001, -5, 0])
    opts = [
        lambda: {"kind": "finding", "rule_id": rng.choice(RULES), "label": rng.choice(TITLES)},
        lambda: {"kind": "Finding", "id": rng.choice(RULES)},
        lambda: {"kind": "finding", "label": "only label"},
        lambda: {"kind": "metric", "metric": rng.choice(METRICS)},
        lambda: {"kind": "metric", "label": "only label"},
        lambda: {"kind": "entity", "entity": rng.choice(ENTITIES)},
        lambda: {"kind": "entity", "label": rng.choice(ENTITIES)},
        lambda: {"kind": "range", "range": {"start": rng.choice([0, 10, 400, -20]), "end": rng.choice([50, 900, 1200])}},
        lambda: {"kind": "range", "range": {"start": 1.7, "end": "20"}, "time": span_pt},
        lambda: {"kind": "evidence", "time": rng.choice([123.9, "456", "abc", True, span_pt, [1], None, "nan", -7.5])},
        lambda: {"kind": "range", "range": {"start": 5}},
        lambda: {"kind": "bogus"},
        lambda: "not-a-dict",
        lambda: None,
        lambda: {"kind": None, "label": "x"},
        lambda: {"kind": "  ENTITY ", "entity": "  Worker  "},
        lambda: {"kind": "evidence", "range": {"start": 2, "end": 3}, "time": 2.5, "label": "  lbl  "},
        lambda: {"kind": "finding", "rule_id": 42},
    ]
    if risky and r < 0.3:
        return rng.choice([
            {"kind": "range", "range": {"start": "x", "end": 1}},
            {"kind": "evidence", "time": "inf"},
            {"kind": "range", "range": {"start": [1], "end": 2}},
        ])
    return rng.choice(opts)()


def rand_refs(rng, risky=False):
    r = rng.random()
    if r < 0.15:
        return None
    if r < 0.2:
        return []
    if risky and r < 0.24:
        return rng.choice(["string-refs", {"kind": "finding"}, 7])
    return [rand_ref(rng, risky) for _ in range(rng.randint(1, 4))]


def rand_card(rng, risky=False):
    r = rng.random()
    if r < 0.15:
        return None
    if r < 0.2:
        return rng.choice([{}, "not-a-dict", 5])
    card = {}
    for k, pool in (("source", SOURCES), ("kind", KINDS), ("author", AUTHORS)):
        if rng.random() < 0.8:
            card[k] = rng.choice(pool)
    if rng.random() < 0.7:
        card["value"] = rng.choice(VALUES)
    if rng.random() < 0.6:
        card["scope"] = rng.choice(SCOPES if not risky else SCOPES + [{"start": "x", "end": 1}])
    for k in ("unit", "task", "core", "trace_id", "hypothesis_id", "created_at", "updated_at"):
        if rng.random() < 0.4:
            card[k] = rng.choice(["ms", "Worker[8]", "Core 1", "abc123", "h1", "", 5, None, "時間"])
    if rng.random() < 0.2:
        card["extra"] = {"nested": [1, 2]}
    return card


def rand_changes(rng, risky=False):
    r = rng.random()
    if r < 0.1:
        return rng.choice([None, {}])
    if risky and r < 0.18:
        return rng.choice([[["note", "pair note"], ["unit", "us"]], "a string", 5, [["kind", "measured"]]])
    keys = ["note", "kind", "value", "unit", "source", "author", "task", "scope", "hypothesis_id", "extra",
            "created_at", "trace_id", "core"]
    out = {}
    for k in rng.sample(keys, rng.randint(1, 4)):
        if k == "kind":
            out[k] = rng.choice(KINDS + [None, 5])
        elif k == "value":
            out[k] = rng.choice(VALUES)
        elif k == "scope":
            out[k] = rng.choice(SCOPES)
        elif k == "source":
            out[k] = rng.choice(SOURCES)
        elif k == "author":
            out[k] = rng.choice(AUTHORS)
        else:
            out[k] = rng.choice(NOTES + [None, 0, 7.5])
    return out


def pick_id(rng, p):
    ids = p.bm_ids()
    r = rng.random()
    if not ids or r < 0.15:
        return rng.choice(["missing-id", "", "  ", "observation-mutex-contention"])
    bid = rng.choice(ids)
    return f"  {bid} " if r < 0.2 else bid


def current_scopes(rng):
    return rng.choice([None, {"start": 1, "end": 2}, {"start": 100, "end": 900}, {}, {"start": None, "end": 3},
                       {"start": "100", "end": 900.0}, "str"])


# ---------------------------------------------------------------------------
# Views recorded after edits
# ---------------------------------------------------------------------------

def core_views(p, rng):
    p.step("derive_status", {"inv": ref("inv")})
    p.step("detect_broken_references", {
        "inv": ref("inv"), "known_rule_ids": rng.choice([None, [], RULES[:4], ["blocking"]]),
        "known_entities": rng.choice([None, [], KNOWN_ENTS]),
        "current_identity": rng.choice([None, IDENT, IDENT_OTHER, IDENT_NOSPAN, {}]),
    }, set="broken")
    p.step("investigation_sections", {"inv": ref("inv"), "broken": ref("broken")})
    p.step("investigation_header", {"inv": ref("inv"), "broken": ref("broken")})
    p.step("conclusion_evidence_chains", {"inv": ref("inv")})


def full_views(p, rng, ai_views=True):
    core_views(p, rng)
    p.step("investigation_sections", {"inv": ref("inv")})
    p.step("investigation_header", {"inv": ref("inv")})
    p.step("dump_investigation", {"inv": ref("inv")}, set="dump")
    p.step("load_investigation", {"raw": ref("dump")})
    p.step("load_investigation", {"raw": ref("inv")})
    p.step("migrate_investigation", {"inv": ref("inv")})
    for i, b in enumerate((p.inv().get("bookmarks") or [])[:12]):
        p.step("evidence_nav_targets", {"bookmark": ref("inv", "bookmarks", i)})
        if isinstance(b, dict) and b.get("evidence"):
            p.step("evidence_scope_restore_plan", {
                "card": ref("inv", "bookmarks", i, "evidence"), "current_scope": current_scopes(rng),
                "fmt": rng.choice([None, "angle", "us"])})
            p.step("guard_evidence_changes", {"card": ref("inv", "bookmarks", i, "evidence"),
                                              "changes": rand_changes(rng)})
    if not ai_views:
        return
    sel = rng.choice([None, [], p.bm_ids()[:2], ["missing-id"]])
    p.step("collaborate_header", {"inv": ref("inv"), "broken": ref("broken"),
                                  "selected_count": rng.choice([0, 2, 5])})
    for aid in rng.sample([a[0] for a in nai.NB_AI_ACTIONS] + ["", "bogus"], 3):
        p.step("collaborate_context", {"inv": ref("inv"), "action": aid, "findings": SYN_FINDINGS,
                                       "selected_evidence_ids": sel, "broken": ref("broken")}, set="ctx")
        p.step("collaborate_digest", {"ctx": ref("ctx")})
    for aid in ("draft_conclusion", "compare_trace", "review_investigation", None):
        p.step("nb_ai_action_reason", {"action_id": aid, "inv": ref("inv"), "ai_enabled": rng.random() < 0.8,
                                       "has_second_trace": rng.random() < 0.5})


# ---------------------------------------------------------------------------
# Synthetic findings
# ---------------------------------------------------------------------------

SYN_FINDINGS = [
    {"id": "blocking", "rule_id": "blocking", "severity": "warning", "title": "Blocking latency on CS[22]",
     "text": "CS[22] blocked 5 ms", "task": "CS[22]", "inspect": "Statistics → Blocking",
     "entities": ["CS[22]", "Mutex 0x2000"], "affected_range": {"start": 100, "end": 400}},
    {"id": "thrashing", "severity": "error", "title": "Migration thrash Low[266]", "text": "hops",
     "inspect_href": "btfstats:migrations", "affected_range": {"start": None, "end": 4}},
    {"id": "exec_max", "severity": "info", "title": "WCET spike High[268]", "observation": "obs text",
     "impact": "impact text"},
    {"rule_id": "load_imbalance", "severity": "critical", "title": "Load imbalance", "text": "41"},
    {"ruleId": "camel", "severity": "warning", "title": "camelCase rule id"},
    {"id": "dup", "severity": "warning", "title": "first dup"},
    {"id": "dup", "severity": "error", "title": "second dup"},
    {"severity": "info", "title": "No findings under current rules", "id": "none"},
    "not-a-dict",
    {"id": "", "title": "", "severity": "error"},
    {"id": "ranged", "severity": "warning", "title": "Ranged", "affected_range": {"start": 5.5, "end": "900"},
     "entities": "AB"},
    {"id": "nosev", "title": "No severity", "observation": "o", "text": "t"},
    {"id": "互斥", "severity": "warning", "title": "互斥鎖競爭", "text": "等待", "entities": ["工作[1]"]},
]


# ---------------------------------------------------------------------------
# Programs
# ---------------------------------------------------------------------------

def edit_sequence(name, seed, env, n_steps=26):
    rng = random.Random(seed)
    p = Prog(name, env)
    rngs = [None, {"start": 10, "end": 900}, {"start": "5", "end": 7.9}, {"start": None}]
    p.step("new_investigation", {"title": rng.choice(TITLES), "trace_identity": rng.choice([None, IDENT, {}]),
                                 "analysis_range": rng.choice(rngs)}, set="inv")
    p.step("push_notebook_state", {"history": rng.choice([None, nb.empty_notebook_history()]), "inv": ref("inv")},
           set="hist")
    full_views(p, rng)
    for k in range(n_steps):
        risky = rng.random() < 0.08
        op = rng.choices(
            ["add_bookmark", "add_evidence", "update_expl", "apply_edit", "update_bm", "remove", "move", "link",
             "unlink", "conclusion", "q_add", "q_remove", "status", "touch", "hist", "scaffold", "roundtrip",
             "guard"],
            weights=[14, 10, 4, 5, 5, 3, 5, 7, 2, 3, 3, 2, 3, 2, 6, 2, 2, 2])[0]
        if op == "add_bookmark":
            bid = rng.choice(["", "", "custom-id", "  spaced-id  ", "custom-id"] + p.bm_ids()[:2])
            p.step("add_bookmark", {"inv": ref("inv"), "type": rng.choice(BTYPES), "title": rng.choice(TITLES),
                                    "note": rng.choice(NOTES), "refs": rand_refs(rng, risky), "bookmark_id": bid,
                                    "evidence": rand_card(rng, risky)}, set="inv")
        elif op == "add_evidence":
            a = {"inv": ref("inv"), "title": rng.choice(TITLES)}
            for key, pool in (("note", NOTES), ("role", BTYPES + ["SUPPORTING"]), ("source", SOURCES),
                              ("kind", KINDS), ("author", AUTHORS), ("task", ["", "Worker[8]", "工作"]),
                              ("core", ["", "Core 1"]), ("unit", ["", "ms", "%"]),
                              ("trace_id", ["", "abc123"]), ("hypothesis_id", ["", "h1"]),
                              ("created_at", TIMES), ("bookmark_id", ["", "ev-1", "ev-1"])):
                if rng.random() < 0.6:
                    a[key] = rng.choice(pool)
            if rng.random() < 0.6:
                a["refs"] = rand_refs(rng, risky)
            if rng.random() < 0.6:
                a["value"] = rng.choice(VALUES)
            if rng.random() < 0.5:
                a["scope"] = rng.choice(SCOPES + ([{"start": "x", "end": 1}] if risky else []))
            p.step("add_evidence", a, set="inv")
        elif op == "update_expl":
            p.step("update_evidence_explanation", {"inv": ref("inv"), "bookmark_id": pick_id(rng, p),
                                                   "note": rng.choice(NOTES), "updated_at": rng.choice(TIMES)},
                   set="inv")
        elif op == "apply_edit":
            p.step("apply_evidence_edit", {"inv": ref("inv"), "bookmark_id": pick_id(rng, p),
                                           "changes": rand_changes(rng, risky), "updated_at": rng.choice(TIMES)},
                   set="inv", pick=0)
        elif op == "update_bm":
            ch = {}
            for key in rng.sample(["type", "title", "note", "refs", "extra"], rng.randint(1, 3)):
                ch[key] = {"type": rng.choice(BTYPES + [None, 5]), "title": rng.choice(TITLES + [None, 0, 3.5]),
                           "note": rng.choice(NOTES + [None, 7]), "refs": rand_refs(rng, risky),
                           "extra": 1}[key]
            p.step("update_bookmark", {"inv": ref("inv"), "bookmark_id": pick_id(rng, p), "changes": ch}, set="inv")
        elif op == "remove":
            p.step("remove_bookmark", {"inv": ref("inv"), "bookmark_id": pick_id(rng, p)}, set="inv")
        elif op == "move":
            p.step("move_bookmark", {"inv": ref("inv"), "bookmark_id": pick_id(rng, p),
                                     "delta": rng.choice([-2, -1, 0, 1, 1, 3]),
                                     "within": rng.choice([None, list(nb.EVIDENCE_BOOKMARK_TYPES), [],
                                                           ["hypothesis"], ["bogus"]])}, set="inv")
        elif op == "link":
            p.step("link_bookmarks", {"inv": ref("inv"), "from_id": pick_id(rng, p), "to_id": pick_id(rng, p),
                                      "relation": rng.choice(list(nb.LINK_RELATIONS) + ["SUPPORTS ", "bogus", ""])},
                   set="inv")
        elif op == "unlink":
            links = p.inv().get("links") or []
            if links and rng.random() < 0.7:
                lk = rng.choice(links)
                a, b = lk.get("from"), lk.get("to")
            else:
                a, b = pick_id(rng, p), pick_id(rng, p)
            p.step("unlink_bookmarks", {"inv": ref("inv"), "from_id": str(a), "to_id": str(b)}, set="inv")
        elif op == "conclusion":
            p.step("set_conclusion", {"inv": ref("inv"), "text": rng.choice(NOTES + TITLES[:4])}, set="inv")
        elif op == "q_add":
            p.step("add_unresolved_question", {"inv": ref("inv"), "text": rng.choice(TITLES[:8] + ["Why?", " Why? "])},
                   set="inv")
        elif op == "q_remove":
            qs = p.inv().get("unresolved_questions") or []
            t = rng.choice(qs) if qs and rng.random() < 0.7 else rng.choice(["Why?", "nope", ""])
            p.step("remove_unresolved_question", {"inv": ref("inv"), "text": f" {t} "}, set="inv")
        elif op == "status":
            p.step("set_status", {"inv": ref("inv"), "status": rng.choice(list(nb.NOTEBOOK_STATUSES) + ["CLOSED", "bogus", ""]),
                                  "updated_at": rng.choice(TIMES)}, set="inv")
        elif op == "touch":
            p.step("touch_investigation", {"inv": ref("inv"), "updated_at": rng.choice(TIMES)}, set="inv")
        elif op == "hist":
            h = rng.choice(["push", "push", "undo", "redo", "goto", "push_limit"])
            if h == "push":
                p.step("push_notebook_state", {"history": ref("hist"), "inv": ref("inv")}, set="hist")
            elif h == "push_limit":
                p.step("push_notebook_state", {"history": ref("hist"), "inv": ref("inv"),
                                               "limit": rng.choice([3, 2, 1, 0, -1])}, set="hist")
            elif h == "undo":
                p.step("notebook_undo", {"history": ref("hist")}, set="hist")
            elif h == "redo":
                p.step("notebook_redo", {"history": ref("hist")}, set="hist")
            else:
                p.step("notebook_goto", {"history": ref("hist"), "index": rng.choice([-3, 0, 1, 2, 5, 99])}, set="hist")
            st = p.step("notebook_history_state", {"history": ref("hist")}, set="hstate")
            if h != "push" and isinstance(st, dict) and st.get("current") is not None:
                p.step("load_investigation", {"raw": ref("hstate", "current")}, set="inv")
        elif op == "scaffold":
            p.step("scaffold_investigation_from_findings", {
                "inv": ref("inv"), "findings": rng.choice([SYN_FINDINGS, None, []]),
                "cursor_range": rng.choice([None, {"start": 50, "end": 60}, {"start": None, "end": 1}]),
                "limit": rng.choice([8, 2, 0]), "include_info": rng.random() < 0.4}, set="inv")
        elif op == "roundtrip":
            p.step("dump_investigation", {"inv": ref("inv")}, set="dump")
            p.step("load_investigation", {"raw": ref("dump")}, set="inv")
        elif op == "guard":
            ids = p.bm_ids()
            i = rng.randrange(len(ids)) if ids else 0
            p.step("guard_evidence_changes", {"card": ref("inv", "bookmarks", i, "evidence"),
                                              "changes": rand_changes(rng, risky)})
        if k % 4 == 3:
            full_views(p, rng, ai_views=(k % 8 == 7))
        else:
            core_views(p, rng)
    full_views(p, rng)
    proposal_steps(p, rng, n=3)
    p.step("notebook_history_state", {"history": ref("hist")})
    return p.dump()


def rand_op(rng, p):
    ids = p.bm_ids()
    any_id = lambda: rng.choice(ids + ["E9", "missing"]) if ids and rng.random() < 0.85 else rng.choice(["E9", ""])  # noqa: E731
    kind = rng.choices(["add", "update", "link", "change_status", "remove", "unknown", "junk"],
                       weights=[10, 6, 4, 3, 3, 1, 1])[0]
    if kind == "junk":
        return rng.choice(["str-op", 5, None, []])
    if kind == "unknown":
        return {"op": rng.choice(["delete", "", None, 5, " ADD-X "]), "title": "x"}
    op = {"op": rng.choice([kind, kind.upper(), f" {kind} "])}
    if rng.random() < 0.15:
        op["trace_id"] = rng.choice(["abc123", "other-trace", ""])
    if kind == "add":
        rk = rng.choice(["role", "role", "type"])
        op[rk] = rng.choice(["observation", "supporting", "contradicting", "hypothesis", "HYPOTHESIS", " Supporting ",
                             "bogus", "", None, "verification"])
        for key, pool in (("title", TITLES + [None, 5]), ("note", NOTES + [None]),
                          ("rationale", ["", "because X", "  ", None]),
                          ("evidence_ids", [ids[:2], ["missing"], "E1", [], None, ids[-1:] + ["", 5]]),
                          ("kind", ["measured", "MEASURED", "derived", "heuristic", None, " measured", "estimate"]),
                          ("source", SOURCES + [None]), ("author", AUTHORS + [None]),
                          ("value", VALUES), ("unit", ["ms", "", None]), ("scope", SCOPES),
                          ("task", ["Worker[8]", "", None]), ("hypothesis_id", ["h1", "", None]),
                          ("card", [{"source": "Timeline", "kind": "measured"}, "garbage"]),
                          ("reason", ["model reason"])):
            if rng.random() < 0.5:
                op[key] = rng.choice(pool)
        if rng.random() < 0.4:
            op["refs"] = rand_refs(rng)
    elif kind == "update":
        if rng.random() < 0.9:
            op["bookmark_id"] = any_id()
        op["changes"] = rng.choice([
            {"note": rng.choice(NOTES)}, {"conclusion": rng.choice(NOTES + [None])}, {"value": 5}, {"kind": "measured"},
            {"source": "Timeline"}, {"note": None}, {"unit": "us", "note": "n"}, None, {}, [["note", "pair"]],
            {"kind": "derived"}, {"conclusion": "c", "note": "n"}, ["conclusion"], "a note with conclusion",
        ])
    elif kind == "link":
        op["from"], op["to"] = any_id(), any_id()
        if rng.random() < 0.8:
            op["relation"] = rng.choice(["supports", "contradicts", "VERIFIES", "relates", "concludes", "bogus", "", None])
    elif kind == "change_status":
        op["status"] = rng.choice(["open", "closed", "CLOSED", "ready_to_conclude", "needs_evidence", "supported", "", None])
    elif kind == "remove":
        op["bookmark_id"] = any_id()
    return op


def proposal_steps(p, rng, n=3):
    for j in range(n):
        prop = {"schema": nai.PROPOSAL_SCHEMA, "summary": rng.choice(["  Summary text  ", "", None, "摘要"]),
                "notes": rng.choice([["note a", None, 0, False, "", "  x  ", 5], "not-a-list", [], None]),
                "operations": [rand_op(rng, p) for _ in range(rng.randint(0, 7))]}
        if rng.random() < 0.6:
            prop["model"] = rng.choice([{"model": "qwen3.5:9b", "provider": "ollama", "api_key": "SECRET",
                                         "context_mode": "Balanced", "prompt": "p"}, "str", {"model": 5}, {}])
        if rng.random() < 0.1:
            prop["operations"] = rng.choice(["not-a-list", None])
        p.step("validate_proposal", {"inv": ref("inv"), "proposal": prop, "allow_other_trace": rng.random() < 0.3},
               set="val")
        p.step("proposal_diff", {"inv": ref("inv"), "validated": ref("val")})
        val = p.regs.get("val") or {}
        idxs = [o.get("index") for o in (val.get("operations") or []) if isinstance(o, dict)]
        sub = [i for i in idxs if rng.random() < 0.6]
        for mode in range(2):
            a = {"inv": ref("inv"), "validated": ref("val"), "now": rng.choice(TIMES)}
            if mode == 0:
                a["accept_all"] = True
                if rng.random() < 0.5:
                    a["confirmed_indices"] = sub
            else:
                a["accept_indices"] = sub + ([99] if rng.random() < 0.3 else [])
                a["confirmed_indices"] = rng.choice([idxs, [], None])
            p.step("apply_proposal", a, set="applied" if mode == 0 else None)
        if isinstance(p.regs.get("applied"), (list, tuple)):
            p.step("apply_proposal", {"inv": ref("inv"), "validated": ref("val"), "accept_all": True,
                                      "confirmed_indices": idxs, "now": "now-ts"}, set="inv", pick=0)
            core_views(p, rng)
            if j == n - 1:
                full_views(p, rng, ai_views=False)


MALFORMED = [
    None, [], 5, "not json", "", "[]", "5", "null", "\"str\"",
    '{"title": "from text", "bookmarks": [{"type": "hypothesis", "title": "H"}], "status": "CLOSED"}',
    '{"title": "dup keys", "title": "second", "bookmarks": [], "x": 1, "x": 2}',
    {}, {"title": 5, "bookmarks": "abc"}, {"title": ["t"], "conclusion": 0, "updated_at": 5},
    {"bookmarks": [None, 1, {"id": "a", "type": "SUPPORTING", "refs": [{"kind": "finding", "rule_id": "r"}]},
                   {"id": "a"}, {"title": "dup"}, {"title": "dup"}, {"seq": "3", "id": "z"}, {"seq": "x"},
                   {"seq": 2.7, "id": "f"}, {"seq": True}, {"seq": -4, "id": "neg"}, {"id": 7, "title": 8},
                   {"id": "  ", "type": None, "note": 0}],
     "links": [{"from": "a", "to": "z"}, {"from": "a", "to": "a"}, "x", {"from": "a", "to": "z", "relation": "SUPPORTS"},
               {"from": "z", "to": "a", "relation": "bogus"}, {"from": "missing", "to": "a"}, {"from": "f", "to": "neg", "relation": None}]},
    {"analysis_range": {"start": 5}},
    {"analysis_range": {"start": "7", "end": 9.9}},
    {"analysis_range": {"start": None, "end": 1}},
    {"analysis_range": [1, 2], "trace_identity": "str"},
    {"analysis_range": {"start": "x", "end": 1}},
    {"unresolved_questions": "abc"},
    {"unresolved_questions": {"q1": 1, "q2": 2}},
    {"unresolved_questions": 5},
    {"unresolved_questions": [" q ", "", 5, None, ["x"], {"k": "v"}, 2.5, True]},
    {"status": "CLOSED"}, {"status": "weird"}, {"status": 5}, {"status": ""}, {"status": " Ready_To_Conclude "},
    {"conclusion": "  concluded  "},
    {"bookmarks": [{"type": "hypothesis"}]},
    {"bookmarks": [{"type": "hypothesis"}, {"type": "supporting"}]},
    {"unresolved_questions": ["Why?"]},
    {"bookmarks": [{"type": "conclusion", "title": "C"}], "status": "open"},
    {"schema": "btf-viewer-investigation/1", "trace_identity": {"hash": "h1", "file": "a.btf", "time_scale": "us"},
     "bookmarks": [{"type": "supporting", "refs": [{"kind": "metric", "metric": "m"}]},
                   {"type": "observation"}, {"type": "contradicting", "refs": [{"kind": "range", "range": {"start": 1, "end": 2}}]},
                   {"type": "observation", "refs": [{"kind": "finding", "rule_id": "blocking"}]},
                   {"type": "hypothesis", "evidence": {"source": "Timeline"}},
                   {"type": "supporting", "evidence": {"source": "AI suggestion", "kind": "measured"}}]},
    {"workflow_stage": "investigate", "extra_key": [1, 2], "custom": {"nested": True}, "status": "open"},
    {"next_seq": 0, "bookmarks": [{"id": "x"}]}, {"next_seq": "abc"}, {"next_seq": 50, "bookmarks": [{"seq": 3}]},
    {"bookmarks": [{"type": "supporting", "evidence": {"scope": {"start": "x", "end": 1}}}]},
    {"bookmarks": [{"refs": "abc"}]},
    {"bookmarks": [{"refs": 5}]},
    {"bookmarks": [{"refs": [{"kind": "range", "range": {"start": [1], "end": 2}}]}]},
    {"bookmarks": [{"refs": [{"kind": "evidence", "time": "inf"}]}]},
    {"bookmarks": [{"refs": [{"kind": "evidence", "time": "nan"}, {"kind": "evidence", "time": "1e3"}]}]},
    {"bookmarks": {"k": {"id": "x"}}},
    {"links": "ab", "bookmarks": [{"id": "a"}, {"id": "b"}]},
    {"trace_identity": [["hash", "h"]]},
    {"trace_identity": {"hash": "h", "file": "f.btf", "time_scale": "ns", "span": {"start": 0, "end": 10}}},
    {"proposal_events": [{"at": "x"}], "bookmarks": [{"id": "e1", "type": "supporting",
                                                       "evidence": {"source": "Statistics", "kind": "measured", "value": 3}}]},
]

RAW_EDIT_INVS = [
    None, 5, "str", [], {}, {"bookmarks": [1]}, {"bookmarks": [["id", "x"]]}, {"bookmarks": [[["id", "q"], ["type", "hypothesis"]]]},
    {"links": "ab"}, {"links": [["from", "a"]]}, {"trace_identity": [["hash", "h"]]}, {"trace_identity": 5},
    {"unresolved_questions": 3}, {"unresolved_questions": "ab"}, {"next_seq": "abc"}, {"next_seq": 2.9},
    {"next_seq": "  4 "}, {"next_seq": 0}, {"bookmarks": [{"id": "a", "refs": "xy"}]}, {"bookmarks": [{"id": "a", "refs": [1]}]},
    {"bookmarks": [{"id": "a", "seq": "x"}, {"id": "b", "seq": 3}, {"id": "c"}], "links": [{"from": "a", "to": "b"}]},
    {"bookmarks": [{"id": "a", "type": "supporting", "evidence": {"kind": "measured", "source": "Timeline"},
                    "refs": [{"kind": "range", "range": {"start": 1, "end": 2}}]}]},
    {"bookmarks": [{"id": "c", "type": "conclusion", "refs": [{"kind": "metric", "metric": "m"}]},
                   {"id": "e", "refs": [{"kind": "metric", "metric": "m"}]}, {}, {"id": "h", "type": "hypothesis"}],
     "links": [{"from": "h", "to": "c"}, {"from": "None", "to": "e"}, {"from": "x"}]},
    {"bookmarks": [{"id": "c", "type": "conclusion", "refs": [{"kind": "finding", "rule_id": ["x"]}]}]},
    {"bookmarks": [{"id": "c", "type": "conclusion", "refs": [{"kind": "finding", "rule_id": ["x"]}]}, {"id": "d"}]},
    {"bookmarks": [{"id": "r", "refs": [{"kind": "range", "range": {"start": 5}, "time": "12"},
                                        {"kind": "evidence", "time": 2000.7}, {"kind": "range", "range": {"start": -1, "end": 5}},
                                        {"kind": "entity", "entity": "Worker(3)"}, {"kind": "finding", "rule_id": 5}]}]},
    {"bookmarks": [{"id": "r", "refs": [{"kind": "evidence", "time": "abc"}]}]},
    {"bookmarks": ["junk"]}, {"bookmarks": [{"refs": [{"kind": 5}]}]}, {"bookmarks": [{"refs": ["x"]}]},
    {"trace_identity": {"hash": "abc123"}, "bookmarks": []}, {"trace_identity": "x"},
]


def malformed_program(env):
    rng = random.Random(7)
    p = Prog("malformed-load", env)
    p.step("_constants")
    for i, raw in enumerate(MALFORMED):
        p.regs["raw"] = raw
        p.step("load_investigation", {"raw": raw}, set="inv")
        p.step("dump_investigation", {"inv": raw})
        p.step("derive_status", {"inv": raw})
        p.step("migrate_investigation", {"inv": raw})
        if i % 3 == 0:
            full_views(p, rng, ai_views=(i % 6 == 0))
        else:
            core_views(p, rng)
    return p.dump()


def raw_edit_program(env):
    rng = random.Random(11)
    p = Prog("raw-edits", env)
    for i, raw in enumerate(RAW_EDIT_INVS):
        a = {"inv": raw}
        p.step("add_bookmark", dict(a, type="supporting", title="T", refs=[{"kind": "metric", "metric": "m"}],
                                    evidence={"source": "Statistics", "kind": "measured"}))
        p.step("add_evidence", dict(a, title="E", value="2.5", scope={"start": 1, "end": 2}))
        p.step("update_evidence_explanation", dict(a, bookmark_id="a", note="n", updated_at="t"))
        p.step("apply_evidence_edit", dict(a, bookmark_id="a", changes={"note": "x", "value": 9, "unit": "us"}, updated_at="t"))
        p.step("update_bookmark", dict(a, bookmark_id="a", changes={"title": "", "note": None, "type": "HYPOTHESIS"}))
        p.step("remove_bookmark", dict(a, bookmark_id="a"))
        p.step("move_bookmark", dict(a, bookmark_id="a", delta=1))
        p.step("move_bookmark", dict(a, bookmark_id="b", delta=-1, within=["observation"]))
        p.step("link_bookmarks", dict(a, from_id="a", to_id="b", relation="supports"))
        p.step("unlink_bookmarks", dict(a, from_id="a", to_id="b"))
        p.step("set_conclusion", dict(a, text=" c "))
        p.step("add_unresolved_question", dict(a, text="b"))
        p.step("remove_unresolved_question", dict(a, text="a"))
        p.step("set_status", dict(a, status="closed", updated_at="t"))
        p.step("touch_investigation", dict(a, updated_at="t"))
        p.step("derive_status", a)
        p.step("conclusion_evidence_chains", a)
        p.step("detect_broken_references", dict(a, known_rule_ids=["r"], known_entities=["Worker"], current_identity=IDENT))
        p.step("detect_broken_references", dict(a, current_identity=rng.choice([None, "str-ident", {"span": 5}])))
        p.step("scaffold_investigation_from_findings", dict(a, findings=SYN_FINDINGS[:3]))
        p.step("evidence_nav_targets", {"bookmark": raw})
        p.step("validate_proposal", dict(a, proposal={"operations": [{"op": "add", "role": "supporting", "title": "t"}]}))
        p.step("apply_proposal", dict(a, validated={"operations": [{"op": "add", "index": 0, "status": "ok"}]}, accept_all=True))
        p.step("push_notebook_state", {"history": None, "inv": raw})
    # Direct history / misc edge calls.
    for h in (None, {}, {"stack": "ab", "index": 0}, {"index": 3, "stack": [{"a": 1}, {"b": 2}]}, {"stack": [], "index": None},
              {"stack": [{"a": 1}], "index": "1"}, {"stack": [1], "index": 0}, [["stack", []]], "str", {"stack": 5}):
        p.step("notebook_undo", {"history": h})
        p.step("notebook_redo", {"history": h})
        p.step("notebook_goto", {"history": h, "index": 1})
        p.step("notebook_history_state", {"history": h})
        p.step("push_notebook_state", {"history": h, "inv": {"title": "x"}})
    for card in (None, {}, "x", {"scope": {"start": 1, "end": 2}}, {"scope": {"start": "5", "end": 6.5}},
                 {"scope": {"start": "x", "end": 1}}, {"scope": {"start": 1}}, {"kind": "measured", "scope": {"start": 0, "end": 9}}):
        for cur in (None, {"start": 1, "end": 2}, {"start": "1", "end": 2.0}, {"start": 1, "end": "x"}, {"start": "x", "end": 2}, [], {}):
            p.step("evidence_scope_restore_plan", {"card": card, "current_scope": cur, "fmt": rng.choice([None, "angle"])})
    for bm in (None, {}, {"refs": None}, "x", {"refs": "ab"}, {"refs": 5},
               {"refs": [{"time": "5"}, {"time": 7}, {"range": {"start": 1, "end": 2}}, {"range": {"start": "1"}}]},
               {"refs": [{"kind": "metric", "metric": 0}, {"kind": "metric", "metric": 5.5}, {"kind": "finding", "rule_id": "r"},
                         {"kind": "finding", "rule_id": "s"}, {"time": 1.9}, "junk"]}):
        p.step("evidence_nav_targets", {"bookmark": bm})
    for card in (None, {}, {"kind": "measured"}, {"kind": "derived"}, "x"):
        for ch in (None, {}, {"kind": "Measured "}, {"kind": "derived", "value": 1, "note": "n"}, {"source": "x", "extra": 1},
                   [["kind", "measured"], ["unit", "s"]], [["k", 1, 2]], ["ab", "cd"], "str", 5, [5], [{"a": 1, "b": 2}]):
            p.step("guard_evidence_changes", {"card": card, "changes": ch})
    for card in (None, "x", {}, {"source": "AI suggestion", "kind": "measured", "author": "user"},
                 {"source": "Timeline", "kind": "MEASURED", "author": "BTFViewer"}, {"kind": "measured"},
                 {"source": "", "kind": "heuristic", "author": "ai", "value": "  ", "scope": {"start": 0, "end": 0}}):
        for refs in (None, [], [{"kind": "finding"}], [{"kind": "metric"}], [{"kind": "range"}], [{"kind": "evidence"}],
                     ["x", {"kind": "entity"}], "abc", {"kind": "finding"}, 5):
            p.step("normalize_evidence_card", {"card": card, "refs": refs})
    for r in [rand_ref(rng, risky=True) for _ in range(40)] + [{"kind": "metric", "metric": None, "label": 5}]:
        p.step("normalize_ref", {"ref": r})
    p.step("empty_notebook_history")
    p.step("evidence_card_is_measured", {"card": {"kind": "measured"}})
    p.step("evidence_card_is_measured", {"card": "measured"})
    p.step("trace_identity", {"trace": None, "filename": "none.btf"})
    p.step("trace_identity", {"trace": None})
    return p.dump()


def history_program(env):
    rng = random.Random(3)
    p = Prog("history", env)
    p.step("new_investigation", {"title": "H"}, set="inv")
    p.step("empty_notebook_history", set="hist")
    for k in range(40):
        p.step("add_bookmark", {"inv": ref("inv"), "type": "observation", "title": f"o{k % 5}"}, set="inv")
        lim = rng.choice([100, 5, 3, 2, 1, 0, -1, -3])
        p.step("push_notebook_state", {"history": ref("hist"), "inv": ref("inv"), "limit": lim}, set="hist")
        if k % 3 == 0:
            p.step("push_notebook_state", {"history": ref("hist"), "inv": ref("inv")}, set="hist")  # identical top
        h = rng.choice(["undo", "redo", "goto", "none"])
        if h == "undo":
            p.step("notebook_undo", {"history": ref("hist")}, set="hist")
        elif h == "redo":
            p.step("notebook_redo", {"history": ref("hist")}, set="hist")
        elif h == "goto":
            p.step("notebook_goto", {"history": ref("hist"), "index": rng.randint(-2, 8)}, set="hist")
        p.step("notebook_history_state", {"history": ref("hist")}, set="hstate")
        if p.regs.get("hstate", {}).get("current") is not None and h != "none":
            p.step("load_investigation", {"raw": ref("hstate", "current")}, set="inv")
    return p.dump()


def findings_program(env):
    rng = random.Random(5)
    p = Prog("findings", env)
    for lim in (3, 0, 1, 10, -1):
        p.step("top_findings_for_start", {"findings": SYN_FINDINGS, "limit": lim})
    p.step("top_findings_for_start", {"findings": None})
    p.step("investigation_from_case", {"case_finding_ids": ["blocking", " thrashing ", "", "none", "missing", "dup", "ranged", "互斥"],
                                       "findings": SYN_FINDINGS, "trace_identity": IDENT,
                                       "analysis_range": {"start": 1, "end": 5}, "title": ""}, set="inv")
    full_views(p, rng)
    p.step("investigation_from_case", {"case_finding_ids": [], "findings": [], "title": "  "})
    p.step("investigation_from_case", {"case_finding_ids": ["exec_max", "nosev"], "findings": SYN_FINDINGS,
                                       "analysis_range": {"start": 9}})
    for inc in (False, True):
        for lim in (8, 1, 0):
            p.step("scaffold_investigation_from_findings", {"inv": None, "findings": SYN_FINDINGS, "limit": lim,
                                                            "include_info": inc,
                                                            "cursor_range": {"start": 7, "end": 70}}, set="inv")
            p.step("scaffold_investigation_from_findings", {"inv": ref("inv"), "findings": SYN_FINDINGS,
                                                            "include_info": not inc}, set="inv")
            core_views(p, rng)
    p.step("scaffold_investigation_from_findings", {"inv": {"bookmarks": [{"refs": [{"kind": "finding", "rule_id": "blocking"}]}]},
                                                    "findings": SYN_FINDINGS, "cursor_range": {"start": 1}})
    p.step("scaffold_investigation_from_findings", {"inv": {}, "findings": [{"id": "x", "severity": "error",
                                                                              "affected_range": {"start": 1}}]})
    p.step("scaffold_investigation_from_findings", {"inv": {}, "findings": [{"id": "x", "severity": "error"}],
                                                    "cursor_range": {"start": 1}})
    return p.dump()


# --- AI text corpora ---------------------------------------------------------

def proposal_texts(rng):
    base = {"schema": "btf-viewer-nb-proposal/1", "summary": "Mutex contention explains the latency.",
            "notes": ["CS[22] waits 5 ms", "  ", None, "需要更多證據"],
            "operations": [{"op": "add", "role": "supporting", "title": "Wait", "note": "query_raw_metric → 5 ms",
                            "evidence_ids": ["E1"]},
                           {"op": "update", "changes": {"conclusion": "Mutex contention {really}"}}]}
    j = json.dumps(base, ensure_ascii=False)
    jc = json.dumps(base, separators=(",", ":"))
    one = json.dumps(dict(base, operations=[base["operations"][0]]))
    review = json.dumps({"schema": "btf-viewer-nb-proposal/1", "summary": "Only reviewing", "operations": []})
    notes_only = json.dumps({"schema": "btf-viewer-nb-proposal/2", "notes": ["n1"]})
    no_shape = json.dumps({"schema": "btf-viewer-nb-proposal/1"})
    bad_schema = json.dumps({"schema": "other/1", "operations": []})
    notes_num = json.dumps({"schema": "btf-viewer-nb-proposal/1", "summary": "s", "notes": 5})
    notes_str = json.dumps({"schema": "btf-viewer-nb-proposal/1", "summary": "s", "notes": "abc", "operations": "x"})
    notes_dict = json.dumps({"schema": "btf-viewer-nb-proposal/1", "notes": [], "summary": 0, "operations": {"a": 1}})
    pretty = json.dumps(base, indent=2, ensure_ascii=False)
    texts = [
        "", "   ", "plain prose without any proposal", None,
        f"```json\n{j}\n```", f"```JSON\n{jc}\n```", f"```\n{j}\n```", f"Here you go:\n```json\n{pretty}\n```\nThanks!",
        f"- {jc}", f"1. {one}", f"* ```json\n{one}\n```", j, f"Intro text {jc} trailing text",
        f"```json\n{{not json}}\n```\n\n```json\n{review}\n```",
        f"{review}\n\n[Run next step](btfnext:run/0)\n[Stats](btfstats:blocking)\n- extra bullet\n`\n```",
        f"Summary first.\n```json\n{j}\n```\nNext steps:\n1. [Open](BTFNEXT:open/1)\n2. Check the mutex\n\"schema\": \"btf-viewer-nb-proposal/1\" stray",
        notes_only, no_shape, bad_schema, notes_num, notes_str, notes_dict,
        f"```json\n{j[:len(j) // 2]}", f"Partial: {pretty[:len(pretty) * 2 // 3]}", "{\"schema\": \"btf-viewer-nb-proposal/1\", \"summary\": \"cut",
        "btf-viewer-nb-proposal mentioned without braces", "} btf-viewer-nb-proposal {", "{ {btf-viewer-nb-proposal} }",
        "{\"a\": {\"schema\": \"btf-viewer-nb-proposal/1\", \"operations\": []}}",
        "x {\"schema\": \"btf-viewer-nb-proposal/1\", \"summary\": \"brace } inside\", \"operations\": []} y",
        "```json  \n  {\"schema\":\"btf-viewer-nb-proposal/1\",\"summary\":\"fence ws\"}```",
        "\u3000```json\n" + review + "\n```\u3000",
        "  - " + review + "\n  + not marker",
        "{\"schema\": \"btf-viewer-nb-proposal/1\", \"operations\": [], \"summary\": \"dup\", \"summary\": \"dup2\"}",
        "```json\n{\"schema\": \"btf-viewer-nb-proposal/1\", \"operations\": [1, \"x\", {\"op\": \"remove\"}]}\n```",
        "Suggested question: Why is Worker[8] late?", "suggested QUESTION:   'quoted'  ", "Suggested question:",
        "Suggested question:\n next line question", "Suggested question: \"\"", "x Suggested question: a\nSuggested question: b",
        "Suggested\u00a0question: nbsp", "Suggested question:\x1c fs sep",
        "# Heading\n- item one\n* item two\n• item three\n1. first\n10) tenth\n**Bold:**\nplain `code` **strong** text\n\n## Sub:\n",
        "#hashtag line\n####### seven\n###   spaced  \n**A** and **B**\n****\n`a` `b`\n- \n-\n   \r\nitem\r\n",
        "no heading line\nsecond line\n### Then heading\n",
        "**Only bold:**", "**Bold** not heading", "###\n# \n#", "1.5 not a bullet\n2.x\n3) yes\n٣. arabic digit",
        LONG, "多語言\n- 項目一\n- 項目二\n## 標題：\n內容",
    ]
    for _ in range(12):
        cut = rng.randint(1, len(pretty) - 1)
        texts.append(rng.choice(["", "Sure:\n", "```json\n"]) + pretty[:cut])
    return texts


def ai_text_program(env):
    rng = random.Random(13)
    p = Prog("ai-texts", env)
    for t in proposal_texts(rng):
        p.step("parse_question_suggestion", {"reply_text": t})
        p.step("parse_reply_blocks", {"reply_text": t})
        p.step("extract_notebook_proposal", {"text": t})
        p.step("looks_like_truncated_proposal", {"text": t})
        p.step("summarize_notebook_proposal_for_chat", {"text": t})
    for m in (None, {}, "x", {"model": "m", "provider": "p", "context_mode": "", "api_key": "K"}, {"model": 5, "provider": [1]}):
        p.step("strip_model_secrets", {"meta": m})
    for ctx in (None, {}, "x", {"investigation": "x"}, {"investigation": {"sections": "ab"}},
                {"investigation": {"sections": [{"id": "question", "items": "abc"}]}},
                {"investigation": {"sections": [{"id": "question", "items": {"k": 1}}]}},
                {"investigation": {"sections": [{"id": "question", "items": [{"text": 5}]}, {"id": "scope", "items": [{"text": "a"}, {"text": 5}]}]}},
                {"investigation": {"sections": [{"id": "scope", "items": [{"text": "a"}, {"text": ""}, {"text": "b"}]},
                                                {"id": "hypotheses", "items": [{"text": "h", "status": None}, {"text": None, "status": "open"}]},
                                                {"id": "evidence", "items": [{"kind": "measured", "text": "e", "note": "l1\nl2", "stale": 1},
                                                                             {"kind": "note", "text": "n"}, {"kind": "bogus"}, {"kind": 5}]},
                                                {"id": "open_checks", "items": [{"text": "c"}, {"text": 0}]},
                                                {"id": "conclusion", "items": [{"kind": "verdict", "text": "v1"}, {"kind": "verdict", "text": "v2"},
                                                                               {"kind": "x", "text": "no"}]}]}},
                {"investigation": {"sections": [{"id": "evidence", "items": [{"kind": ["x"]}]}]}},
                {"investigation": {"sections": [{"id": ["x"]}]}},
                {"investigation": {"sections": [{"id": None, "items": [1]}, {"id": 5}]}},
                {"selected_evidence": [{"kind": "derived", "text": "sel"}], "investigation": {"sections": [{"id": "conclusion", "items": [{"kind": "verdict", "text": 5}]}]}},
                {"selected_evidence": "ab"}, {"investigation": {"sections": [{"id": "hypotheses", "items": 5}]}},
                {"investigation": {"sections": [1]}}):
        p.step("collaborate_digest", {"ctx": ctx})
    return p.dump()


def synthetic_corpus():
    env = Env()
    progs = [malformed_program(env), raw_edit_program(env), history_program(env), findings_program(env),
             ai_text_program(env)]
    # NOTEBOOK_SEQS / NOTEBOOK_SEED widen or move the random sweep.
    base = int(os.environ.get("NOTEBOOK_SEED", "1000"))
    for s in range(int(os.environ.get("NOTEBOOK_SEQS", "36"))):
        progs.append(edit_sequence(f"seq-{base + s}", base + s, env))
    return {"mode": "synthetic", "programs": progs}, env


# --- Trace mode ----------------------------------------------------------------

def trace_env(path):
    """Parse TRACE and build its Analysis Findings the way the Notebook gets
    them (``panel.build_analysis_findings()[0]``, headless like the CLI)."""
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    for k in [k for k in os.environ if k.endswith("_API_KEY")]:
        os.environ.pop(k, None)
    sys.path.insert(0, HERE)
    import ai_dump  # noqa: E402  (installs the BTFViewer package path + Qt bootstrap)
    from btf_viewer_pkg.parser import _parse_btf as parse_btf  # noqa: E402

    del ai_dump
    return Env(trace=parse_btf(path))


def findings_part(p, rng, name, lo, hi, scope):
    """Findings-driven seeding: start cards, scaffold, case → investigation."""
    p.step("_findings", {"scope": scope}, set="findings")
    p.step("_rule_ids", {"findings": ref("findings")}, set="rule_ids")
    p.step("trace_identity", {"trace": TRACE, "filename": name}, set="ident")
    for lim in (3, 0, 1, 10, -1):
        p.step("top_findings_for_start", {"findings": ref("findings"), "limit": lim})
    mid = (lo + hi) // 2
    rngs = [None, {"start": lo, "end": hi}, {"start": mid, "end": hi}]
    for k, ar in enumerate(rngs):
        p.step("new_investigation", {"title": name, "trace_identity": ref("ident"), "analysis_range": ar}, set="inv")
        p.step("scaffold_investigation_from_findings", {
            "inv": ref("inv"), "findings": ref("findings"),
            "cursor_range": [None, {"start": mid, "end": mid + 10}, {"start": lo}][k],
            "limit": [8, 3, 50][k], "include_info": k == 2}, set="inv")
        p.step("scaffold_investigation_from_findings", {"inv": ref("inv"), "findings": ref("findings"),
                                                        "include_info": True}, set="inv")
        trace_views(p)
    findings = p.regs.get("findings") or []
    fids = [str(f.get("id") or "") for f in findings if isinstance(f, dict)]
    p.step("investigation_from_case", {"case_finding_ids": fids[:5] + ["missing"], "findings": ref("findings"),
                                       "trace_identity": ref("ident"), "analysis_range": {"start": lo, "end": hi},
                                       "title": name}, set="inv")
    trace_views(p)
    return findings


def trace_corpus(path):
    env = trace_env(path)
    trace = env.trace
    name = os.path.basename(path)
    rng = random.Random(name)
    lo, hi = int(trace.time_min), int(trace.time_max)
    mid = (lo + hi) // 2
    slo, shi = lo + (hi - lo) * 20 // 100, lo + (hi - lo) * 45 // 100
    ps = Prog("trace-scoped", env)
    findings_part(ps, rng, name, slo, shi, [slo, shi])
    p = Prog("trace", env)
    p.step("trace_identity", {"trace": TRACE})
    findings = findings_part(p, rng, name, lo, hi, None)
    # An investigation that references real / decorated / missing tasks, cores, ranges and rules.
    p.step("new_investigation", {"title": "refs", "trace_identity": ref("ident")}, set="inv")
    tasks = list(trace.tasks or [])
    reprs = list((getattr(trace, "task_repr", None) or {}).items())
    cores = list(trace.core_names or [])
    ents = []
    for mk in tasks[:6]:
        ents.append(mk)
    for mk, raw in reprs[:6]:
        ents += [raw, f"[0/1]{raw}", f"{raw}[8]", f"{raw}(0x9)", f"\x001\x00{raw}", f"  {raw}  "]
    ents += cores[:3] + ["NoSuchTask", "NoSuchTask[3]", "Core_999", ""]
    rules = (rule_ids_of(findings)[:4] or ["none"]) + ["missing_rule"]
    for i, e in enumerate(ents):
        refs = [{"kind": "entity", "entity": e}]
        if i % 3 == 0:
            refs.append({"kind": "finding", "rule_id": rules[i % len(rules)]})
        if i % 2 == 0:
            refs.append({"kind": "range", "range": rng.choice([{"start": lo, "end": hi}, {"start": lo - 1, "end": hi},
                                                               {"start": mid, "end": hi + 1}, {"start": mid, "end": mid}])})
        if i % 4 == 1:
            refs.append({"kind": "evidence", "time": rng.choice([lo, hi, mid, lo - 1, hi + 1])})
        p.step("add_bookmark", {"inv": ref("inv"), "type": rng.choice(["observation", "supporting", "conclusion", "hypothesis"]),
                                "title": f"ref {i}: {e!r}", "refs": refs}, set="inv")
    other = {"file": name, "hash": "0000000000000000", "span": {"start": lo, "end": mid}}
    for ri, ke, ci in ((ref("rule_ids"), None, ref("ident")), (None, None, ref("ident")), (ref("rule_ids"), ents[:3], other),
                       (None, ["Extra[1]"], None), ([], [], {})):
        p.step("detect_broken_references", {"inv": ref("inv"), "trace": TRACE, "known_rule_ids": ri,
                                            "known_entities": ke, "current_identity": ci}, set="broken")
        p.step("investigation_sections", {"inv": ref("inv"), "broken": ref("broken")})
        p.step("investigation_header", {"inv": ref("inv"), "broken": ref("broken")})
        p.step("collaborate_header", {"inv": ref("inv"), "broken": ref("broken"), "selected_count": 1})
    p.step("detect_broken_references", {"inv": ref("inv"), "known_entities": ents[:2]})
    p.step("conclusion_evidence_chains", {"inv": ref("inv")})
    p.step("collaborate_context", {"inv": ref("inv"), "action": "update_from_findings", "findings": ref("findings"),
                                   "broken": ref("broken")}, set="ctx")
    p.step("collaborate_digest", {"ctx": ref("ctx")})
    proposal_steps(p, rng, n=2)
    return {"mode": "trace", "trace": os.path.abspath(path), "programs": [p.dump(), ps.dump()]}, env


def trace_views(p):
    p.step("detect_broken_references", {"inv": ref("inv"), "trace": TRACE, "known_rule_ids": ref("rule_ids"),
                                        "current_identity": ref("ident")}, set="broken")
    p.step("investigation_sections", {"inv": ref("inv"), "broken": ref("broken")})
    p.step("investigation_header", {"inv": ref("inv"), "broken": ref("broken")})
    p.step("conclusion_evidence_chains", {"inv": ref("inv")})
    p.step("dump_investigation", {"inv": ref("inv")})
    for i in range(min(6, len(p.bm_ids()))):
        p.step("evidence_nav_targets", {"bookmark": ref("inv", "bookmarks", i)})
    p.step("collaborate_context", {"inv": ref("inv"), "action": "update_from_findings", "findings": ref("findings"),
                                   "broken": ref("broken")}, set="ctx")
    p.step("collaborate_digest", {"ctx": ref("ctx")})


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--synthetic", action="store_true")
    ap.add_argument("--trace")
    ap.add_argument("--run")
    ap.add_argument("--corpus")
    ap.add_argument("-o", "--out", required=True)
    a = ap.parse_args()
    if a.run:
        corpus = json.load(open(a.run, encoding="utf-8"))
        env = trace_env(corpus["trace"]) if corpus.get("trace") else Env()
    elif a.trace:
        corpus, env = trace_corpus(a.trace)
    else:
        corpus, env = synthetic_corpus()
    if a.corpus:
        with open(a.corpus, "w", encoding="utf-8") as fh:
            json.dump(corpus, fh, ensure_ascii=False)
        # Re-read so the runner sees exactly what Rust will (tuples → lists etc.).
        corpus = json.load(open(a.corpus, encoding="utf-8"))
    res = run_corpus(corpus, env)
    with open(a.out, "w", encoding="utf-8") as fh:
        json.dump(res, fh, ensure_ascii=False)


if __name__ == "__main__":
    main()
