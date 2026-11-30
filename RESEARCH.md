# Reporting rule for multiple testing (issue #68)

Question: what reporting rule ships — Holm scope, pass thresholds, withdrawn-NIST wording, external vs measured labels?

## Answer (one paragraph)
Holm-Bonferroni at family-wise \u03b1=0.05 applies ONLY to the in-house measured suite (monobit + runs + per-position chi-square p-values computed here); external suites (NIST SP 800-22, dieharder) carry no p-values in statistics-evidence.json so multipleTesting=null and no Holm is computed over them. Throughput has its own SEPARATE Holm family (all welchP in all-results.json, m=126, 113/126 significant). Pass = zero Holm rejections in-house; the manuscript's p\u22650.01 language describes the archived 123-value NIST battery (41/layout \u00d73), not the Holm gate. NIST is always reported with the pinned withdrawn-not-sufficient wording, as sanity-check only.

## 1. Holm scope
- In-house only: stats-evidence.ts builds batteryPValues(structured) = monobit + runs (if not skipped) + one chi-square p per active byte position; buildSuiteEvidence() calls holmBonferroni() iff pValues.length>0 (src/scripts/stats-evidence-core.ts). Current artifact: 9 entries (monobit, runs, chi-square-byte-7/10/11/12/13/14/15), all reject=false (results/statistics-evidence.json \u2192 suites[0].multipleTesting, method holm-bonferroni, alpha 0.05, rejected []).
- External suites excluded by construction: classifyExternalSuite() returns pValues=[] always (status external or unavailable), so buildSuiteEvidence leaves multipleTesting=null (statistics-evidence.json: nist-sp800-22, dieharder, practrand, testu01 all multipleTesting null).
- Separate throughput family: src/scripts/throughput-holm.ts walks ALL welchP in results/all-results.json (m=126) with its own Holm-Bonferroni (alpha 0.05, sigHolm005 = holmP<0.05); artifact results/throughput-holm.json; manifest sec_throughput_holm claims 113/126 significant. Paper cites it in Table paired caption (Holm over 126 comparisons) and Threats to Validity — NOT mixed with the in-house battery.

## 2. Pass thresholds
- In-house Holm gate: alpha=0.05 default (holmBonferroni(entries, alpha=0.05); stats-evidence.ts passes no alpha so default holds). Per-rank threshold alpha/(m-rank), adjusted p = min(1, p*(m-rank)) with running-max. Pass = rejected[] empty; the generator script exits 1 (STATISTICS EVIDENCE FAILED) if any suite has rejections.
- Manuscript NIST battery wording (different gate): paper \u00a75.4 + artifact-map sec_nist claim \u201call 123 p-values satisfy p \u2265 0.01 (41/layout \u00d7 3)\u201d — a per-value 0.01 floor over the archived results/nist-sp800-22-results.json, with \u201cType-I noise\u201d and the Spectral-repeat follow-up (2/5 \u2192 1/30, 0/30, 1/30 at 10^6 bits) in the Appendix. Do not conflate the 0.01 floor with the 0.05 Holm alpha.
- Throughput: sigHolm005 = running Holm-adjusted p < 0.05.

## 3. Withdrawn-NIST wording (ship verbatim)
- Pinned limitation in src/scripts/stats-evidence.ts: \u201cSP 800-22 is withdrawn and is not sufficient evidence of cryptographic security\u201d \u2192 statistics-evidence.json suites[nist-sp800-22].limitations[0].
- Paper \u00a75.4: \u201cSanity check only, not certification: SP~800-22 is withdrawn, five streams per layout (NIST prefers \u2265100).\u201d Threats to Validity: \u201cNIST PASS is necessary, not sufficient, for security.\u201d In-house limitations likewise ship: \u201cmonobit, runs, per-position chi-square, and correlation only\u201d + \u201cdoes not test computational unpredictability.\u201d

## 4. External vs measured vs unavailable labels
- Logic (classifyExternalSuite + buildSuiteEvidence, stats-evidence-core.ts): measured = ran here AND sampleBits>0 AND pValues non-empty (only in-house; enforced by throw otherwise). external = archived artifact file exists on disk \u2192 source = repo-relative label (nist-sp800-22 \u2192 results/nist-sp800-22-results.json; dieharder \u2192 results/dieharder-results.md), sampleBits null, pValues [], multipleTesting null + pinned limitation. unavailable = no artifact (practrand \u2192 results/statistics/practrand.txt; testu01 \u2192 results/statistics/testu01.txt) \u2192 source = runner script, limitation appends \u201c<tool> is not installed; install it and rerun to convert this to measured\u201d.
- Manifest mirror: results/artifact-manifest.json sec_statistics points at results/statistics-evidence.json (command bun run stats:evidence); sec_nist/sec_dieharder point at the archived external artifacts.

## Sources
- results/statistics-evidence.json (suites[0] Holm entries; external suites multipleTesting null; limitations)
- src/scripts/stats-evidence-core.ts (holmBonferroni, buildSuiteEvidence, classifyExternalSuite, SAMPLE_DEFINITIONS)
- src/scripts/stats-evidence.ts (batteryPValues scope, pinned withdrawn wording, default alpha, exit-1-on-rejection)
- src/scripts/throughput-holm.ts + results/throughput-holm.json (separate 126-comparison family)
- paper/paper.tex \u00a75.4, Table paired caption, Threats, Appendix (sanity-check-only framing, 123-value p\u22650.01 claim, 113/126 line)
- results/artifact-manifest.json (sec_statistics, sec_nist, sec_throughput_holm entries)
