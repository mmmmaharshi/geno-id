# Keyed-path threat model

Status: **self-review, not an independent audit.** The external review is still
needed and can only be commissioned by the project owner.

## Assets

1. Unpredictability of generated identifiers.
2. Integrity and authenticity of identifiers for a key holder.
3. Confidentiality of encrypted fields.
4. Key material and key-derived state.
5. Authenticity of layout declarations stored in the registry.

## Adversary

In scope:

- Can read, modify, replay, reorder or truncate stored identifiers.
- Can request many sealed or masked identifiers under a chosen layout.
- Can observe wall-clock timing of verification.
- Knows every public algorithm and format.

Out of scope:

- Physical side channels, fault injection, power analysis.
- A compromised OS CSPRNG or a stolen key.
- Memory disclosure by the host OS or a debugger.
- Malicious compiler or hardware.

## Trust assumptions

- `getrandom` provides a correct OS CSPRNG on every production path.
- The 32-byte key is secret, uniformly random and never reused across
  unrelated purposes.
- A caller of the nonce-carrying mask stores the nonce and never reuses it
  under the same key.
- HMAC-SHA256 is a pseudorandom function.
- `SeededRng` is test and benchmark only; `gen_math_random` is an explicitly
  insecure ablation.

## Path: seal / verify

Construction: `HMAC-SHA256(key, layout_id || uuid_with_mac_field_zeroed)`.

- Integrity field: 32 bits in every valid layout (layout validation also
  accepts 64, but no contiguous 64-bit field can fit). `seal` and `verify` are
  deprecated for this reason; the UUID format cannot hold a 256-bit MAC
  alongside useful data.
- Forgery bound per attempt is about `2^-32` for a 32-bit field and `2^-64`
  for a 64-bit field.
- `verify` compares the full field in constant time and returns `false` for a
  wrong key or any tamper.
- `seal_tag` / `verify_tag` return and check the full 256-bit tag for callers
  that can store it beside the identifier.
- Replay: a valid sealed identifier stays valid. There is no freshness or
  counter in the tag. Callers that need freshness must include it in a field or
  in the out-of-band tag context.
- Key lifetime: the key is borrowed from the caller. The library does not own,
  lock or wipe the caller's copy. HMAC and digest state are wiped through the
  `sha2` zeroize feature.
- Domain separation: `seal` uses `genoid-seal-v2\0` and the nonce mask uses
  `genoid-mask-v2\0`. `verify` and `verify_tag` accept only v2. The unprefixed
  legacy tag is checked only by the explicit `verify_legacy` and
  `verify_tag_legacy` APIs, so the default forgery probability is `2^-32` for a
  32-bit field (not the doubled `2^-31`).
- Field width: a contiguous 64-bit MAC cannot fit in a v8 UUID. The free runs
  are 48, 12 and 62 bits around the forced version/variant bits, so 62 is the
  structural maximum and 32 is the practical one.

## Path: mask / unmask

Construction: XOR with keystream blocks
`HMAC-SHA256(key, layout_id || nonce || field_name || block_index_be)`.

- `mask_fresh` draws a 128-bit OS nonce, returns it with the ciphertext, and is
  the safe default.
- `mask` (deprecated) derives the nonce from the identifier with encrypted
  fields zeroed. Two identifiers that agree outside the encrypted fields share
  a keystream. That is a two-time-pad leak of plaintext XOR.
- The mask is unauthenticated and malleable. A bit flip flips the same
  plaintext bit. It must be paired with `seal` / `verify` or replaced by an
  authenticated construction.
- A wrong nonce produces garbage, not an error.
- Nonce reuse under one key leaks plaintext relationships.
- The mask is an involution: `mask_with_nonce(mask_with_nonce(x)) == x`.

## Path: relational policy

A sealed relational ID authenticates its relation set. The tag covers a
canonical digest of the relations (names, field lists and sorted tuples) as
authenticated context under `genoid-seal-v3\0`. Verifying with a relaxed or
different relation set fails, even when the ID satisfies the relaxed tuples.
`verify_relational_sealed_legacy` checks only the base tag and exists for old
data.

## Path: registry signatures

Construction:
`HMAC-SHA256(key, "genoid-registry-v1\\0" || layout_id || encoded_layout)`.

- Full 32-byte tag, verified in constant time.
- The whole persisted registry state (magic, version, count and every record)
  carries a keyed MAC that is checked before parsing. An existing zero-byte
  registry file is a load error, not a fresh registry.
- Domain-separated by the prefix.
- The signature authenticates the layout bytes, not freshness. Replaying an old
  but correctly authenticated registry state is still possible; rollback
  protection needs an external monotonic anchor.
- No key identifier is in the message; one key per registry instance.

## Self-review findings

1. A 32-bit MAC field is too weak for production integrity, and a 64-bit
   contiguous field is structurally impossible in a v8 UUID. Use the full
   out-of-band tag (`seal_tag` / `verify_tag`).
2. `mask` is unauthenticated and its derived nonce is best-effort. It is
   deprecated; use `mask_fresh`.
3. Domain separation is now explicit for v2 seal and nonce mask. The legacy
   unprefixed paths remain for compatibility and should be retired.
4. Key zeroization is the caller's responsibility for the caller's key. The
   library wipes its derived state.
5. `gen_math_random` must never be used in production; it is an ablation.

## External audit scope (needs the project owner)

Suggested scope for an independent review:

- `crates/genoid/src/secure.rs` and the sealed relational path.
- Registry encoding, persistence and signature verification.
- Wasm key and nonce conversion in the bridge.
- Zeroization under compiler optimization.
- Nonce, truncation and key-lifetime assumptions above.

Deliverable: a written report with severity-ranked findings. I cannot
commission, pay for or perform that independent review.
