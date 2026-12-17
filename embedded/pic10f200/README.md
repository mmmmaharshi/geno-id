# GenoID PIC10F200 profile

A deployable PIC10F200 assembly target for a valid GenoID RFC 9562 v8 layout.

## Run the proof

From the repo root:

```sh
sh embedded/pic10f200/run.sh
```

This runs `gpasm`, the instruction-level `sim.py`, the 200k-ID statistical check, the boot-seed check, the independent full-system `gpsim` boot-seed/UUID capture check, the host compiler test, and the SOTA benchmark.

Compiles a declarative layout family: 16-bit monotonic counter at bits 0..15, one 4-bit shard/node/process field at bits 52..55 with 1..16 allowed values (contiguous up to 16, arbitrary non-contiguous up to 13), and 102 random filler bits. Unsupported layouts return explicit reasons.

Compile a declarative layout (or get explicit unsupported reasons):

```sh
python3 embedded/pic10f200/compile.py embedded/pic10f200/layout.json --out /tmp/pic-build
```

Set `GPASM`, `GPUTILS_INCLUDE`, `GPSIM`, and `GPSIM_LIB` if the tools are installed elsewhere.

## Hardware protocol

- GP0: UUID data output (MSB-first).
- GP1: UUID bit clock output (idle low).
- GP2: 32-bit boot seed data input.
- GP3: boot seed clock input (idle low); sample GP2 on each rising edge.

Send four seed bytes MSB-first before reading IDs. The firmware waits for all 32 bits, rejects an all-zero seed, then streams 16-byte UUIDs continuously, one bit per GP1 clock pulse. Supply a fresh seed on every reset for non-repeating streams.

## Result

PIC10F200 firmware: 183/256 twelve-bit program words (274.5/384 bytes), 15/16 GPR bytes, valid v8 layout, exact Fast Dice Roller entropy cost 105.6 bits/ID (H=104.3219, gap 1.278 bits). See `DREAM-BIG.md` for the full preregistration, baselines, attack paths, and evidence.
