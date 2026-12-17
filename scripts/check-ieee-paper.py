#!/usr/bin/env python3
"""Check paper/paper.tex and paper/paper.pdf against the stored IEEE rules."""
from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEX = ROOT / "paper" / "paper.tex"
PDF = ROOT / "paper" / "paper.pdf"
LOG = ROOT / "paper" / "paper.log"
MAX_PAGES = 16

ABBREVIATIONS = [
    "RFC", "UUID", "CSPRNG", "GA", "NIST", "Wasm", "OS", "API", "DB",
    "HMAC", "PRNG", "RNG", "SQL", "DBMS", "JS", "WASM",
]


def fail(msg: str) -> None:
    print(f"FAIL: {msg}")


def ok(msg: str) -> None:
    print(f"PASS: {msg}")


def strip_tex(text: str) -> str:
    text = re.sub(r"\\[a-zA-Z]+\*?(\[[^]]*\])?(\{[^}]*\})?", " ", text)
    text = text.replace("~", " ").replace("{", " ").replace("}", " ")
    return re.sub(r"\s+", " ", text).strip()


def main() -> int:
    if not TEX.exists() or not PDF.exists():
        fail("paper.tex or paper.pdf missing")
        return 1
    src = TEX.read_text()
    good = True

    if "\\documentclass[journal]{IEEEtran}" in src:
        ok("IEEEtran journal class")
    elif "\\documentclass[conference]{IEEEtran}" in src:
        ok("IEEEtran conference class")
    else:
        fail("not an IEEEtran class")
        good = False

    a0 = src.find("\\begin{abstract}")
    a1 = src.find("\\end{abstract}", a0)
    if a0 < 0 or a1 < 0:
        fail("abstract environment missing")
        return 1
    abstract = src[a0 + len("\\begin{abstract}"):a1]
    words = len(strip_tex(abstract).split())
    if words <= 250:
        ok(f"abstract words={words} (<=250)")
    else:
        fail(f"abstract words={words} (>250)")
        good = False
    bad = [a for a in ABBREVIATIONS if re.search(rf"\b{re.escape(a)}\b", strip_tex(abstract))]
    if bad:
        fail("abstract contains abbreviations: " + ", ".join(bad))
        good = False
    else:
        ok("abstract abbreviations: none")
    if re.search(r"\$|\\cite|\\ref|\\eqref|\\begin\{equation", abstract):
        fail("abstract contains math/reference markup")
        good = False
    else:
        ok("abstract math/references: none")

    k0 = src.find("\\begin{IEEEkeywords}")
    k1 = src.find("\\end{IEEEkeywords}", k0)
    if k0 < 0 or k1 < 0:
        fail("IEEEkeywords environment missing")
        good = False
    else:
        terms = [t.strip() for t in src[k0 + len("\\begin{IEEEkeywords}"):k1].split(",") if t.strip()]
        if 3 <= len(terms) <= 5:
            ok(f"index terms={len(terms)} (3..5)")
        else:
            fail(f"index terms={len(terms)} (need 3..5)")
            good = False
        if terms == sorted(terms, key=str.casefold):
            ok("index terms alphabetical")
        else:
            fail("index terms not alphabetical")
            good = False

    body = src[src.find("\\begin{document}"):src.find("\\begin{thebibliography}")]
    order: list[str] = []
    for m in re.finditer(r"\\cite(?:\[[^]]*\])?\{([^}]*)\}", body):
        for key in m.group(1).split(","):
            key = key.strip()
            if key and key not in order:
                order.append(key)
    bib = re.findall(r"\\bibitem\{([^}]+)\}", src)
    if order != bib:
        fail("references are not in first-citation order")
        good = False
    else:
        ok("references in first-citation order")
    uncited = [k for k in bib if k not in order]
    if uncited:
        fail("uncited references: " + ", ".join(uncited))
        good = False
    else:
        ok("all references cited")

    info = subprocess.run(["pdfinfo", str(PDF)], capture_output=True, text=True).stdout
    pages = int(re.search(r"^Pages:\s+(\d+)", info, re.M).group(1))
    if pages <= MAX_PAGES:
        ok(f"pages={pages} (<= {MAX_PAGES})")
    else:
        fail(f"pages={pages} (> {MAX_PAGES})")
        good = False
    if "612 x 792" in info:
        ok("page size US Letter")
    else:
        fail("page size is not US Letter")
        good = False
    version = re.search(r"^PDF version:\s+([0-9.]+)", info, re.M)
    if version and version.group(1) >= "1.4":
        ok(f"PDF version {version.group(1)}")
    else:
        fail("PDF version older than 1.4")
        good = False
    if "Encrypted:       no" in info:
        ok("not encrypted")
    else:
        fail("PDF is encrypted")
        good = False

    fonts = subprocess.run(["pdffonts", str(PDF)], capture_output=True, text=True).stdout.splitlines()
    bad_fonts = []
    for line in fonts[2:]:
        parts = line.split()
        if len(parts) >= 5 and parts[-5] != "yes":
            bad_fonts.append(parts[0])
    if bad_fonts:
        fail("fonts not embedded: " + ", ".join(bad_fonts))
        good = False
    else:
        ok("all fonts embedded")

    overfull = LOG.read_text(errors="ignore").count("Overfull") if LOG.exists() else 0
    if overfull == 0:
        ok("overfull boxes=0")
    else:
        fail(f"overfull boxes={overfull}")
        good = False

    return 0 if good else 1


if __name__ == "__main__":
    raise SystemExit(main())
