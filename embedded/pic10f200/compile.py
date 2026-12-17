#!/usr/bin/env python3
"""Host-side declarative layout compiler for the PIC10F200 GenoID profile.

Accepts a GenoID JSON layout, validates it with the repository conformance
validator, and either emits PIC10F200 firmware or reports unsupported reasons.
"""
import argparse
import importlib.util
import json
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
        if c["start"] != 0 or c["length"] != 16:
            reasons.append("counter profile requires start=0 and length=16")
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
        if shard["type"] != "shard" or shard["start"] != 52 or shard["length"] != 4:
            reasons.append("only a 4-bit shard at start=52 is supported")
        c = shard.get("constraint") or {}
        allowed = c.get("allowed")
        if allowed is None or c.get("min") is not None or c.get("max") is not None:
            reasons.append("shard constraint must be an allowed list")
        elif len(allowed) != 5 or len(set(allowed)) != 5:
            reasons.append("shard allowed list must contain exactly 5 distinct values")
        elif any(not isinstance(v, int) or not (0 <= v <= 15) for v in allowed):
            reasons.append("shard values must fit in the 4-bit field")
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


def shard_map_block(allowed):
    if allowed == [1, 2, 3, 4, 5]:
        body = """EMIT_SHARD:
    call FDR5
    movf FC,w
    movwf VTMP
    incf VTMP,w
    iorlw 0x80
    call OUTPUT
    goto NEXTBYTE"""
    else:
        lines = [
            "EMIT_SHARD:",
            "    call FDR5",
        ]
        for idx in range(4):
            lines += [
                "    movf FC,w",
                f"    xorlw 0x{idx:02X}",
                "    btfsc STATUS,Z",
                f"    goto SHARD_{idx}",
            ]
        lines += [
            f"    movlw 0x{allowed[4]:02X}",
            "    goto SHARD_EMIT",
        ]
        for idx in range(4):
            lines += [
                f"SHARD_{idx}:",
                f"    movlw 0x{allowed[idx]:02X}",
                "    goto SHARD_EMIT",
            ]
        lines += [
            "SHARD_EMIT:",
            "    iorlw 0x80",
            "    call OUTPUT",
            "    goto NEXTBYTE",
        ]
        body = "\n".join(lines)
    return f"; BEGIN_SHARD_MAP\n{body}\n; END_SHARD_MAP"


def emit_asm(template, allowed, layout_id):
    pattern = re.compile(r"; BEGIN_SHARD_MAP\n.*?\n; END_SHARD_MAP", re.S)
    assert pattern.search(template), "template shard map markers missing"
    out = pattern.sub(lambda _: shard_map_block(allowed), template, count=1)
    return out.replace(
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
        asm = emit_asm(template, allowed, layout_id)
        asm_path = out_dir / "genoid_pic10f200.asm"
        asm_path.write_text(asm)
        manifest.update(
            {
                "layout_id": layout_id,
                "allowed": allowed,
                "random_bits": 102,
                "counter_bits": 16,
                "expected_bits_per_id": 105.6,
                "H_bits_per_id": 104.32192809488737,
                "entropy_gap_bits": 1.2780719051126255,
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
                res = subprocess.run(
                    [gpasm, "-p", "p10f200", f"-I{args.include}", "-o", str(hex_path), str(asm_path)],
                    capture_output=True,
                    text=True,
                )
                if res.returncode != 0:
                    reasons.append("gpasm failed: " + res.stderr.strip()[:200])
                    manifest["supported"] = False
                    manifest["reasons"] = reasons
                else:
                    mem = parse_words(hex_path)
                    used = len(mem)
                    max_addr = max(mem) if mem else -1
                    fits = used <= 255 and max_addr < 0xFF
                    manifest.update(
                        {
                            "hex": str(hex_path),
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
    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(json.dumps(manifest, indent=2))
    return 0 if manifest["supported"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
