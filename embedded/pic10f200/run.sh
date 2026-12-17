#!/bin/sh
set -eu
cd "$(dirname "$0")"
: "${GPASM:=/tmp/gputils-root/usr/bin/gpasm}"
: "${GPUTILS_INCLUDE:=/tmp/gputils-common/usr/share/gputils/header}"
"$GPASM" -p p10f200 -I"$GPUTILS_INCLUDE" -o genoid_pic10f200.hex genoid_pic10f200.asm
python3 sim.py --ids 1000 --seed 12345678 --json sim-result.json
python3 analyze.py
python3 seedcheck.py
python3 gpsim_check.py
python3 gpsim_full.py
python3 test_compiler.py
python3 benchmark.py
