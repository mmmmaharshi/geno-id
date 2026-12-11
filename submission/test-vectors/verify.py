#!/usr/bin/env python3
"""Verify the reference vectors for the structured UUIDv8 descriptor.

The check is self-contained: no GenoID import, no network. It implements the
bit layout, the relation, the version/variant reservation, and the truncated
HMAC-SHA256 tag from the descriptor in vectors.json.
"""
from __future__ import annotations

import hashlib
import hmac
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFAULT_VECTORS = HERE / "vectors.json"


def parse_uuid(text: str) -> bytes:
    clean = text.replace("-", "").strip().lower()
    if len(clean) != 32:
        raise ValueError(f"UUID must have 32 hex digits, got {len(clean)}")
    try:
        return bytes.fromhex(clean)
    except ValueError as exc:
        raise ValueError(f"UUID is not hex: {text}") from exc


def read_bits(data: bytes, offset: int, width: int) -> int:
    value = 0
    for i in range(width):
        bit = offset + i
        value = (value << 1) | ((data[bit // 8] >> (7 - bit % 8)) & 1)
    return value


def zero_bits(data: bytes, offset: int, width: int) -> bytes:
    out = bytearray(data)
    for i in range(width):
        bit = offset + i
        out[bit // 8] &= ~(1 << (7 - bit % 8)) & 0xFF
    return bytes(out)


def tag_for(data: bytes, key: bytes, derived: dict) -> int:
    offset = int(derived["offset"])
    width = int(derived["width"])
    payload = zero_bits(data, offset, width)
    digest = hmac.new(key, payload, hashlib.sha256).digest()
    return int.from_bytes(digest[: width // 8], "big")


def check(descriptor: dict, key: bytes, uuid: str) -> list[str]:
    failures: list[str] = []
    data = parse_uuid(uuid)

    if data[6] >> 4 != 8:
        failures.append("version")
    if data[8] >> 6 != 0b10:
        failures.append("variant")

    fields = {f["name"]: f for f in descriptor["fields"]}
    for relation in descriptor["relations"]:
        tuple_values = [
            read_bits(data, int(fields[name]["offset"]), int(fields[name]["width"]))
            for name in relation["fields"]
        ]
        if tuple_values not in relation["allowed"]:
            failures.append(relation["name"])

    for derived in descriptor.get("derived", []):
        offset = int(derived["offset"])
        width = int(derived["width"])
        actual = read_bits(data, offset, width)
        expected = tag_for(data, key, derived)
        if actual != expected:
            failures.append(derived["name"])

    return failures


def main() -> int:
    path = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_VECTORS
    doc = json.loads(path.read_text())
    descriptor = doc["descriptor"]
    default_key = bytes.fromhex(doc["key"])

    for field in descriptor["fields"]:
        width = int(field["width"])
        for value in field.get("allowed", []):
            if not 0 <= int(value) < (1 << width):
                print(f"descriptor error: {field['name']}={value} exceeds {width} bits")
                return 1
    for relation in descriptor["relations"]:
        for tuple_values in relation["allowed"]:
            if len(tuple_values) != len(relation["fields"]):
                print(f"descriptor error: relation {relation['name']} tuple width")
                return 1

    ok = True
    for vector in doc["vectors"]:
        key = bytes.fromhex(vector.get("key", doc["key"])) or default_key
        failures = check(descriptor, key, vector["uuid"])
        passed = not failures
        expected = bool(vector["expect"])
        reason = vector.get("reason")
        relation_names = {r["name"] for r in descriptor["relations"]}
        reason_ok = (
            reason is None
            or reason in failures
            or (reason == "relation" and bool(relation_names & set(failures)))
        )
        good = passed == expected and reason_ok
        ok = ok and good
        status = "PASS" if good else "FAIL"
        detail = ",".join(failures) if failures else "all checks hold"
        print(f"{status} {vector['name']}: {detail}")
        if not good:
            print(f"     expected={expected} reason={reason!r} failures={failures}")

    print(f"{len(doc['vectors'])} vectors checked")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
