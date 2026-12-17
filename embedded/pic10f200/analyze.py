#!/usr/bin/env python3
"""Statistical and exactness checks for the GenoID-PIC profile."""
import importlib.util
import json
import math
from pathlib import Path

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


def stream(total, seed=(0x12, 0x34, 0x56, 0x78), allowed=(1, 2, 3, 4, 5)):
    state = list(seed)
    if all(x == 0 for x in state):
        state = [0xF1, 0xEE, 0xEE, 0xEE]
    a, b, c, d = state
    bits = []
    consumed = 0

    def refill():
        nonlocal a, b, c, d
        e = (a - (((b << 1) | (b >> 7)) & 0xFF)) & 0xFF
        a = b ^ (((c << 4) | (c >> 4)) & 0xFF)
        b = (c + d) & 0xFF
        c = (d + e) & 0xFF
        d = (e + a) & 0xFF
        for j in range(8):
            bits.append((d >> j) & 1)

    def next_bit():
        nonlocal consumed
        if not bits:
            refill()
        consumed += 1
        return bits.pop(0)

    def fdr(n):
        if n <= 1:
            return 0
        v = 1
        cc = 0
        while True:
            v *= 2
            cc = cc * 2 + next_bit()
            if v >= n:
                if cc < n:
                    return cc
                v -= n
                cc -= n

    def next_bits(k):
        val = 0
        for _ in range(k):
            val = ((val << 1) | next_bit()) & 0xFF
        return val

    out = []
    shards = []
    cnt = 0
    for _ in range(total):
        cnt = (cnt + 1) & 0xFFFF
        row = [cnt >> 8, cnt & 0xFF]
        for _ in range(4):
            row.append(next_bits(8))
        shard = allowed[fdr(len(allowed))]
        shards.append(shard)
        row.append(0x80 | shard)
        row.append(next_bits(8))
        row.append(0x80 | next_bits(6))
        for _ in range(7):
            row.append(next_bits(8))
        out.append(bytes(row))
    return out, shards, consumed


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
    allowed = None
    for f in layout["fields"]:
        c = f.get("constraint") or {}
        if f.get("type") != "counter" and c.get("allowed") is not None:
            allowed = c["allowed"]
            break
    assert allowed
    ids, shards, consumed = stream(n, seed, allowed)
    counts = [shards.count(v) for v in allowed]
    bad_version = sum(1 for b in ids if (b[6] >> 4) != 8)
    bad_variant = sum(1 for b in ids if (b[8] >> 6) != 2)
    bad_shard = sum(1 for s in shards if s not in set(allowed))
    counters = [(b[0] << 8) | b[1] for b in ids]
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
        "shard_chi2_df4": chi_square(counts),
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
    assert res["shard_chi2_df4"] < 20.0
    assert res["within_h_plus_2"]
    assert res["measured_within_0_05_of_expected"]


if __name__ == "__main__":
    main()
