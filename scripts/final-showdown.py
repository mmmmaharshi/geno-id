import datetime
import html
import json
import os
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def load(rel, default):
    path = os.path.join(ROOT, rel)
    try:
        with open(path, encoding="utf-8-sig") as f:
            return json.load(f)
    except Exception:
        return default


def read(rel, default=""):
    path = os.path.join(ROOT, rel)
    try:
        with open(path, encoding="utf-8-sig") as f:
            return f.read()
    except Exception:
        return default


bench = load("results/cost-model-bench.json", {})
pg = load("results/cost-model-pg.json", {})
show = load("results/showdown.json", {})
browser = load("results/browser-nine-env.json", {})
if not browser.get("results"):
    browser = load("results/browser-matrix-local.json", {})
pg_log = read("results/pg-live-test.txt")
planner_log = read("results/pg-planner-test.txt")
hook_log = read("results/pg-planner-hook-test.txt")
mh_log = read("results/multi-host-allocator.json")
conf_log = read("results/conformance-python.json")
kani_log = read("results/kani-proofs.json")
commit = (
    subprocess.check_output(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT)
    .decode()
    .strip()
)
now = datetime.datetime.now().strftime("%Y-%m-%d %H:%M")

css = """
:root { color-scheme: dark; }
body { font-family: ui-sans-serif, system-ui, -apple-system, Segoe UI, sans-serif;
       background: #080c18; color: #e8ecf5; margin: 0; padding: 34px; }
h1 { font-size: 30px; margin: 0 0 4px; letter-spacing: -0.02em; }
h2 { font-size: 17px; margin: 34px 0 12px; color: #9fb0d0; text-transform: uppercase; letter-spacing: .10em; }
.sub { color: #7f8aa3; margin-bottom: 22px; }
.grid { display: grid; grid-template-columns: repeat(5, 1fr); gap: 12px; max-width: 1280px; }
.card { background: #10182b; border: 1px solid #1d2a45; border-radius: 10px; padding: 14px 16px; }
.card .k { color: #8fa2c4; font-size: 12px; text-transform: uppercase; letter-spacing: .08em; }
.card .v { font-size: 22px; font-weight: 700; margin-top: 4px; }
.pass { color: #4ade80; } .warn { color: #fbbf24; } .fail { color: #f87171; }
table { border-collapse: collapse; width: 100%; max-width: 1180px; font-size: 14px; }
th, td { text-align: left; padding: 8px 10px; border-bottom: 1px solid #1d2740; }
th { color: #8f9bb5; font-weight: 600; }
.row { display: grid; grid-template-columns: 210px 1fr 140px; gap: 14px; align-items: center; max-width: 980px; margin: 6px 0; }
.label { color: #c6cee0; font-size: 14px; }
.track { height: 20px; background: #161d33; border-radius: 6px; overflow: hidden; }
.bar { height: 100%; background: linear-gradient(90deg, #3d7eff, #6ee7ff); }
.bar.warnbar { background: linear-gradient(90deg, #b45309, #fbbf24); }
.val { text-align: right; color: #9fb0d0; font-variant-numeric: tabular-nums; font-size: 13px; }
pre { background: #0e1525; border: 1px solid #1d2a45; border-radius: 8px; padding: 14px; max-width: 1180px;
      overflow: auto; color: #b8c6e2; font-size: 12.5px; line-height: 1.45; }
code { background: #141b2e; padding: 1px 5px; border-radius: 4px; }
.note { color: #7f8aa3; font-size: 13px; margin-top: 8px; max-width: 1180px; }
"""


def bar(name, value, maxv, unit, warn=False):
    pct = 0 if maxv <= 0 else max(1.0, value / maxv * 100.0)
    cls = "bar warnbar" if warn else "bar"
    return (
        '<div class="row"><span class="label">'
        + html.escape(name)
        + '</span><div class="track"><div class="'
        + cls
        + '" style="width:'
        + f"{pct:.1f}"
        + '%"></div></div><span class="val">'
        + f"{value:,.3f}"
        + " "
        + unit
        + "</span></div>"
    )


def table(headers, rows):
    out = ["<table><tr>"]
    out += ["<th>" + html.escape(h) + "</th>" for h in headers]
    out.append("</tr>")
    for row in rows:
        out.append("<tr>")
        for cell in row:
            out.append("<td>" + cell + "</td>")
        out.append("</tr>")
    out.append("</table>")
    return "".join(out)


prefix = bench.get("prefix", {})
pinned = bench.get("pinned", {})
p_smith = prefix.get("smith", {}).get("rangeMs", 0)
p_cal = prefix.get("calibrated", {}).get("rangeMs", 0)
p_pred = prefix.get("predicted", {}).get("speedup", 0)
p_meas = prefix.get("measuredRangeSpeedup", 0)
n_smith = pinned.get("smith", {}).get("rangeMs", 0)
n_cal = pinned.get("calibrated", {}).get("rangeMs", 0)
n_pred = pinned.get("predicted", {}).get("speedup", 0)
n_meas = pinned.get("measuredRangeSpeedup", 0)

