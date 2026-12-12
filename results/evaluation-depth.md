# Evaluation depth

Two larger runs, both reproducible on one host.

## 500K-row workload planning

```bash
cargo run -q --release -p genoid-export -- \
  --paper-harness=workload --rows=500000 --trials=5 --lookups=1000 \
  --out=results/workload-planning-500k.json
```

Result:

| Metric | Planned | Hand order | Ratio |
|---|---:|---:|---:|
| Insert | 139,802 rows/s | 135,333 rows/s | 1.03x |
| Lookup mean | 1,930 us | 9,919 us | 5.14x |
| Lookup 95% CI | 1,901–1,960 us | 8,511–11,326 us | disjoint |

The trace is synthetic and seeded; this is a prefix-scan effect, not a planner
change. Across archived runs the planned/hand ratio ranges from 4.2x to 5.1x;
the direction is stable, the absolute ratio is not.

## 200K-row SQLite composite

```bash
cargo run -q --release -p genoid-export -- \
  --paper-harness=composite --rows=200000 --trials=10 --lookups=200 \
  --out=results/db-sqlite-composite-200k.json
```

| Arm | Bytes/row | Page count | Insert rows/s | Integrity |
|---|---:|---:|---:|---|
| Embedded v8 | 27.59 | 1,347 | 1,558,216 | ok |
| Composite | 29.00 | 1,416 | 1,064,274 | ok |
| Composite indexed | 54.58 | 2,665 | 724,145 | ok |
| Expression index | 53.74 | 2,624 | 743,244 | ok |
| Concatenated | 52.57 | 2,567 | 1,482,067 | ok |

Embedding costs 1.05x the composite storage and 1.46x fewer inserts, while
avoiding the second index for identifier-only lookup.

## Limits

- One host, one SQLite build.
- Synthetic seeded trace, not production traffic.
- No cross-node dispatch or replication.
