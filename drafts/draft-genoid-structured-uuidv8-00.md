---
title: "Verifiable Structured UUIDv8: Relational Constraints and Derived Integrity Fields"
abbrev: "v8-constrained-uuid"
docname: draft-genoid-structured-uuidv8-00
category: info
submissiontype: IETF
consensus: false
workgroup: none
ipr: trust200902
area: "Applications and Real-Time"
keyword:
  - UUID
  - RFC 9562
  - verifiable identifier
  - constrained generation
  - integrity
date: 2026-12-11
author:
  - ins: P. M. Maharshi
    name: Padala Manohar Maharshi
    org: Vignan's Institute of Information Technology
    email: pmmaharshi@vignaniit.edu.in
normative:
  RFC2119:
  RFC8174:
  RFC9562:
  RFC2104:
  RFC6234:
informative:
  GENOID:
    title: "GenoID: Declarative RFC 9562 v8 Layouts with Exact Bounded-Draw Repair"
    author:
      - ins: P. M. Maharshi
      - ins: O. Jasmine
    date: 2026
    target: "https://github.com/mmmmaharshi/geno-id"
---

# Abstract

RFC 9562 version 8 reserves 122 bits for application-defined structure but
defines no layout language, no constraint semantics, and no integrity field.
This document defines a profile for **verifiable structured UUIDv8**: an
out-of-band constraint descriptor declares typed fields, allowed sets, a
relational constraint across fields, and an optional keyed derived integrity
field. Generation is exactly uniform over the admissible set with bounded
draws; verification checks the constraints and the derived field offline. The
UUID remains an RFC 9562 v8 UUID and is opaque to legacy systems.

# Status of This Memo

This is an individual Internet-Draft submitted for discussion. It is not an
IETF consensus document. Distribution is unlimited.

# Introduction

UUIDv8 is the escape hatch of RFC 9562 {{RFC9562}}: 122 bits are free, and the
RFC provides no creation algorithm for them. In practice every deployment
invents a private layout. The result is a set of incompatible, undocumented
formats, and an identifier that carries application data cannot be checked for
well-formedness, relation consistency, or integrity without the issuer's
database.

This document specifies a small, interoperable profile:

1. a canonical **constraint descriptor** for the 122 free bits;
2. **relational constraints** over fields (for example a tenant/region pair
   that must be one of a declared set, not the full Cartesian product);
3. an optional **derived integrity field** (a keyed MAC over the identifier);
4. an exact, bounded-draw **generation** algorithm and an offline
   **verification** algorithm;
5. the **capacity** and **security** consequences of each choice.

The profile does not change the UUID wire format. A system that does not know
the descriptor treats the identifier as an opaque v8 UUID.

# Conventions

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT,
RECOMMENDED, NOT RECOMMENDED, MAY, and OPTIONAL are to be interpreted as
described in BCP 14 {{RFC2119}} {{RFC8174}}.

Bit offsets are counted from the most significant bit of the 128-bit UUID
(rfc9562 canonical order, bit 0 is the most significant bit of byte 0).
Fields are disjoint.

# Constraint Descriptor

A layout is described by a JSON object with the following members:

- `descriptor_version` (integer, REQUIRED): 1.
- `layout_id` (string, REQUIRED): the lowercase hex SHA-256 of the canonical
  descriptor with `layout_id` removed. It identifies the layout, not the UUID.
- `fields` (array, REQUIRED): ordered field objects.
- `relations` (array, OPTIONAL): relational constraints.
- `derived` (array, OPTIONAL): derived fields.
- `random_windows` (array, OPTIONAL): free bit ranges not covered by a field.
- `reserved_bits` (array, REQUIRED): the version/variant bits and any bits the
  profile forbids; they MUST be 48-51 and 64-65 for v8.

Each field object has:

- `name` (string, REQUIRED, unique);
- `offset` and `width` (integers, REQUIRED);
- `type` (string, REQUIRED): `uint`, `timestamp-ms`, `counter`, or
  `opaque`;
- `allowed` (array of integers, OPTIONAL): the admissible set;
- `fixed` (integer, OPTIONAL): a constant value;
- `monotonic` (boolean, OPTIONAL): a counter that increases within a tick.

A relation object has `name`, `fields` (two or more field names), and
`allowed` (an array of tuples). A derived field has `name`, `offset`,
`width`, `algorithm`, and `key_id`.

Example descriptor (the reference layout used in the test vector):

```json
{
  "descriptor_version": 1,
  "layout_id": "<sha256 of the canonical descriptor>",
  "fields": [
    {"name": "a", "offset": 0, "width": 4, "type": "uint", "allowed": [0,1,2,3]},
    {"name": "b", "offset": 4, "width": 4, "type": "uint", "allowed": [0,1,2,3]}
  ],
  "relations": [
    {"name": "ab", "fields": ["a","b"],
     "allowed": [[0,0],[0,1],[1,0],[1,2],[2,1],[2,3],[3,2],[3,3]]}
  ],
  "derived": [
    {"name": "tag", "offset": 8, "width": 16,
     "algorithm": "hmac-sha256-trunc", "key_id": "k1"}
  ],
  "random_windows": [[24,47],[52,63],[66,127]],
  "reserved_bits": [[48,51],[64,65]]
}
```

