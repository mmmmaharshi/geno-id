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

- Integrity field: 32 or 64 bits (layout validation). The UUID format cannot
  hold a 256-bit MAC alongside useful data.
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
- Domain separation: `seal` has no explicit domain prefix, unlike the registry
  signature. The structured inputs differ in shape, but an explicit prefix is
  recommended before the format is frozen.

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

## Path: registry signatures

Construction:
`HMAC-SHA256(key, "genoid-registry-v1\\0" || layout_id || encoded_layout)`.

- Full 32-byte tag, verified in constant time.
- Domain-separated by the prefix.
- The signature authenticates the layout bytes, not freshness. Replaying an old
  but correctly signed layout is possible; the registry must decide whether a
  stored layout is current.
- No key identifier is in the message; one key per registry instance.

## Self-review findings

1. A 32-bit MAC field is too weak for production integrity. Prefer 64 bits,
   or the full out-of-band tag.
2. `mask` is unauthenticated and its derived nonce is best-effort. It is
   deprecated; use `mask_fresh`.
3. `seal` and `mask` rely on input-shape separation rather than explicit domain
   prefixes. Low risk, worth fixing before freezing the format.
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
