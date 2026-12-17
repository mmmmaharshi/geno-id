# Prize assessment and impact path

Status: honest assessment, 2026-12-12. This file is a strategy note, not a claim
of any award.

## 1. The literal objective cannot be engineered

A Nobel Prize and a Turing Award are not paper properties. They are awarded, years
after the fact, for (a) a conceptual advance that changes how a field thinks, or
(b) a validated public good at scale. No manuscript, benchmark, or repository can
guarantee either. Claiming otherwise would be dishonest and would damage the work.

What can be engineered is the *evidence and adoption surface* that makes a prize
possible. This note separates what the repository already does, what remains
technical, and what only the authors can do.

## 2. How the current work maps to the two prizes

**Turing-shaped contribution (systems/PL).** The strongest candidate is the exact
constraint compiler: declarative RFC 9562 v8 layouts, exact bounded-draw repair,
exact relational sampling, and a workload-driven allocator. Its scientific content
is a composition of known ideas (Smith's rule, Lemire draws, factor graphs) applied
to a new object. That is a solid systems paper, not yet a field-changing result.
The gap to a Turing-shaped claim is a *new general theorem or abstraction* that
others adopt, not a better UUID.

**Nobel-shaped contribution (peace/public good).** The only credible path is the
identity-credential programme in `docs/moonshot/verifiable-identity.md`: offline,
unlinkable, coercion-resistant credentials for people without documents. A Peace
Prize requires a field-validated public good, independent evaluation, and
institutional adoption. The prototype is a technical core; the prize claim would
rest on the pilot, not the cryptography.

## 3. What is already true (evidence in this repository)

- The manuscript is 6 pages, IEEEtran, with zero overfull boxes and all fonts
  embedded; it passes `check-paper` and the IEEE script.
- The nine-gate pipeline passes: fmt, clippy, tests, paper lint, evidence check,
  rejection sweep, export, CI benchmark, Wasm bridge smoke.
- 62 evidence artifacts and 14 metric claims are checked by `verify-evidence`.
- The formal core (Lean) proves admissibility, the exact-redraw index bijection,
  the keep-plus-redraw weight identity, the general k-field mixed-radix
  encode/decode roundtrip, and composition invertibility: 229 theorems,
  `propext`/`Quot.sound` only. Exact uniformity of the shipped repair
  also has an exhaustive preimage check and 200k-draw statistical checks.
- Sixteen golden streams (16,000 UUIDs) regenerate byte-for-byte in an
  independent Python implementation, including 3,000 from the shipped
  two-parent generator and 3,000 from the joint sampler; a Rust test pins
  the shipped streams to production.
- The joint path is exposed through the Wasm/npm bridge (`genJointGenoID`,
  `genJointMany`) and recorded in every browser-matrix cell. Local Linux
  Chromium/Firefox/WebKit: joint single call 36.3k/357.1k/357.1k vs
  14.3k/33.6k/41.7k two-parent IDs/s; 50k joint batch 36.4k/526.3k/537.6k
  IDs/s; 1000/1000 field checks per engine, zero page errors. WebKit ran via
  its WPE bundle with the missing Linux libraries extracted under /tmp.
- A Zipfian 4096-tenant workload (exponent 1.0, 200k rows) keeps the planned
  layout's win at 12.6x (probe) and 7.4x (hottest tenant) with insert parity.
- The relational/tag theory has a 200k-identifier prototype, a TLA+ model, and
  Lean counting proofs.
- The submission bundle (preprint, Internet-Draft, test vectors, TLA+ model, npm
  tarball) verifies with one command.

## 4. The three real bottlenecks

1. **Independent validation.** Every number is produced by the authors. The
   manuscript says so. A prize case needs third-party replication and review.
2. **Adoption.** A UUID layout wins only if systems emit and read it. One
   production deployment with published results is worth more than another
   benchmark table.
3. **A field pilot (Nobel path).** Ethics approval, a humanitarian partner,
   funding, and 10,000 participants. These are user-only inputs.

## 5. Falsifiable next milestones

Technical (can be done in the repository):
- [ ] Independent reimplementation by someone outside the project, reproducing
      the golden vectors and the uniformity claim.
- [ ] A production-shaped deployment study: one service, one database, one
      quarter, with before/after latency, storage, and operational incidents.
- [ ] A general treewidth sampler with a machine-checked correctness proof
      (currently only instances and the counting recurrence are proved).

Institutional (user-only):
- [ ] Submit the preprint and the Internet-Draft; record the identifiers.
- [ ] Recruit two external reviewers or a university collaborator.
- [ ] For the identity programme: ethics/IRB approval, a humanitarian partner,
      a 10,000-person protocol, and pre-registered metrics.

## 6. What not to do

- Do not add "Nobel" or "Turing" to the paper, README, or cover letter.
- Do not claim peer review, acceptance, or deployment that has not happened.
- Do not trade a precise, bounded claim for a broad, unsupported one. The
  manuscript's credibility is its main asset.

## 7. Bottom line

The repository is a credible, reproducible systems paper with an unusual amount of
verification for its size. That is the correct foundation. The prize, if it ever
comes, will come from independent validation and adoption that no code change can
manufacture. The highest-value next action is to submit, replicate, and deploy —
all of which need the authors' accounts, partners, and time.
