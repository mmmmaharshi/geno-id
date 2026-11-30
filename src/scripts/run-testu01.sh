#!/bin/sh
# Local driver for the TestU01 randomness battery (SmallCrush only).
#
# Local box only: WSL Ubuntu probe, version recorded from the installed
# build, heavy Crush/BigCrush suites stay hand-run and are refused here.
# No CI wiring: this script never runs per-change.
#
# Setup (once, by hand): wsl --install, then inside WSL
#   sudo apt-get install -y testu01-bin libtestu01-0-dev   # TestU01 1.2.3
# then build the small C harness that pipes a sample file into SmallCrush.
#
# Usage: ./src/scripts/run-testu01.sh [sample.bin]
#   With no harness present the script records the missing build and exits 1
#   (evidence status: unavailable) instead of faking a pass.

set -e

root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$root/results/statistics/testu01.txt"
if [ $# -ge 1 ]; then sample="$1"; else sample="$root/dist/genoid.dieharder.bin"; fi

if [ "$sample" = "--crush" ] || [ "$sample" = "--bigcrush" ]; then
  echo "Refusing heavy TestU01 suite: hand-run only, never per-change." >&2
  echo "Run Crush/BigCrush by hand inside WSL and archive the log." >&2
  exit 1
fi

if command -v wsl >/dev/null 2>&1; then
  LX="wsl sh -c"
elif command -v dpkg >/dev/null 2>&1; then
  LX="sh -c"
else
  echo "Linux layer not found: TestU01 runs through WSL on this box." >&2
  echo "Install WSL, then: sudo apt-get install -y testu01-bin libtestu01-0-dev" >&2
  exit 1
fi

version="$($LX 'dpkg -l testu01-bin 2>/dev/null | awk "/^ii/ {print $3; exit}"')"
if [ -z "$version" ]; then
  mkdir -p "$(dirname "$out")"
  {
    echo "## TestU01 1.2.3 (unavailable: local build missing)"
    echo
    echo "SmallCrush harness not installed in WSL. By hand:"
    echo "  sudo apt-get install -y testu01-bin libtestu01-0-dev"
    echo "then build the SmallCrush stdin harness and re-run this script."
    echo "Heavy Crush/BigCrush stay hand-run only."
  } >"$out"
  echo "TestU01 1.2.3 not installed in WSL; wrote $out" >&2
  exit 1
fi

harness="$($LX 'command -v smallcrush || command -v testu01-smallcrush || true')"
if [ -z "$harness" ]; then
  mkdir -p "$(dirname "$out")"
  {
    echo "## TestU01 $version (unavailable: SmallCrush harness missing)"
    echo
    echo "testu01-bin is installed but no SmallCrush stdin harness was found."
    echo "Build the small C harness against libtestu01, then re-run."
    echo "Heavy Crush/BigCrush stay hand-run only."
  } >"$out"
  echo "SmallCrush harness missing; wrote $out" >&2
  exit 1
fi

mkdir -p "$(dirname "$out")"
workdir="$root/dist/testu01"
mkdir -p "$workdir"

sample_lx="$(echo "$sample" | sed -e 's/^\([A-Za-z]\):/\/mnt\/\L\1/' -e 's/\\/\//g')"
$LX "cat '$sample_lx' | $harness" >"$workdir/smallcrush.log" 2>&1 || {
  echo "SmallCrush run failed; see $workdir/smallcrush.log" >&2
  exit 1
}

{
  echo "## TestU01 $version (SmallCrush, WSL, local-only)"
  echo
  echo "SmallCrush only; Crush/BigCrush are hours-scale and stay hand-run."
  echo
  cat "$workdir/smallcrush.log"
} >"$out"

echo "Wrote $out"
