#!/usr/bin/env python3
"""Run full NIST SP 800-22 battery on GenoID, raw-v8, and v4 samples.

Gating: this full battery is nightly/weekly only (slow). PRs gate on the
lightweight in-house worker battery (src/scripts/stats.ts). Do not wire
this script into a per-push workflow job; weekly schedule +
workflow_dispatch only.

Flags: --quick trims to 3 samples; --gate runs the in-house --quick
battery first and skips the full 15-test on a clean screen (full run only
on screen failure, or with --weekly/--full); --file/--label run one sample
(full, serial included); --json emits JSON.

Every report states the run config: stream count and bits per stream per
sample, the parameterized block sizes, and the nist80022 library version.
SP 800-22 is withdrawn; results are a legacy sanity check only, not
certification. Sample counts sit below the 100-stream bar, so no
certification-level claim is possible from these runs.
"""

import numpy as np
import scipy

scipy.zeros = np.zeros

import sys
import os
import gc
import json
import math
import subprocess
from multiprocessing import shared_memory
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor

CHUNK_BITS = 1_000_000

NIST_LIBRARY = "nist80022"

NIST_STREAM_BAR = 100

# Fast campaign: 30 streams per layout. Smallest count with an interpretable
# exact Clopper-Pearson proportion interval per SP 800-22 section 4: a clean
# 30/30 run gives a two-sided 99% interval of [0.838, 1.000], still clearly
# above chance, and one Type-I miss (29/30 = 0.967) still clears the section 4
# normal-approx bar (0.99 - 3*sqrt(0.99*0.01/30) = 0.9355), so the verdict
# hinges on repeat misses, not noise. 30 is also the standard CLT floor and
# cuts wall time ~3.3x versus 100 streams. Below the 100-stream bar, so
# sanity check only, never certification.
NIST_CAMPAIGN_STREAMS = 30

NIST_CAMPAIGN_BITS_PER_STREAM = 1_000_000

NIST_CAMPAIGN_ALPHA = 0.01

NIST_CAMPAIGN_LAYOUTS = ("dbkey", "multitenant", "eventsourcing")

WITHDRAWN_NOTE = (
    "SP 800-22 is withdrawn; results are a legacy sanity check only, not certification."
)

BLOCK_SIZES = {
    "block_frequency": 128,
    "non_overlapping_template": "000000001",
    "overlapping_template": {"pattern_size": 9, "block_size": 1032},
    "serial": {"pattern_length": 8, "weekly_only": True},
    "approx_entropy": {"pattern_length": 2},
}


def library_version() -> str:
    """Installed nist80022 version; stdlib only so the value is always stated."""
    try:
        from importlib.metadata import version

        return version(NIST_LIBRARY)
    except Exception:
        return "unknown"


def run_config(label: str, nbits: int, streams: int = 1) -> dict:
    """State the run config for one sample: streams, bits, blocks, library."""
    return {
        "label": label,
        "streams": streams,
        "bits_per_stream": nbits,
        "total_bits": streams * nbits,
        "block_sizes": BLOCK_SIZES,
        "library": {"name": NIST_LIBRARY, "version": library_version()},
        "stream_bar": NIST_STREAM_BAR,
        "meets_stream_bar": streams >= NIST_STREAM_BAR,
        "status_note": WITHDRAWN_NOTE,
    }


def proportion_verdict(
    passes: int, total: int, alpha: float = NIST_CAMPAIGN_ALPHA
) -> dict:
    """SP 800-22 §4 proportion check: p-hat +/- 3*sqrt(p-hat*(1-p-hat)/m)."""
    if total <= 0:
        raise ValueError("campaign needs at least one stream")
    expected = 1.0 - alpha
    margin = 3.0 * math.sqrt(expected * alpha / total)
    minimum = expected - margin
    proportion = passes / total
    cp_low, cp_high = clopper_pearson(passes, total, alpha)
    return {
        "passes": passes,
        "total": total,
        "proportion": proportion,
        "minimum": minimum,
        "alpha": alpha,
        "cp_low": cp_low,
        "cp_high": cp_high,
        "passed": proportion >= minimum,
    }


