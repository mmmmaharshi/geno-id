#!/usr/bin/env python3
"""Cross-check the PIC10F200 firmware with gpsim (independent simulator)."""
import json
import os
import re
import subprocess
from pathlib import Path

import sim

ROOT = Path(__file__).resolve().parent
GPASM = os.environ.get("GPASM", "/tmp/gputils-root/usr/bin/gpasm")
GPUTILS_INCLUDE = os.environ.get("GPUTILS_INCLUDE", "/tmp/gputils-common/usr/share/gputils/header")
GPSIM = os.environ.get("GPSIM", "/tmp/gpsim-root/usr/bin/gpsim")
GPSIM_LIB = os.environ.get("GPSIM_LIB", "/tmp/gpsim-root/usr/lib")


def main():
    src = (ROOT / "genoid_pic10f200.asm").read_text()
    body = src[src.index("; JSF8 PRNG"):]
    head = src[:src.index("RESET:")]
    reset = """RESET:
    movlw 0x00
    tris GPIO
    bcf GPIO,0
    bcf GPIO,1
    movlw 0xF1
    movwf VA
    movlw 0xEE
    movwf VB
    movwf VC
    movwf VD
    clrf VCNTH
    clrf VCNTL
    clrf RBUF
    clrf RCNT
    goto MAIN

"""
    tmp_asm = Path("/tmp/gpsim_check.asm")
    tmp_hex = Path("/tmp/gpsim_check.hex")
    tmp_asm.write_text(head + reset + body)
    subprocess.run(
        [GPASM, "-p", "p10f200", f"-I{GPUTILS_INCLUDE}", "-o", str(tmp_hex), str(tmp_asm)],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    lst = Path("/tmp/gpsim_check.lst").read_text()
    m = re.search(r"EMIT_SHARD\s+ADDRESS\s+([0-9A-Fa-f]+)", lst)
    assert m, "EMIT_SHARD label not found"
    addr = int(m.group(1), 16)
    stc = Path("/tmp/gpsim_check.stc")
    stc.write_text(
        f"load s {tmp_hex}\nbreak e 0x{addr:02x}\nrun\ndump r\nquit\n"
    )
    env = dict(os.environ)
    env["LD_LIBRARY_PATH"] = GPSIM_LIB
    out = subprocess.run(
        [GPSIM, "-i", "-p", "p10f200", "-c", str(stc)],
        check=True,
        capture_output=True,
        text=True,
        env=env,
        timeout=15,
        stdin=subprocess.DEVNULL,
    ).stdout
    regs = None
    for line in out.splitlines():
        if re.match(r"^0010:", line):
            parts = line.split()
            regs = [int(x, 16) for x in parts[1:17]]
            break
    assert regs is not None, out
    mem = sim.load_hex(tmp_hex)
    s = sim.Pic10F200(mem)
    for _ in range(200000):
        if s.pc == addr:
            break
        s.step()
    own = [s.ram[a] for a in range(0x10, 0x20)]
    match = regs == own
    res = {
        "breakpoint": f"0x{addr:02x}",
        "gpsim_regs_10_1f": [f"{x:02x}" for x in regs],
        "own_sim_regs_10_1f": [f"{x:02x}" for x in own],
        "match": match,
        "gpsim_cycle_marker": (re.search(r"0x[0-9a-f]+ p10f200 0x0077", out) or [None])[0],
    }
    (ROOT / "gpsim-result.json").write_text(json.dumps(res, indent=2) + "\n")
    print(json.dumps(res, indent=2))
    assert match


if __name__ == "__main__":
    main()
