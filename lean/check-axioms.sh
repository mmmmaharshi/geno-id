#!/usr/bin/env sh
# Fail unless every theorem in Genoid/*.lean depends only on propext and Quot.sound,
# and every proof ends with done.
set -eu
cd "$(dirname "$0")"
tmp="Genoid/__axioms.lean"
out="Genoid/__axioms.out"
trap 'rm -f "$tmp" "$out"' EXIT
{
  echo "import Genoid"
  echo "open Genoid.Relational"
  echo "open Genoid.GraphCount"
  echo "open Genoid.Conditioning"
  grep -rhoE '^theorem [^( ]+' Genoid --include='*.lean' | cut -d' ' -f2 | sed 's/^/#print axioms /'
} > "$tmp"
lake env lean "$tmp" > "$out" 2>&1
cat "$out"
count=$(grep -cE "depends on axioms|does not depend" "$out" || true)
theorems=$(grep -rhoE '^theorem [^( ]+' Genoid --include='*.lean' | wc -l | tr -d ' ')
[ "$count" -eq "$theorems" ] || { echo "audit covered $count of $theorems theorems" >&2; exit 1; }
if grep -E "depends on axioms" "$out" | grep -vE "depends on axioms: \[(propext, Quot\.sound|propext|Quot\.sound)\]$"; then
  echo "off-rule axioms listed above" >&2
  exit 1
fi
echo "AXIOMS OK: $count theorems, propext/Quot.sound only"

done_count=$(grep -rhoE "^[[:space:]]+done[[:space:]]*$" Genoid --include="*.lean" | wc -l | tr -d ' ')
[ "$done_count" -eq "$theorems" ] || {
  echo "every proof must end with done: $done_count for $theorems theorems" >&2
  exit 1
}
echo "DONE OK: $done_count proofs closed with done"
