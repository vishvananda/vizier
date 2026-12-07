# MTGJSON as a source and interchange format

Research date: September 22, 2026. Recommendation: retain Scryfall for the
compiler's default source; use MTGJSON as a supplemental catalog and product
source. Do not change card admission as part of this research.

## What would change

Our current input is structured Scryfall JSONL, not a plain Oracle-text dump.
It already contains identities, characteristics, faces, relationships and rules
text. The [compiler contract](../design/oracle-compiler.md) separates those
facts from the prose that needs semantic compilation.

MTGJSON's [Atomic model](https://mtgjson.com/data-models/card/card-atomic/)
separates types, supertypes and subtypes into arrays, but its `text` field is
still rules prose. Keywords are labels, not executable costs, targeting,
timing or effect graphs. **Changing sources would not remove our compiler,
typed IR, foundation cases or whole-card coverage requirements.**

| Need | Recommended source or representation |
|---|---|
| Oracle identities, current compiler input | Existing pinned Scryfall snapshot |
| Booster sheets, sealed products, fixed contents | Pinned MTGJSON set/product data |
| Creator-to-token art candidates | Existing Scryfall `all_parts`, supplemented by MTGJSON token links |
| Cross-catalog lookup, optional external import | MTGJSON adapter into the same normalized source model |
| External catalog export | A documented MTGJSON-compatible metadata view, if a consumer needs it |
| Executable/custom card behavior, coverage and replay | Vizier's own versioned source and compiled formats |

