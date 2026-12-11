# Rust-exported statistical checks (2026-12-11)

## NIST SP 800-22 (alpha = 0.01)

Three layouts (dbkey, multitenant, eventsourcing), 10^7 random-field bits each,
exported by `genoid-export --layout-bits=<layout> --bits=10000000`.

- **123/123 PASS**
- archive: `results/nist-draws/draw-20261211T131057Z-123of123.json`
- raw battery output: `results/nist-sp800-22-results.json`

## PractRand 0.96

64 MB packed free-bit stream from the Rust exporter, `RNG_test stdin8 -tlmax 64MB`.

- **no anomalies in 95 test results**

## TestU01 1.2.3 SmallCrush

Rust-exported packed free-bit stream, stock SmallCrush.

- **15/15 PASS**

## dieharder

Not re-run (GSL is not installed on this host); the archived run remains
152/152 modal PASS, 0 WEAK/FAILED. See `results/dieharder-results.md`.
