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


def make_layout(base, name, allowed, field_type="shard"):
    layout = json.loads(json.dumps(base))
    layout["name"] = name
    layout["fields"] = [
        {"name": "counter", "start": 0, "length": 16, "type": "counter", "constraint": {"monotonic": True}},
        {"name": "ra", "start": 16, "length": 20, "type": "random"},
        {"name": "rb", "start": 36, "length": 12, "type": "random"},
        {"name": "code", "start": 52, "length": 4, "type": field_type, "constraint": {"allowed": allowed}},
        {"name": "rc", "start": 56, "length": 8, "type": "random"},
        {"name": "rd", "start": 66, "length": 6, "type": "random"},
        {"name": "re", "start": 72, "length": 56, "type": "random"},
    ]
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
    allowed = [f["constraint"]["allowed"] for f in json.loads(Path(layout_path).read_text())["fields"]
               if f.get("type") != "counter" and (f.get("constraint") or {}).get("allowed") is not None][0]
    mem = sim.load_hex(hex_path)
    s = sim.Pic10F200(mem)
    s.run_with_seed(bytes.fromhex(seed), ids * 128)
    raw = s.bytes(ids * 16)
    seen = {raw[i * 16 + 6] & 0x0F for i in range(ids)}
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
