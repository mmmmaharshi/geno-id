# genoid-theory

Standalone research prototype for the paper's relational/derived constraint
extension and the constraint-graph sampler. It is not part of the Cargo
workspace.

```sh
cargo run --release --bin genoid-theory
cargo run --release --bin graph
```

- `results/genoid-theory.json`: 200k identifiers with an 8-tuple relation and
  a 16-bit keyed tag; checksum verification, tamper rejection, forgery bound.
- `results/genoid-graph.json`: exact path/cycle sampling against the
  enumerated distribution, and the dense rejection baseline.

The paper's Formal Analysis (Section 5.3) states the theorem and the measured
result; the artifact map and `results/artifact-manifest.json` map the claims to
these files.