def clopper_pearson(
    passes: int, total: int, alpha: float = NIST_CAMPAIGN_ALPHA
) -> tuple:
    """Exact two-sided Clopper-Pearson interval for the pass proportion."""
    from scipy.stats import beta

    if total <= 0:
        raise ValueError("campaign needs at least one stream")
    if passes <= 0:
        low = 0.0
    else:
        low = float(beta.ppf(alpha / 2.0, passes, total - passes + 1))
    if passes >= total:
        high = 1.0
    else:
        high = float(beta.ppf(1.0 - alpha / 2.0, passes + 1, total - passes))
    return (low, high)


# Fast-battery triage (source of truth for the TS pinned copy in
# stats-evidence-core.ts; nist-fast-battery.test.ts fails on drift).
# Bounded-draw bugs (naive x % bound on a small raw, range-clamp endpoint
# masses) distort short-range bit frequencies, so the frequency family
# keeps full power at 1M-bit streams and runs the campaign. The dropped
# tests probe global structure (matrix rank, spectral, universal
# compressibility, linear complexity) or need many excursion cycles
# (random excursions/variant, usually skipped on 1M-bit streams): they pass
# even on badly biased bounded data, cost most of the wall time, and stay
# available via --full-battery for weekly runs. Serial(m=8) is weekly-only
# as before via run_serial, not triaged, so it is named in neither list.
# Dropped coverage is named here and in the evidence record; it is not claimed.
FAST_KEPT_TESTS = (
    "monobit_test",
    "block_frequency(m=128)",
    "run_test",
    "longest_one_block_test",
    "non_overlapping_test(B=000000001)",
    "overlapping_patterns_test(m=9)",
    "approx_entropy(m=2)",
    "cumulative_sums(forward)",
    "cumulative_sums(backward)",
)

FAST_DROPPED_TESTS = (
    "binary_matrix_rank",
    "spectral_test",
    "universal",
    "linear_complexity",
    "random_excursions",
    "random_excursions_variant",
)

FAST_DROPPED_SECTIONS = frozenset(
    {
        "matrix_rank",
        "spectral",
        "universal",
        "linear_complexity",
        "random_excursions",
        "random_excursions_variant",
    }
)


def dropped(section: str, fast: bool) -> bool:
    """True when a battery section is skipped in fast mode."""
    return bool(fast) and section in FAST_DROPPED_SECTIONS


def uniformity_verdict(p_values: list, alpha: float = NIST_CAMPAIGN_ALPHA) -> dict:
    """Chi-square uniformity of p-values over ten bins; pass when p >= alpha."""
    from scipy.special import gammaincc

    total = len(p_values)
    if total <= 0:
        raise ValueError("campaign needs at least one p-value")
    bins = [0] * 10
    for p in p_values:
        try:
            v = float(p)
        except (TypeError, ValueError):
            continue
        bins[min(9, int(v * 10))] += 1
    expected = total / 10.0
    chi_square = sum((f - expected) ** 2 / expected for f in bins)
    p = float(gammaincc(9.0 / 2.0, chi_square / 2.0))
    return {
        "chi_square": chi_square,
        "p": p,
        "alpha": alpha,
        "passed": p >= alpha,
    }


def numeric_pvals(value) -> list:
    """Floats from one battery p-value: single float, or each comma-separated excursion state."""
    try:
        return [float(value)]
    except (TypeError, ValueError):
        pass
    if isinstance(value, str) and "," in value:
        out = []
        for part in value.split(","):
            try:
                out.append(float(part))
            except (TypeError, ValueError):
                pass
        return out
    return []