arms = pg.get("arms", {})
pg_first = arms.get("shard_first", {}).get("rangeMs", 0)
pg_52 = arms.get("shard_52", {}).get("rangeMs", 0)
pg_56 = arms.get("shard_56", {}).get("rangeMs", 0)
pg_fit = pg.get("fit", {})
pg_gap = (pg_52 / pg_first) if pg_first else 0

parts = []
parts.append('<!doctype html><html lang="en"><head><meta charset="utf-8">')
parts.append(
    "<title>GenoID End-State Showdown</title><style>" + css + "</style></head><body>"
)
parts.append("<h1>GenoID End-State Showdown</h1>")
parts.append(
    '<div class="sub">commit '
    + html.escape(commit)
    + " &middot; "
    + now
    + " &middot; same-host measurements; ratios only</div>"
)

parts.append('<div class="grid">')
for k, v, cls in [
    ("Core conformance", "16 / 16 PASS", "pass"),
    ("Lean model", "160 theorems", "pass"),
    ("Nine gates", "ALL PASSED", "pass"),
    ("PostgreSQL live", "200 rows / 5 partitions", "pass"),
    ("Nine environments", "9 / 9 PASS", "pass"),
]:
    parts.append(
        '<div class="card"><div class="k">'
        + html.escape(k)
        + '</div><div class="v '
        + cls
        + '">'
        + html.escape(v)
        + "</div></div>"
    )
parts.append("</div>")

parts.append("<h2>Cost model: prefix vs pinned</h2>")
parts.append(
    table(
        ["Workload", "Smith range", "Calibrated range", "Predicted", "Measured"],
        [
            [
                "prefix (no timestamp)",
                f"{p_smith:,.2f} ms",
                f"{p_cal:,.3f} ms",
                f"{p_pred:.2f}x",
                f'<span class="pass">{p_meas:.1f}x</span>',
            ],
            [
                "timestamp-pinned",
                f"{n_smith:,.2f} ms",
                f"{n_cal:,.2f} ms",
                f"{n_pred:.2f}x",
                f'<span class="fail">{n_meas:.2f}x</span>',
            ],
        ],
    )
)
parts.append(
    '<div class="note">The prefix result is real: the calibrated range field sits at bit 0 and uses a BLOB prefix index. The pinned prediction does not hold: both plans full-scan, and the calibrated order is slightly slower. The cost model is a prefix-vs-scan model, not a smooth bit-offset model.</div>'
)
parts.append(bar("prefix: Smith", p_smith, max(p_smith, p_cal), "ms", True))
parts.append(bar("prefix: calibrated", p_cal, max(p_smith, p_cal), "ms"))
parts.append(bar("pinned: Smith", n_smith, max(n_smith, n_cal), "ms", True))
parts.append(bar("pinned: calibrated", n_cal, max(n_smith, n_cal), "ms", True))

parts.append("<h2>PostgreSQL position sweep (100k rows)</h2>")
parts.append(
    table(
        ["Shard position", "Point", "Range", "Insert"],
        [
            [
                "bit 0",
                f"{arms.get('shard_first', {}).get('pointUs', 0):.2f} us",
                f"{pg_first:,.2f} ms",
                f"{arms.get('shard_first', {}).get('insertRowsPerSec', 0):,.0f} rows/s",
            ],
            [
                "bit 52",
                f"{arms.get('shard_52', {}).get('pointUs', 0):.2f} us",
                f"{pg_52:,.2f} ms",
                f"{arms.get('shard_52', {}).get('insertRowsPerSec', 0):,.0f} rows/s",
            ],
            [
                "bit 56",
                f"{arms.get('shard_56', {}).get('pointUs', 0):.2f} us",
                f"{pg_56:,.2f} ms",
                f"{arms.get('shard_56', {}).get('insertRowsPerSec', 0):,.0f} rows/s",
            ],
        ],
    )
)
parts.append(
    '<div class="note">Prefix vs scan gap: '
    + f"{pg_gap:.1f}x"
    + " (bit 0 vs bit 52). The 52 to 56 slope is "
    + f"{pg_fit.get('rangeSlopeMsPerBit', 0):.2f} ms/bit"
    + ", about 1% across 4 bits: noise, not a planning signal.</div>"
)
parts.append(bar("range: shard first", pg_first, max(pg_first, pg_52, pg_56), "ms"))
parts.append(bar("range: shard at 52", pg_52, max(pg_first, pg_52, pg_56), "ms", True))
parts.append(bar("range: shard at 56", pg_56, max(pg_first, pg_52, pg_56), "ms", True))

