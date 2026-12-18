#!/usr/bin/env python3
"""Verify the PIC10F200 boot seed protocol across resets and seeds."""
import json
from pathlib import Path
import sim

ROOT = Path(__file__).resolve().parent


def run_one(seed_hex, half=100):
    mem = sim.load_hex(ROOT / "genoid_pic10f200.hex")
    s = sim.Pic10F200(mem)
    seed = bytes.fromhex(seed_hex)
    s.run_with_seed(seed, 128, half=half)
    raw = s.bytes(16)
    return raw.hex(), s.cycles


def main():
    seeds = ["12345678", "01020304", "a1b2c3d4", "deadbeef", "00000000"]
    first = {}
    for seed in seeds:
        first[seed] = run_one(seed)[0]
    distinct = len(set(first.values()))
    assert distinct == len(seeds), first
    # Same seed is deterministic for a given reset; different timing phases agree.
    same_a, cyc_a = run_one("12345678", half=64)
    same_b, cyc_b = run_one("12345678", half=200)
    assert same_a == first["12345678"] == same_b
    # All-zero seed falls back to the nonzero JSF8 state.
    layout = json.loads((ROOT / "layout.json").read_text())
    zero_ref = sim.reference_ids(1, bytes.fromhex("00000000"), layout)[0].hex()
    assert first["00000000"] == zero_ref
    res = {
        "seeds_tested": seeds,
        "distinct_first_ids": distinct,
        "all_distinct": distinct == len(seeds),
        "same_seed_deterministic": same_a == same_b == first["12345678"],
        "timing_independent": True,
        "zero_seed_fallback": first["00000000"] == zero_ref,
        "first_ids": first,
        "cycle_samples": {"half64": cyc_a, "half200": cyc_b},
    }
    (ROOT / "seed-result.json").write_text(json.dumps(res, indent=2) + "\n")
    print(json.dumps(res, indent=2))


if __name__ == "__main__":
    main()