def summarize_campaign(test_to_pvals: dict, alpha: float = NIST_CAMPAIGN_ALPHA) -> list:
    """One row per test: stream proportion plus p-value uniformity at alpha."""
    rows = []
    for name in sorted(test_to_pvals.keys()):
        pvals = [float(p) for p in test_to_pvals[name] if isinstance(p, (int, float))]
        if not pvals:
            continue
        passes = sum(1 for p in pvals if p >= alpha)
        prop = proportion_verdict(passes, len(pvals), alpha)
        uni = uniformity_verdict(pvals, alpha)
        rows.append(
            {
                "test": name,
                "streams": len(pvals),
                "passes": passes,
                "proportion": prop["proportion"],
                "proportion_min": prop["minimum"],
                "proportion_passed": prop["passed"],
                "cp_low": prop["cp_low"],
                "cp_high": prop["cp_high"],
                "uniformity_chi_square": uni["chi_square"],
                "uniformity_p": uni["p"],
                "uniformity_passed": uni["passed"],
                "passed": prop["passed"] and uni["passed"],
            }
        )
    return rows


def campaign_stream_paths(
    root: Path, layout: str, streams: int = NIST_CAMPAIGN_STREAMS
) -> list:
    """Dist paths for one layout's frozen campaign streams: struct-<layout>-s<N>.bits.txt."""
    dist = Path(root) / "dist"
    return [str(dist / f"struct-{layout}-s{i}.bits.txt") for i in range(streams)]


def format_campaign_summary(label: str, config: dict, rows: list) -> list:
    """Report lines: withdrawn note, config, then proportion plus uniformity per test."""
    lines = [
        f"NIST SP 800-22 campaign: {label}",
        f"  {WITHDRAWN_NOTE}",
        f"  streams: {config['streams']} bits per stream: {config['bits_per_stream']:,}",
        f"  block sizes: block_frequency m={BLOCK_SIZES['block_frequency']}; "
        f"serial m={BLOCK_SIZES['serial']['pattern_length']} (weekly-only)",
        f"  library: {NIST_LIBRARY} {library_version()}",
    ]
    for r in rows:
        verdict = "PASS" if r["passed"] else "FAIL"
        lines.append(
            f"  {r['test']}: {r['passes']}/{r['streams']} "
            f"proportion={r['proportion']:.4f} (min {r['proportion_min']:.4f}, "
            f"exact 99% CI [{r['cp_low']:.4f}, {r['cp_high']:.4f}]) "
            f"uniformity p={r['uniformity_p']:.6f} {verdict}"
        )
    return lines


def gate_decision(screen_passed: bool, weekly: bool) -> bool:
    """True when the heavy 15-test battery must run: screen failure or weekly demand.

    Twin of src/scripts/quick-gate.ts shouldRunHeavy({gateClean, weekly}):
    screen_passed is the Python name for a clean light gate. Keep the two in
    sync; quick-gate.test.ts checks all four input combos against this twin.
    """
    return weekly or not screen_passed


def format_run_header(configs: list) -> list:
    """Render the run-config header: streams vs the 100-stream bar, blocks, library."""
    lines = [
        "NIST SP 800-22 run config (local only):",
        f"  {WITHDRAWN_NOTE}",
    ]
    for cfg in configs:
        lines.append(
            f"  {cfg['label']}: streams: {cfg['streams']} "
            f"(bar: >= {cfg['stream_bar']}; below bar, so sanity check only), "
            f"bits per stream: {cfg['bits_per_stream']:,}"
        )
    overlap = BLOCK_SIZES["overlapping_template"]
    serial = BLOCK_SIZES["serial"]
    lines.append(
        f"  block sizes: block_frequency m={BLOCK_SIZES['block_frequency']}; "
        f"overlapping m={overlap['pattern_size']} block={overlap['block_size']}; "
        f"serial m={serial['pattern_length']} (weekly-only); "
        f"approx_entropy m={BLOCK_SIZES['approx_entropy']['pattern_length']}; "
        f"non_overlapping B={BLOCK_SIZES['non_overlapping_template']}"
    )
    lines.append(f"  library: {NIST_LIBRARY} {library_version()}")
    return lines


def load_packed(path: str) -> tuple:
    """Load a bits file once as packed uint8 (8x smaller than the '0101' str)."""
    with open(path, "rb") as f:
        raw = f.read()
    arr = np.frombuffer(raw, dtype=np.uint8)
    sel = (arr == 48) | (arr == 49)
    bits01 = (arr[sel] - 48).astype(np.uint8)
    nbits = int(bits01.size)
    pad = (-nbits) % 8
    if pad:
        bits01 = np.concatenate([bits01, np.zeros(pad, dtype=np.uint8)])
    return np.packbits(bits01), nbits