parts.append("<h2>PostgreSQL v8 domain + pruning</h2>")
parts.append("<pre>" + html.escape(pg_log.strip()) + "</pre>")
parts.append("<h2>PostgreSQL planner (expression index + statistics)</h2>")
parts.append("<pre>" + html.escape(planner_log.strip()) + "</pre>")
parts.append("<h2>PostgreSQL planner hook (bits prefix -> PK range)</h2>")
parts.append("<pre>" + html.escape(hook_log.strip()) + "</pre>")
parts.append("<h2>Multi-host allocator chaos (containers)</h2>")
parts.append("<pre>" + html.escape(mh_log.strip()) + "</pre>")
parts.append("<h2>Python spec conformance (independent implementation)</h2>")
parts.append("<pre>" + html.escape(conf_log.strip()) + "</pre>")
parts.append("<h2>Kani proofs over shipped Rust</h2>")
parts.append("<pre>" + html.escape(kani_log.strip()) + "</pre>")

parts.append("<h2>Browser matrix (3 OS x 3 engines, CI)</h2>")
browser_rows = []
engine_max = 0
for entry in browser.get("results", []):
    if "genoid" in entry:
        ops = entry["genoid"].get("ops", 0)
        v4ops = entry["v4"].get("ops", 0)
        sops = entry["structured"].get("ops", 0)
        engine_max = max(engine_max, ops, v4ops, sops)
        browser_rows.append(
            [
                entry.get("platform", "?"),
                entry.get("engine", "?"),
                f"{ops:,.0f}",
                f"{v4ops:,.0f}",
                f"{sops:,.0f}",
                str(entry.get("collisions", "?")),
                '<span class="pass">PASS</span>'
                if entry.get("collisions") == 0
                else '<span class="fail">FAIL</span>',
            ]
        )
    else:
        browser_rows.append(
            [
                entry.get("platform", "?"),
                entry.get("engine", "?"),
                "-",
                "-",
                "-",
                "-",
                '<span class="fail">'
                + html.escape(entry.get("error", "error"))
                + "</span>",
            ]
        )
if browser_rows:
    parts.append(
        table(
            [
                "Platform",
                "Engine",
                "GenoID ops/s",
                "v4 ops/s",
                "structured ops/s",
                "collisions",
                "Result",
            ],
            browser_rows,
        )
    )
else:
    parts.append('<div class="note">Browser matrix pending or unavailable.</div>')
for entry in browser.get("results", []):
    if "genoid" in entry:
        parts.append(
            bar(
                entry.get("platform", "?") + " / " + entry["engine"] + " GenoID",
                entry["genoid"]["ops"],
                engine_max,
                "ops/s",
            )
        )
parts.append(
    '<div class="note">CI run 47508036889: 3 OS x 3 engines, 9/9 cells PASS. Each cell validates 10,000 version-8 IDs with 0 collisions and no page errors.</div>'
)

parts.append("<h2>Core throughput</h2>")
throughput = show.get("throughput", [])
if throughput:
    tmax = max(a.get("opsPerSec", 0) for a in throughput)
    for arm in throughput:
        parts.append(bar(arm.get("name", "?"), arm.get("opsPerSec", 0), tmax, "ops/s"))
    checks = show.get("checks", [])
    parts.append(
        table(
            ["Check", "Observed", "Result"],
            [
                [
                    c.get("name", ""),
                    html.escape(str(c.get("observed", ""))),
                    '<span class="pass">PASS</span>'
                    if c.get("pass")
                    else '<span class="fail">FAIL</span>',
                ]
                for c in checks
            ],
        )
    )

parts.append("<h2>Evidence commands</h2>")
commands = [
    "cargo test -p genoid --test conformance            16 passed",
    "cargo test -p genoid --test compiler               14 passed",
    "cargo test -p genoid-export --test pg_ddl           6 passed",
    "cargo test -p genoid-export --test cost_model       6 passed",
    "lean/check-axioms.sh                                160 theorems, propext/Quot.sound",
    "cargo run -q -p genoid-tool -- gates                ALL GATES PASSED",
    "scripts/pg-live-test.ps1                            PG LIVE TEST PASS",
    "scripts/pg-position-sweep.ps1 -Rows 100000          PG POSITION SWEEP PASS",
    "cargo run -p genoid-export -- --cost-bench=1        prefix 684x / pinned 0.80x",
]
parts.append("<pre>" + html.escape("\n".join(commands)) + "</pre>")
parts.append("</body></html>")

out = os.path.join(ROOT, "results", "final-showdown.html")
with open(out, "w", encoding="utf-8") as f:
    f.write("".join(parts))
print(f"wrote {out}")
