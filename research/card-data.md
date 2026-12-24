# Oracle cards and rulings

## What is covered

The card source that Oracle Grammar publishes with each release is the project's
text reference. It is Scryfall's `oracle_cards` product at the timestamp that
Oracle Grammar parsed, so the text and the parsed faces always agree. The
release of 2026-12-19 verified as:

- 39,415 rows and 39,415 unique Oracle IDs;
- 38,906 unique top-level names;
- 6,779 additional card faces;
- 24 layouts, including ordinary, split, flip, transform, modal double-faced,
  meld, adventure, class, saga, prototype, case, omen, `prepare`, and
  `front_card` reference records;
- 80,941 ruling rows concerning 20,387 Oracle IDs, with no orphan foreign keys.

The generated `catalog-summary.json` is authoritative for exact current counts.
The full gzip JSONL files reside in `research/snapshots/`, and
`snapshot-manifest.json` pins their URL, upstream timestamp, byte count, and
SHA-256. The ignored `hard-card-evidence.json` makes the smaller adversarial
subset reviewable without scanning the full corpus.

This is one representative printing per Oracle ID, not every physical printing,
language, art treatment, or historical wording. It cannot tell which cards
belong to a set, so Vizier also pins Scryfall's `default_cards`, a separate
catalog keyed by printing ID. Never overload Oracle ID with printing identity.

New printings and rulings move alone:

```sh
python3 scripts/sync_research.py refresh default_cards rulings
python3 scripts/card-corpus-coverage.py --sets
```

The second command prints the sets that now need an import with
`scripts/update-card-set.sh`; refresh the imported sets in the same change. A
new Oracle Grammar release moves the card text and the parsed faces together.

Vizier's own older `oracle_cards` download stays pinned only as the release
that compliance cases and set records name.

## Identity rules

- `CardDefinitionId`: internal dense ID assigned by a content-addressed cardpack.
- `oracle_id`: stable external semantic identity and update join key.
- `printing_id`: optional cosmetic/product identity; never selects game logic.
- `ObjectId`: fresh generational runtime identity. A zone change normally
  creates a new object under CR 400.7 even when the physical card is unchanged.
- `CardComponentId`: identifies faces or meld components without pretending a
  multi-card merged object is one physical card.

Names are display/search data, not primary keys. The current snapshot itself has
more Oracle IDs than unique names. Face names, interchangeable names, renamed
types, and localization make string identity unsafe.

## Ingestion model

Keep three representations and do not use the raw JSON object as live match
state:

1. **Raw snapshot.** Lossless gzip JSONL, immutable and hash-pinned.
2. **Normalized source record.** Only rules-relevant source fields: Oracle ID,
   names/faces, layout, mana cost, color indicator, type line, Oracle text,
   power/toughness/loyalty/defense/hand/life modifiers, keywords, produced mana,
   component relationships, and game availability. Preserve unknown upstream
   fields in an audit sidecar so schema drift is visible.
3. **Compiled cardpack.** Dense integer IDs, interned strings and symbols,
   parsed characteristics, ability IR/bytecode, native-handler references, and
   a coverage status. The immutable file is memory-mapped or loaded once and
   shared by every match.

Multi-face fields may live on `card_faces` rather than at top level. A missing
mana cost differs from `{0}`; nonnumeric `*` power/toughness is an expression;
reminder text is not the rules implementation; and some objects legitimately
have no Oracle text. Tokens and emblems are game objects but are not cards under
CR 108.2b.

## Text is not executable semantics

Having Oracle text for every card does not imply correct emulation of every
card. The compiler assigns every Oracle ID one explicit status:

- `DataOnly`: characteristics are known but one or more abilities are not
  executable;
- `Parsed`: text maps completely to typed effect IR;
- `Native`: a reviewed Rust handler covers semantics that the IR cannot express;
- `Unsupported`: intentionally excluded physical/manual/dexterity, ante, or
  unbounded external-content behavior, with a reason code;
- `Verified`: executable and covered by conformance fixtures for every ability.

Deck admission for an automated match must require `Verified` (or an explicitly
configured lower tier). It must never accept a card and silently skip text. A
coverage report grouped by set, layout, keyword, and reason is a release gate.

## Compiler pipeline

1. Validate gzip and JSONL framing, required IDs, UUID shapes, uniqueness, face
   topology, ruling foreign keys, and upstream schema keys.
2. Normalize Unicode and line endings only for parsing; retain exact source text
   for audit and display.
3. Lex mana symbols, names, numbers, punctuation, ability words, keyword
   parameters, reflexive triggers, intervening-if clauses, targets, durations,
   and zone references.
4. Parse to typed clauses. Resolve self-references to an object variable, not a
   copied name string.
5. Lower to a small effect IR: select/choose, validate, pay, move, create,
   modify, replace/prevent, trigger, schedule, copy, reveal, randomize, and
   branch/repeat.
6. Link named tokens, predefined tokens, linked abilities, card-name references,
   and native handlers by IDs.
7. Emit deterministic compiled bytes and coverage diagnostics. Hash both source
   inputs and compiler version into the cardpack ID.
8. Run every compiled card through structural, round-trip, determinism, and
   curated interaction tests before promotion.

Never use runtime regex matching of Oracle prose to decide rules. Parsing is a
build-time compiler job, and ambiguous constructs fail closed for review.

## Updates and format legality

Oracle updates must produce a semantic diff: changed characteristic, changed
ability AST, changed ruling only, new card, retired external ID, or upstream
schema change. A human approves changes that alter compiled behavior.

Legality, rotation windows, deck-size rules, sideboards, restricted cards, and
digital rebalances are a separate versioned format package. The current
Scryfall `legalities` field is useful input but is not a historical policy
record and cannot reproduce an old match by itself.