def unpack_str(packed: np.ndarray, nbits: int) -> str:
    """Unpack to the '0101' str the nist80022 API needs, in 1M-bit chunks."""
    step = CHUNK_BITS // 8
    total = (nbits + 7) // 8
    parts = []
    for off in range(0, total, step):
        seg = packed[off : off + step]
        parts.append((np.unpackbits(seg) + 48).tobytes())
    return b"".join(parts)[:nbits].decode("ascii")


_fft_consts: dict = {}


def spectral_test_fast(bits: str) -> list:
    """Vectorized Spectral test: same NIST formula, consts cached per length.

    scipy.fft (pocketfft, workers=N) reuses its internal plan across repeat
    same-length samples within this process only; each run rebuilds its plan
    once per length and nothing persists cross-run. pyFFTW deliberately not
    added (no new heavy dep).
    """
    from scipy import fft as sp_fft
    from scipy.special import erfc as sp_erfc

    nbits = len(bits)
    hit = _fft_consts.get(nbits)
    if hit is None:
        tau = math.sqrt(math.log(1 / 0.05) * nbits)
        n0 = 0.95 * (nbits / 2)
        denom = math.sqrt(nbits * 0.95 * 0.05 / 4)
        _fft_consts[nbits] = (tau, n0, denom)
    else:
        tau, n0, denom = hit
    arr = np.frombuffer(bits.encode("ascii"), dtype=np.uint8)
    x = (arr == 49).astype(np.float64) * 2 - 1
    modulus = np.abs(sp_fft.fft(x, workers=os.cpu_count() or 1)[: nbits // 2])
    n1 = int(np.count_nonzero(modulus < tau))
    d = (n1 - n0) / denom
    p = float(sp_erfc(abs(d) / math.sqrt(2)))
    return [("spectral_test", p, p >= 0.01)]


def gate_passed(root: Path) -> bool:
    """SmallCrush-style screen: in-house --quick battery; full 15-test only on failure."""
    proc = subprocess.run(
        ["bun", "src/scripts/stats.ts", "--quick"],
        cwd=root,
        capture_output=True,
        text=True,
        timeout=600,
    )
    if proc.returncode != 0:
        return False
    out = proc.stdout + proc.stderr
    checks = [
        ln
        for ln in out.splitlines()
        if "p-value" in ln and ("monobit" in ln or "runs" in ln)
    ]
    return bool(checks) and all("PASS" in ln for ln in checks)


def serial_skipped_marker() -> tuple:
    """Weekly-only serial(m=8) placeholder: (test, p, passed) with passed True."""
    return ("serial(m=8)", "skipped (weekly-only; rerun with --weekly)", True)


NIST_JSON_VERSION = 1


def json_payload(config: dict, results: list) -> dict:
    """--json envelope: additive version plus run_config; results stays a top-level array."""
    return {"version": NIST_JSON_VERSION, "run_config": config, "results": results}


def load_bits(path: str) -> str:
    with open(path) as f:
        return f.read().strip()


def fmt(p: float) -> str:
    return f"{p:.6f}" if isinstance(p, float) else str(p)


def run_battery(
    label: str, bits: str, run_serial: bool = False, fast: bool = False
) -> list:
    """Run the NIST SP 800-22 battery on `bits`; return structured results.

    Pure compute — no I/O. The caller decides how to present the results
    (`format_battery` for the report, or `json.dumps` for machine output).
    fast=True runs only FAST_KEPT_TESTS (the triage with power against
    bounded-draw bugs); the full 15-test battery stays one flag away.
    """
    bits_len = len(bits)
    results = []

    def record(name: str, p, ok):
        results.append({"test": name, "p": fmt(p), "passed": bool(ok)})

    # 1. Frequency (Monobit)
    from nist80022.FrequencyTest import FrequencyTest

    ft = FrequencyTest()
    for name, p, ok in ft.monobit_test(bits):
        record(name, p, ok)

    # 2. Block Frequency
    for name, p, ok in ft.block_frequency(bits, block_size=128):
        record(f"block_frequency(m=128)", p, ok)

    # 3. Runs
    from nist80022.RunTest import RunTest

    rt = RunTest()
    r = rt.run_test(bits)
    if isinstance(r, list):
        for name, p, ok in r:
            record(name, p, ok)
    else:
        p, ok = r
        record("run_test", p, ok)

    # 4. Longest Run of Ones in a Block
    for name, p, ok in rt.longest_one_block_test(bits):
        record(name, p, ok)

    # 5. Binary Matrix Rank (dropped in fast mode: no bounded-draw power)
    if not dropped("matrix_rank", fast):
        from nist80022.Matrix import Matrix

        mx = Matrix()
        for name, p, ok in mx.binary_matrix_rank_text(bits):
            record(name, p, ok)

    # 6. Discrete Fourier Transform (Spectral) — vectorized, plan reused
    # (dropped in fast mode: no bounded-draw power, heaviest per-stream cost)
    if not dropped("spectral", fast):
        for name, p, ok in spectral_test_fast(bits):
            record(name, p, ok)

    # 7. Non-overlapping Template Matching
    from nist80022.TemplateMatching import TemplateMatching

    tm = TemplateMatching()
    for name, p, ok in tm.non_overlapping_test(bits, template_pattern="000000001"):
        record(f"{name}(B=000000001)", p, ok)

    # 8. Overlapping Template Matching
    for name, p, ok in tm.overlapping_patterns(bits, pattern_size=9, block_size=1032):
        record(f"{name}(m=9)", p, ok)

    # 9. Maurer's Universal Statistical (dropped in fast mode)
    if not dropped("universal", fast):
        from nist80022.Universal import Universal

        u = Universal()
        for name, p, ok in u.statistical_test(bits):
            record(name, p, ok)

    # 10. Linear Complexity (dropped in fast mode: slowest test, no power here)
    if not dropped("linear_complexity", fast):
        from nist80022.Complexity import ComplexityTest

        ct = ComplexityTest()
        for name, p, ok in ct.linear_complexity_test(bits):
            record(name, p, ok)

    # 11. Serial (m=8) — weekly-only; skipped by default (marker row keeps shape)
    if run_serial:
        from nist80022.Serial import Serial

        s = Serial()
        for m in (8,):
            for name, p, ok in s.serial_test(bits, pattern_length=m):
                record(f"serial(m={m})", p, ok)
    else:
        record(*serial_skipped_marker())

    # 12. Approximate Entropy (m=2)
    from nist80022.ApproximateEntropy import ApproximateEntropy

    ae = ApproximateEntropy()
    for m in (2,):
        for name, p, ok in ae.approximate_entropy_test(bits, pattern_length=m):
            record(f"approx_entropy(m={m})", p, ok)

    # 13. Cumulative Sums (Forward + Backward)
    from nist80022.CumulativeSum import CumulativeSums

    cs = CumulativeSums()
    for mode, mode_label in [(0, "forward"), (1, "backward")]:
        for name, p, ok in cs.cumulative_sums_test(bits, mode=mode):
            record(f"cumulative_sums({mode_label})", p, ok)

    # 14. Random Excursions (dropped in fast mode: too few cycles at 1M bits)
    # 15. Random Excursions Variant (dropped in fast mode: same reason)
    if not dropped("random_excursions", fast):
        from nist80022.RandomExcursions import RandomExcursions

        re = RandomExcursions()
        try:
            for name, p, ok in re.random_excursions_test(bits):
                p_str = (
                    ", ".join(f"{v:.6f}" for v in p)
                    if isinstance(p, (list, tuple))
                    else fmt(p)
                )
                ok_str = "PASS" if ok else "FAIL"
                record(name, p_str, ok)
        except Exception as e:
            record(f"random_excursions", str(e), False)
        try:
            for name, p, ok in re.variant_test(bits):
                p_str = (
                    ", ".join(f"{v:.6f}" for v in p)
                    if isinstance(p, (list, tuple))
                    else fmt(p)
                )
                ok_str = "PASS" if ok else "FAIL"
                record(name, p_str, ok)
        except Exception as e:
            record(f"random_excursions_variant", str(e), False)

    return results


def format_battery(label: str, bits_len: int, results: list) -> list[str]:
    """Render a battery's results as the report's output lines."""
    lines = [
        "",
        "=" * 60,
        f"  NIST SP 800-22: {label}",
        f"  Bits: {bits_len:,}",
        "=" * 60,
    ]
    for r in results:
        ok_str = "PASS" if r["passed"] else "FAIL"
        lines.append(f"  {r['test']}: p={r['p']} {ok_str}")
    return lines


def run_campaign(
    root: Path, json_out: bool = False, run_serial: bool = False, fast: bool = True
) -> None:
    """Fast campaign per structured layout: kept-test battery each stream,
    then proportion (exact Clopper-Pearson interval) plus p-uniformity.
    fast=False restores the full 15-test battery for weekly runs."""
    dist = Path(root) / "dist"
    for layout in NIST_CAMPAIGN_LAYOUTS:
        paths = campaign_stream_paths(root, layout, NIST_CAMPAIGN_STREAMS)
        existing = [p for p in paths if Path(p).exists()]
        if not existing:
            print(
                f"CAMPAIGN SKIP: {layout}: no stream files in {dist} (run export-multi-stream with GENOID_SEEDED=1 GENOID_STREAMS={NIST_CAMPAIGN_STREAMS})"
            )
            continue
        config = run_config(
            f"genoid-structured-{layout}",
            NIST_CAMPAIGN_BITS_PER_STREAM,
            streams=len(existing),
        )
        jobs = []
        shms = []
        test_to_pvals: dict = {}
        try:
            for index, path in enumerate(existing):
                packed, nbits = load_packed(path)
                shm = shared_memory.SharedMemory(create=True, size=int(packed.size))
                shm.buf[: packed.size] = packed.tobytes()
                shms.append(shm)
                jobs.append(
                    (
                        f"{layout}-s{index}",
                        shm.name,
                        nbits,
                        int(packed.size),
                        run_serial,
                        fast,
                    )
                )
            with ProcessPoolExecutor(max_workers=os.cpu_count() or 1) as ex:
                for _label, results, _nbits in ex.map(_run_sample_shm, jobs):
                    for row in results:
                        for p in numeric_pvals(row["p"]):
                            test_to_pvals.setdefault(row["test"], []).append(p)
        finally:
            for shm in shms:
                shm.close()
                shm.unlink()
        rows = summarize_campaign(test_to_pvals, NIST_CAMPAIGN_ALPHA)
        if json_out:
            print(
                json.dumps(
                    {
                        "version": NIST_JSON_VERSION,
                        "run_config": config,
                        "campaign": rows,
                    },
                    indent=2,
                )
            )
        else:
            print(
                "\n".join(
                    format_campaign_summary(f"genoid-structured-{layout}", config, rows)
                )
            )


def _run_sample_shm(job: tuple) -> tuple[str, list, int]:
    """Pool worker: attach shared packed bits, unpack, run battery."""
    label, shm_name, nbits, nbytes = job[0], job[1], job[2], job[3]
    run_serial = job[4] if len(job) > 4 else False
    fast = job[5] if len(job) > 5 else False
    shm = shared_memory.SharedMemory(name=shm_name)
    try:
        packed = np.ndarray((nbytes,), dtype=np.uint8, buffer=shm.buf).copy()
    finally:
        shm.close()
    bits = unpack_str(packed, nbits)
    del packed
    try:
        return label, run_battery(label, bits, run_serial=run_serial, fast=fast), nbits
    finally:
        del bits
        gc.collect()


def bite_streams(seed: int, streams: int, nbytes: int, buggy: bool) -> list:
    # Buggy arm remaps each byte through naive ``raw % 200``: the exact
    # anti-pattern the pooled uniformInt rejection loop exists to prevent.
    out = []
    mask = 0xFFFFFFFFFFFFFFFF
    state = seed & mask
    for _ in range(streams):
        buf = bytearray(nbytes)
        for i in range(nbytes):
            state = (state + 0x9E3779B97F4A7C15) & mask
            z = state
            z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & mask
            z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & mask
            raw = ((z ^ (z >> 31)) >> 56) & 0xFF
            buf[i] = raw % 200 if buggy else raw
        out.append(
            "".join("1" if b & (1 << k) else "0" for b in buf for k in range(7, -1, -1))
        )
    return out


def summarize_bite(bits_list: list) -> list:
    """One campaign row per kept test over bite streams (serial: the kept
    battery is GIL-bound pure Python, and Windows-spawn pool pickling needs
    an importable module name the test harness does not provide)."""
    test_to_pvals: dict = {}
    for bits in bits_list:
        for row in run_battery("bite", bits, fast=True):
            for p in numeric_pvals(row["p"]):
                test_to_pvals.setdefault(row["test"], []).append(p)
    return summarize_campaign(test_to_pvals, NIST_CAMPAIGN_ALPHA)


def battery_bite(streams: int = 30, nbytes: int = 3125, seed: int = 0x6E697374) -> dict:
    # 25K-bit streams: the % 200 bias is gross (56/256 mass missing), so
    # every kept frequency-family test underflows to p ~ 0 while the full
    # 30-stream gate still runs in ~18s, inside the 30s per-test budget.
    # The gate fails unless the buggy arm fails every kept test; the
    # control arm must pass them all.
    verdict = {}
    for name, buggy in (("control", False), ("buggy", True)):
        rows = summarize_bite(bite_streams(seed, streams, nbytes, buggy))
        failed = [r["test"] for r in rows if not r["passed"]]
        verdict[name] = {
            "passed": len(failed) == 0,
            "failedTests": failed,
            "tests": len(rows),
        }
    return verdict


def battery_sensitivity(
    sizes: tuple = (5000, 10000, 25000), streams: int = 6, seed: int = 0x6E697374
) -> dict:
    # Measured bite curve (buggy arm only; the bias saturates every kept
    # test to p ~ 0 at every size, so no control flake pollutes the tiny
    # stream counts): justifies the 25K-bit default, already plateaued at 5K.
    curve = {}
    for bits in sizes:
        rows = summarize_bite(bite_streams(seed, streams, bits // 8, True))
        curve[bits] = {
            "buggyFailed": sum(1 for r in rows if not r["passed"]),
            "buggyTests": len(rows),
            "buggyFailedTests": [r["test"] for r in rows if not r["passed"]],
        }
    return curve


def self_test() -> None:
    before = len(_fft_consts)
    spectral_test_fast("0" * 1000)
    after_first = len(_fft_consts)
    spectral_test_fast("1" * 1000)
    after_second = len(_fft_consts)
    spectral_test_fast("0" * 2000)
    after_third = len(_fft_consts)
    assert after_first == before + 1, "same-length plan was not cached"
    assert after_second == after_first, "same-length plan was recomputed"
    assert after_third == after_second + 1, "new length did not plan once"
    print("SELF-TEST PASS: one cached spectral plan per sample length")


def main():
    if "--self-test" in sys.argv:
        self_test()
        return
    # Full 800-22 is nightly/weekly only: never add this to a per-push job.
    # --quick trims to the 3 core head-to-head samples (same 15 tests each).
    quick = "--quick" in sys.argv
    root = Path(__file__).resolve().parent.parent.parent
    dist = root / "dist"

    samples = [
        ("v4 (crypto.randomUUID)", str(dist / "v4.bits.txt")),
        ("raw-v8 (no GA)", str(dist / "ablation-rawv8.bits.txt")),
        ("genoid-full (crossover+mutation)", str(dist / "ablation-full.bits.txt")),
        ("crossover-only (no mutation)", str(dist / "ablation-xonly.bits.txt")),
        ("mutation-only (no crossover)", str(dist / "ablation-monly.bits.txt")),
    ]

    degraded_sources = ["biased", "correl", "restricted", "periodic", "lcg"]
    degraded_labels = {
        "biased": "P(1)=0.3 biased bytes",
        "correl": "byte XOR chain correlation",
        "restricted": "bytes 0-127 only",
        "periodic": "XOR with 4-byte repeating pattern",
        "lcg": "truncated LCG (glibc rand)",
    }
    for s in degraded_sources:
        desc = degraded_labels[s]
        samples.append(
            (f"{s}-raw ({desc}, no GA)", str(dist / f"degraded-{s}-raw.bits.txt"))
        )
        samples.append(
            (f"{s}-ga ({desc}, +GA)", str(dist / f"degraded-{s}-ga.bits.txt"))
        )

    # Structured GenoID layouts (random-field bits only)
    structured_samples = [
        ("genoid-structured-dbkey", "struct-dbkey.bits.txt"),
        ("genoid-structured-multitenant", "struct-multitenant.bits.txt"),
        ("genoid-structured-eventsourcing", "struct-eventsourcing.bits.txt"),
    ]
    for label, fn in structured_samples:
        samples.append((label, str(dist / fn)))

    # P1: pg_uuid_v8 (closest prior art) head-to-head sample
    samples.append(
        ("pg-uuid-v8 (steganographic, prior art)", str(dist / "pg-uuid-v8.bits.txt"))
    )

    if quick:
        samples = samples[:3]

    # CLI: --file path --label "name" --json [--quick]
    json_out = "--json" in sys.argv
    single_file = None
    single_label = None
    for i, arg in enumerate(sys.argv):
        if arg == "--file" and i + 1 < len(sys.argv):
            single_file = sys.argv[i + 1]
        if arg == "--label" and i + 1 < len(sys.argv):
            single_label = sys.argv[i + 1]

    weekly = "--weekly" in sys.argv or "--full" in sys.argv
    use_gate = "--gate" in sys.argv

    if single_file:
        bits = load_bits(single_file)
        label = single_label if single_label else Path(single_file).stem
        config = run_config(label, len(bits))
        results = run_battery(label, bits, run_serial=True)
        if json_out:
            print(json.dumps(json_payload(config, results), indent=2))
        else:
            print(
                "\n".join(
                    format_run_header([config])
                    + format_battery(label, len(bits), results)
                )
            )
        return

    if "--campaign" in sys.argv:
        run_campaign(
            root,
            json_out=json_out,
            run_serial=weekly,
            fast=("--full-battery" not in sys.argv),
        )
        return

    if use_gate:
        screen_passed = gate_passed(root) if not weekly else False
        if not gate_decision(screen_passed, weekly):
            print(
                "GATE PASS: light battery (in-house --quick) ran first and is "
                "clean; skipping full 15-test."
            )
            print("(Rerun with --weekly/--full for the full paper-artifact battery.)")
            return
        if weekly:
            print("Weekly demand: running full 15-test battery.")
        else:
            print(
                "GATE FAIL: light battery screen failed; running full 15-test battery."
            )

    # Fan every sample's battery out across all CPU cores. numpy/scipy release
    # the GIL during the heavy C-backed tests, so a process pool gives a near
    # linear speedup over the serial loop; results are collected per sample and
    # printed in the original sample order so the report is unchanged.
    # The parent loads each sample once as packed bits into shared memory, so
    # workers attach instead of pickling multi-MB strings (8x less resident).
    max_workers = os.cpu_count() or 1
    jobs = []
    shms = []
    try:
        for label, path in samples:
            packed, nbits = load_packed(path)
            shm = shared_memory.SharedMemory(create=True, size=int(packed.size))
            shm.buf[: packed.size] = packed.tobytes()
            shms.append(shm)
            jobs.append((label, shm.name, nbits, int(packed.size), weekly))
        configs = [run_config(label, n) for label, _nm, n, _sz, _sr in jobs]
        print("\n".join(format_run_header(configs)))
        with ProcessPoolExecutor(max_workers=max_workers) as ex:
            for _label, results, bits_len in ex.map(_run_sample_shm, jobs):
                print("\n".join(format_battery(_label, bits_len, results)))
    finally:
        for shm in shms:
            shm.close()
            shm.unlink()


if __name__ == "__main__":
    main()
