#!/usr/bin/env python3
"""Run every paper harness at reduced size and assert its shape.

This is the fast, CI-safe reproduction check: it proves the shipped commands
produce the expected structure without waiting for the full-size runs. The
full-size commands are recorded in results/artifact-manifest.json.
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO = ["cargo", "run", "-q", "--release", "-p", "genoid-export", "--"]


def run(args):
    subprocess.run(args, cwd=ROOT, check=True)


def harness(name, out, extra):
    run(CARGO + [f"--paper-harness={name}", f"--out={out}"] + extra)
    return json.loads(Path(out).read_text())


def main():
    tmp = Path(tempfile.mkdtemp(prefix="genoid-paper-"))

    composite = harness(
        "composite",
        tmp / "composite.json",
        ["--rows=2000", "--trials=1", "--lookups=10"],
    )
    assert set(composite["arms"]) == {
        "composite", "composite-indexed", "embedded",
        "embedded56", "concatenated", "expression-index",
    }
    assert composite["arms"]["embedded"]["bytesPerRow"] < composite["arms"]["composite-indexed"]["bytesPerRow"]

    workload = harness(
        "workload",
        tmp / "workload.json",
        ["--rows=5000", "--trials=1", "--lookups=50"],
    )
    assert workload["plan"]["smithOrder"] == ["tenant", "region"]
    assert workload["engines"]["sqlite"]["ratio"] > 1.0

    micro = harness(
        "microshard",
        tmp / "microshard.json",
        ["--rows=5000", "--trials=1", "--lookups=50", "--burst=20000"],
    )
    assert micro["frozenTickBurst"]["genoidDuplicates"] == 0
    assert micro["competitor"]["mirrorVerification"].startswith("shard extraction matched")

    direct = harness("direct", tmp / "direct.json", ["--rows=2000"])
    assert len(direct["rows"]) == 2
    assert "shard" in direct["rows"][0]["nonUniformFields"]

    cluster = harness(
        "cluster",
        tmp / "cluster.json",
        ["--rows=2000", "--trials=1", "--probes=10", "--migrate=200"],
    )
    assert cluster["reshard"]["rowsPerSec"] > 0
    assert cluster["reshard"]["integrityOk"] is True

    sweep = harness(
        "workload-sweep",
        tmp / "sweep.json",
        ["--rows=5000", "--trials=1", "--lookups=50"],
    )
    assert len(sweep["rows"]) == 5
    assert sweep["rows"][0]["ratio"] > 1.0

    scale = harness(
        "workload-scale",
        tmp / "scale.json",
        ["--rows=1000,2000", "--trials=1", "--lookups=20"],
    )
    assert len(scale["rows"]) == 2
    assert scale["rows"][1]["ratio"] > 1.0

    tenant = harness(
        "workload-tenant4096",
        tmp / "tenant.json",
        ["--rows=3000", "--trials=1", "--lookups=20"],
    )
    assert tenant["ratio"] > 1.0

    zipf = harness(
        "workload-zipf",
        tmp / "zipf.json",
        ["--rows=3000", "--trials=1", "--lookups=20", "--exponent=1.0"],
    )
    assert zipf["ratio"]["zipf"] > 1.0

    joint = harness("joint", tmp / "joint.json", ["--rows=2000", "--trials=1"])
    assert joint["layouts"]["dbkey"]["bytesRatio"] > 1.0
    assert joint["layouts"]["dbkey"]["collisions"] == 0

    ablation = harness("ablation", tmp / "ablation.json", ["--rows=20000"])
    assert ablation["twoParentCollisions"] == 0
    assert ablation["singleParentCollisions"] == 0

    e1_path = tmp / "e1.json"
    run([
        "cargo", "run", "-q", "--release", "-p", "genoid-bench", "--",
        "e1", "50000", str(e1_path),
    ])
    e1 = json.loads(e1_path.read_text())
    assert e1["pass"] is True
    assert e1["total_field_checks"] == 150000

    print("paper harnesses reproduce: composite, workload, microshard, direct, cluster, sweep, scale, tenant4096, zipf, joint, ablation, e1")


if __name__ == "__main__":
    sys.exit(main())
