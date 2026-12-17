#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
tmpdir=$(mktemp -d)
trap 'rm -rf "$tmpdir"' EXIT

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

need() {
  [ -s "$1" ] || fail "missing or empty: $1"
}

for f in \
  README.md \
  preprint/paper.pdf \
  preprint/paper.tex \
  preprint/IEEEtran.cls \
  theory-note/theory-note.pdf \
  theory-note/theory-note.md \
  draft/draft-genoid-structured-uuidv8-00.txt \
  draft/draft-genoid-structured-uuidv8-00.md \
  draft/draft-genoid-structured-uuidv8-00.xml \
  test-vectors/vectors.json \
  test-vectors/verify.py \
  formal/ConstraintGraph.tla \
  formal/ConstraintGraph.cfg \
  formal/tlc-output.txt \
  MANIFEST.sha256; do
  need "$f"
done

cmp -s ../paper/paper.tex preprint/paper.tex \
  || fail "preprint source is not the gated paper"

python3 test-vectors/verify.py

python3 - <<'PY'
from pathlib import Path
text = Path("draft/draft-genoid-structured-uuidv8-00.xml").read_text()
assert text.startswith("<?xml"), "draft XML lacks an XML declaration"
assert "<rfc" in text or "<internet-draft" in text, "draft XML lacks an RFC root"
print("draft XML: rendered structure present")
PY

grep -q "draft-genoid-structured-uuidv8-00" draft/draft-genoid-structured-uuidv8-00.txt \
  || fail "draft text lacks its document name"
grep -q "Internet-Draft" draft/draft-genoid-structured-uuidv8-00.txt \
  || fail "draft text lacks the Internet-Draft header"
grep -Fq '\begin{document}' preprint/paper.tex \
  || fail "paper source lacks a document body"

if command -v pdfinfo >/dev/null 2>&1; then
  paper_pages=$(pdfinfo preprint/paper.pdf | awk '/^Pages:/ {print $2}')
  note_pages=$(pdfinfo theory-note/theory-note.pdf | awk '/^Pages:/ {print $2}')
  [ "${paper_pages:-0}" -ge 4 ] && [ "${paper_pages:-0}" -le 16 ] \
    || fail "paper PDF page count out of range: ${paper_pages:-missing}"
  [ "${note_pages:-0}" -ge 4 ] && [ "${note_pages:-0}" -le 12 ] \
    || fail "theory-note page count out of range: ${note_pages:-missing}"
  echo "PDFs: paper=${paper_pages} pages, theory note=${note_pages} pages"
else
  echo "SKIP: pdfinfo not installed; page counts not checked"
fi

if grep -Eiq "nobel|worldwide recognition|turing-level|option [ABC] in the research" theory-note/theory-note.md; then
  fail "theory note contains submission-inappropriate meta commentary"
fi

tarball=$(find npm -maxdepth 1 -name '*.tgz' -print -quit)
[ -n "$tarball" ] || fail "npm tarball missing"
tar -xOf "$tarball" package/package.json > /dev/null \
  || fail "npm tarball lacks package.json"
tar -xOf "$tarball" package/wasm/genoid_wasm.d.ts > "$tmpdir/wasm.d.ts" \
  || fail "npm tarball lacks wasm typings"
grep -q "genRelationalGenoID" "$tmpdir/wasm.d.ts" \
  || fail "npm tarball wasm typings lack genRelationalGenoID"
tar -xOf "$tarball" package/index.d.ts > "$tmpdir/index.d.ts" \
  || fail "npm tarball lacks wrapper typings"
grep -q "RelationalIdGenerator" "$tmpdir/index.d.ts" \
  || fail "npm tarball wrapper typings lack RelationalIdGenerator"

python3 - "$tarball" <<'PY'
import json
import sys
import tarfile

with tarfile.open(sys.argv[1], "r:gz") as archive:
    meta = json.load(archive.extractfile("package/package.json"))
    names = archive.getnames()
assert meta["name"] == "@manohar_maharshi/genoid", meta["name"]
assert meta["version"] == "1.31.1", meta["version"]
print("npm tarball: %s@%s, %d files" % (meta["name"], meta["version"], len(names)))
PY

grep -q "No error has been found" formal/tlc-output.txt \
  || fail "TLC output does not report a clean run"

sha256sum -c --quiet MANIFEST.sha256
echo "SUBMISSION BUNDLE VERIFIED"
