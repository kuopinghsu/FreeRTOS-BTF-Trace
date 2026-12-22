#!/usr/bin/env python3
"""Compare tools/ai_tools_corpus.py output with `btf-ai-dump --tools-corpus`."""
import json
import sys


def canon(x):
    return json.dumps(x, ensure_ascii=False, sort_keys=False)


py = json.load(open(sys.argv[1], encoding="utf-8"))
rs = json.load(open(sys.argv[2], encoding="utf-8"))
bad = total = 0
for a, b in zip(py["validate"], rs["validate"]):
    total += 1
    if canon(a) != canon(b):
        bad += 1
        if bad <= 25:
            diffs = {k: (a.get(k), b.get(k)) for k in a if canon(a.get(k)) != canon(b.get(k))}
            print(f"FAIL validate {a['name']} #{a['args_index']} {py['arg_variants'][a['args_index']]}: {diffs}")
for key in ("canon", "extract", "text_results"):
    for i, (a, b) in enumerate(zip(py[key], rs[key])):
        total += 1
        if canon(a) != canon(b):
            bad += 1
            print(f"FAIL {key}[{i}]:\n  py={canon(a)[:600]}\n  rs={canon(b)[:600]}")
for key in ("normalized", "gemini"):
    total += 1
    if canon(py[key]) != canon(rs[key]):
        bad += 1
        for i, (a, b) in enumerate(zip(py[key], rs[key])):
            if canon(a) != canon(b):
                print(f"FAIL {key}[{i}]:\n  py={canon(a)[:600]}\n  rs={canon(b)[:600]}")
                break
print(f"{'OK  ' if not bad else 'FAIL'} tools corpus: {total - bad}/{total}")
sys.exit(1 if bad else 0)
