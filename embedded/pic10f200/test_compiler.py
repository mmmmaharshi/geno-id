#!/usr/bin/env python3
"""Test host-side compiler emission, extended layouts, and rejection paths."""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import sim

ROOT = Path(__file__).resolve().parent
GPASM = "/tmp/gputils-root/usr/bin/gpasm"
INCLUDE = "/tmp/gputils-common/usr/share/gputils/header"


def compile_layout(layout_path, out_dir):
    return subprocess.run(
        [sys.executable, str(ROOT / "compile.py"), str(layout_path), "--out", str(out_dir),
         "--gpasm", GPASM, "--include", INCLUDE],
        capture_output=True,
        text=True,
    )


def make_layout(base, name, allowed, field_type="shard", counter_start=0, shard_start=52, strict=True):
    layout = json.loads(json.dumps(base))
    layout["name"] = name
    forced = set(range(48, 52)) | {64, 65}
    occupied = set(range(counter_start, counter_start + 16)) | set(range(shard_start, shard_start + 4))
    if strict:
        assert not (occupied & forced)
    fields = [{"name": "counter", "start": counter_start, "length": 16, "type": "counter",
               "constraint": {"monotonic": True}}]
    fields.append({"name": "code", "start": shard_start, "length": 4, "type": field_type,
                   "constraint": {"allowed": allowed}})
    free = sorted(set(range(128)) - forced - occupied)
    idx = 0
    run = 0
    while idx < len(free):
        j = idx
        while j + 1 < len(free) and free[j + 1] == free[j] + 1:
            j += 1
        fields.append({"name": f"r{run}", "start": free[idx], "length": j - idx + 1, "type": "random"})
        run += 1
        idx = j + 1
    layout["fields"] = fields
    return layout


def run_sim(hex_path, asm_path, layout_path, seed, ids, out_json):
    r = subprocess.run(
        [sys.executable, str(ROOT / "sim.py"), "--hex", str(hex_path),
         "--asm", str(asm_path), "--layout", str(layout_path),
         "--seed", seed, "--ids", str(ids), "--json", str(out_json)],
        capture_output=True, text=True, cwd=str(ROOT),
    )
    assert r.returncode == 0, r.stdout + r.stderr
    return json.loads(Path(out_json).read_text())


def decode_shards(hex_path, seed, ids, layout_path):
    layout = json.loads(Path(layout_path).read_text())
    _, shard_start, allowed = sim.layout_params(layout)
    sb = shard_start // 8
    shift = 4 if shard_start % 8 == 0 else 0
    mem = sim.load_hex(hex_path)
    s = sim.Pic10F200(mem)
    s.run_with_seed(bytes.fromhex(seed), ids * 128)
    raw = s.bytes(ids * 16)
    seen = {(raw[i * 16 + sb] >> shift) & 0x0F for i in range(ids)}
    return allowed, seen


def main():
    with tempfile.TemporaryDirectory(prefix="genoid-pic-") as tmp:
        tmp = Path(tmp)
        default = json.loads((ROOT / "layout.json").read_text())
        cases = [
            ("default-5", default, 20),
            ("contiguous-4", make_layout(default, "contiguous-4", [4, 5, 6, 7]), 200),
            ("contiguous-16", make_layout(default, "contiguous-16", list(range(16))), 500),
            ("noncontig-8", make_layout(default, "noncontig-8", [0, 1, 2, 3, 7, 8, 12, 15]), 500),
            ("noncontig-13", make_layout(default, "noncontig-13", [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 15]), 100),
            ("node-5", make_layout(default, "node-5", [2, 4, 6, 8, 10], field_type="node"), 200),
            ("single", make_layout(default, "single", [9]), 64),
            ("counter16", make_layout(default, "counter16", [1, 2, 3, 4, 5], counter_start=16), 200),
            ("shard-high-7", make_layout(default, "shard-high-7", [1, 2, 3, 4, 5, 6], counter_start=32, shard_start=56), 500),
            ("shard-low-7", make_layout(default, "shard-low-7", [0, 2, 4, 6], counter_start=72, shard_start=60), 200),
            ("variant-shard", make_layout(default, "variant-shard", [2, 3, 4], counter_start=96, shard_start=68), 200),
            ("late-shard", make_layout(default, "late-shard", [7, 8, 9, 10, 11], counter_start=16, shard_start=124), 500),
            ("first-shard", make_layout(default, "first-shard", [0, 5, 10, 15], counter_start=16, shard_start=0), 500),
        ]
        results = {}
        for name, layout, ids in cases:
            lp = tmp / f"{name}.json"
            lp.write_text(json.dumps(layout))
            out = tmp / f"{name}-out"
            r = compile_layout(lp, out)
            assert r.returncode == 0, name + ": " + r.stdout + r.stderr
            m = json.loads((out / "manifest.json").read_text())
            assert m["supported"] and m["fits_pic10f200"], name
            sres = run_sim(out / "genoid_pic10f200.hex", out / "genoid_pic10f200.asm",
                           out / "layout.json", "deadbeef", ids, out / "sim.json")
            allowed, seen = decode_shards(out / "genoid_pic10f200.hex", "deadbeef", ids, out / "layout.json")
            if ids >= 200:
                assert seen == set(allowed), (name, sorted(seen), sorted(allowed))
            results[name] = {
                "supported": True,
                "allowed": allowed,
                "program_words": m["program_words"],
                "program_words_free": m["program_words_free"],
                "output_unrolled": m.get("output_unrolled"),
                "expected_bits_per_id": round(m["expected_bits_per_id"], 6),
                "H_bits_per_id": round(m["H_bits_per_id"], 6),
                "entropy_gap_bits": round(m["entropy_gap_bits"], 6),
                "exact_match": sres["exact_match_reference"],
                "bad_shard": sres["bad_shard"],
                "shards_seen": sorted(seen),
            }
        unsupported = {}
        for name, layout in [
            ("noncontig-14", make_layout(default, "noncontig-14", list(range(13)) + [15])),
            ("duplicate-5", make_layout(default, "duplicate-5", [1, 1, 2, 3, 4])),
            ("unaligned-counter", make_layout(default, "unaligned-counter", [1, 2, 3, 4, 5], counter_start=1)),
            ("forced-overlap", make_layout(default, "forced-overlap", [1, 2, 3, 4, 5], shard_start=64, strict=False)),
        ]:
            lp = tmp / f"{name}.json"
            lp.write_text(json.dumps(layout))
            out = tmp / f"{name}-out"
            r = compile_layout(lp, out)
            assert r.returncode != 0, name
            m = json.loads((out / "manifest.json").read_text())
            assert not m["supported"] and m["reasons"]
            unsupported[name] = {"supported": False, "reasons": m["reasons"]}
        res = {"accepted": results, "unsupported": unsupported}
        (ROOT / "compiler-result.json").write_text(json.dumps(res, indent=2) + "\n")
        print(json.dumps(res, indent=2))


if __name__ == "__main__":
    main()
