#!/usr/bin/env python3
"""Independent GenoID v8 conformance implementation.

Derived solely from docs/spec/genoid-v8-layout.md (sections 1-8). Standard
library only. Running this file validates the committed golden corpus in
golden/ (canonical v8 form for every stream, full layout validation for the
dbkey streams whose layout is given in spec section 2, SHA256SUMS integrity)
and checks the section 3, 4 and 7 vectors. Writes
results/conformance-python.json and exits non-zero on any failure.
"""

import hashlib
import hmac
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MASK64 = (1 << 64) - 1
FIELD_TYPES = {
    "timestamp-ms",
    "timestamp-us",
    "counter",
    "shard",
    "node",
    "process",
    "fixed",
    "random",
}
FORCED_BITS = set(range(48, 52)) | {64, 65}
V8_RE = re.compile(
    r"^[0-9a-f]{8}-[0-9a-f]{4}-8[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$"
)


# --- bit helpers (spec section 1: bit 0 is MSB of byte 0, MSB-first) ---


def write_bits(buf, start, length, value):
    for i in range(length):
        pos = start + i
        bit = (value >> (length - 1 - i)) & 1
        idx = pos >> 3
        shift = 7 - (pos & 7)
        buf[idx] = (buf[idx] & ~(1 << shift)) | (bit << shift)


def read_bits(buf, start, length):
    value = 0
    for i in range(length):
        pos = start + i
        value = (value << 1) | ((buf[pos >> 3] >> (7 - (pos & 7))) & 1)
    return value


def stamp_version_variant(buf):
    buf[6] = (buf[6] & 0x0F) | 0x80
    buf[8] = (buf[8] & 0x3F) | 0x80


def format_uuid(buf):
    h = bytes(buf).hex()
    return f"{h[0:8]}-{h[8:12]}-{h[12:16]}-{h[16:20]}-{h[20:32]}"


def parse_uuid(text):
    if not isinstance(text, str):
        return None
    t = text.strip().lower()
    if "-" in t:
        parts = t.split("-")
        if [len(p) for p in parts] != [8, 4, 4, 4, 12]:
            return None
        t = "".join(parts)
    if len(t) != 32 or any(c not in "0123456789abcdef" for c in t):
        return None
    try:
        return bytearray(bytes.fromhex(t))
    except ValueError:
        return None


# --- layout validation (spec section 3) ---


def validate_layout(layout):
    if not isinstance(layout, dict):
        return "layout must be an object"
    fields = layout.get("fields")
    if not isinstance(fields, list) or len(fields) > 64:
        return "layout must have at most 64 fields"
    seen = set()
    spans = []
    for f in fields:
        name = f.get("name")
        start = f.get("start")
        length = f.get("length")
        ftype = f.get("type")
        if not isinstance(name, str) or not name:
            return "field name must be non-empty"
        if name in seen:
            return f"duplicate field name {name!r}"
        seen.add(name)
        if ftype not in FIELD_TYPES:
            return f"field {name}: unknown type {ftype!r}"
        if not isinstance(start, int) or not isinstance(length, int):
            return f"field {name}: start/length must be integers"
        if length < 1 or start < 0 or start + length > 128:
            return f"field {name}: length/start out of range"
        if FORCED_BITS & set(range(start, start + length)):
            return f"field {name}: covers forced version/variant bits"
        spans.append((start, start + length, name))
        if ftype in ("counter", "timestamp-ms", "timestamp-us") and length > 64:
            return f"field {name}: {ftype} wider than 64 bits"
        c = f.get("constraint") or {}
        lo, hi, allowed = c.get("min"), c.get("max"), c.get("allowed")
        if ftype in ("timestamp-ms", "timestamp-us") and c:
            return f"field {name}: timestamp fields carry no constraint"
        if length > 64 and c:
            return f"field {name}: constraints on >64-bit fields are rejected"
        if lo is not None and hi is not None and lo > hi:
            return f"field {name}: min > max"
        limit = (1 << length) - 1
        for label, v in (("min", lo), ("max", hi)):
            if v is not None and not (0 <= v <= limit):
                return f"field {name}: {label} does not fit in {length} bits"
        if allowed is not None:
            if not allowed:
                return f"field {name}: allowed set is empty"
            for v in allowed:
                if not (0 <= v <= limit):
                    return f"field {name}: allowed value does not fit in {length} bits"
                if lo is not None and v < lo:
                    return f"field {name}: allowed value below min"
                if hi is not None and v > hi:
                    return f"field {name}: allowed value above max"
        if c.get("monotonic") and ftype != "counter":
            return f"field {name}: monotonic only on counter"
        if ftype == "counter" and not c.get("monotonic"):
            return f"field {name}: counter must declare monotonic"
        if ftype == "fixed":
            v = f.get("value")
            if not isinstance(v, int) or not (0 <= v <= limit):
                return f"field {name}: fixed value missing or does not fit"
    spans.sort()
    for (_, end_a, name_a), (start_b, _, name_b) in zip(spans, spans[1:]):
        if start_b < end_a:
            return f"fields {name_a} and {name_b} overlap"
    return None


