# Dream big: GenoID on the extreme low-end MCU class

**Next action:** run `sh embedded/pic10f200/run.sh` from the repo root. It assembles the PIC10F200 firmware, runs the instruction-level simulator, and checks the layout, entropy, and statistical properties.

Integrated on `main` (commit `a15bd4d`, merged from branch `dream/pic10f200`).

## 1. End-state and preregistered pass line

**Goal beyond the goal:** make GenoID's declarative structured-ID model run on the extreme low-end MCU class -- an 8-bit core with at most 16 bytes of GPR RAM, at most 256 twelve-bit program words, and no entropy hardware -- which is less RAM and flash than any published RFC 9562 UUID library, and make the fit reproducible and checkable. The PIC10F200 is the concrete representative and verification target, not the only device the method is meant for.

**Preregistered pass line (fixed before implementation):**
1. A valid GenoID v8 layout compiles/assembles to PIC10F200 firmware with zero `gpasm` errors.
2. Firmware uses at most 255 of 256 twelve-bit program words, leaves the 0x00FF oscillator calibration word untouched, and uses at most 16 GPR bytes.
3. Simulated GPIO output emits 16-byte RFC 9562 v8 UUIDs: version nibble 8, variant 10, allowed shard in 1..5, monotonic 16-bit counter.
4. At least 1,000 simulated identifiers match a bit-exact reference model.
5. Exact entropy-optimal draw: `H <= E < H + 2` bits per identifier, with measured mean within 0.05 bits of the closed form.
6. A 200,000-ID statistical run has zero layout violations and zero duplicates; shard uniformity passes chi-square.
7. Resource and cycle claims are reported from measured runs, not estimates.

**Pre-mortem (if the claim failed):** code > 384 bytes, RAM > 16 bytes, 2-level stack overflow, no hardware multiply/divide, WDT reset, output bit-order error, FDR state bug, counter rollover bug, or a false security claim for an MCU with no CSPRNG. Each risk is addressed or explicitly scoped below.

## 2. Ground: facts, baselines, and neighbor scan

### Measured PIC10F200 limits

Microchip PIC10F200 datasheet and product page (DS40001239F, 2014-09-12; accessed 2026-12-18):
- 16 bytes SRAM (register file user GPRs 0x10..0x1F).
- 256 x 12-bit flash words = 384 bytes; 0x00FF holds the oscillator calibration literal.
- 4 MHz internal oscillator, 1 us instruction cycle (1 MIPS).
- 33 single-word instructions, 2-level hardware stack.
- 3 bidirectional I/O pins plus 1 input-only pin; TMR0 only. No ADC, no comparator, no EEPROM, no UART, no hardware multiply/divide.
- Source: https://ww1.microchip.com/downloads/aemDocuments/documents/OTH/ProductDocuments/DataSheets/40001239F.pdf and https://www.microchip.com/en-us/product/pic10f200.

### Existing SOTA baseline

- **bkwoka/UUIDv7** (embedded RFC 9562 v7/v4 generator): README reports AVR ~1.5 KB flash, ~88 B RAM, ~60 us per UUID (ESP32/RP2040 ~68 B RAM). It cannot fit PIC10F200: flash is 4.0x the 384-byte budget and RAM is 5.5x the 16-byte budget. Source: https://github.com/bkwoka/UUIDv7, accessed 2026-12-18.
- **Rosten 8bit_rng**: 32-bit state xorshift in PIC12F675 assembly (4 bytes state, PRNG only, no DECLARATIVE layout, constraints, or UUID codec). Source: https://github.com/edrosten/8bit_rng, accessed 2026-12-18.
- **GenoID main tree**: full Rust library with 232 Lean theorems and exact FDR/joint sampling, plus arbitrary layout validation and relations; it is a host/server library, not a 16-byte-RAM target.

**Local baseline by run:** no PIC10F200 firmware existed before this work; the local baseline is the native GenoID Rust library and the AVR UUIDv7 comparator above. The proof artifact was created in branch `dream/pic10f200` and merged into `main`.

### Reference class forecast

Embedded UUID libraries in this class need roughly 1--2 KB flash and 68--125 B RAM. The PIC10F200 budget is ~4x less flash and ~5x less RAM than the smallest published embedded UUID generator. The forecast was a low probability of fitting a full UUID generator without streaming and layout specialization. The resulting 206-word / 16-byte implementation breaks that baseline by changing the representation (stream, do not buffer) rather than shrinking the same design.

### Neighbor scan (methods from adjacent fields)

