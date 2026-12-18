#!/usr/bin/env python3
"""Host-side declarative layout compiler for the PIC10F200 GenoID profile.

Accepts a GenoID JSON layout, validates it with the repository conformance
validator, and either emits PIC10F200 firmware or reports unsupported reasons.
"""
import argparse
import importlib.util
import json
import math
import os
import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent
FORCED_BITS = set(range(48, 52)) | {64, 65}
PROFILE = "pic10f200-genoid-v8-v1"


def load_conformance():
    path = ROOT.parents[1] / "conformance" / "genoid_conformance.py"
    spec = importlib.util.spec_from_file_location("conformance", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def bit_set(start, length):
    return set(range(start, start + length))


def parse_words(hex_path):
    mem = {}
    for line in Path(hex_path).read_text().splitlines():
        if not line.startswith(":"):
            continue
        raw = bytes.fromhex(line[1:])
        n = raw[0]
        addr = (raw[1] << 8) | raw[2]
        kind = raw[3]
        data = raw[4:4 + n]
        if kind == 0:
            for i in range(0, n, 2):
                waddr = (addr + i) // 2
                if waddr < 0x100:
                    mem[waddr] = data[i] | (data[i + 1] << 8)
        elif kind == 1:
            break
    return mem


def check_profile(layout):
    reasons = []
    counters = [
        f for f in layout["fields"]
        if f["type"] == "counter" and (f.get("constraint") or {}).get("monotonic")
    ]
    if len(counters) != 1:
        reasons.append(f"expected exactly one monotonic counter, found {len(counters)}")
    else:
        c = counters[0]
        if c["length"] != 16:
            reasons.append("counter profile requires length=16")
        if c["start"] % 8 != 0:
            reasons.append("counter profile requires byte-aligned start")
    constrained = []
    for f in layout["fields"]:
        if f["type"] == "counter":
            continue
        c = f.get("constraint") or {}
        if c.get("allowed") is not None or c.get("min") is not None or c.get("max") is not None:
            constrained.append(f)
    if len(constrained) != 1:
        reasons.append(f"expected exactly one constrained field, found {len(constrained)}")
        shard = None
        allowed = None
    else:
        shard = constrained[0]
        if shard["type"] not in ("shard", "node", "process") or shard["length"] != 4:
            reasons.append("only a 4-bit shard/node/process constrained field is supported")
        elif shard["start"] % 4 != 0:
            reasons.append("shard/node/process field must be nibble-aligned")
        c = shard.get("constraint") or {}
        allowed = c.get("allowed")
        if allowed is None or c.get("min") is not None or c.get("max") is not None:
            reasons.append("shard constraint must be an allowed list")
        elif not (1 <= len(allowed) <= 16) or len(set(allowed)) != len(allowed):
            reasons.append("shard allowed list must contain 1..16 distinct values")
        elif any(not isinstance(v, int) or not (0 <= v <= 15) for v in allowed):
            reasons.append("shard values must fit in the 4-bit field")
        elif len(allowed) > 13 and allowed != list(range(allowed[0], allowed[0] + len(allowed))):
            reasons.append("non-contiguous allowed sets with 14..16 values exceed PIC10F200 program memory")
    for f in layout["fields"]:
        if f is not shard and f["type"] != "counter" and f["type"] != "random":
            reasons.append(f"unsupported field type {f['type']} for {f['name']}")
        if f["type"] == "random" and f.get("constraint") is not None:
            reasons.append(f"random field {f['name']} may not carry a constraint")
    covered = set()
    for f in layout["fields"]:
        covered |= bit_set(f["start"], f["length"])
    missing = set(range(128)) - FORCED_BITS - covered
    if missing:
        reasons.append(f"uncovered bits: {sorted(missing)[:8]}")
    random_bits = sum(f["length"] for f in layout["fields"] if f["type"] == "random")
    if random_bits != 102:
        reasons.append(f"expected 102 random filler bits, got {random_bits}")
    return reasons, (allowed or [])


def fdr_block(n):
    return f"""; BEGIN_FDR_N
; Exact Fast Dice Roller for n = {n} from the shared bit reservoir.
FDR_N:
    movlw 1
    movwf FV
    clrf FC
FDR_LOOP:
    bcf STATUS,C
    rlf FV,f
    bcf STATUS,C
    rlf FC,f
    movf RCNT,w
    btfss STATUS,Z
    goto FDR_BIT
    call PRNG
    movf VD,w
    movwf RBUF
    movlw 8
    movwf RCNT
FDR_BIT:
    bcf STATUS,C
    rrf RBUF,f
    decf RCNT,f
    btfsc STATUS,C
    incf FC,f
    movlw 0x{n:02X}
    subwf FV,w
    btfss STATUS,C
    goto FDR_LOOP
    movlw 0x{n:02X}
    subwf FC,w
    btfss STATUS,C
    goto FDR_DONE
    movlw 0x{n:02X}
    subwf FV,f
    movlw 0x{n:02X}
    subwf FC,f
    goto FDR_LOOP
FDR_DONE:
    return
; END_FDR_N"""


def map_fc_lines(allowed, prefix="SMAP"):
    n = len(allowed)
    if n == 1:
        return [f"    movlw 0x{allowed[0]:02X}"]
    if allowed == list(range(allowed[0], allowed[0] + n)):
        if allowed[0] == 0:
            return ["    movf FC,w"]
        if allowed[0] == 1:
            return ["    movf FC,w", "    movwf VTMP", "    incf VTMP,w"]
        return [
            "    movf FC,w",
            "    movwf VTMP",
            f"    movlw 0x{allowed[0]:02X}",
            "    addwf VTMP,w",
        ]
    lines = []
    for idx in range(n - 1):
        lines += [
            "    movf FC,w",
            f"    xorlw 0x{idx:02X}",
            "    btfsc STATUS,Z",
            f"    goto {prefix}_SET_{idx}",
        ]
    lines += [f"    movlw 0x{allowed[-1]:02X}", f"    goto {prefix}_DONE"]
    for idx in range(n - 1):
        lines.append(f"{prefix}_SET_{idx}:")
        lines.append(f"    movlw 0x{allowed[idx]:02X}")
        if idx < n - 2:
            lines.append(f"    goto {prefix}_DONE")
    lines.append(f"{prefix}_DONE:")
    return lines


def byte_emit_lines(kind, allowed, shard_high):
    draw = [] if len(allowed) == 1 else ["    call FDR_N"]
    if kind == "CNT_HI":
        return ["    movf VCNTH,w", "    call OUTPUT"]
    if kind == "CNT_LO":
        return ["    movf VCNTL,w", "    call OUTPUT"]
    if kind == "VERSION":
        return [
            "    movlw 4",
            "    movwf VBIT",
            "    call NEXT_BITS",
            "    movf VOUT,w",
            "    iorlw 0x80",
            "    call OUTPUT",
        ]
    if kind == "VARIANT":
        return [
            "    movlw 6",
            "    movwf VBIT",
            "    call NEXT_BITS",
            "    movf VOUT,w",
            "    iorlw 0x80",
            "    call OUTPUT",
        ]
    if kind == "VERSION_SHARD":
        return draw + map_fc_lines(allowed) + ["    iorlw 0x80", "    call OUTPUT"]
    if kind == "VARIANT_SHARD":
        return [
            "    movlw 2",
            "    movwf VBIT",
            "    call NEXT_BITS",
            "    swapf VOUT,f",
            "    bsf VOUT,7",
        ] + draw + map_fc_lines(allowed) + ["    iorwf VOUT,w", "    call OUTPUT"]
    if kind == "SHARD":
        if shard_high:
            lines = draw + ["    movlw 4", "    movwf VBIT", "    call NEXT_BITS"]
            lines += map_fc_lines(allowed)
            lines += ["    movwf VTMP", "    swapf VTMP,w", "    iorwf VOUT,w", "    call OUTPUT"]
        else:
            lines = ["    movlw 4", "    movwf VBIT", "    call NEXT_BITS"] + draw
            lines += map_fc_lines(allowed)
            lines += ["    movwf VTMP", "    swapf VOUT,w", "    iorwf VTMP,w", "    call OUTPUT"]
        return lines
    raise AssertionError(kind)


def special_bytes(layout):
    counter = next(f for f in layout["fields"] if f["type"] == "counter")
    shard = next(
        f for f in layout["fields"]
        if f["type"] != "counter" and (f.get("constraint") or {}).get("allowed") is not None
    )
    cb = counter["start"] // 8
    sb = shard["start"] // 8
    special = {cb: "CNT_HI", cb + 1: "CNT_LO", 6: "VERSION", 8: "VARIANT", sb: "SHARD"}
    if sb == 6:
        special[6] = "VERSION_SHARD"
    elif sb == 8:
        special[8] = "VARIANT_SHARD"
    return special, shard["start"] % 8 == 0


def byte_dispatch_block(layout, allowed, unrolled):
    special, shard_high = special_bytes(layout)
    random_lines = ["    call NEXT8", "    movf VOUT,w", "    call OUTPUT"]
    if unrolled:
        lines = []
        for byte_idx in range(16):
            lines += byte_emit_lines(special[byte_idx], allowed, shard_high) if byte_idx in special else random_lines
        lines.append("    goto MAIN")
        return "; BEGIN_BYTE_DISPATCH\n" + "\n".join(lines) + "\n; END_BYTE_DISPATCH"
    lines = ["BYTELOOP:"]
    for byte_idx in sorted(special):
        lines += [
            "    movf VIDX,w",
            f"    xorlw 0x{byte_idx:02X}",
            "    btfsc STATUS,Z",
            f"    goto EMIT_B{byte_idx}",
        ]
    lines += random_lines + ["    goto NEXTBYTE"]
    labels = sorted(special)
    for pos, byte_idx in enumerate(labels):
        lines.append(f"EMIT_B{byte_idx}:")
        lines += byte_emit_lines(special[byte_idx], allowed, shard_high)
        lines.append("    goto NEXTBYTE" if pos != len(labels) - 1 else "    goto NEXTBYTE")
    lines += [
        "NEXTBYTE:",
        "    incf VIDX,f",
        "    movf VIDX,w",
        "    xorlw 0x10",
        "    btfss STATUS,Z",
        "    goto BYTELOOP",
        "    goto MAIN",
    ]
    return "; BEGIN_BYTE_DISPATCH\n" + "\n".join(lines) + "\n; END_BYTE_DISPATCH"


def output_block(unrolled):
    if unrolled:
        body = ["OUTPUT:", "    movwf VOUT"]
        for _ in range(8):
            body += [
                "    bcf STATUS,C",
                "    rlf VOUT,f",
                "    btfsc STATUS,C",
                "    bsf GPIO,0",
                "    btfss STATUS,C",
                "    bcf GPIO,0",
                "    bsf GPIO,1",
                "    bcf GPIO,1",
            ]
        body.append("    return")
    else:
        body = [
            "OUTPUT:",
            "    movwf VOUT",
            "    movlw 8",
            "    movwf VBIT",
            "OUTBIT:",
            "    bcf STATUS,C",
            "    rlf VOUT,f",
            "    btfsc STATUS,C",
            "    bsf GPIO,0",
            "    btfss STATUS,C",
            "    bcf GPIO,0",
            "    bsf GPIO,1",
            "    bcf GPIO,1",
            "    decfsz VBIT,f",
            "    goto OUTBIT",
            "    return",
        ]
    return "; BEGIN_OUTPUT\n" + "\n".join(body) + "\n; END_OUTPUT"


def emit_asm(template, layout, allowed, layout_id, unrolled=True, dispatch_unrolled=True):
    fpat = re.compile(r"; BEGIN_FDR_N\n.*?\n; END_FDR_N", re.S)
    assert fpat.search(template), "template FDR markers missing"
    template = fpat.sub(lambda _: fdr_block(len(allowed)), template, count=1)
    dpat = re.compile(r"; BEGIN_BYTE_DISPATCH\n.*?\n; END_BYTE_DISPATCH", re.S)
    assert dpat.search(template), "template byte-dispatch markers missing"
    template = dpat.sub(lambda _: byte_dispatch_block(layout, allowed, dispatch_unrolled), template, count=1)
    opat = re.compile(r"; BEGIN_OUTPUT\n.*?\n; END_OUTPUT", re.S)
    assert opat.search(template), "template output markers missing"
    template = opat.sub(lambda _: output_block(unrolled), template, count=1)
    template = re.sub(r"^; Generated by compile.py.*\n", "", template, count=1, flags=re.M)
    return template.replace(
        "    PROCESSOR 10F200",
        f"; Generated by compile.py; layout_id={layout_id}; profile={PROFILE}\n    PROCESSOR 10F200",
        1,
    )


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("layout")
    ap.add_argument("--out", required=True)
    ap.add_argument("--gpasm", default=os.environ.get("GPASM", "/tmp/gputils-root/usr/bin/gpasm"))
    ap.add_argument("--include", default=os.environ.get("GPUTILS_INCLUDE", "/tmp/gputils-common/usr/share/gputils/header"))
    ap.add_argument("--no-assemble", action="store_true")
    args = ap.parse_args()
    conf = load_conformance()
    raw = json.loads(Path(args.layout).read_text())
    err = conf.validate_layout(raw)
    if err is not None:
        reasons = [f"GenoID layout validation failed: {err}"]
        layout = raw
        allowed = []
    else:
        layout = conf.complete_layout(raw)
        err = conf.validate_layout(layout)
        reasons = [] if err is None else [f"completed layout invalid: {err}"]
        if not reasons:
            reasons, allowed = check_profile(layout)
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "layout.json").write_text(json.dumps(layout, indent=2) + "\n")
    manifest = {
        "supported": not reasons,
        "profile": PROFILE,
        "layout_name": layout.get("name", ""),
        "reasons": reasons,
    }
    if not reasons:
        layout_id = conf.layout_id_hex(layout)
        template = (ROOT / "genoid_pic10f200.asm").read_text()
        asm_path = out_dir / "genoid_pic10f200.asm"
        unrolled = True
        asm_path.write_text(emit_asm(template, layout, allowed, layout_id, unrolled))
        n = len(allowed)
        e_n = 0.0
        rem = 1 % n
        for d in range(600):
            e_n += rem * (2.0 ** -d)
            rem = (rem * 2) % n
        h_total = 102.0 + math.log2(n)
        expected_total = 102.0 + e_n
        manifest.update(
            {
                "layout_id": layout_id,
                "allowed": allowed,
                "shard_count": n,
                "random_bits": 102,
                "counter_bits": 16,
                "expected_bits_per_id": expected_total,
                "H_bits_per_id": h_total,
                "entropy_gap_bits": expected_total - h_total,
                "asm": str(asm_path),
            }
        )
        if not args.no_assemble:
            gpasm = args.gpasm if Path(args.gpasm).exists() else (shutil.which("gpasm") or "")
            if not gpasm:
                reasons.append("gpasm not found")
                manifest["supported"] = False
                manifest["reasons"] = reasons
            else:
                hex_path = out_dir / "genoid_pic10f200.hex"
                combos = ((True, True), (True, False), (False, True), (False, False))
                for attempt, (dispatch_unrolled, unrolled) in enumerate(combos):
                    asm_path.write_text(
                        emit_asm(template, layout, allowed, layout_id, unrolled, dispatch_unrolled)
                    )
                    res = subprocess.run(
                        [gpasm, "-p", "p10f200", f"-I{args.include}", "-o", str(hex_path), str(asm_path)],
                        capture_output=True,
                        text=True,
                    )
                    if res.returncode != 0:
                        reasons.append("gpasm failed: " + res.stderr.strip()[:200])
                        manifest["supported"] = False
                        manifest["reasons"] = reasons
                        break
                    mem = parse_words(hex_path)
                    used = len(mem)
                    max_addr = max(mem) if mem else -1
                    fits = used <= 255 and max_addr < 0xFF
                    if fits or attempt == len(combos) - 1:
                        manifest.update(
                            {
                                "hex": str(hex_path),
                                "output_unrolled": unrolled,
                                "dispatch_unrolled": dispatch_unrolled,
                                "program_words": used,
                                "program_words_free": 256 - used,
                                "program_words_total": 256,
                                "program_bytes_12bit": used * 1.5,
                                "calibration_word_untouched": 0xFF not in mem,
                                "fits_pic10f200": fits,
                            }
                        )
                        if not fits:
                            reasons.append("generated firmware exceeds PIC10F200 program memory")
                            manifest["supported"] = False
                            manifest["reasons"] = reasons
                        break
    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(json.dumps(manifest, indent=2))
    return 0 if manifest["supported"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