# --- exact bounded draws (spec section 4) ---


class ScriptedWords:
    """Entropy source over a fixed word list (tests) or a fill function."""

    def __init__(self, words):
        self.words = list(words)
        self.i = 0

    def next_u64(self):
        v = self.words[min(self.i, len(self.words) - 1)]
        self.i += 1
        return v & MASK64

    def next_u128(self):
        return (self.next_u64() << 64) | self.next_u64()


def bounded_u64(src, n):
    # Spec 4.1 pseudocode, literally.
    if n == 1:
        return 0
    while True:
        x = src.next_u64()
        m = x * n
        low = m & MASK64
        if low < n:
            threshold = ((1 << 64) - n) % n
            if low < threshold:
                continue
        return m >> 64


def bounded_u128(src, n):
    if n <= MASK64:
        return bounded_u64(src, n)
    k = (n - 1).bit_length()
    mask = (1 << k) - 1
    while True:
        v = src.next_u128() & mask
        if v < n:
            return v


# --- reading / validation (spec section 8) ---


def read_field(buf, field):
    return read_bits(buf, field["start"], field["length"])


def constraint_holds(field, value):
    c = field.get("constraint") or {}
    if c.get("allowed") is not None and value not in c["allowed"]:
        return False
    if c.get("min") is not None and value < c["min"]:
        return False
    if c.get("max") is not None and value > c["max"]:
        return False
    return True


def validate_id(text, layout):
    buf = parse_uuid(text)
    if buf is None:
        return False
    if (buf[6] >> 4) != 0x8 or (buf[8] >> 6) != 0b10:
        return False
    for f in layout["fields"]:
        v = read_field(buf, f)
        if f["type"] == "fixed" and v != f["value"]:
            return False
        c = f.get("constraint") or {}
        if not c.get("monotonic") and not constraint_holds(f, v):
            return False
    return True


# --- generation (spec sections 5-7) ---


