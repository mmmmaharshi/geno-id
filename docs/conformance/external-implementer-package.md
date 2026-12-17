# External conformance package

Purpose: let an implementer who has never seen this repository write a
GenoID v8 implementation from the specification alone, then compare it
against the committed corpus. This is the only conformance evidence the
repository cannot produce by itself; the Python implementation in
`conformance/` was written inside this repository and therefore does not
count as third-party.

## Inputs to give the implementer

Give exactly these, and nothing from `crates/`:

1. `docs/spec/genoid-v8-layout.md` — the normative document.
2. `golden/` — sixteen streams plus `SHA256SUMS`.
3. `conformance/genoid_conformance.py` — optional, only after their own
   implementation runs, as a cross-check.

The Rust sources are the reference implementation, not an input: reading
them invalidates independence. State this in writing to the implementer.

## Scope (spec sections 1-8, 10, 16)

The implementation must:

1. Validate a layout document: field names, bit offsets, forced-bit
   avoidance, non-overlap, at most 64 fields, allowed-set/range
   consistency, and the fixed-value requirement (section 3).
2. Generate a UUID for a layout: fill every field, stamp version nibble
   `8` at bits 48-51 and variant `10` at bits 64-65, and repair
   constrained fields exactly (section 4: keep-if-admissible, else a
   bounded draw over the admissible set; ranges as min plus a bounded
   draw; packed groups as one joint draw then divmod). Also implement the
   joint sampler from section 5.1 (bit-reservoir draw of section 4.3,
   mixed-radix decode, and filler placement).
3. Implement the bounded draw and bit-reservoir draw from section 4
   (Lemire multiply-high with rejection; persistent bit reservoir and Fast
   Dice Roller), and pass the committed vectors.
4. Compute `layout_id` byte-exactly from section 10 (canonical encoding),
   and the HMAC-SHA256 signature over `genoid-registry-v1\0 || layout_id ||
   encoded_layout` (section 10, section 16 vector).
5. Regenerate the sixteen golden streams byte-for-byte from section 16's
   stream models, with seeds `(0xDEADBEEF, 0x4F15F00D)` and fixed time
   `1_700_000_000_000` ms.

The streams come in five models: `*-single-parent.txt` (SplitMix32),
`*-two-parent.txt` (historical xorshift128+, two parents with a u16
selector), `compiled-*.txt` (SplitMix32, one fresh 16-byte draw per UUID),
`shipped-*.txt` (the shipped two-parent generator with `SeededRng`), and
`shipped-joint-*.txt` (the joint sampler with its persistent bit reservoir
and Fast Dice Roller). Section 16 gives each model's pool, counter, draw,
and repair behaviour.

## Acceptance test

The implementer's program must, using only their own code:

- produce each of the sixteen files and match `golden/<name>.txt` exactly;
- verify `SHA256SUMS`;
- validate every `dbkey*` line against the section 2 layout and report
  zero violations and zero duplicates;
- reproduce the section 4 bounded-draw and bit-reservoir vectors;
- reproduce the section 10 `layout_id` and signature vectors;
- reject every invalid layout class in section 3.

A conformant result is sixteen exact file matches, all vectors equal, and
zero validation violations. Anything else is a finding: report it with
the stream, the line number, the expected and actual bytes, and the
specification sentence that settles it.

## Validating their output

Run the bundled checker on the directory holding their sixteen streams:

```
python scripts/verify-external-conformance.py <their-output-dir> [report.json]
```

It compares bytes against `golden/`, checks their `SHA256SUMS` against the
reference, and (when a report is given) rejects an empty implementer name,
a non-zero violation or duplicate count, a false vector flag, and a stream
count below sixteen. It prints a JSON verdict and exits non-zero on any problem,
naming the first differing line per stream. It never reads their source, so
the result stays independent.

Self-check: running it on `golden/` returns `conformant: true`; a single
altered line in a copy returns `conformant: false` naming that line.

## What to send back

A single `report.json`:

```json
{
  "implementer": "<name or organisation>",
  "language": "<language and version>",
  "spec_version": "1",
  "built_from": ["docs/spec/genoid-v8-layout.md"],
  "unverifiable_ambiguities": ["<spec sentence + where it was unclear>"],
  "results": {
    "golden_streams": {"matched": 0, "total": 16, "diffs": []},
    "sha256sums": true,
    "dbkey_violations": 0,
    "dbkey_duplicates": 0,
    "bounded_draw_vectors": true,
    "layout_id_vectors": true,
    "signature_vector": true,
    "invalid_layouts_rejected": true
  },
  "elapsed_hours": 0
}
```

`unverifiable_ambiguities` is the most valuable field: it is the only way
the specification learns where it is underspecified. Ask for it even when
everything passes.

## How the result becomes evidence

Record the returned report at `results/external-conformance.json` and add
one line to spec section 16 naming the implementer, the language and the
date. Until that file exists with a non-empty `implementer`, the
repository must describe conformance as "in-repository implementations
only" — the Python and Rust implementations agreeing is weaker evidence
than an outside implementation matching the same bytes.

## Status

Not yet done. The package exists; no external implementer has run it.