The relation has 8 of the 16 possible pairs, so it costs one bit against the
Cartesian product. The tag costs 16 bits. The capacity is 3 + 98 = 101 bits.

Validation MUST reject overlapping fields, fields intersecting reserved bits,
empty allowed sets, values outside the field width, a monotonic field that is
not a counter, a derived field that is not in `derived`, and a relation that
references unknown fields. Implementations MUST cap the descriptor size and
the size of every allowed set.

# Generation

Given a valid descriptor and an entropy source:

1. For each relation, draw one index uniformly from `allowed` and write the
   tuple into its fields. This is a single bounded draw, not per-field
   rejection.
2. For every remaining field with `allowed`, draw uniformly from that set.
3. For `fixed` fields, write the constant.
4. Fill `random_windows` with uniform entropy.
5. Set the version nibble to 8 and the variant bits to 10.
6. For each derived field, compute the algorithm over the 128-bit value with
   the derived field's bits cleared, and write the result.
7. Return the 128-bit value as a canonical UUID.

The generator MUST NOT draw a value outside a declared set. The distribution
is exactly uniform over the admissible set; the count is

    |A| = |R| * product(|A_i| for non-relational fields) * 2^r,

where `|R|` is the size of each relation and `r` is the number of random
bits. The capacity is `log2 |A|` bits.

# Verification

Given a UUID, a descriptor, and the key identified by `key_id`:

1. Check the version and variant bits.
2. Parse every field; check its width, `allowed` set, `fixed` value, and
   monotonicity where applicable.
3. Check every relation against the declared tuples.
4. If a derived field is present, recompute the algorithm over the UUID with
   that field's bits cleared and compare in constant time.
5. Accept only if all checks pass.

Verification is offline and requires no registry lookup: the descriptor and the
key are the only inputs. A verifier that does not know the descriptor MUST
treat the UUID as opaque.

# Capacity and Integrity

The derived field of width `t` bits costs `t` bits of collision space and
gives a `2^-t` forgery bound under a keyed MAC (HMAC {{RFC2104}} with SHA-256
{{RFC6234}}, truncated). A relation of size `|R|` over fields whose product is
`P` costs `log2(P/|R|)` bits. The residual formula is

    r = 122 - sum(width of fields) - sum(t of derived fields),

before any reserved bits. Implementations SHOULD expose this trade-off to the
deployer; the choice of `t` is a security decision, not a wire-format one.

# Security Considerations

**Forgery.** The derived field is a MAC, not a signature. An attacker without
the key succeeds with probability at most `q * 2^-t` after `q` attempts. A
verifier that holds the key can also forge; keys MUST be scoped per issuer and
rotated.

**Replay.** A MAC does not prevent replay. Applications that need one-time use
MUST add a nonce, a spent-nullifier check, or a freshness window.

**Metadata.** Structured fields leak by design: a tenant, region, shard, or
timestamp is visible to every holder. The profile does not provide
confidentiality. Deployments that require concealment MUST encrypt the free
bits or use a separate confidentiality layer.

**Collisions.** The birthday bound is over the admissible set, not over 122
bits. A layout with a 16-bit tag and few free bits has a correspondingly lower
collision bound; deployments MUST compute it and size the free bits.

**Denial of service.** Descriptor validation, allowed-set size, and relation
size MUST be bounded. A verifier MUST NOT allocate unbounded memory from an
untrusted descriptor.

**Key compromise.** A compromised key allows forgery for every UUID under that
`key_id`. Rotation and revocation are deployment concerns; the descriptor
carries the `key_id`, not the key.

# IANA Considerations

This document requests:

- a media type `application/uuidv8-constraint+json` for the descriptor;
- a registry "UUIDv8 Derived Field Algorithms" with the initial entry
  `hmac-sha256-trunc` (16, 24, and 32-bit truncations);
- expert review for new algorithms.

The `layout_id` is a content hash and needs no registry.

# Interoperability

A UUID produced under this profile is a valid RFC 9562 v8 UUID. Legacy
systems MUST accept it as opaque. Systems that know the descriptor can verify
constraints and integrity. The profile does not require a new UUID version,
variant, or wire encoding.

# Test Vectors

The reference implementation, golden vectors, and a 200,000-identifier
conformance run are in {{GENOID}}. A layout with an 8-tuple relation, a 16-bit
keyed tag, and 98 random bits has a capacity of 101 bits; the run verifies
200,000/200,000 identifiers, rejects 1,000/1,000 tampered identifiers, and
accepts 16/1,000,000 forgeries against a `2^-16` bound.

One fixed vector for the descriptor above, with key
`00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff`:

```
UUID  0192a900-0000-8000-8000-000000000000
fields a=0, b=1, tag=0x92a9
verify: true
flip byte 0 to 0x00: tag check fails
```

The vector is a valid instance (a=0, b=1 is in the relation); it is not a
generator output, because the random windows are zero. A verifier checks the
constraints and the tag, not the entropy of the random windows.

# References

Normative references are listed in the header. Informative reference {{GENOID}}
is the open reference implementation.

# Author

Padala Manohar Maharshi  
Vignan's Institute of Information Technology, Vishakhapatnam, India  
ORCID: 0009-0006-5807-4151  
Email: pmmaharshi@vignaniit.edu.in