The [set model](https://mtgjson.com/data-models/card/card-set/) adds printing,
finish and related-card metadata. Its
[booster sheets](https://mtgjson.com/data-models/booster/booster-sheet/) carry
weighted membership and duplicate policy, and
[sealed products](https://mtgjson.com/data-models/sealed-product/) describe
product contents. This fits the existing
collection source plan in the hosted service;
we should implement that plan rather than introduce a competing catalog owner.

## Captured evidence

[mtgjson-assessment.json](mtgjson-assessment.json) pins ten compressed files
from build `5.3.0+20260922`: AtomicCards and ARN, ATQ, LEG, DRK, FEM, ICE, EMN,
ELD and ZNR. All upstream compressed-file SHA-256 checks passed. The retained
files total 55,872,229 bytes and are ignored under
`research/snapshots/mtgjson-2026-09-22/`.

The comparison uses the existing August 22 Scryfall Oracle snapshot, identified
by its digest in the report. It does not refresh that source or compile cards.

- All 1,196 printing/face rows in the six legacy set samples join to a pinned
  Scryfall Oracle ID. Each sample also has booster configuration and sealed
  product records. This checks semantic identity joins, not printing inventory
  joins or historical collation accuracy.
- AtomicCards contains 36,242 face records, 35,282 name groups and 35,265
  distinct Oracle IDs. It is not one row per Oracle ID. There are 281 rows
  whose Oracle IDs are absent from our older snapshot, and 3,627 pinned
  Scryfall identities absent from AtomicCards. These are scope/freshness
  questions, not evidence that either source is wrong.
- EMN has 223 card rows but 208 distinct Scryfall printing IDs; ZNR has 460
  rows but 407 printing IDs. Multiple faces must not become duplicate physical
  cards or independent engine definitions by accident.
- The report compares nine raw characteristic/text fields. Of 35,961 joined
  Atomic rows, 32,136 match all nine and 3,825 differ. These are **raw field
  differences, not semantic failures**: missing versus empty values, face
  field placement and the different snapshot dates need separate handling.

Inspection confirms concrete examples: a land's absent `manaCost` versus an
empty Scryfall cost, a vanilla creature's absent `text` versus an empty Oracle
string, and adventure colors stored at different levels. Dragon Engine's type
line differs as well (Dragon Construct versus Construct), which needs an
Oracle-update review, not a format-normalization rule. Of the 3,627 identities
missing from AtomicCards, 2,243 are art-series records, 910 tokens, 291
front-card references, 87 emblems and 80 double-faced tokens; the remaining
16 are normal/flip records. AtomicCards alone would shrink the research scope.

The probe deliberately preserves these differences. It neither replaces a
missing mana cost with `{0}` nor silently supplies face-local fields from the
parent. It joins by Oracle ID; names are used only to locate a face inside an
already joined card. It does not yet prove normalization or compiler parity.

## Import and export boundaries

The [identifier model](https://mtgjson.com/data-models/identifiers/) provides
`scryfallOracleId` for semantic identity and `scryfallId` for printing identity.
Both are optional in the schema. MTGJSON UUIDs belong in the external identity
map, not in place of `CardDefinitionId`, `ObjectId` or Oracle ID. Do not join
globally by AtomicCards' name-map keys or invent missing upstream IDs.

An import adapter should retain raw records and provenance, reconstruct faces
and meld relationships, and lower to the existing source model. It must use
the same compiler, diagnostics and admission checks as Scryfall. Structured
type arrays could remove a small parsing step, but do not justify a second
semantic compiler or a migration of existing coverage identities.

Export has two distinct meanings. Re-exporting retained upstream metadata can
preserve its unknown fields. Exporting a compiled Vizier card as MTGJSON cannot
preserve executable IR, foundation evidence, custom mechanics or replay state
in the documented upstream schema. If needed, provide a metadata projection
with explicit losses and a separate Vizier sidecar; do not advertise a lossless
engine round trip or mint apparent MTGJSON identities for custom cards.

MTGJSON's [FAQ](https://mtgjson.com/faq/) identifies Scryfall among its inputs,
so agreement is a useful consistency check, not independent rules proof.
The project publishes an [MIT license](https://mtgjson.com/license/); that does
not change our existing policy for Wizards card content, art and attribution.
Keep full snapshots out of Git and retain the source/license record.

## Follow-up acceptance checks

1. For collection ingest, join every sheet member through Scryfall printing ID
   against the pinned printing inventory. Reject missing or ambiguous joins;
   audit early print sheets separately.
2. Before adding a compiler adapter, classify the observed differences and
   compare same-date inputs where possible. Cover split, transform, modal,
   adventure, meld, tokens, digital variants and non-card reference records.
   Preserve missing versus zero costs, face colors, relationship topology and
   ruling-source provenance. Unknown layouts must fail closed.
3. Prove normalized-source and compiled-output parity for existing supported
   cards, then round-trip any claimed export format. Keep unknown-field audit
   sidecars. No class membership or support promotion follows from import.
4. Only adopt MTGJSON as the default after showing a concrete coverage,
   correctness or maintenance benefit beyond the product data we already need.

These are source/collection follow-ups, not blockers for foundation-driven
card intake. The consolidation's compiler, rendering and template work remains
necessary with either source.

## Token art is another useful supplemental use

The captured set files contain `relatedCards.tokens` links and token records
with Scryfall printing identifiers. For example, EMN's Desperate Sentry links
to MTGJSON token UUID `97d1206f-a2e2-5a25-b24b-ff685b87d47e`, whose Eldrazi
Horror record names printing `11d25bde-a303-4b06-a3e1-4ad642deae58`. That is a
usable printing-to-image route under our existing art delivery policy.

The [token-link assessment](mtgjson-token-assessment.json) checks all nine set
samples against our pinned August 27 Scryfall `default_cards` file. It finds
166 forward-link occurrences, all UUID-shaped. Of those, 140 resolve in the
43 captured token/reference records, and **all 140 select the same printing
already present in that creator printing's Scryfall `all_parts` token links**.
The other 26 point outside this bounded token index. This sample establishes
that we can begin token-art selection using existing Scryfall inputs; it does
not establish a coverage advantage for MTGJSON. A full cross-set comparison
would be needed to measure extra associations.

There is a schema documentation discrepancy worth preserving: the
[Related Cards documentation](https://mtgjson.com/data-models/related-cards/)
describes `tokens` as names, but the captured build uses UUIDs. Its
`reverseRelated` values are names. The
[token model](https://mtgjson.com/data-models/card/card-token/) provides the
record's UUID, identifiers, characteristics and artist information. Validate
actual pinned records; do not use reverse names as authoritative identity joins.

Legacy set files are not self-contained token catalogs: LEG and FEM have
forward links but no local token rows, and ICE has neither in this capture.
Missing links do not prove a card cannot create tokens. Resolving cross-set
links needs a broader pinned token index, not name guessing or a runtime API
lookup. The set `tokens` array can also contain checklist/reference records;
membership in that array alone does not prove a playable token shape.

The current browser presentation loader maps supported card definitions to
Oracle-ID-indexed printing sidecars in `web/src/lib/content.ts`. It has no
creator-to-token art selection in that path. Compiled token identity already
includes characteristics and ability semantics (`token_key.rs`), so token art
should get a separate presentation mapping rather than changing token rules.

Add a build-time token presentation owner that:

1. Collects Scryfall `all_parts` token links for the chosen source printing and
   MTGJSON forward links as additional candidates/provenance.
2. Resolves exact token printing IDs and validates candidates against the
   compiled token definition: colors, types, stats, keywords and abilities.
   A shared name such as Soldier is insufficient. Keep emblems and references
   separate; support more than one token kind per creator.
3. Selects art deterministically, preferring an appropriate source-set printing
   among compatible candidates, with stable fallback and explicit overrides.
   Carries printing ID, face and attribution in a versioned presentation
   sidecar bound to the cardpack/source releases, not in gameplay semantics.
4. Uses the existing Scryfall image-host/cache path. If a link, compatible art
   or image is absent, keeps the generated token face. No live catalog API
   call, support promotion or rule change follows from an art association.

Prove this with same-name/different-token cases, multiple tokens per creator,
cross-set references, face selection, missing art and malformed links. Also
cover token copies: their appearance may need the copied object's presentation,
not the token-maker's stock token art. The offline token-link audit is research
evidence for this follow-up, not an implemented selector.

## Reproduce

With the captured files present, verify entirely offline:

```sh
python3 research/mtgjson_probe.py verify --oracle research/snapshots/oracle-cards.jsonl.gz
python3 -m unittest discover -s research -p test_mtgjson_probe.py
python3 research/mtgjson_tokens.py verify --printings research/snapshots/default-cards.jsonl.gz
```

This supplemental corpus has its own assessment manifest; the standard
`sync_research.py` commands do not restore or verify it. Each entry records its
URL, digest, size and upstream build metadata. The upstream `/api/v5/` URLs
are rolling, not immutable archives. A later download must match the recorded
digest to count as a restore; otherwise retain the old bytes or record a new
capture explicitly. Do not silently update this report to accept new bytes.

For a new assessment, run `capture` with an unused `--report` path. The tool
checks upstream checksums and rejects mixed builds or replacement of different
same-day snapshot bytes. Capture is opt-in network access; `verify` does not
fetch. The tests cover identity joins, face records, missing costs, checksum
failure, offline loading, overwrite refusal and exact token-printing links.
`mtgjson_tokens.py report` writes a new offline token assessment to an unused
`--report` path; its `verify` mode checks both source digests and derived data.
