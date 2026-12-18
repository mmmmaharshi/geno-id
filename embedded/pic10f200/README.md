# GenoID extreme-low-end MCU profile (PIC10F200)

A deployable assembly target for a valid GenoID RFC 9562 v8 layout on the
extreme low-end MCU class: 8-bit core, at most 16 bytes of GPR RAM, at most
256 twelve-bit program words, and no entropy hardware. The PIC10F200 is the
concrete representative and verification target, not the only device the
method is meant for.

## Run the proof

From the repo root:

```sh
sh embedded/pic10f200/run.sh
```

This runs `gpasm`, the instruction-level `sim.py`, the 200k-ID statistical check, the boot-seed check, the independent full-system `gpsim` boot-seed/UUID capture check, the host compiler test, and the SOTA benchmark.

Compiles a declarative layout family: a byte-aligned 16-bit monotonic counter, one nibble-aligned 4-bit shard/node/process field that avoids the forced version/variant bits, 1..16 distinct allowed values (contiguous up to 16, arbitrary non-contiguous up to 13), and 102 random filler bits. The field geometry is not fixed: counter and shard may move, and the emitted byte dispatch follows them. Unsupported layouts return explicit reasons.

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

Default firmware: 235/256 twelve-bit program words (352.5/384 bytes), 15/16 GPR bytes, valid v8 layout, exact Fast Dice Roller entropy cost 105.6 bits/ID (H=104.3219, gap 1.278 bits), 2048.5 cycles/ID (1.83x faster than the 3741.4-cycle baseline). Other geometries verified in `compiler-result.json` stay within the same program-memory budget (205 to 253 words). See `DREAM-BIG.md` for the full preregistration, baselines, attack paths, and evidence.
