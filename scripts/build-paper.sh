#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
(cd paper && latexmk -pdf -interaction=nonstopmode paper.tex)
python3 scripts/check-ieee-paper.py
