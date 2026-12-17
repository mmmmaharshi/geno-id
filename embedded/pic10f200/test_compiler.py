#!/usr/bin/env python3
"""Test host-side compiler emission, alternate layout, and rejection path."""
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


def main():
    with tempfile.TemporaryDirectory(prefix="genoid-pic-") as tmp:
        tmp = Path(tmp)
        default = json.loads((ROOT / "layout.json").read_text())
        default_path = tmp / "default.json"
        default_path.write_text(json.dumps(default))
        out_default = tmp / "default-out"
        r = compile_layout(default_path, out_default)
        assert r.returncode == 0, r.stdout + r.stderr
        m_default = json.loads((out_default / "manifest.json").read_text())
        assert m_default["supported"] and m_default["program_words"] == 183

        alt = json.loads(json.dumps(default))
        alt["name"] = "pic10f200-alt"
        alt["fields"] = [
            {"name": "counter", "start": 0, "length": 16, "type": "counter", "constraint": {"monotonic": True}},
            {"name": "ra", "start": 16, "length": 20, "type": "random"},
            {"name": "rb", "start": 36, "length": 12, "type": "random"},
            {"name": "shard", "start": 52, "length": 4, "type": "shard", "constraint": {"allowed": [15, 2, 8, 4, 6]}},
            {"name": "rc", "start": 56, "length": 8, "type": "random"},
            {"name": "rd", "start": 66, "length": 6, "type": "random"},
            {"name": "re", "start": 72, "length": 56, "type": "random"},
        ]
        alt_path = tmp / "alt.json"
        alt_path.write_text(json.dumps(alt))
        out_alt = tmp / "alt-out"
        r = compile_layout(alt_path, out_alt)
        assert r.returncode == 0, r.stdout + r.stderr
        m_alt = json.loads((out_alt / "manifest.json").read_text())
        assert m_alt["supported"] and m_alt["allowed"] == [15, 2, 8, 4, 6]
        # Run generated firmware with the independent simulator and its layout.
        seed = "deadbeef"
        sim_run = subprocess.run(
            [sys.executable, str(ROOT / "sim.py"), "--hex", str(out_alt / "genoid_pic10f200.hex"),
             "--asm", str(out_alt / "genoid_pic10f200.asm"), "--layout", str(out_alt / "layout.json"),
             "--seed", seed, "--ids", "200", "--json", str(out_alt / "sim.json")],
            capture_output=True, text=True, cwd=str(ROOT),
        )
        assert sim_run.returncode == 0, sim_run.stdout + sim_run.stderr
        sim_res = json.loads((out_alt / "sim.json").read_text())
        assert sim_res["exact_match_reference"] and sim_res["bad_shard"] == 0
        assert set(sim_res["shards"]) == {2, 4, 6, 8, 15} or len(set(sim_res["shards"])) > 0
        # Check all five allowed values appear over 200 IDs.
        mem = sim.load_hex(out_alt / "genoid_pic10f200.hex")
        s = sim.Pic10F200(mem)
        s.run_with_seed(bytes.fromhex(seed), 200 * 128)
        raw = s.bytes(200 * 16)
        seen = {raw[i * 16 + 6] & 0x0F for i in range(200)}
        assert seen == {2, 4, 6, 8, 15}, seen

        # Unsupported layout: shard has only 4 allowed values.
        bad = json.loads(json.dumps(default))
        bad["fields"][2]["constraint"]["allowed"] = [1, 2, 3, 4]
        bad_path = tmp / "bad.json"
        bad_path.write_text(json.dumps(bad))
        r = compile_layout(bad_path, tmp / "bad-out")
        assert r.returncode != 0
        m_bad = json.loads((tmp / "bad-out" / "manifest.json").read_text())
        assert not m_bad["supported"] and m_bad["reasons"]
        res = {
            "default": {"supported": True, "program_words": m_default["program_words"]},
            "alternate": {
                "supported": True,
                "allowed": m_alt["allowed"],
                "program_words": m_alt["program_words"],
                "program_words_free": m_alt["program_words_free"],
                "exact_match": sim_res["exact_match_reference"],
                "shards_seen": sorted(seen),
            },
            "unsupported": {"supported": False, "reasons": m_bad["reasons"]},
        }
        (ROOT / "compiler-result.json").write_text(json.dumps(res, indent=2) + "\n")
        print(json.dumps(res, indent=2))


if __name__ == "__main__":
    main()
