#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../paper"
exec latexmk -pdf -pvc -view=none -interaction=nonstopmode paper.tex
