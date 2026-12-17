#!/usr/bin/env python3
"""Validate a candidate GenoID v8 implementation's output.

Usage:
    python scripts/verify-external-conformance.py <dir-with-golden-streams> [report.json]

The candidate directory must hold the sixteen stream files named as in golden/.
Exit code is non-zero when any stream differs, SHA256SUMS does not match the
reference, or (when given) report.json does not record a clean result.

This script never reads the candidate's source: it compares bytes.
"""

import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GOLDEN = ROOT / "golden"


def reference_sums():
    sums = {}
    for line in (GOLDEN / "SHA256SUMS").read_text().splitlines():
        parts = line.split()
        if len(parts) == 2:
            sums[parts[1]] = parts[0]
    return sums


def check_streams(candidate: Path):
    failures = []
    names = sorted(p.name for p in GOLDEN.glob("*.txt"))
    for name in names:
        target = candidate / name
        if not target.exists():
            failures.append(f"{name}: missing")
            continue
        expected = (GOLDEN / name).read_bytes()
        actual = target.read_bytes()
        if actual == expected:
            continue
        exp_lines = expected.decode(errors="replace").splitlines()
        act_lines = actual.decode(errors="replace").splitlines()
        first = next(
            (
                i
                for i, (a, b) in enumerate(zip(act_lines, exp_lines))
                if a.strip().lower() != b.strip().lower()
            ),
            min(len(act_lines), len(exp_lines)),
        )
        want = exp_lines[first].strip() if first < len(exp_lines) else "<eof>"
        got = act_lines[first].strip() if first < len(act_lines) else "<eof>"
        failures.append(f"{name}: line {first + 1} expected {want} got {got}")
    return names, failures


def check_report(report: Path):
    data = json.loads(report.read_text())
    problems = []
    if not data.get("implementer"):
        problems.append("report.json: implementer is empty")
    results = data.get("results", {})
    streams = results.get("golden_streams", {})
    if streams.get("matched") != streams.get("total"):
        problems.append(
            f"report.json: golden_streams {streams.get('matched')}/{streams.get('total')}"
        )
    if streams.get("total", 0) < 16:
        problems.append(
            f"report.json: golden_streams total {streams.get('total', 0)} is below 16"
        )
    for key in (
        "sha256sums",
        "bounded_draw_vectors",
        "layout_id_vectors",
        "signature_vector",
        "invalid_layouts_rejected",
    ):
        if results.get(key) is not True:
            problems.append(f"report.json: results.{key} is not true")
    if results.get("dbkey_violations") != 0:
        problems.append("report.json: dbkey_violations is not 0")
    if results.get("dbkey_duplicates") != 0:
        problems.append("report.json: dbkey_duplicates is not 0")
    return problems


def main(argv):
    if len(argv) < 2:
        print(__doc__.strip())
        return 2
    candidate = Path(argv[1])
    if not candidate.is_dir():
        print(f"not a directory: {candidate}")
        return 2
    names, failures = check_streams(candidate)
    sums = reference_sums()
    extra = []
    if (candidate / "SHA256SUMS").exists():
        for line in (candidate / "SHA256SUMS").read_text().splitlines():
            parts = line.split()
            if len(parts) == 2 and sums.get(parts[1]) != parts[0]:
                extra.append(f"SHA256SUMS: {parts[1]} does not match the reference")
    report_problems = []
    if len(argv) > 2:
        report_problems = check_report(Path(argv[2]))
    all_problems = failures + extra + report_problems
    out = {
        "streams_checked": len(names),
        "streams_matched": len(names) - len(failures),
        "problems": all_problems,
        "conformant": not all_problems,
    }
    print(json.dumps(out, indent=2))
    return 0 if not all_problems else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
