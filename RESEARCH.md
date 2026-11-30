# NIST SP 800-22 run config: what counts as journal grade (ticket #63)

## Answer in one paragraph
This box currently runs a single-stream sanity check, not a journal-grade
NIST campaign: one ~10M-bit stream per layout through all 15 tests
(`src/scripts/export-structured.ts` default TARGET_BITS=10M;
`results/nist-sp800-22-results.json` holds 1 p-value/test/layout, 123 rows).
Journal grade per SP 800-22 Rev 1a Sec 4 is >=100 streams of >=1M bits each
per sample, reporting proportion-passing plus p-value uniformity, at fixed
block sizes, pinned library, alpha=0.01. Paper already hedges correctly
("sanity check only, not certification", five streams, withdrawn).

## This box today (primary sources)
- Export: `src/scripts/export-structured.ts`: TARGET_BITS default 10_000_000,
  one file per layout (`dist/struct-<name>.bits.txt`), random-field bits only
  via `uuidToRandomBits`. Multi-stream variant
  `src/scripts/export-multi-stream.ts`: default 1M bits x 10 streams.
- Battery: `src/scripts/nist-bridge.py::run_battery`: all 15 tests, alpha 0.01
  (p >= 0.01 PASS). Serial m=8 skipped by default (weekly-only marker row).
- Block sizes pinned in code: block_frequency m=128; non-overlapping B=000000001;
  overlapping m=9, block 1032; serial m=8; approx_entropy m=2.
- Library pins: `requirements.txt`: nist80022==0.2.0, numpy==2.5.2, scipy==1.18.1.
- Committed result: `results/nist-sp800-22-results.json`: alpha 0.01, 123 rows
  (3 layouts x ~41 rows), single p-value per test, no proportion/uniformity table.
  `results/statistics-evidence.json` marks nist-sp800-22 suite "external" with
  limitation "withdrawn and not sufficient evidence of cryptographic security".
- Paper `paper/paper.tex` \label{sec:nist}: "Sanity check only, not
  certification: SP 800-22 is withdrawn, five streams per layout (NIST prefers
  >=100). Full battery ran on all three layouts (10^7-bit exports)."

## Journal-grade config (SP 800-22 Rev 1a Sec 4 + CSRC review page)
- Streams x length: >=100 sequences, each >=1M bits (1M is the document's
  recommended default input size; Universal/LinearComplexity need long inputs,
  so keep the 10M-bit length and multiply streams, not shorten).
  Target: 100 x 10M bits per layout = 1G bits/layout, or minimum 100 x 1M bits
  if compute-bound. Report per-test: (a) proportion passing at alpha=0.01 with
  confidence interval, (b) chi-square uniformity of the 100 p-values.
- Block sizes to fix and report: m=128 (block frequency), B=000000001
  (non-overlap), m=9/block 1032 (overlap), m=8 (serial, run it, don't skip),
  m=2 (ApEn). Any deviation from these = new config, re-run.
- Library: pin and cite nist80022==0.2.0 + numpy/scipy versions; note it is a
  community port, not the NIST reference C code.
- Withdrawn status (no overclaim): SP 800-22 Rev 1a is under NIST Crypto
  Publication Review (CSRC "completed reviews / under review" pages list
  Reaffirm/Revise/Withdraw decisions). Safe sentence: "SP 800-22 Rev 1a
  statistical testing is reported as a legacy sanity check; the suite is dated
  and, per the evidence manifest, is not sufficient evidence of cryptographic
  security. Security rests on the OS CSPRNG; statistics only check for
  implementation bias." Never write "NIST-certified / validated / compliant".

## Cost note for this box
Current single 10M-bit battery is weekly-gated for a reason (slow FFT/spectral
+ serial). 100x that is a weekly/overnight job: reuse the pooled
ProcessPoolExecutor + shared-memory path in nist-bridge.py, run per-stream
batteries, aggregate proportions. In-house `stats.ts` stays the per-push gate.

## Sources
- src/scripts/nist-bridge.py (run_battery, block sizes, serial weekly-only)
- src/scripts/export-structured.ts, export-multi-stream.ts (stream counts/sizes)
- requirements.txt (nist80022/numpy/scipy pins)
- results/nist-sp800-22-results.json, results/statistics-evidence.json
- paper/paper.tex Sec NIST (label sec:nist)
- NIST SP 800-22 Rev 1a Sec 4 (sequence-count guidance); CSRC Crypto Publication
  Review Project pages (withdraw/review decision vocabulary).
