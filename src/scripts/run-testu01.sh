#!/bin/sh
# Local driver for the TestU01 randomness battery (SmallCrush, Crush, BigCrush).
#
# Local box only: WSL Ubuntu probe, version recorded from the installed
# build, staged SmallCrush then Crush then BigCrush, never per-change or in CI.
# A stage that dies resumes by re-running this script: completed stage logs in
# dist/testu01/ are kept and only missing stages run.
# No CI wiring: this script never runs per-change.
#
# Setup (once, by hand): wsl --install, then inside WSL either
#   sudo apt-get install -y testu01-bin libtestu01-0-dev   # TestU01 1.2.3
# or build from the official source (no root needed):
#   curl -sSL -o TestU01.zip http://simul.iro.umontreal.ca/testu01/TestU01.zip
#   unzip TestU01.zip && cd TestU01-1.2.3
#   ./configure --prefix=$HOME/genoid-suites/testu01 && make -j4 && make install
#   echo 1.2.3 > $HOME/genoid-suites/testu01/VERSION
# then build the small C harness (source: src/scripts/testu01-harness.c)
# that buffers the piped sample
# into memory and serves it cyclically as ~/genoid-suites/testu01-
# smallcrush, testu01-crush, testu01-bigcrush. Cyclic reuse past the first
# pass is disclosed in the evidence record: p-values after the wrap point
# are completeness, not independent draws.
#
# Usage: ./src/scripts/run-testu01.sh [--suite smallcrush|crush|bigcrush|--all] [--weekly|--gate-fail] [sample.bin]
#   Heavy work runs only with --weekly or --gate-fail (quick gate failed); otherwise the script skips with exit 0.
#   Default is --suite smallcrush. --all runs SmallCrush then Crush then
#   BigCrush in order, stopping at the first failing stage and naming it.
#   With no harness present the script records the missing build and exits 1
#   (evidence status: unavailable) instead of faking a pass.

set -e

root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$root/results/statistics/testu01.txt"
suite="smallcrush"
sample=""
want_suite=0
weekly=0
gate_fail=0
for arg in "$@"; do
  if [ "$want_suite" = 1 ]; then
    suite="$arg"
    want_suite=0
    continue
  fi
  case "$arg" in
    --suite=*) suite="${arg#--suite=}" ;;
    --suite) want_suite=1 ;;
    --all) suite="all" ;;
    --weekly) weekly=1 ;;
    --gate-fail) gate_fail=1 ;;
    smallcrush|crush|bigcrush) suite="$arg" ;;
    *) sample="$arg" ;;
  esac
done
if [ -z "$sample" ]; then sample="$root/dist/genoid.dieharder.bin"; fi
case "$suite" in
  smallcrush|crush|bigcrush|all) ;;
  *) echo "Unknown suite: $suite (want smallcrush|crush|bigcrush|all)." >&2; exit 1 ;;
esac

if [ "$weekly" = 0 ] && [ "$gate_fail" = 0 ]; then
  echo "Skipping heavy TestU01 battery: quick gate is clean (re-run with --gate-fail or --weekly)."
  exit 0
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
  version="$($LX 'cat ~/genoid-suites/testu01/VERSION 2>/dev/null')"
fi
if [ -z "$version" ]; then
  mkdir -p "$(dirname "$out")"
  {
    echo "## TestU01 1.2.3 (unavailable: local build missing)"
    echo
    echo "SmallCrush harness not installed in WSL. By hand:"
    echo "  sudo apt-get install -y testu01-bin libtestu01-0-dev"
    echo "then build the stdin harnesses (smallcrush, crush, bigcrush) and re-run this script."
    echo "Staged SmallCrush then Crush then BigCrush; resume by re-running."
  } >"$out"
  echo "TestU01 1.2.3 not installed in WSL; wrote $out" >&2
  exit 1
fi

mkdir -p "$(dirname "$out")"
workdir="$root/dist/testu01"
mkdir -p "$workdir"

sample_lx="$(echo "$sample" | sed -e 's|^\([A-Za-z]\):|/mnt/\L\1|' -e 's|\\|/|g')"

run_suite() {
  name="$1"
  harness="$($LX "command -v testu01-$name 2>/dev/null || command -v $name 2>/dev/null || { [ -x ~/genoid-suites/testu01-$name ] && echo ~/genoid-suites/testu01-$name; } || true")"
  if [ -z "$harness" ]; then
    echo "## TestU01 $version (unavailable: $name harness missing)" >>"$out.part"
    echo >>"$out.part"
    echo "testu01-bin is installed but no $name stdin harness was found." >>"$out.part"
    echo "Build the small C harness against libtestu01, then re-run to resume." >>"$out.part"
    echo "$name harness missing; see $out" >&2
    return 1
  fi
  if [ -f "$workdir/$name.log" ]; then
    echo "Keeping completed $name log; delete $workdir/$name.log to force a re-run."
    return 0
  fi
  $LX "cat '$sample_lx' | $harness" >"$workdir/$name.log" 2>&1 || {
    echo "$name run failed; see $workdir/$name.log" >&2
    return 1
  }
}

: >"$out.part"
{
  echo "## TestU01 $version (staged: $suite, WSL, local-only)"
  echo
  echo "Staged SmallCrush then Crush then BigCrush; each stage resumes from dist/testu01/*.log."
  echo
} >>"$out.part"

if [ "$suite" = "all" ]; then stages="smallcrush crush bigcrush"; else stages="$suite"; fi
failed=""
for stage in $stages; do
  if ! run_suite "$stage"; then failed="$stage"; break; fi
  {
    echo "### $stage"
    echo
    cat "$workdir/$stage.log"
    echo
  } >>"$out.part"
done
mv "$out.part" "$out"

if [ -n "$failed" ]; then
  echo "TestU01 stage failed or harness missing: $failed; re-run to resume." >&2
  exit 1
fi

echo "Wrote $out"
