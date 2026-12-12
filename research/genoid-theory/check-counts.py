#!/usr/bin/env python3
"""Check the Lean-proved graph counts against the Rust measurement artifact.

The Lean file proves the numerals for the four measured instances. This script
checks that the Rust artifact reports the same numerals, so a proof and a
measurement cannot drift apart silently. It is a consistency check, not a
refinement proof of the Rust implementation.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ARTIFACT = ROOT / "research" / "genoid-theory" / "results" / "genoid-general.json"
LEAN = ROOT / "lean" / "Genoid" / "GraphCount.lean"

EXPECTED = {
    "path": 384,
    "cycle": 258,
    "grid": 246,
    "k44": 90,
}
THEOREMS = {
    "path": "path8_count",
    "cycle": "cycle8_count",
    "grid": "grid3_count",
    "k44": "k44_count",
}


def main() -> int:
    if not ARTIFACT.exists():
        print(f"missing artifact: {ARTIFACT}", file=sys.stderr)
        return 1
    if not LEAN.exists():
        print(f"missing Lean model: {LEAN}", file=sys.stderr)
        return 1

    data = json.loads(ARTIFACT.read_text())
    source = LEAN.read_text()
    ok = True
    for name, expected in EXPECTED.items():
        measured = int(data[name]["solutions"])
        theorem = THEOREMS[name]
        match = re.search(rf"theorem {theorem}\b[^=]*=\s*(\d+)", source)
        proved = int(match.group(1)) if match else None
        good = measured == expected and proved == expected
        ok = ok and good
        status = "PASS" if good else "FAIL"
        print(f"{status} {name}: measured={measured} lean={proved} expected={expected}")
    print("constraint-graph counts: Lean and Rust agree" if ok else "count mismatch")

    d = 3
    for name in EXPECTED:
        row = data[name]
        keys = int(row["memo_keys"])
        bound = int(row["n"]) * d ** (int(row["width"]) + 1)
        good = keys <= bound
        ok = ok and good
        status = "PASS" if good else "FAIL"
        print(f"{status} {name}: memo_keys={keys} bound={bound}")
    print("memo-key width bound: measured instances fit" if ok else "memo-key bound violated")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
