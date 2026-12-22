#!/usr/bin/env python3
"""File exports, Python vs Rust, byte for byte (run through export_parity.sh).

For each trace: Perfetto JSON and cursor-range BTF slices from the app's own
code (`export_perfetto`, `filter_btf_file_to_range`, `reconstruct_btf_slice`,
`MainWindow._export_task_alias_map` and the anonymizing rewrite of
`MainWindow._run_perfetto_export`) against `btf-export`.
"""
import json
import os
import subprocess
import sys
import types

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(HERE, "..", "BTFViewer"))
sys.dont_write_bytecode = True

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import mainwindow as mw  # noqa: E402
from btf_viewer_pkg.anonymize_export import anonymize_btf_text, anonymize_json_strings  # noqa: E402
from btf_viewer_pkg.btf_slice import filter_btf_file_to_range, reconstruct_btf_slice, write_btf_text  # noqa: E402
from btf_viewer_pkg.parser import _parse_btf as parse_btf  # noqa: E402
from btf_viewer_pkg.perfetto_export import export_perfetto  # noqa: E402

RS = os.path.join(HERE, "target", "release", "btf-export")


def first_diff(a: bytes, b: bytes) -> str:
    n = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    return f"@{n} py …{a[max(0, n - 60):n + 60]!r} rs …{b[max(0, n - 60):n + 60]!r}"


def main() -> int:
    out, spec, traces = sys.argv[1], sys.argv[2], sys.argv[3:]
    part, _, win = spec.partition(":")
    pick = (lambda seq: [seq[int(win)]]) if win else (lambda seq: seq)
    bad = 0
    for path in traces:
        path = os.path.abspath(path)
        name = os.path.basename(path)
        trace = parse_btf(path)
        amap = mw.MainWindow._export_task_alias_map(types.SimpleNamespace(_trace=trace))
        span = trace.time_max - trace.time_min
        lo, hi = trace.time_min + span // 5, trace.time_min + span * 9 // 20
        t0 = trace.segments[0].start if trace.segments else trace.time_min
        wins = [None, (lo, hi), (t0, t0 + 1)]
        ok = n = 0

        def check(label, py, rs_args):
            nonlocal ok, n, bad
            rs = os.path.join(out, "rs.out")
            p = subprocess.run([RS, rs_args[0], path, "-o", rs, *rs_args[1:]], capture_output=True, text=True)
            n += 1
            a = open(py, "rb").read()
            b = open(rs, "rb").read() if p.returncode == 0 else p.stderr.encode()
            if a == b:
                ok += 1
            else:
                bad += 1
                print(f"  DIFF {name} {label}: {first_diff(a, b)}")
            return p.stdout.strip()

        py = os.path.join(out, "py.out")
        for w in pick(wins) if part.startswith("perfetto") else ():
            wa = [] if w is None else ["--lo", str(w[0]), "--hi", str(w[1])]
            export_perfetto(trace, py, lo=w and w[0], hi=w and w[1])
            if part == "perfetto":
                check(f"perfetto {w}", py, ["perfetto", *wa])
                continue
            if amap:
                with open(py, encoding="utf-8") as fh:
                    data = json.load(fh)
                with open(py, "w", encoding="utf-8") as fh:
                    json.dump(anonymize_json_strings(data, amap), fh)
            check(f"perfetto anon {w}", py, ["perfetto", *wa, "--anonymize"])
        for w in pick(wins[1:] + [(trace.time_min, trace.time_max)]) if part == "slice" else ():
            wa = ["--lo", str(w[0]), "--hi", str(w[1])]
            for recon in (False, True):
                text, kept = reconstruct_btf_slice(trace, *w) if recon else filter_btf_file_to_range(path, *w)
                ra = ["--reconstruct"] if recon else []
                for anon in (False, True):
                    write_btf_text(anonymize_btf_text(text, amap) if anon else text, py)
                    got = check(f"slice {w} recon={recon} anon={anon}", py,
                                ["slice", *wa, *ra, *(["--anonymize"] if anon else [])])
                    if got != str(kept):
                        bad += 1
                        print(f"  DIFF {name} kept: py {kept} rs {got}")
        print(f"{'OK  ' if ok == n else 'FAIL'} {name} {spec}: {ok}/{n} files identical")
    return 1 if bad else 0


sys.exit(main())
