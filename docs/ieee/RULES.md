# IEEE conference paper rules used by this repository

Fetched 2026-12-12 from IEEE Author Center:

- https://conferences.ieeeauthorcenter.ieee.org/write-your-paper/structure-your-paper
- https://conferences.ieeeauthorcenter.ieee.org/write-your-paper/meet-ieee-xplore-requirements
- https://www.ieee.org/conferences/publishing/templates

Local copies:

- `docs/ieee/rules/structure-your-paper.html`
- `docs/ieee/rules/meet-ieee-xplore-requirements.html`
- `docs/ieee/IEEEtran_HOWTO.pdf`

## Structural rules

- Use the IEEE conference template. This paper uses
  `\documentclass[conference]{IEEEtran}`.
- Two columns, US Letter, 10 pt body, Times-like fonts.
- Title, authors, affiliations, abstract, and index terms use the IEEEtran
  environments.
- Abstract: one paragraph, at most 250 words, self-contained, with no
  abbreviations, footnotes, references, or mathematical equations.
- Index terms: 3 to 5 terms, alphabetical.
- Section headings: numbered with Roman numerals.
- Table captions above tables; figure captions below figures.
- References: numbered in order of first citation; every listed reference must
  be cited.

## PDF/Xplore checks

- PDF version 1.4 or later.
- All fonts embedded or subset.
- No encryption, bookmarks, links, crop marks, or attachments.
- Page size US Letter.

## Venue-specific rule

Page limits are set by the conference, not by IEEE. This repository uses a
six-page limit for the current target.

## Checker

`scripts/check-ieee-paper.py` checks the source and compiled PDF:

- abstract length and forbidden content;
- index-term count and alphabetical order;
- citation-first-appearance order;
- IEEEtran conference class;
- page count, page size, PDF version;
- embedded fonts;
- overfull boxes.
