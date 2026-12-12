#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.."
last=""
while true; do
  current=$(sha256sum paper/paper.tex | cut -d' ' -f1)
  if [ "$current" != "$last" ]; then
    last="$current"
    if (cd paper && latexmk -pdf -interaction=nonstopmode paper.tex); then
      python3 scripts/check-ieee-paper.py || true
    else
      echo "FAIL: paper compile"
    fi
  fi
  sleep 2
done
