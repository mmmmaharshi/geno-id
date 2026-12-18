#!/usr/bin/env python3
"""Statistical and exactness checks for the GenoID-PIC profile."""
import importlib.util
import json
import math
from pathlib import Path

import sim

ROOT = Path(__file__).resolve().parent


def load_conformance():
    path = ROOT.parents[1] / "conformance" / "genoid_conformance.py"
    spec = importlib.util.spec_from_file_location("conformance", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def expected_bits(n):
    rem = 1 % n
    total = 0.0
    for d in range(600):
        total += rem * (2.0 ** -d)
        rem = (rem * 2) % n
    return total


def chi_square(counts):
    n = sum(counts)
    k = len(counts)
    exp = n / k
    return sum((c - exp) ** 2 / exp for c in counts)


def main():
    layout = json.loads((ROOT / "layout.json").read_text())
    conf = load_conformance()
    conf.validate_layout(layout)
    layout_id = conf.layout_id_hex(layout)
    seed = (0x12, 0x34, 0x56, 0x78)
    n = 200_000
    counter_start, shard_start, allowed = sim.layout_params(layout)
    ids, shards, consumed = sim.stream_ids(n, seed, layout)
    counts = [shards.count(v) for v in allowed]
    bad_version = sum(1 for b in ids if (b[6] >> 4) != 8)
    bad_variant = sum(1 for b in ids if (b[8] >> 6) != 2)
    bad_shard = sum(1 for s in shards if s not in set(allowed))
    cb = counter_start // 8
    counters = [(b[cb] << 8) | b[cb + 1] for b in ids]
    bad_counter = sum(1 for i in range(1, n) if counters[i] != ((counters[i - 1] + 1) & 0xFFFF))
    unique = len(set(ids))
    en = expected_bits(len(allowed))
    expected_per_id = 102.0 + en
    h_per_id = 102.0 + math.log2(len(allowed))
    actual_bits = consumed / n
    res = {
        "layout_valid": True,
        "layout_id": layout_id,
        "seed": bytes(seed).hex(),
        "ids": n,
        "shard_counts": dict(zip(allowed, counts)),
        "shard_chi2": chi_square(counts),
        "shard_chi2_df": len(allowed) - 1,
        "bad_version": bad_version,
        "bad_variant": bad_variant,
        "bad_shard": bad_shard,
        "bad_counter_step": bad_counter,
        "unique_ids": unique,
        "duplicates": n - unique,
        "H_bits_per_id": h_per_id,
        "expected_bits_per_id": expected_per_id,
        "measured_bits_per_id": actual_bits,
        "entropy_gap_bits": expected_per_id - h_per_id,
        "within_h_plus_2": h_per_id <= expected_per_id < h_per_id + 2,
        "measured_within_0_05_of_expected": abs(actual_bits - expected_per_id) < 0.05,
    }
    (ROOT / "analysis.json").write_text(json.dumps(res, indent=2) + "\n")
    print(json.dumps(res, indent=2))
    assert all(
        res[k] == 0
        for k in ("bad_version", "bad_variant", "bad_shard", "bad_counter_step", "duplicates")
    )
    assert res["shard_chi2"] < 20.0
    assert res["within_h_plus_2"]
    assert res["measured_within_0_05_of_expected"]


if __name__ == "__main__":
    main()
