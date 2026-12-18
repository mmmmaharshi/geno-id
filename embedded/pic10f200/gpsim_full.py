#!/usr/bin/env python3
"""Full-system gpsim run: GP2/GP3 boot seeding plus GPIO UUID capture."""
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

import sim

ROOT = Path(__file__).resolve().parent
GPASM = os.environ.get("GPASM", "/tmp/gputils-root/usr/bin/gpasm")
GPUTILS_INCLUDE = os.environ.get("GPUTILS_INCLUDE", "/tmp/gputils-common/usr/share/gputils/header")
GPSIM = os.environ.get("GPSIM", "/tmp/gpsim-root/usr/bin/gpsim")
GPSIM_LIB = os.environ.get("GPSIM_LIB", "/tmp/gpsim-root/usr/lib")


def run_seed(seed_hex, out_dir):
    seed = bytes.fromhex(seed_hex)
    bits = []
    for byte in seed:
        for j in range(7, -1, -1):
            bits.append((byte >> j) & 1)
    pairs = [(350 + 200 * (i - 1), bits[i]) for i in range(1, 32)]
    pstr = ", ".join(f"{t},{v}" for t, v in pairs)
    hex_path = out_dir / "firmware.hex"
    subprocess.run(
        [GPASM, "-p", "p10f200", f"-I{GPUTILS_INCLUDE}", "-o", str(hex_path),
         str(ROOT / "genoid_pic10f200.asm")],
        check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    log_path = out_dir / f"gpsim-{seed_hex}.log"
    stc = out_dir / f"gpsim-{seed_hex}.stc"
    stc.write_text(f"""load s {hex_path}
node n2
node n3
stimulus asynchronous_stimulus initial_state {bits[0]} start_cycle 0 {{ {pstr} }} period 20000 name data end
stimulus asynchronous_stimulus initial_state 0 start_cycle 100 {{ 100,1, 200,0 }} period 200 name clk end
attach n2 gpio2 data
attach n3 gpio3 clk
log on {log_path}
log w p10f200.gpio
break c 16000
run
log off
quit
""")
    env = dict(os.environ)
    env["LD_LIBRARY_PATH"] = GPSIM_LIB
    subprocess.run(
        [GPSIM, "-i", "-p", "p10f200", "-c", str(stc)],
        check=True, capture_output=True, text=True, env=env, timeout=20,
        stdin=subprocess.DEVNULL,
    )
    output_bits = []
    edge_cycles = []
    prev = 0
    last_cycle = 0
    for line in log_path.read_text().splitlines():
        mcyc = re.match(r"^0x([0-9a-f]+)\s", line)
        if mcyc:
            last_cycle = int(mcyc.group(1), 16)
        m = re.search(r"Wrote: 0x([0-9a-fA-F]+) to gpio", line)
        if not m:
            continue
        val = int(m.group(1), 16) & 0x0F
        if not (prev & 2) and (val & 2):
            output_bits.append(val & 1)
            edge_cycles.append(last_cycle)
        prev = val
    n_full = len(output_bits) // 128
    assert n_full >= 2, f"captured {len(output_bits)} bits"
    raw_bytes = []
    for i in range(n_full * 16):
        v = 0
        for j in range(8):
            v = (v << 1) | output_bits[i * 8 + j]
        raw_bytes.append(v)
    got = [bytes(raw_bytes[i * 16:(i + 1) * 16]) for i in range(n_full)]
    layout = json.loads((ROOT / "layout.json").read_text())
    ref = sim.reference_ids(n_full, seed, layout)
    match = got == ref
    frame_cycles = [
        edge_cycles[(i + 1) * 128] - edge_cycles[i * 128]
        for i in range(n_full - 1)
    ]
    return {
        "seed": seed_hex,
        "full_ids_captured": n_full,
        "captured_bits": len(output_bits),
        "exact_match_reference": match,
        "first_ids": [b.hex() for b in got[:2]],
        "frame_cycles_mean": sum(frame_cycles) / len(frame_cycles) if frame_cycles else None,
        "reference_first_ids": [b.hex() for b in ref[:2]],
    }


def main():
    with tempfile.TemporaryDirectory(prefix="gpsim-full-") as tmp:
        results = [run_seed("12345678", Path(tmp)), run_seed("deadbeef", Path(tmp))]
    out = {
        "tool": "gpsim 0.32.1",
        "protocol": "GP2 data + GP3 clock seed stimulus, GP0 data + GP1 clock output capture",
        "runs": results,
        "all_match": all(r["exact_match_reference"] for r in results),
    }
    (ROOT / "gpsim-full-result.json").write_text(json.dumps(out, indent=2) + "\n")
    print(json.dumps(out, indent=2))
    assert out["all_match"]


if __name__ == "__main__":
    main()
