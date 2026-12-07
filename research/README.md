# Research corpus

This directory records the evidence and design constraints for Vizier's Magic
implementation. It distinguishes authoritative rules, Oracle card text,
card-specific rulings, tournament policy, and engineering interpretation. That
separation matters: a card ruling explains an interaction, but neither it nor
tournament policy silently replaces the Comprehensive Rules.

## Contents

- `sources.md`: source hierarchy, provenance, refresh policy, and legal notes.
- `rules-engine-notes.md`: implementation-focused reading of the current
  Comprehensive Rules.
- `hard-rulings.md`: adversarial interactions to turn into executable tests.
- `card-data.md`: Oracle-card schema, ingestion policy, and coverage rules.
- [MTGJSON assessment](mtgjson.md): supplemental catalog/product sources,
  import/export boundaries and a separately pinned comparison corpus.
- `networking.md`: authoritative-server and multi-client protocol research.
- `catalog-summary.json`: machine-generated coverage report for the local
  Oracle and rulings snapshots.
- `hard-card-evidence.json`: ignored, machine-generated Oracle text and source
  rulings for cards named in the adversarial test catalog.
- `snapshot-manifest.json`: machine-generated hashes and upstream timestamps.
- `snapshots/`: ignored local copies of upstream documents and bulk datasets.

## Reproduce and verify

Run from the repository root:

```sh
python3 scripts/sync_research.py restore
python3 scripts/sync_research.py verify
```

Restore downloads only the releases named in the tracked manifest and checks
their hashes. To restore the matched card compiler inputs, run
`python3 scripts/sync_research.py restore oracle_grammar_faces oracle_grammar_source`.
The two entries pin the published AST archive and the exact raw Oracle source
used by its exporter. The sourced set membership and research reports have
their own pins. `refresh` discovers new research releases and retains the
compiler's release pins until Vizier adopts a new grammar release.

Verification checks all pinned asset hashes, parses the research Oracle and
ruling rows, checks ruling foreign keys, and compares the derived reports.
`verify-tracked` checks manifest and summary provenance without the ignored
snapshots.

The snapshot is a research input, not runtime state. Production builds should
compile a reviewed snapshot into the engine's own immutable card-definition
format and pin its content hash in match records.
