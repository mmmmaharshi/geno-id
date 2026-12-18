#!/usr/bin/env python3
"""Footprint, cycle, and SOTA comparison with an explicit threat model."""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def main():
    sim_res = json.loads((ROOT / "sim-result.json").read_text())
    analysis = json.loads((ROOT / "analysis.json").read_text())
    manifest = json.loads((ROOT / "compiler-result.json").read_text())
    gpsim_full = json.loads((ROOT / "gpsim-full-result.json").read_text())
    baseline = json.loads((ROOT / "cycle-baseline.json").read_text())
    cycles = sim_res["cycle_budget"]["mean"]
    seconds = cycles / 1_000_000.0
    ours = {
        "target": "Microchip PIC10F200 (16 B SRAM, 256 x 12-bit flash, 4 MHz, 1 MIPS)",
        "program_words": sim_res["program_words"],
        "program_bytes_12bit": sim_res["program_words"] * 1.5,
        "flash_budget_bytes": 384,
        "gpr_bytes": sim_res["gpr_bytes_used"],
        "gpr_budget_bytes": 16,
        "cycles_per_id": cycles,
        "cycles_per_id_before_optimization": baseline["mean"],
        "cycle_speedup": baseline["mean"] / cycles,
        "seconds_per_id_at_1mips": seconds,
        "ids_per_second_at_1mips": 1.0 / seconds,
        "layout_valid": analysis["layout_valid"],
        "layout_id": analysis["layout_id"],
        "exact_match_reference": sim_res["exact_match_reference"],
        "gpsim_full_system_all_match": gpsim_full["all_match"],
        "entropy_gap_bits": analysis["entropy_gap_bits"],
        "within_h_plus_2": analysis["within_h_plus_2"],
        "boot_seed": "external 32-bit seed on GP2/GP3, MSB-first; all-zero rejected",
        "compiler_accepts_extended_profiles": len(manifest["accepted"]),
        "compiler_noncontig_8_exact": manifest["accepted"]["noncontig-8"]["exact_match"],
        "compiler_contiguous_16_exact": manifest["accepted"]["contiguous-16"]["exact_match"],
        "compiler_rejects_unsupported": not manifest["unsupported"]["noncontig-14"]["supported"],
    }
    sota = [
        {
            "name": "bkwoka/UUIDv7",
            "device": "AVR (ATmega328 / similar); ESP32/RP2040 variants",
            "flash_bytes": 1536,
            "ram_bytes": 88,
            "seconds_per_uuid": 60e-6,
            "layout": "fixed RFC 9562 v7/v4; no declarative fields",
            "fits_pic10f200": False,
            "source": "https://github.com/bkwoka/UUIDv7 (README performance table; accessed 2026-12-18)",
        },
        {
            "name": "Rosten 8bit_rng",
            "device": "PIC12F675 (1 KB flash, 64 B RAM)",
            "flash_bytes": None,
            "ram_bytes": 4,
            "seconds_per_uuid": None,
            "layout": "32-bit PRNG only; no UUID layout, constraints, or streaming codec",
            "fits_pic10f200": False,
            "source": "https://github.com/edrosten/8bit_rng (accessed 2026-12-18)",
        },
    ]
    res = {
        "ours": ours,
        "sota": sota,
        "comparison": {
            "flash_ratio_vs_avr_uuidv7": 1536 / ours["program_bytes_12bit"],
            "ram_ratio_vs_avr_uuidv7": 88 / ours["gpr_bytes"],
            "speed_ratio_vs_avr_uuidv7": sota[0]["seconds_per_uuid"] / seconds,
            "pic10f200_avr_uuidv7_fits": False,
            "supersedes_claim": "device reach and footprint: first verified RFC 9562 v8 GenoID profile on PIC10F200; not speed or cryptographic security",
        },
        "threat_model": {
            "in_scope": [
                "conditional exact uniform distribution on the admissible set given fixed counter and independent uniform seed bytes",
                "deterministic replay for a fixed seed",
                "resource limits 16 B GPR and 256 twelve-bit program words",
                "boot seed protocol timing independence and zero-seed rejection",
            ],
            "out_of_scope": [
                "CSPRNG or side-channel resistance: PIC10F200 has no entropy hardware and uses JSF8",
                "same seed repeats across resets; host must provide fresh seed",
                "full arbitrary GenoID layouts, relations, tags, and host compiler beyond the supported profile",
                "physical silicon measurement (no hardware in this environment)",
            ],
            "guard_metric": "no speed or security superiority is claimed; footprint/device-reach claim only",
        },
    }
    (ROOT / "sota-benchmark.json").write_text(json.dumps(res, indent=2) + "\n")
    print(json.dumps(res, indent=2))


if __name__ == "__main__":
    main()
