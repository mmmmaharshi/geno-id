# GenoID submission bundle

Assembled 2026-12-11. This bundle is ready for manual submission. It does not
claim acceptance, publication, citation, or adoption.

## Contents

| Path | What it is |
|---|---|
| `preprint/paper.pdf` | IEEEtran journal manuscript, 10 pages |
| `preprint/paper.tex` + `IEEEtran.cls` | Paper source for arXiv or a venue |
| `theory-note/theory-note.pdf` | Supplementary theory note, 7 pages |
| `theory-note/theory-note.md` | Theory-note source |
| `draft/draft-genoid-structured-uuidv8-00.txt` | Internet-Draft text for Datatracker |
| `draft/...md` + `...xml` | Internet-Draft source and rendered XML |
| `test-vectors/vectors.json` | Descriptor, key, valid and invalid UUIDs |
| `test-vectors/verify.py` | Independent vector verifier |
| `formal/ConstraintGraph.tla` + `.cfg` + `tlc-output.txt` | TLA+ model and TLC result |
| `npm/manohar_maharshi-genoid-1.31.1.tgz` | Built and smoke-tested npm tarball |

## One-command verification

From the repository root:

```bash
bash submission/verify.sh
```

The script checks every required file, runs the test-vector verifier, parses the
draft XML, checks PDF page counts, checks the npm tarball metadata and relational
exports, checks the TLC result, and verifies `MANIFEST.sha256`.

Expected final line:

```
SUBMISSION BUNDLE VERIFIED
```

## Manual submission steps

These steps need your accounts. The agent cannot submit or publish for you.

### 1. Internet-Draft

1. Sign in at <https://datatracker.ietf.org/>.
2. Upload `draft/draft-genoid-structured-uuidv8-00.txt`.
3. Use document name `draft-genoid-structured-uuidv8-00`, category
   Informational, no working group, no IETF consensus.
4. Confirm the submission by email.

### 2. Preprint

1. Use an arXiv account with endorsement for `cs.CR` or `cs.DB`, or use another
   preprint server or venue.
2. Upload `preprint/paper.pdf`; upload `preprint/paper.tex` and
   `preprint/IEEEtran.cls` if source is requested.
3. Upload `theory-note/theory-note.pdf` as a supplementary note, or submit it
   separately.
4. Record the arXiv or venue identifier in the repository README and
   `CITATION.cff` after acceptance.

### 3. npm package

```bash
npm login
npm publish submission/npm/manohar_maharshi-genoid-1.31.1.tgz --access public
npm view @manohar_maharshi/genoid version
```

The tarball was built from the verified Wasm bridge and both smoke suites pass.
Publishing needs the package owner token and the `@manohar_maharshi` scope.

### 4. Community review

Send the paper and draft links to the relevant IETF list, a systems or security
venue, and the UUID/RFC 9562 community. Ask for review; do not describe the work
as accepted or peer reviewed before it is.

## Provenance

- The main paper passed `check-paper` and the evidence gate: 50 artifact paths,
  14 metric claims.
- The Wasm bridge rebuilds from source; ESM and CJS smoke suites pass.
- The test vectors are independently verifiable with only Python's standard
  library.
- The TLA+ model reports `No error has been found` (70 states generated,
  46 distinct).