1. **Tiny PRNG design for 8-bit MCUs** (filterpaper notes, JSF8 32-bit state; accessed 2026-12-18, https://filterpaper.github.io/prng.html; IoT PRNG guideline arXiv:2007.11839v3). Carries over: 4-byte state, byte-wise add/sub/xor/rotate, no multiply. Breaks: JSF8 is a non-cryptographic PRNG, not a CSPRNG; it fails PractRand around 512 MB per the same source. Term returned: JSF8.
2. **SRAM-startup and hardware entropy harvesting** (Erhard-Rng, arXiv:1903.09365v3, accessed 2026-12-18, https://arxiv.org/html/1903.09365v2). Carries over: the idea that a device without an entropy API must account for an external/startup seed. Breaks: harvesting and conditioning entropy needs RAM/flash we do not have, and the PIC10F200 has no comparator/ADC. Term returned: seed assumption.
3. **Entropy-optimal exact sampling** (Knuth-Yao; GenoID Fast Dice Roller / bit reservoir; Saad et al., POPL 2020, https://www.cs.cmu.edu/~fsaad/assets/papers/2020-SaadEtAl-POPL.pdf). Carries over: 8-bit state (`v < 5`, `c < 5`) for an exact 5-way draw from the shared bitstream; expected `E(5) = 3.6` bits. Breaks: no 128-bit buffer; filler bits are streamed directly. Term returned: Fast Dice Roller with shared bit reservoir.

### Causal DAG and confounders

Layout specification -> required domain size (`5 * 2^102` values; H = 104.32 bits) -> draw algorithm (FDR + direct filler stream) -> output bits. Resource limits (16 B GPR, 256 words) constrain whether buffering is possible; streaming removes the 16-byte UUID buffer. Confounders: fixed PRNG seed, counting semantics (counter is state, conditional on fixed state), and host-side simulation rather than physical silicon.

## 3. Escalate

- **Incremental baseline:** buffering a 16-byte UUID uses all 16 GPR bytes and leaves no state or loop variables; the full Rust core plus validator/relations/SHA cannot fit.
- **Absolute bar:** fit the exact device limits AND satisfy every declared layout constraint AND keep expected random bits in `[H, H+2)` AND pass a bit-exact simulator check. No lax "approximately fits" claim.
- **Lever:** prove each invariant and sweep the cases: assemble size, RAM usage, exact layout constraints, FDR entropy bound, 200k distribution.
- **Stretch target:** a host compiler emitting only the needed decode code per layout under 384 B. Built for the supported PIC10F200 profile (`compile.py`, alternate accepted at 206/256 words, unsupported rejected with reasons); emitted output is a valid GenoID declarative layout (`layout.json`).
- **Method named:** Fast Dice Roller / Knuth-Yao entropy-optimal sampling over a shared bit reservoir, with JSF8 byte generation and a streaming bit-serial output protocol.

## 4. Invariants and hard limits

1. No more than 16 GPR bytes and 255 usable program words; do not touch the 0x00FF calibration word.
2. Output must be a valid RFC 9562 v8 layout from `layout.json`; version 8, variant 10, allowed shard 1..5, counter increments mod 2^16.
3. Conditional on fixed counter and ideal independent random bytes, the output is exactly uniform on the admissible set (`5 * 2^102` values per counter state).
4. Expected random-bit cost is `102 + E(5) = 105.6` bits, with `H = 104.3219` and gap 1.278 < 2.
5. Boot seed protocol must accept a 32-bit seed from GP2/GP3, reject the all-zero state, and work with different host clock timings.
6. Honest security scope: PIC10F200 has no CSPRNG, ADC, comparator, or nonvolatile state. The prototype uses a fixed JSF8 seed for reproducibility; production must supply and protect a seed and may not claim GenoID's CSPRNG axiom on this device.
6. Work in the repository branch; never push or publish without confirmation.

## 5. Attack: three competing paths (no shared context)

| Path | Idea | Scores (count, variety, novelty, detail) | Falsifier / result |
|---|---|---|---|
| 1. Reverse the buffer belief | Keep a 16-byte UUID buffer and shrink the Rust/algo core | 3, 2, 3, 3 | 16-byte buffer alone consumes 16/16 GPR; no RAM for loop state, PRNG, or FDR. Killed by resource arithmetic. |
| 2. Cross-domain rebuild | Stream bytes to pins; JSF8 byte PRNG; bytewise + FDR bit reservoir; no multiply/divide; layout-specialized firmware | 5, 5, 5, 5 | Passes gpasm, simulator, layout, entropy, and 200k checks. Selected. |
| 3. Lateral entropy-only | External/GP3 entropy pin or counter-only generator; no PRNG | 4, 3, 4, 2 | No ADC/comparator; sampling an asynchronous pin without conditioning is not a reliable uniform bit source; a counter-only layout loses 102 filler bits and fails the declaration. Killed; reservoir/seed caveat kept. |

**Local-optimum trap:** optimizing the same buffered Rust algorithm or mimicking a 1.5 KB AVR library. The design change is streaming the UUID directly and specializing the firmware to one validated declarative layout.

## 6. Decide

**Recommended path:** Path 2, GenoID-PIC profile. Build direct: one declarative v8 layout, generated/assembled PIC10F200 firmware under hard limits, exact FDR + streaming, verified by instance simulator and reference model.

### Baseline by run vs change by run

| Metric | bkwoka UUIDv7 on AVR (external baseline) | GenoID-PIC on PIC10F200 (this run) |
|---|---:|---:|
| Flash | ~1.5 KB | 206 words = 309 bytes of 12-bit words (80.5% of 384 B) |
| RAM | ~88 B | 16 of 16 GPR bytes (no byte free) |
| Fits PIC10F200 | No (4x flash, 5.5x RAM) | Yes |
| Layout constraints | fixed v7/v4, no declarative fields | valid GenoID v8, shard 1..5, counter, 102 filler bits |
| Per-ID random cost | RNG-dependent | 105.6049 bits measured; E=105.6, H=104.3219, gap 1.278 |
| Latency on target | ~60 us on 16 MHz AVR (not on target) | 1064 cycles mean = 1.06 ms at 1 MIPS = 940 UUID/s (was 3741 cycles, 267 UUID/s) |
| Security | platform RNG; not inherently crypto | fixed JSF8 seed for test; non-cryptographic; seed/security not met on PIC10F200 |

Cycle budget over 1000 simulated IDs: min 1045, max 1277, mean 1063.95 cycles. That is ~1.06 ms per UUID at the PIC10F200 1 us instruction cycle, 940 UUID/s. The same simulator measured 3741.37 cycles (267 UUID/s) before six changes: full 8-bit random fields take a PRNG byte directly instead of looping through the shared bit reservoir, the 128-bit serializer is unrolled, the 16-byte dispatch is unrolled in layout order, each serializer bit is written with one port write (a constant shifted through carry) instead of separate data and clock writes, the JSF8 round writes its new state word directly with no carry branch and no final W shuffle, and a random byte calls the PRNG in place instead of through an extra helper call. The speedup is 3.52x. Compact forms remain available for layouts that do not fit: 183 words with looped serializer and dispatch. It is still not a throughput win over a 16 MHz AVR (0.056x), so only the footprint and device-reach claim is made.

### Cycle breakdown and same-device floor

Measured on the checked-in firmware with the instruction-level simulator (100 IDs after boot):

| Region | Cycles/ID | Share |
|---|---:|---:|
| Serializer (`OUTPUT`) | 560 | 48% |
| JSF8 PRNG | 264 | 23% |
| Layout dispatch / mapping | 88 | 8% |
| FDR + shared reservoir | 150 | 13% |
| Other | 100 | 9% |

The serializer is 4 cycles per bit (two rotates, one port write, one clock clear), and the PRNG is one 32-bit JSF8 round per byte. Together they are 824 cycles, which is the floor for emitting 128 bits and drawing 105.6 entropy bits on this device with this protocol. The full frame is 1064 cycles, a 1.29x overhead over that floor for exact layout constraints and FDR.

### Protocol options evaluated

Per two output bits, the current free-running serializer costs 8 cycles: two rotates, one port write and one clock clear, twice.

- **Host-clocked 2-bit parallel (data on GP0/GP1, host clock on GP2):** the device saves the two clock writes but must poll the host clock, and still pays two rotates plus a write to place two bits. Budget: 2 rotates + 1-2 mapping ops + 1 write + 3-cycle poll = 7-9 cycles per two bits. No device-cycle gain, and wall time becomes host-clock-bound.
- **Two data pins with a device clock on GP2:** collecting two carry bits needs two extra rotates into a shadow register, then a write and a clock pulse: 8 cycles per two bits. No gain.
- **Faster PRNG (e.g. a 32-bit LFSR):** about 10 cycles/byte instead of 21, but it is linear and much weaker statistically. Not an honest SOTA win.
- **Entropy source:** GP2/GP3 can accept an external clock, but a stable external clock carries no entropy, and the device has no ADC or comparator to measure jitter.

Conclusion: none of these reduces the device-bound cycle count. Speed and security SOTA are not attainable on this device without changing the device class or overstating the result.

No published RFC 9562 UUID library runs on this device class, so there is no same-device SOTA to time against; the floor above is the only fair same-device baseline. Against the AVR baseline the profile is still 0.056x the speed, and no cryptographic-strength claim is made.

### Acceptance criteria and evidence

| Criterion | Result | Evidence |
|---|---|---|
| `gpasm` clean | 0 errors | `genoid_pic10f200.asm`, command below |
| Program memory | 206/256 words, 309/384 B; 0x00FF untouched | `analysis.json` / `sim-result.json` |
| GPR memory | 16/16 bytes | `sim-result.json` `gpr_bytes_used: 16` |
| Boot seeding | 5 seeds distinct, timing-independent, zero fallback | `seed-result.json` |
| Independent full-system emulator | gpsim drives GP2/GP3 seed, captures GP0/GP1 for 2 IDs across 2 seeds; exact reference match | `gpsim-full-result.json` |
| Independent core state | gpsim RAM 0x10..0x1F equals own simulator | `gpsim-result.json` |
| Layout valid | `validate_layout` passes, layout_id `35943b499d66c339f086f24ddd597582` | `analyze.py`, `analysis.json` |
| Emulator vs reference | 1000/1000 exact matches | `sim-result.json` `exact_match_reference: true` |
| Version/variant/constraints | 0 violations in 200,000 IDs | `analysis.json` |
| Counter monotonic | 0 step violations | `analysis.json` |
| Unique IDs | 200,000/200,000, 0 duplicates | `analysis.json` |
| Shard balance | chi2=1.92185, df=4 | `analysis.json` |
| Entropy optimality | E=105.6000, measured=105.604945, gap=1.278 < 2 | `analysis.json` |
| Cycle reduction | 3741.37 -> 1063.95 cycles/ID (3.52x) | `cycle-baseline.json`, `sim-result.json`, `sota-benchmark.json` |
| Host compiler | 13 geometries, 203..252 words; field positions and 1..16 allowed-set sizes vary; unrolled serializer and dispatch kept only when they fit, compact otherwise; unsupported rejected | `compiler-result.json` |
| SOTA/threat model | explicit footprint comparison and scope, no false security/speed claim | `sota-benchmark.json` |

### Confidence

- Resource fit and layout correctness: **high** (assembled binary and measured program words/GPR map).
- Simulation match and exact FDR distribution: **high** on 1,000-instruction-level IDs and 200,000 reference IDs; **medium** on physical silicon because no hardware was run, and simulator cycle counts use standard instruction timing.
- Security/CSPRNG claim: **not claimed**. PIC10F200 has no entropy hardware; fixed seed repeats across power cycles. Production needs an external seed and threat model.
- Superseding SOTA: **high for footprint/device feasibility** (no published UUID library fits PIC10F200; this one does), **not claimed for speed or cryptographic strength**.

### Run log proof

```sh
# in repo root
GPASM=/tmp/gputils-root/usr/bin/gpasm \
GPUTILS_INCLUDE=/tmp/gputils-common/usr/share/gputils/header \
sh embedded/pic10f200/run.sh
```

Observed results:
- `gpasm`: 206 program words used, 50 free, 0 errors, 1 processor warning (header line).
- `sim.py --ids 1000`: `exact_match_reference: true`, `gpr_bytes_used: 16`, `cycle mean 1063.95` (baseline 3741.37, 3.52x).
- `analyze.py`: `layout_valid: true`, `layout_id: 35943b499d66c339f086f24ddd597582`, 200,000 unique IDs, 0 bad fields, `measured_bits_per_id 105.604945`, `within_h_plus_2: true`.

**Independent full-system run:** `gpsim_full.py` executes the checked-in firmware end-to-end: it drives the 32-bit MSB-first seed on GP2/GP3 with stimulus nodes, logs GPIO writes, captures 128-bit frames from GP0/GP1 for two seeds, and matches the bit-exact reference. gpsim is used for functional agreement only; cycle counts come from the instruction-level simulator, because gpsim's register-write log does not carry a reliable cycle stamp for every write.

**Device-class statement:** the contribution is the method and its fit on the extreme low-end class (8-bit core, <=16 B RAM, <=256 words, no entropy hardware). The PIC10F200 is the most constrained representative used to prove the fit; the same streaming, shared-reservoir FDR and layout-specialized dispatch idea applies to comparable devices, while the checked-in firmware is PIC10F200 assembly.

**Hard limit statement:** full GenoID with arbitrary declarative validation, relations, keyed tags, and a CSPRNG cannot run within 16 B RAM / 384 B flash / no entropy hardware on PIC10F200; that ceiling is stated rather than hidden. The GenoID-PIC profile reaches the achievable exact-layout, entropy-optimal, device-fit target and supersedes the prior state of the art on footprint and target-device reach. Physical silicon benchmarking remains blocked without hardware access.