class Generator:
    def __init__(self, layout, src):
        err = validate_layout(layout)
        if err:
            raise ValueError(err)
        self.layout = layout
        self.src = src
        self.last_tick = 0
        self.counters = {}

    def _counter_max(self, f):
        return (1 << f["length"]) - 1 if f["length"] < 64 else MASK64

    def next_id(self, now_ms):
        tick = max(self.last_tick, now_ms)
        counters = [f for f in self.layout["fields"] if f["type"] == "counter"]
        for f in counters:
            if f["name"] not in self.counters:
                m = self._counter_max(f)
                self.counters[f["name"]] = bounded_u64(self.src, m // 2 + 1)
        if counters and any(
            self.counters[f["name"]] >= self._counter_max(f) for f in counters
        ):
            tick += 1
            for f in counters:
                self.counters[f["name"]] = 0
        else:
            for f in counters:
                m = self._counter_max(f)
                self.counters[f["name"]] = min(self.counters[f["name"]] + 1, m)
        self.last_tick = tick

        buf = bytearray(self.src.next_u128().to_bytes(16, "big"))
        for f in self.layout["fields"]:
            mask = (1 << f["length"]) - 1
            if f["type"] == "timestamp-ms":
                write_bits(buf, f["start"], f["length"], tick & mask)
            elif f["type"] == "timestamp-us":
                write_bits(buf, f["start"], f["length"], (tick * 1000) & mask)
            elif f["type"] == "fixed":
                write_bits(buf, f["start"], f["length"], f["value"])
            elif f["type"] == "counter":
                write_bits(buf, f["start"], f["length"], self.counters[f["name"]])

        for f in self.layout["fields"]:
            if f["type"] == "fixed":
                write_bits(buf, f["start"], f["length"], f["value"])
                continue
            c = f.get("constraint") or {}
            if c.get("monotonic") or not c:
                continue
            if constraint_holds(f, read_field(buf, f)):
                continue
            if c.get("allowed") is not None:
                idx = bounded_u64(self.src, len(c["allowed"]))
                write_bits(buf, f["start"], f["length"], c["allowed"][idx])
                continue
            lo = c.get("min", 0)
            hi = c.get("max", (1 << f["length"]) - 1)
            v = lo + bounded_u64(self.src, hi - lo + 1)
            write_bits(buf, f["start"], f["length"], v)

        stamp_version_variant(buf)
        return format_uuid(buf)


# dbkey layout from spec section 2 (used for the golden dbkey streams).
DBKEY_LAYOUT = {
    "name": "dbkey",
    "fields": [
        {"name": "timestamp", "start": 0, "length": 48, "type": "timestamp-ms"},
        {
            "name": "shard",
            "start": 52,
            "length": 8,
            "type": "shard",
            "constraint": {"allowed": [1, 2, 3, 4, 5]},
        },
        {
            "name": "counter",
            "start": 66,
            "length": 16,
            "type": "counter",
            "constraint": {"monotonic": True},
        },
    ],
}


def check_lemire():
    cases = []
    src = ScriptedWords([0])
    cases.append(("n=1 x=0 -> 0, no draw", bounded_u64(src, 1) == 0 and src.i == 0))
    src = ScriptedWords([1])
    cases.append(("n=1 x=1 -> 0, no draw", bounded_u64(src, 1) == 0 and src.i == 0))
    src = ScriptedWords([1])
    cases.append(("n=5 x=1 -> 0", bounded_u64(src, 5) == 0 and src.i == 1))
    src = ScriptedWords([2])
    cases.append(("n=5 x=2 -> 0", bounded_u64(src, 5) == 0 and src.i == 1))
    src = ScriptedWords([MASK64])
    cases.append(("n=5 x=max -> 4", bounded_u64(src, 5) == 4 and src.i == 1))
    src = ScriptedWords([0, 1])
    cases.append(
        (
            "n=5 x=0 rejected, x=1 -> 0 (2 draws)",
            bounded_u64(src, 5) == 0 and src.i == 2,
        )
    )
    src = ScriptedWords([0, (1 << 64) - 1])
    cases.append(
        ("u128 n=2^64+1 mask-reject", bounded_u128(src, (1 << 64) + 1) == (1 << 64) - 1)
    )
    return cases


def check_invalid_layouts():
    def F(**kw):
        base = {"name": "f", "start": 0, "length": 8, "type": "random"}
        base.update(kw)
        return {"name": "x", "fields": [base]}

    def L(fields):
        return {"name": "x", "fields": fields}

    counter = {
        "name": "c",
        "start": 66,
        "length": 16,
        "type": "counter",
        "constraint": {"monotonic": True},
    }
    cases = [
        ("valid dbkey layout accepted", validate_layout(DBKEY_LAYOUT) is None),
        (
            "duplicate name rejected",
            validate_layout(
                L(
                    [
                        {"name": "a", "start": 0, "length": 8, "type": "random"},
                        {"name": "a", "start": 8, "length": 8, "type": "random"},
                    ]
                )
            )
            is not None,
        ),
        ("zero length rejected", validate_layout(F(length=0)) is not None),
        (
            "overflow past 128 rejected",
            validate_layout(F(start=120, length=16)) is not None,
        ),
        (
            "version bits covered rejected",
            validate_layout(F(start=48, length=4)) is not None,
        ),
        (
            "variant bits covered rejected",
            validate_layout(F(start=64, length=2)) is not None,
        ),
        (
            "counter 65 bits rejected",
            validate_layout(
                F(type="counter", length=65, constraint={"monotonic": True})
            )
            is not None,
        ),
        (
            "min>max rejected",
            validate_layout(F(constraint={"min": 9, "max": 3})) is not None,
        ),
        (
            "allowed value too wide rejected",
            validate_layout(F(length=4, constraint={"allowed": [16]})) is not None,
        ),
        (
            "empty allowed rejected",
            validate_layout(F(constraint={"allowed": []})) is not None,
        ),
        (
            "allowed outside range rejected",
            validate_layout(F(constraint={"min": 2, "max": 4, "allowed": [9]}))
            is not None,
        ),
        (
            "monotonic on shard rejected",
            validate_layout(F(type="shard", constraint={"monotonic": True}))
            is not None,
        ),
        (
            "counter without monotonic rejected",
            validate_layout(F(type="counter", length=16)) is not None,
        ),
        (
            "timestamp with constraint rejected",
            validate_layout(F(type="timestamp-ms", length=48, constraint={"min": 1}))
            is not None,
        ),
        ("fixed without value rejected", validate_layout(F(type="fixed")) is not None),
        (
            "fixed value too wide rejected",
            validate_layout(F(type="fixed", length=4, value=16)) is not None,
        ),
        (
            "constraint on wide field rejected",
            validate_layout(F(length=65, constraint={"min": 1})) is not None,
        ),
        (
            "overlap rejected",
            validate_layout(
                L(
                    [
                        {"name": "a", "start": 0, "length": 16, "type": "random"},
                        {"name": "b", "start": 8, "length": 16, "type": "random"},
                    ]
                )
            )
            is not None,
        ),
        ("valid counter accepted", validate_layout(L([counter])) is None),
    ]
    return cases


def check_generator():
    cases = []
    layout = {
        "name": "prop",
        "fields": [
            {"name": "timestamp", "start": 0, "length": 48, "type": "timestamp-ms"},
            {
                "name": "shard",
                "start": 52,
                "length": 8,
                "type": "shard",
                "constraint": {"allowed": [1, 2, 3, 4, 5]},
            },
            {
                "name": "counter",
                "start": 66,
                "length": 4,
                "type": "counter",
                "constraint": {"monotonic": True},
            },
            {"name": "tag", "start": 80, "length": 8, "type": "fixed", "value": 0xAB},
        ],
    }
    src = ScriptedWords([1] * 256)
    g = Generator(layout, src)
    ids = [g.next_id(1700000000000) for _ in range(40)]
    cases.append(("generated ids validate", all(validate_id(i, layout) for i in ids)))
    cases.append(("generated ids unique", len(set(ids)) == len(ids)))
    vals = [
        (read_bits(parse_uuid(i), 0, 48), read_bits(parse_uuid(i), 66, 4)) for i in ids
    ]
    cases.append(
        ("(tick,counter) non-decreasing", all(a <= b for a, b in zip(vals, vals[1:])))
    )
    cases.append(
        (
            "fixed field written",
            all(read_bits(parse_uuid(i), 80, 8) == 0xAB for i in ids),
        )
    )
    cases.append(
        (
            "shard in allowed set",
            all(read_bits(parse_uuid(i), 52, 8) in (1, 2, 3, 4, 5) for i in ids),
        )
    )
    ticks = [t for t, _ in vals]
    cases.append(("counter stall advanced tick", ticks[-1] > ticks[0]))

    g2 = Generator(layout, ScriptedWords([7] * 64))
    a = g2.next_id(5000)
    b = g2.next_id(1000)
    ta = read_bits(parse_uuid(a), 0, 48)
    tb = read_bits(parse_uuid(b), 0, 48)
    cases.append(("clock clamped under regression", tb >= ta))
    return cases


def check_golden():
    golden = ROOT / "golden"
    sums = {}
    for line in (golden / "SHA256SUMS").read_text().splitlines():
        parts = line.split()
        if len(parts) == 2:
            sums[parts[1]] = parts[0]
    files = {}
    hash_ok = True
    for path in sorted(golden.glob("*.txt")):
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        if sums.get(path.name) != digest:
            hash_ok = False
        lines = [ln.strip() for ln in path.read_text().splitlines() if ln.strip()]
        ids = [ln.lower() for ln in lines]
        dbkey = "dbkey" in path.stem
        entry = {
            "lines": len(lines),
            "v8_format": sum(1 for i in ids if V8_RE.match(i)),
            "unique": len(set(ids)),
            "dbkey_validated": sum(1 for i in ids if validate_id(i, DBKEY_LAYOUT))
            if dbkey
            else None,
        }
        files[path.name] = entry
    return {"sha256sums_ok": hash_ok, "files": files}


# --- layout identity (spec section 10, byte-exact) ---

TYPE_TAGS = {
    "timestamp-ms": 1,
    "timestamp-us": 2,
    "counter": 3,
    "shard": 4,
    "node": 5,
    "process": 6,
    "fixed": 7,
    "random": 8,
    "mac": 9,
    "encrypted": 10,
}


def _u32(v):
    return v.to_bytes(4, "big")


def _u64(v):
    return v.to_bytes(8, "big")


def _enc_str(s):
    b = s.encode("utf-8")
    return _u32(len(b)) + b


def canonical_layout(layout):
    out = bytearray()
    out += _enc_str(layout["name"])
    out += _u32(len(layout["fields"]))
    for f in layout["fields"]:
        out += _enc_str(f["name"])
        out += _u32(f["start"])
        out += _u32(f["length"])
        out.append(TYPE_TAGS[f["type"]])
        c = f.get("constraint")
        if c is None:
            out.append(0)
        else:
            out.append(1)
            allowed = c.get("allowed")
            if allowed is None:
                out.append(0)
            else:
                out.append(1)
                out += _u32(len(allowed))
                for v in allowed:
                    out += _u64(v)
            for key in ("min", "max"):
                if c.get(key) is None:
                    out.append(0)
                else:
                    out.append(1)
                    out += _u64(c[key])
            out.append(1 if c.get("monotonic") else 0)
        if f.get("value") is None:
            out.append(0)
        else:
            out.append(1)
            out += _u64(f["value"])
    return bytes(out)


def layout_id_hex(layout):
    digest = hashlib.sha256(b"genoid-layout-v1\x00" + canonical_layout(layout)).digest()
    return digest[:16].hex()


def _c(allowed=None, mn=None, mx=None, mono=False):
    return {"allowed": allowed, "min": mn, "max": mx, "monotonic": mono}


SHIPPED_LAYOUTS = {
    "dbkey": {
        "name": "dbkey",
        "fields": [
            {"name": "timestamp", "start": 0, "length": 48, "type": "timestamp-ms"},
            {
                "name": "shard",
                "start": 52,
                "length": 8,
                "type": "shard",
                "constraint": _c(allowed=[1, 2, 3, 4, 5]),
            },
            {
                "name": "counter",
                "start": 66,
                "length": 16,
                "type": "counter",
                "constraint": _c(mono=True),
            },
        ],
    },
    "multitenant": {
        "name": "multitenant",
        "fields": [
            {
                "name": "tenant",
                "start": 0,
                "length": 12,
                "type": "shard",
                "constraint": _c(allowed=[1, 2, 3, 4, 5, 6, 7, 8]),
            },
            {
                "name": "region",
                "start": 52,
                "length": 8,
                "type": "shard",
                "constraint": _c(allowed=[1, 2, 3, 4]),
            },
        ],
    },
    "eventsourcing": {
        "name": "eventsourcing",
        "fields": [
            {"name": "stream", "start": 0, "length": 16, "type": "node"},
            {
                "name": "seq",
                "start": 66,
                "length": 24,
                "type": "counter",
                "constraint": _c(mono=True),
            },
        ],
    },
    "conformance": {
        "name": "conformance",
        "fields": [
            {
                "name": "window",
                "start": 0,
                "length": 16,
                "type": "shard",
                "constraint": _c(mn=100, mx=4999),
            },
            {"name": "kind", "start": 16, "length": 4, "type": "fixed", "value": 9},
            {"name": "wide", "start": 66, "length": 40, "type": "random"},
        ],
    },
}

# Layout IDs computed by the Rust implementation (crates/genoid registry).
EXPECTED_LAYOUT_IDS = {
    "dbkey": "970f3634a3a2d7d20e73dea97229e16c",
    "multitenant": "5589cc36b14c9601060359e29e56c6f9",
    "eventsourcing": "72f2bb4b350e40c653d831f79d1b6c8e",
    "conformance": "f46fdf6c84663208275a6da3f07d71a3",
}


COMPLETION_BITS = [48, 49, 50, 51, 64, 65, 66, 67]


def complete_layout(layout):
    fields = [dict(f) for f in layout["fields"]]
    covered = [False] * 128
    for f in fields:
        for i in range(f["start"], f["start"] + f["length"]):
            covered[i] = True
    for i in COMPLETION_BITS:
        covered[i] = True
    used = {f["name"] for f in fields}
    i = 0
    while i < 128:
        if covered[i]:
            i += 1
            continue
        j = i
        while j < 128 and not covered[j]:
            j += 1
        nm = f"rand_{i}"
        s = 0
        while nm in used:
            s += 1
            nm = f"rand_{i}_{s}"
        used.add(nm)
        fields.append({"name": nm, "start": i, "length": j - i, "type": "random"})
        i = j
    return {"name": layout["name"], "fields": fields}


def check_signature_vectors():
    # Rust layout_signature(dbkey_layout(), key=[7u8; 32]) cross-check (spec 10).
    layout = complete_layout(SHIPPED_LAYOUTS["dbkey"])
    msg = (
        b"genoid-registry-v1\x00"
        + bytes.fromhex(layout_id_hex(layout))
        + canonical_layout(layout)
    )
    sig = hmac.new(bytes([7] * 32), msg, hashlib.sha256).hexdigest()
    expected = "9973f923f1e455408342541b637429ffb194ebed18bde4e309da47d1d447c400"
    return [("layout_signature[dbkey,key=07*32] byte-exact", sig == expected)]


def check_layout_ids():
    return [
        (
            f"layout_id[{name}] byte-exact",
            layout_id_hex(complete_layout(SHIPPED_LAYOUTS[name]))
            == EXPECTED_LAYOUT_IDS[name],
        )
        for name in EXPECTED_LAYOUT_IDS
    ]


def main():
    lemire = check_lemire()
    layout_ids = check_layout_ids()
    signatures = check_signature_vectors()
    layouts = check_invalid_layouts()
    gen = check_generator()
    golden = check_golden()

    def ok(cases):
        return all(passed for _, passed in cases)

    golden_ok = golden["sha256sums_ok"]
    for name, e in golden["files"].items():
        if e["v8_format"] != e["lines"] or e["unique"] != e["lines"]:
            golden_ok = False
        if e["dbkey_validated"] is not None and e["dbkey_validated"] != e["lines"]:
            golden_ok = False

    report = {
        "implementation": "python-stdlib (conformance/genoid_conformance.py)",
        "derived_from": "docs/spec/genoid-v8-layout.md sections 1-8",
        "lemire_section4": [{"case": n, "pass": p} for n, p in lemire],
        "layout_id_section10": [{"case": n, "pass": p} for n, p in layout_ids],
        "signature_section10": [{"case": n, "pass": p} for n, p in signatures],
        "layout_validation_section3": [{"case": n, "pass": p} for n, p in layouts],
        "generator_properties_sections5_7": [{"case": n, "pass": p} for n, p in gen],
        "golden_corpus": golden,
        "pass": ok(lemire)
        and ok(layout_ids)
        and ok(signatures)
        and ok(layouts)
        and ok(gen)
        and golden_ok,
    }
    out = ROOT / "results" / "conformance-python.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    return 0 if report["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
