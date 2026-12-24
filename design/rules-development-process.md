# Rules and Card Development Process

Status: normative

Use this process to add a card, expand a mechanic, or repair rules behavior.
The goal is a complete card that enters through Oracle compilation, executes
through typed rule contracts, and carries evidence at the layer that owns each
behavior.

An ordinary card change should touch content, compliance cases, and one
per-card support shard. A missing reusable rule concept may also touch the IR
and engine. A card must not acquire its own runtime dispatch path solely
because its Oracle wording is unique.

## 1. Start with the complete card

Start from the checked audit for the set being changed:

```text
scripts/update-card-set.sh --check SET
```

For a batch spanning sets, pass their codes together, for example
`scripts/update-card-set.sh --check ARN ATQ`. The command verifies the pinned
printing snapshot and reads it once for the batch, then checks each set's
membership and original-printing provenance. It still refreshes and compares
each compiler audit. The importer reuses a decoded selection keyed by the
verified snapshot bytes, reader implementation and requested sets. It verifies
the full snapshot hash and checks current support/provenance on cache hits;
it does not cache validation results. The disposable cache holds one selection,
at most 16 MiB, under `target/card-sets/membership-cache.json`.

After changing the snapshot reader or cache, compare it with the full scan:

```text
python3 scripts/manage-card-set.py --set-code ARN --set-code ATQ \
  import-membership --check --snapshot-cache checked
```

Use `--snapshot-cache fresh` for uncached diagnostics. Missing, damaged,
oversized or stale entries fall back to the full reader. Snapshot-absent checks
retain the tracked-artifact and compiler-hash validation used by single-set
checks.

`fixtures/cards/sets/<SET>/audit.json` records every blocker on each complete
Oracle identity, groups exact ability clauses, and ranks reusable semantic
clusters by complete-card unlocks. The 2ED compatibility path remains
`fixtures/cards/unlimited-audit.json`. Prefer a cluster with several complete
unlocks over one that merely touches many still-blocked cards. Use the scaffold
when blank case-pair and support drafts are useful:

```text
python3 scripts/scaffold-card-cluster.py --set-code SET \
  --route A --delivery-scope card-local \
  fixtures/cards/sets/<SET>/audit.json RANK SLUG
```

The default scaffold rank selects `semantic_clusters`; pass `--gap exact` for
one normalized diagnostic group. Drafts mirror independently owned foundation,
set-case, and per-card support paths under `target/card-sets/<SET>/scaffolds`.
They never edit a generated aggregate.

Use the named-batch scaffold when the queue includes identities that already
parse and therefore have no audit gap rank:

```text
python3 scripts/scaffold-card-batch.py --set-code SET \
  --route A --delivery-scope card-local \
  fixtures/cards/sets/<SET>/audit.json BATCH-SLUG ORACLE_ID...
```

Both commands require the reviewed route and delivery scope before they write
drafts. They record the representation-review start, serialization owner,
reserved format boundaries, and pending per-card focused-evidence time. The
generated batch-close template carries those fields into publication review.

Before scoping the change, read the complete normalized card source. Collect
every audit row for the Oracle ID. Account for every rules paragraph,
structured characteristic, keyword, linked ability, and face. A card is not
complete when one selected audit row compiles and another clause remains
unsupported.

Write down these facts before coding:

- the card or semantic cluster;
- the existing behaviors it appears to compose;
- the missing behavior, if any;
- the reviewed Route A-E and delivery scope;
- the runtime work family it can affect, if any, and the workload row that
  measures that family;
- whether the behavior changes choices, visibility, persistence, or a public
  contract; and
- the foundation and set cases that will prove it.

A Route A card that emits an existing typed program has no runtime work-family
change. Record `none` instead of running a card-specific benchmark. A Route B-D
change that alters proposal selection, characteristic derivation, payment
search, evaluation, replay, or a resident boundary must name the affected row
before implementation so its scaling behavior is tested with the reusable
mechanic rather than inferred from one small card case.

### 1.1 Playable cards and set imports

The corpus should hold every playable paper card in the pinned Oracle
snapshot. `scripts/card_corpus.py` owns the rule. Set imports apply it to each
printing and the coverage report applies it to each Oracle card; both read
the same Oracle-level facts. An Oracle card is a playable paper card when:

- its layout is a card that goes in a deck. Tokens, double-faced tokens,
  emblems, art-series cards, Jumpstart front cards, planes, schemes and
  vanguards are not. Neither are sticker sheets, which "are not cards"
  (CR 123.2);
- it has an English paper printing released by the default-card snapshot date.
  Digital-only cards, including Alchemy's rebalanced `A-` printings, have none.
  Previews of unreleased products wait for a later snapshot; and
- some format lists it as legal, restricted or banned.

The legality condition decides Un-set ("funny") cards the same way as every
other card. Black-bordered Unfinity cards, Attractions included, are legal in
eternal formats and follow the Comprehensive Rules, so they count.
Silver-bordered and acorn-stamped cards are legal nowhere and rely on rules
outside the Comprehensive Rules, so they stay out. The same condition excludes
Mystery Booster playtest cards, holiday cards and challenge-deck cards. Banned
cards, such as ante and Conspiracy cards, count because the rules still define
them.

The card pipeline defers part of the corpus for now (owner decision,
2026-09-26). `card_corpus.deferral` names two kinds of playable printing: those
in a set whose Scryfall `set_type` is `funny` (the Un-sets; UNF is the only
imported one), and those with the `acorn` security stamp in any set, such as
seven Mystery Booster 2 cards. A scry foundation parked when its exemplar was
an Unfinity Attraction. The catalog reader (`catalog_sources`) keeps deferred
printings in each set's catalog, pins and statuses, and adds them to the
set's exclusions. The class sweep, the planner, gap discovery and the
dashboard's pending counts all read those exclusions, so none of them plans a
deferred card. The rule applies per printing: a card that a normal set also
prints, such as Saw in Half, stays pending under that set. Set imports,
coverage and cards already verified or released do not change, and the
campaign's approved sets still include UNF.

A set's membership is its released English paper printings of playable cards.
The importer accepts this snapshot structure and still rejects real
inconsistencies:

- Collector numbers are opaque identifiers, such as starter-deck `S7`, The
  List's `XLN-217` and Secret Lair's `VS`. Padding, `|` and control characters
  are still invalid.
- A reversible card row has no top-level Oracle ID. Its faces must name one
  Oracle card, which supplies the identity and the name.
- A set's printings may release on different days, as with set extensions and
  early concept promos. Their set name and URIs must still agree. The
  collection's release date is the date most printings share.
- A card first printed only in a digital product records its first English
  paper printing as its original printing. A card with no original printing at
  all is still an error.
- A set registered in `compliance/coverage/sets.conf` as equivalent to another
  set's suite is never imported. A second import would register its code
  twice.

Plan the remaining imports with:

```text
python3 scripts/card-corpus-coverage.py [--json PATH] [--sets]
```

The report checks both snapshot pins and gives a reason for every excluded
Oracle card. It counts the cards that imported sets and registered sets
already cover. It then plans a set for each remaining card: its original
printing set if the importer accepts that set, else its best reprint set, with
core and expansion sets first and promotional products last. The report drops
any planned set whose playable cards all arrive through other sets, starting
with promotional products. `--sets` prints the planned codes for
`scripts/update-card-set.sh`. The report names each set the importer rejects
and the cards that no other set covers.

The card pipeline keys sets by three-character codes in paths, case IDs and
agent contracts, so the importer rejects Scryfall's longer codes, which mostly
belong to promotional products. At the 2026-08-27 snapshot, 31,871 cards are
playable. Importing the 196 planned sets covers all but two of them: Sewers of
Estark and Windseeker Centaur, which appear only in `PHPR`.

## 2. Trace the production path

The current card path is:

```text
Scryfall or custom source
  -> normalized structured facts and the Oracle Grammar AST
  -> node lowering: frames, instructions and operands, one owner per AST type
  -> verified Program IR
  -> typed evaluator effects
  -> decisions, proposals, committed events, and reducer state
  -> viewer projection, checkpoint, replay, and clients
```

The [Oracle lowering reset](oracle-lowering-reset.md) defines this path and
takes precedence over this page where they differ. The compiler reports a
refusal when a node cannot lower. There is no matcher fallback. Keep new work
in the typed node owners. Do not add `AbilityAst` or `EffectSpec` variants, shape-specific renderers or card-shaped actions,
queries or selectors.

Structured and fixture-local card definitions build the Oracle AST, or
`ProgramIr` for a narrow engine test, under the reset's rule for
[sources other than Oracle text](oracle-lowering-reset.md#sources-other-than-oracle-text).
Until they move, they join at `AbilityAst` and `AbilitySpec`. They do not
own alternate game behavior.

### 2.1 Content and compiler ownership

| Concern | Primary location | Change it when |
|---|---|---|
| Source normalization | `crates/vizier-content-magic-compiler/src/source.rs`, `scryfall.rs` | The upstream source has a new typed field, layout, or component relation. |
| Source semantic AST | `crates/vizier-content-magic-compiler/src/authoring.rs` | The source grammar needs a reusable node that cannot use `SpellEffects`, `ActivatedEffects`, `TriggeredEffects`, or another existing shape. |
| Ability composition | `crates/vizier-content-magic-compiler/src/ability_spec.rs` and `ability_spec/*.rs` | The mechanic needs a reusable cost, target, trigger, condition, recipient, effect, or duration. |
| Oracle node lowering | One owner module per Oracle AST type in `crates/vizier-content-magic-compiler/src`, under the [lowering reset](oracle-lowering-reset.md#one-owner-per-ast-type) | An AST variant, operand or frame needs lowering. Extend the owner of that AST type. |
| Semantic hashing | `crates/vizier-content-magic-compiler/src/semantic_tag/*.rs` and the focused compiler module | A new semantic node has been added. Existing nodes use their existing hash path. |
| Ruleset capability publication | `crates/vizier-content-magic-compiler/src/compiler_ruleset.rs` | A program requires a new query, action, selector, contribution, or registered extension. |
| Cardpack codec | `crates/vizier-content-magic/src/artifact/*.rs` | A serialized IR or catalog shape changes. Ordinary card composition does not change it. |
| Cold base/overlay compilation | `crates/vizier-content-magic-compiler/src/catalog_compiler.rs` | Source preparation, finished catalog assembly, rendering policy or overlay identity changes. |

Confirm the edited module belongs to the compiled package. Remove old sources
after an ownership move and inspect Cargo's module dependencies for leftovers;
an unreferenced copy escapes type checking. The architecture gate also checks
authoring declaration ownership in uncompiled files.

Prefer the generic `AbilityAst` variants and compose `AbilitySpec` from small
typed parts. A full-clause parser production is acceptable for unusual Oracle
wording when it emits reusable semantic nodes. It must have an
identity-independent test and a near-miss test. Normalize source self-reference
to a typed source reference; do not preserve a card name as runtime meaning.

Authors compose new recognition code from the shared subject, target, quantity,
condition, duration, and object-filter productions. Do not introduce another whole-clause
constant or `strip_prefix`/`strip_suffix` template when those typed clause parts
can represent the sentence.

Before adding a new `AbilityAst`, `EffectSpec`, or card-shaped `ActionKind`
variant, inspect the checked middle-tier census emitted by
`scripts/check-card-scale-architecture.py check`. Record the failed composition
attempt and an identity-independent representation decision in the batch close
report. A new variant is not admitted until the architecture policy registers
that decision; ordinary card lanes cannot expand the debt registry.
When adding a nested effect or generated ability, check the census walker too.
It must visit both conditional branches, delayed and subgame payloads, follow-up
vectors and generated-token abilities. Add a traversal regression; a zero
consumer count is not evidence of absence when the walker skips the owner.

Do not add a card-named AST variant, effect variant, semantic hash path, or
compiler module. Domain names such as `compiler_damage.rs` and
`compiler_ordered_zones.rs` are stable ownership boundaries. A temporary
worker-wave or final-lane module is not one.

For characteristic changes, keep scalar evaluation separate from the fields
being assigned. Extend the shared field operands for a missing axis; do not
add a sibling effect or renderer for one omitted field. Distinguish live CDA
expressions from resolution-time captures, and preserve the layer, dependency
order, identity and lifetime of the whole effect. Prove that an absent field
preserves its value while an explicit zero assigns zero.

Trace one requested continuous effect through its committed creation event.
Keep its layer parts under one effect identity and lifetime, with bounded
per-part slices of the effect-owned captures. Select shared provenance from
the resolution context, independent of contribution order. Validate grouped
recipient contracts at pack load and keep separate requests independent.
Compiler contribution counts alone do not prove runtime ownership. Cover
distinct operand values, checkpoint/replay, and retirement of the whole group.

For delayed work, separate the immediate effects, captured subject and values,
registration condition, cancellation, timing, and delayed payload. Use one
compiler analysis to bind primary, companion, and continuous programs. Test
crossed payload/timing combinations beyond the admitted cards. Render from the
linked payload and its captured operands and boundary; a damage or prevention
operation does not imply a particular delayed action. Reject extra clauses and
ambiguous subject references. After changing catalog ability owners or links,
finish catalog assembly to rebuild indexes before rendering or encoding.

For a continuous effect followed by delayed work, vary its duration separately
from the delayed boundary. Cross source/target captures, constant and captured
numeric parts, keywords, and registration conditions in structured compiler
tests. Reject unsupported combinations with a source diagnostic before generic
lowering. The renderer must check the complete primary and companion programs,
contribution capture tags, and agreement with the linked trigger metadata;
action presence or contribution count does not establish those contracts.
Keep the existing cards as characterization cases and test new capture
combinations through production commands and replay.
Finish the compiler/renderer contract review and focused tests before release
preparation. Record a late correction that invalidates prepared binaries as
rework, with its rebuild cost separate from test execution.

### 2.2 IR and evaluator ownership

| Concern | Primary location | Change it when |
|---|---|---|
| IR values, queries, selectors, operations, and actions | `crates/vizier-rules/src/model.rs` | No existing typed contract can express one reusable rule operation. |
| Stable action tags | `crates/vizier-rules/src/action_kind_tags.rs` | A new `ActionKind` is serialized. Removed tags remain reserved, except under the [reset rules](oracle-lowering-reset.md#reset-rules). |
| Action contract | `decision_action_contract.rs` or `effect_action_contract.rs` | A new action needs exact operands, capabilities, program kinds, visibility, suspension, and work charges. |
| IR verification | `crates/vizier-rules/src/verify.rs` and focused `verify_*_tests.rs` | A contract, type, bound, control-flow rule, or continuation rule changes. |
| Artifact round trip | `crates/vizier-content-magic/src/artifact/catalog.rs` and focused `catalog_*_tests.rs` | A new serialized tag or operand shape is introduced. |
| IR evaluation | `crates/vizier-magic/src/game/evaluator_action.rs`, `evaluator_effect.rs`, and focused evaluator tests | A verified operation must become an explicit engine effect. |
| Effect resolution | `crates/vizier-magic/src/game/resolve*.rs`, `effect_action.rs`, `triggers_core_action.rs`, and focused mechanic modules | The typed effect needs legality, choice, proposal, or resolution behavior. |
| Rules queries | `crates/vizier-magic/src/game/query.rs` and evaluator query code | A program needs a derived fact from authoritative state. |

An `ActionKind` names one rule-level action. Its operands contain all facts that
may vary between cards. It must not encode an Oracle sentence, a card identity,
or a bundle of unrelated actions that the compiler could order itself.

The action contract is part of the implementation, not documentation added
afterward. Decide its allowed program kinds, visibility, suspension behavior,
required capabilities, item bound, and deterministic work cost before writing
the resolver.

Share fixed query and selector vocabularies between source lowering, the
evaluator, and rules-text decoding. Decode existing integer tags at those
boundaries before passing typed operands to rules queries or rendering.
Exercise unknown tags at both consumers and preserve encoded values during an
ownership refactor.

Trace shared state reads through IR queries and live characteristic expressions.
Put designation lookup below both callers; retain slot validation, last matching
value, defaults, explicit zero, and last-known snapshots. Keep mutation in the
committed-event path. Caller-specific missing-object behavior must remain explicit.

### 2.3 State, replay, and public ownership

| Concern | Primary location | Change it when |
|---|---|---|
| Event proposals and committed events | `crates/vizier-magic/src/state/proposal.rs`, `state/event*.rs` | The rule creates a semantic state change that no current event represents. |
| Canonical mutation | `crates/vizier-magic/src/state/transition*.rs` | A new committed event must change authoritative state. |
| Persistent state and validation | Focused `crates/vizier-magic/src/state/*.rs` modules | The game must remember a new fact beyond the current command. |
| Commands and suspended choices | `game/command*.rs`, `game/in_flight*.rs` | A player supplies a new kind of answer or a rule action must suspend and resume. |
| Knowledge and projection | `game/knowledge.rs`, `game/projection*.rs`, the kernel's `vizier-engine/src/projection.rs` | Different viewers may know different facts or see different options. |
| Checkpoint and event codecs | `crates/vizier-magic-wire/src/wire/*.rs` | New state, events, or continuations cross a persistence boundary. |
| Network and client contracts | `proto/`, `crates/vizier-protocol` and `crates/vizier-client-*` | A command, choice, or projected fact crosses the game-server boundary. |

Rules execution may query state and emit proposals or typed decisions.
Committed events and the reducer own authoritative mutation. Do not repair a
missing event by mutating state in a resolver, fixture helper, projection, or
client.

### 2.4 Compliance and support ownership

| Concern | Primary location | Change it when |
|---|---|---|
| Foundation behavior | `compliance/cases/foundation/<domain>/*.mtg` and `.check` | A reusable mechanic or interaction needs public evidence. |
| Canonical card behavior | `compliance/cases/sets/<SET>/*.mtg` and `.check` | Oracle compilation must be connected to the mechanic. |
| Fixture authoring syntax | `crates/vizier-compliance/src/parse/*.rs` and `content/*.rs` | A generic local card definition cannot express an existing `AbilitySpec`. |
| Expected facts | `.check` files and `crates/vizier-compliance/src/observation_text.rs` | The public typed observation lacks a fact needed for a rules assertion. |
| Card promotion | `fixtures/card-support/<SET>/cards/<prefix>/<oracle-id>.json` | Import or verification status and evidence case IDs change. |
| Compiler evidence | `fixtures/cardpacks/sets/<SET>-playtest.evidence` (or `fixtures/cardpacks/unlimited-playtest.evidence` for 2ED) | The promoted card's rows in the canonical aggregate evidence change. |

Compliance grammar is authoring infrastructure. Adding a phrase there does not
implement a mechanic. Each phrase must lower through the same path as the
Oracle compiler: the Oracle AST for new phrases, and `AbilitySpec` only for
phrases that have not moved.

Keep activation restrictions and scheduled payloads separate from immediate
fixture operations. Cross those operands in adapter/Oracle equivalence tests,
and reject combinations the shared compiler cannot represent before lowering.
For a source-language compatibility alias, normalize once at ingestion and
remove its separate semantic implementation. Preserve the original parsed
definition bytes and overlay identity for unchanged input; migrate active
fixtures to the shared fields. Record whether a grammar change needs a version
bump under section 5.4.

The support and evidence shards are independently owned source records.
Generated suite indexes, coverage indexes, aggregate candidate and playtest
sources, aggregate evidence, tracker, cardpacks, and browser manifests belong
to the integration publication lane.

### 2.5 Performance ownership

Runtime performance follows reusable semantic work, never card identity. Use
the workload matrix and counters in the
[runtime performance plan](runtime-performance-optimization.md#workload-matrix)
when a card foundation changes one of these paths:

| Runtime change | Required workload | Structural invariant |
|---|---|---|
| Proposal, replacement, prevention, tap, or untap candidate selection | U100, X, or payment-tap as appropriate | Production examines the indexed `ProposalKind` candidates, not the full effect arena; checked mode compares the complete scan. |
| Continuous effects, affected-object policy, relations, zones, or characteristic invalidation | L200, T500, and C4 as appropriate | Candidate indexes and dirty reasons cover the new dependency; checked mode derives the complete reference result. |
| Object selection, aggregates, or trigger and replacement candidate collection | A scaling fixture at 50, 200 and 800 candidates, plus L200 or T500 as appropriate | Candidates examined, allocations and proposals grow linearly. One pass evaluates the whole predicate. An effect over a set proposes one batch. Checked mode compares an indexed candidate source with the complete scan. |
| Permanent-set conditions on continuous modifiers | L200-conditions, plus L200/C4 if derivation changes | Exercise existence and absence, including a late matching candidate; report condition queries, candidate visits, and earlier-layer reads. Measure an ordinary command and projection against their latency limits; a bulk sweep does not establish those budgets. |
| Mana production, restrictions, source preference, affordability, or automatic payment | P32, payment-tap, and C4 as appropriate | Record sources, options, visited nodes, pruning, depth, and limit exhaustion; retain the exhaustive small-source oracle. |
| IR evaluation or verifier behavior | X custom IR | Programs verify at cardpack load and the dispatch-time verification counter remains zero. |
| Committed state, canonical hashing, or replay | O2 and C4 replay | The incremental replay root agrees with a complete reconstruction after every checked/test batch. |
| Cardpack, checkpoint, resident game-core, or WASM ABI | R10K-S and R10K-L | A resident hit performs no catalog-sized identity work. Reports record dispatch input, identity, response, checkpoint, and total output bytes. Miss and restore preserve the expected canonical bytes; an admitted raw checkpoint names its canonical envelope as the expected output. |
| Retained index, cache, or match state | Allocation mode for the affected row plus O2 or C4 | Report allocation count and bytes, peak and retained match-owned heap, live arena counts, and zero teardown residue. |

Add or extend a structural counter only when the existing vocabulary cannot
explain the new generic work. Counters live in test or profiling sessions; they
must not enter authoritative state, events, checkpoints, hashes, projections,
or ordinary production dispatch. Do not add a counter, cache key, workload, or
fast path named for a card, set, deck, or Oracle phrase.

A performance fixture must prove that it reaches the intended game/query
path. Assert the expected ordinary action, choice, or successful payment;
nonempty output or a setup-only offer is insufficient. Finish opening choices
before measuring normal legal-action enumeration.

Prove the intended work reduction in the small diagnostic fixture before
building timing and allocation variants. Assert the command and projection
counters as well as the bulk-query counters; an optimized bulk loop can leave
an uncached caller on the ordinary action path.

For a new mana-production family, exercise candidate definitions before
publication and assert that the benchmark finds the expected payment. Repeated
`None` results are deterministic but do not establish affordability. Include
mixed output amounts or capabilities at 32-source scale, not only identical
sources, and compare bounded small cases against the exhaustive oracle.
The [diagnostic lane](test-lanes.md#diagnostic) describes P32's candidate-pack
override; record the supplied artifact hash and whether its added variants ran.

A card consumer does not rerun this matrix when it emits a measured typed
program. Use the focused card gate and periodic reference lane. Run an affected
workload when the reusable runtime implementation, its index membership or
invalidation rules, its work bound, retained memory, or a serialized/runtime
boundary changes.

Use a small version of a performance fixture for its library correctness test,
then reuse that constructor at capacity in the release diagnostic. Record the
library test's execution time when adding a workload. Capacity measurements
must not turn a focused correctness check into a multi-second sweep.

## 3. Choose reuse, extension, refactor, or rewrite

Use the lowest route that represents the complete semantics.

Classify its delivery scope as well:

- `card-local` for Route A content, cases, and per-card shards;
- `engine-local` for a reusable typed foundation that preserves existing
  persisted and public contracts; or
- `systemic/publication` for the boundaries listed in Route E.

A refactor or subsystem rewrite can be engine-local or systemic. Its affected
contract, not its file count, determines the scope.

A replacement-shaped clause over tap, untap, discard, an as-enters choice, or
another event not yet proposed cannot be Route A. Route it through the generic
proposal machinery and register its `ProposalKind` before adding the card
consumer. Audit confidence in a nearby primitive is not evidence that the
event is replaceable.

### 3.1 Route A: compose existing parts

Choose this route when existing targets, costs, triggers, effects, durations,
queries, and actions already express the card.

Typical changes:

- none in the compiler when every node on the card already lowers;
- accept another variant or operand in the owner of its AST type, using
  existing queries, predicates and actions;
- add a row to a vocabulary table;
- add compiler and compliance evidence; and
- update the card's support and evidence shards.

Do not add an `ActionKind`, `ProgramEffect`, resolver, state field, format
version, or fixture-only rule operation. A card with unique prose can still be
a Route A card.

### 3.2 Route B: add one reusable typed leaf

Choose this route when the card composes existing behavior except for one
atomic rule action or query. The new leaf must have a stable meaning outside
the card and explicit typed operands.

Examples of suitable leaves include:

- query the number of creatures that died this turn;
- select a bounded set of objects with a subtype;
- ask one player to choose from a bounded public candidate set; or
- apply one continuous contribution with a typed duration.

Add the smallest IR contract, verifier support, codec round trip, evaluator
mapping, and mechanic implementation. Then make the card a consumer of it.
When practical, commit the reusable foundation separately from the Oracle
consumer. The foundation commit should not mention a card identity in runtime
code.

### 3.3 Route C: refactor an existing narrow primitive

Choose this route when the desired behavior already exists, but its current
representation bundles it with one card's timing, target, duration, recipient,
or follow-up effect.

Refactor before admitting the second concrete user. Preserve the old behavior
with characterization tests, extract the shared typed parts, migrate the old
consumer, then add the new consumer. Keep readable authoring conveniences when
they lower into the shared representation.

Refactor rather than extend the old variant when any of these would be
required:

- a card-name check or native operation ID check;
- a boolean whose only purpose is to select another card's behavior;
- optional fields that create invalid combinations;
- duplicate target, duration, or follow-up-effect logic;
- a second hash, link, metadata, or runtime dispatch path for the same concept;
  or
- a composite action for effects that `AbilitySpec` can express in order.

For example, an old "pump target until end of turn" primitive may bundle a
target, a modify-layer contribution, and an end-of-turn duration. A color
change until a captured player's next upkeep should reuse target, continuous
effect, capture, and duration machinery. It should add the missing typed color
operation or step boundary. It should not add a generalized pump variant with
color and upkeep flags.

### 3.4 Route D: rewrite the owning rules subsystem

A card should trigger an underlying rewrite when it reveals that the engine's
current model is false or incomplete for the rules concept. Adding a leaf in
that situation preserves the bad assumption and moves the defect to the next
card.

Rewrite the owner when the feature exposes one of these conditions:

- a two-player, single-defender, or fixed-turn-order assumption where the rule
  is multiplayer or APNAP ordered;
- command-time selection where the rules lock targets, choices, or last-known
  information at another boundary;
- direct mutation where replacement, prevention, event ordering, or replay
  requires a proposal and committed event;
- a timestamp, dependency, or layer calculation represented as ad hoc current
  characteristics;
- object identity surviving a zone change when the rules create a new object;
- owner, controller, affected player, and decision authority treated as the
  same identity;
- hidden information represented by a public flag instead of viewer knowledge
  and exposure history;
- randomness drawn outside the typed match RNG record;
- cost affordability, automatic payment, and manual payment using different
  transition models;
- a duration implemented by a card callback or cleanup scan instead of a typed
  boundary;
- a suspended choice that cannot be checkpointed and resumed from typed
  continuation data; or
- behavior that cannot pass through the same event reducer, state hash,
  checkpoint, replay, and projection path as existing actions.

First add a reduced characterization for the old behavior. Define the correct
rules-level invariant and move all existing consumers to it. Then add the new
card. A rewrite is complete only when the old shortcut is removed or recorded
as bounded debt with an owner and retirement condition.

Do not use a subsystem rewrite to generalize hypothetical dimensions. The
trigger is a demonstrated false assumption or a second concrete consumer, not
the possibility that a future card may differ.

### 3.5 Route E: cross a systemic or publication boundary

Classify a change as `systemic/publication` when it changes any of these:

- command or answer shapes;
- in-flight continuation or persisted state;
- committed event bytes, state hashes, or checkpoint codecs;
- viewer knowledge or public projection;
- Protobuf, server, WASM, or client contracts;
- dependencies, toolchains, or repository gates; or
- a released IR, artifact, ruleset, continuation, or protocol meaning.

Record every affected surface before implementation. Include state, event,
reducer, validation, checkpoint, replay, projection, protocol, client, and
migration work as applicable. A new UI for an existing projected choice is not
automatically a rules change. A new choice shape or visibility rule is.

### 3.6 When a separate primitive is justified

Add a separate primitive when the behavior differs in an observable semantic
dimension that composition cannot express:

- selection time or lock point;
- legal candidate domain;
- operation layer or set/add/remove/switch behavior;
- ordering or simultaneity;
- recipient or decision authority;
- duration or expiration boundary;
- public, private, or rules-authority visibility;
- suspension and continuation shape; or
- committed event contract.

Matching operand types are not enough to merge two actions. Conversely,
different Oracle wording is not enough to split them.

### 3.7 Native extension threshold

Do not add a native card implementation. First try existing IR composition,
then a reusable typed query or action, then a refactor of the owning subsystem.

A trusted Rust extension is appropriate only when a reusable mechanic cannot
be expressed safely and boundedly by the current IR. It requires a semantic
descriptor with stable ID, typed inputs and outputs, capabilities, visibility,
suspension schema, event contract, and work bound. Document why a typed IR
extension is insufficient and name the expected second consumer or rules-wide
concept. Card identity must still end in the compiler.

## 4. Design the evidence before implementation

Write the smallest failing evidence at the earliest layer that owns the fact.
Do not make every test an end-to-end card test.

| Change | Required focused evidence |
|---|---|
| New Oracle production | Accepted full clause, identity-independent source name, near miss or trailing text rejection, exact compiled `AbilitySpec` or IR, and `CoverageStatus::Parsed`. |
| New `EffectSpec` composition | Semantic hash/reference coverage and exact ordered IR operations. |
| New query, selector, or action | Exact verifier operands and program kinds, missing capability rejection where relevant, bounds and work contract, stable codec round trip, and evaluator mapping. |
| New player decision | Legal and illegal answers, deciding player, option visibility, stable continuation slot, idempotent resume, checkpoint at the suspended boundary, and reconnect/replay behavior. |
| New event or state | Proposal/replacement path, committed event and reducer result, state validation, canonical hash, checkpoint round trip, replay, and projection. |
| Continuous effect or duration | Correct layer operation, timestamp/dependency interaction where applicable, creation boundary, survival across irrelevant boundaries, and exact expiration. |
| Hidden or revealed information | Viewer-specific knowledge before and after exposure, shuffle or identity loss, checkpoint, replay, and absence from unauthorized projection. |
| Random behavior | Pinned RNG consumption, public result, replay equivalence, and no ambient randomness. |
| Indexed or cached hot-path change | Complete-reference comparison in checked mode, lifecycle and restore coverage, a production counter assertion excluding the old broad scan, and the affected workload row. |
| Payment-search change | Exhaustive small-source parity, the affected P32/payment-tap/C4 row, node/pruning/depth counters, and zero unexpected plan-limit exhaustion. |
| Canonical-hash or replay change | Frozen hash/profile vector, old-profile compatibility decision, checked complete-root comparison after every replay batch, and O2/C4 replay evidence. |
| Canonical card | One set case proving that the pinned Oracle source composes the already-tested mechanics. |

Compiler tests should assert that the resulting program contains the intended
typed operation and no `NativeCall` when the card is parsed. Give the source a
fictional name or vary its Oracle ID in the identity-independence test. A test
that compiles only the canonical card can miss a hidden identity branch.

Foundation cases own interaction matrices. Prefer generic local definitions
that compose existing authoring fragments. Do not add a card-shaped fixture
phrase solely to avoid using a canonical compiled card in a foundation case.
Set cases use canonical card names and prove the Oracle-to-mechanic connection.
Do not repeat a foundation matrix in every set case.

For a boundary trigger, start at the preceding stable phase or step and cross
the boundary with production actions. Do not add an unrelated creature attack
to advance the turn. Keep other creatures when they provide a necessary
selection contrast. Starting inside upkeep does not prove an upkeep trigger.

For delayed steps, separate the step from whose step it is. Cross the other
player's matching step before the scheduled controller's, and assert both the
trigger and its payload. Cross immediate duration and cancellation with those
operands; neither determines the scheduled step or player scope. Preserve the
same events through checked execution and checkpoint restoration. Keep this
matrix in the shared foundation rather than copying it into each card case.

A keyword-grant case must prove the keyword's behavior; unchanged object zones
and an empty stack are insufficient. For a multi-action rejection case, check
that setup and choices succeed and that the intended final action rejects.
If the portable illegal result cannot expose that distinction, retain a small
native outcome regression and a legal control with one relevant fact changed.
Test exact duration expiry through the existing boundary machinery without
adding observation syntax for a private effect record.

For created tokens, check the produced object's keywords as well as its
definition and numeric characteristics. Reuse the general keyword behavior
matrix. If the portable facts omit a keyword, add a focused native assertion
through the production characteristic API instead of copying that matrix into
the card case.

Native adapter tests should prove parsing, routing and outcome bookkeeping
with a small representative set. Keep the full rules matrix in the mandatory
comprehensive suite instead of rerunning its fixtures inside one native test.
Before removing duplicate execution, verify that the comprehensive selection
still includes those cases and preserves their observation, checkpoint and
replay checks. Retain native regressions for facts that the public fixtures
cannot observe.

Prepare immutable cardpacks once for native variants that change only state or
actions. Assert that their typed local definitions match before reusing a pack;
build and execute a separate game for each variant. Use the production
`CasePackCompiler` to share the base catalog across different local overlays.
Do not replace variant execution, replay or outcome assertions with cached
results.
If variants have an identical command prefix, execute and validate that prefix
once, then clone the engine at the first differing command. Retain the full
prefix history and idempotency state in each branch; run every distinct answer,
departure, work yield and restore. Never reuse the outcome of a differing path.

Use concise fixture mana when production and provenance are incidental. Use
explicit battlefield mana sources, and assert their resulting state, when the
case proves source choice, activation order, mana expiration, spending
restrictions, or the payment search itself. Affordability, automatic payment,
and manual next-action offers must traverse the same ordered payment model.
When a case proves that an activation produces spendable mana, declare an empty
or constrained initial pool. The first-cast convenience can otherwise fund the
consumer even if the tested activation produces nothing. Keep the shorthand
for cases where mana production is incidental.

The `.check` file contains only relevant final typed facts. Prefer final state
when it proves ordering indirectly. Assert exact stack order, choice order,
known cards, or exposure records when those are the behavior. Do not match
rendered substrings.
For replacement or retrieval effects, assert the positive result as well as the
suppressed action: for example, the chosen outside-game card's definition,
owner and hand zone, not just that the original library card was not drawn.

Card authors check in only the paired `.mtg` input and `.check` predicates. A
successful adapter emits a complete `observation = 1;` typed-fact stream
directly from typed state; `.mtgobs` is a conformance-vector suffix, not another
per-card expected-output format. Do not construct, retain, or transcode a
ProtoJSON observation, and do not copy a complete adapter observation into a
`.check` file. Add a fact path only when a public typed fact required for a
rules assertion is absent.

All current suites request a final checkpoint round trip and production replay
through suite policy. Add an explicit `checkpoint;` only when the case proves a
specific suspended or persisted boundary. `assert_replay;` does not belong in
ordinary cases.

Use untagged execution for the Native side of a paired rules proof. The
`boundary:recipient-root-order` tag selects PlayerView and enables an
independent recipient root audit. Apply it in a separate proof run of the
same case when the case also needs Native coverage.

Keep suite-policy edits in the parsed input model. Recheck the emitted byte and
Unicode limits and the typed tree's structural bounds; do not render and
reparse an unchanged case to append final checks. Grammar or policy changes
need the framework's typed/reference round-trip and limit tests. Observation
path caches may retain grammar classifications, but values, completeness,
duplicates and per-document limits still require validation on each response.

Use the same boundary discipline in native multi-command matrices. Keep
checkpoints at the decisions, departures or turn boundaries the case proves;
avoid replaying each growing history prefix after routine priority passes.
A restore helper that already validates the complete replay needs no duplicate
explicit replay. Preserve dedicated coverage for intermediate persistence bugs.
For several answers branching from the same prepared decision, validate the
shared setup history once and use its state as the replay snapshot for each
branch. Retain the continuation and pending command's idempotency records;
restore each answer path and compare its complete resulting record. Replay
the branch's committed suffix, including its final outcome. This removes
repeated setup replay without reducing the choice or recovery matrix.

Keep fine-grained work-budget matrices in evaluator tests, including cursor,
effect and remaining-work equality. In live checkpoint tests, choose a budget
that pauses the boundary being proved and assert that the pause occurred: a
partial effect group, unfinished post-choice work or departure continuation.
Restore every yielded slice at that budget and retain complete state/event,
replay and retry comparisons. Test-fixture slice budgets do not change
production work prices or verification time limits.

When adding an operation to live staged evaluation, audit the invocation as
well as the operation. Optional choices, resolution payments, sacrifices and
stored-number choices must still run before their dependent instructions.
The published-catalog test in `resolution_evaluation_catalog_tests.rs` guards
the currently separate handlers. If a new card composes those paths, extend
the typed invocation context and prove the composition; do not remove the
check, bypass the cost or reject an already supported operation contract.

Run syntax and corpus validation while authoring:

```text
python3 compliance/run.py check
```

Run `scripts/run-conformance.sh framework` when the fixture grammar, source
schema, runner, typed-fact vocabulary, or adapter protocol changes.

## 5. Implement by route

### 5.1 Parser and composition route

For Route A:

1. Find the refusing node in the audit and extend the owner of its AST type.
2. Emit IR from existing queries, predicates, actions and contributions.
3. Reuse existing bindings, reference discovery, hashing, and metadata.
4. Add the exact compiler tests described in section 4.
5. Add or update the foundation and set cases.
6. Declare the exact promotion evidence to the focused gate; it updates the
   per-card support record and that Oracle ID's evidence shard after the cases
   pass.

A parser-only card must not add another hash implementation, linker branch,
metadata registry, runtime effect, resolver, or codec version.

### 5.2 Typed foundation route

For Route B or C, implement the reusable foundation in this order:

1. Define the semantic contract and its exact operands.
2. Add the IR query, selector, contribution, duration, or `ActionKind` only if
   existing vocabulary cannot express it.
3. Assign a stable serialized tag and add the verifier contract.
4. Publish the capability from `compiler_ruleset.rs`.
5. Add a cardpack round-trip test for the exact operation and operands.
6. Map verified registers to a typed evaluator effect.
7. Resolve the effect through existing generic state, decision, proposal, and
   reducer machinery. Add a focused mechanic module only when needed.
8. If the foundation changes a hot runtime family, maintain its candidate
   index, invalidation and restore lifecycle, checked complete-reference path,
   and structural counters. Run the affected workload from section 2.5.
9. Add foundation compliance cases. Extend generic fixture authoring only when
   the form will remain reusable and clearer than using the canonical card.
10. Make the Oracle card a small consumer of the foundation.

If a legacy native path exists, characterize it first. After the typed consumer
passes, remove its native constant, compiler call, registry entry, evaluator
dispatch, and card-shaped runtime branch. Keep shared mechanic code when the
typed resolver still owns it; rename it by rules concept if it is card-named.

### 5.3 Version and tag rules

During the [Oracle lowering reset](oracle-lowering-reset.md#reset-rules), IR
tags are reassigned for the target vocabulary, hashes may change, and each
affected version moves once per integration batch with no per-step migration
record. Readers still reject every version they were not built for. The
rules in this section apply to boundaries the reset does not touch and to
all boundaries once it closes.

Stable serialized tags never move and are never reused. Coordinate tag ranges
before parallel IR work. A new serialized meaning requires a recorded migration
in `policy/version-migrations.json` and the matching compatibility versions.

Before foundation lanes branch, the integration owner fills the scaffold's
`delivery_scope`, `serialization_owner`, and `reserved_format_boundaries`.
Exactly one lane owns each serialized boundary. When several planned
foundations need new tags, that lane lands their shared unpublished version and
round-trip contracts first; consumer lanes rebase on it and do not increment
the version again.

One coordinated, unpublished IR boundary may contain several disjoint new tags
and use one IR version bump, artifact-section refresh, and migration entry. Do
not create a new version for each card in that batch. Once a version or
cardpack has been pushed as a publication boundary, changing its meaning
requires another version or a retained evaluator.

An ordinary parser-only card changes content and compiler hashes, not IR or
codec versions.

Before a systemic runtime refactor, run the specialized-path characterization
test and preserve its command and event hashes. Explain a changed state hash
with a reviewed hash-profile change or a changed pinned artifact identity:
the canonical match header includes the cardpack hash. A cardpack-only change
does not change the hash profile or excuse different commands or events.
Retain the artifact compatibility decision and review every affected row.
When such a change is intended, use:

```text
scripts/update-card-scale-behavior.sh
```

Review every changed row in `policy/card-scale-behavior.json`; do not accept an
unrelated command or event change to clear the gate. The current replay hash
path maintains an ephemeral incremental tree, so a new persistent state fact
must participate in both the canonical complete construction and the
incremental update path, with checked/test comparison after each batch.

### 5.4 Fixture language route

Extend the fixture language only when a generic local definition cannot express
an existing production semantic:

1. Add typed grammar and Protobuf vocabulary only as needed.
2. Lower the new authoring form to the Oracle AST. Do not add an
   `AbilityAst` or `AbilitySpec` form.
3. Update `compliance/spec/fixtures.md`, valid and invalid parser vectors, the Python
   typed decoder, Rust parser tests, and codec tests.
4. Increment a language, schema, profile, or adapter version when an existing
   document would change meaning. Unknown versions must fail closed.

Never add a compliance operation whose implementation bypasses the content
compiler or production engine.

## 6. Promote the card without editing aggregates

Do not hand-edit the ordinary promotion state. Declare each card and the exact
case IDs that prove it when running the focused gate:

```text
scripts/check-card-increment.sh --set-code SET \
  --promote ORACLE_ID=foundation.example,set.SET.card_example \
  OTHER_AFFECTED_CASE_FILTER...
```

The gate runs the declared evidence as exact filters. It sets that Oracle ID's
support shard to `compiled` and `verified`, records the declared foundation and
set cases, and regenerates that Oracle ID's evidence shard after each selected
case passes. A promotion requires at least
one `set.SET.*` case and rejects unproved or cross-set evidence. The set
cases or template instances must exercise each ability of the card. A
foundation case that uses the card is not card-specific coverage, and a
foundation witness needs its own set cases before promotion. Review the
card's pinned AST against its printed Oracle text and rulings first, under
the [second pass](oracle-lowering-reset.md#second-pass-card-verification). It then rebuilds
the ephemeral set cardpack and requires all support and evidence shards to
reproduce it, so an evidence change to an unrelated verified card fails instead
of being swept into the card commit.

If another lane has unindexed set cases in the shared worktree, pass each one
as `--pending-set-case set.SET.case_id`. This option admits the exact case for
corpus validation without recording it as evidence or promoting its card.
The systemic gate forwards those declarations through publication checking;
the aggregate generators omit the declared in-progress cases and require the
tracked indexes to remain unchanged. Do not hide, move, or temporarily delete
pending cases to refresh or verify a shared foundation.

Card completion also requires rules-text rendering from the compiled catalog.
The canonical renderer must complete for the imported card, and the effective
renderer must complete for the card's unmodified current name, abilities, and
keywords. For created definitions, also check the embedded ability text and
the created object's own text. A current-name change must update self-references
without changing literal names, such as a named token. Test recursive and
oversized definition expansion through the renderer's bounded failure path.
Review any non-exact source comparison: reminder-text differences
may be intentional, but a semantic difference must be fixed or represented by
an explicit renderer test before the card is verified.

An ability that node lowering admits takes its text from a display template
under the reset's [rules text](oracle-lowering-reset.md#rules-text)
decision. Compare the template text with the pinned Oracle text. A
difference there is an Oracle Grammar finding. Add no decoder or formatter
for a program shape.

Review the changed Oracle-ID evidence file. A card worker must not hand-edit or
commit generated coverage indexes, suite indexes, aggregate sources, aggregate
evidence, audit, tracker, cardpack bytes, or browser manifests.

The integration lane refreshes publication artifacts once at the batch
boundary:

```text
scripts/update-publication-artifacts.sh
scripts/update-publication-artifacts.sh --check
```

The full refresh generates deck support only after all set artifacts and the
aggregate source/manifest agree. Its Unlimited substep defers that generation;
standalone Unlimited updates still generate it, and checks cannot defer it.
Do not repair an intermediate count mismatch by editing the generated mapping.

For a coordinated IR boundary, the prior compiled evidence and cardpacks may
be incompatible before admission. The integration lane first runs the affected
native tests and the declared compliance cases through a rebuilt adapter.
Retain the source head, adapter hash and JSON case report. Assemble a temporary
candidate source containing the unchanged published identities plus the pinned
set records proposed for admission, then check it before changing support:

```text
cargo run --locked -q -p vizier-content-magic-compiler --bin cardpack -- \
  evidence target/candidate.jsonl target/candidate.evidence
python3 scripts/check-card-scale-architecture.py check \
  --candidate-source target/candidate.jsonl \
  --candidate-evidence target/candidate.evidence
```

The candidate check compiles a fresh census, checks the same architecture
ratchet and includes candidate names in runtime identity checks. It rejects
missing or changed published records, duplicate identities and additions that
differ from pinned set sources. It writes no support, published census or
baseline. Compiler evidence alone does not prove card behavior.

After the candidate gate and behavioral cases pass, the integration lane may
prepare the declared shards with `scripts/card_promotion.py --set-code SET
--passed-report REPORT.json --promote ORACLE_ID=CASE_ID[,CASE_ID...]`. This tool
requires a passing case report; expected command rejections count as passing
when the runner's comparisons pass. Refresh the coordinated artifacts, then
run the focused systemic and full/reference gates before committing and pushing
the publication. Keep these prepared admissions unpublished until those gates
pass. Ordinary card lanes continue to use `check-card-increment.sh --promote`.

The focused gate rejects `--promote` when its scope is systemic, whether you
requested that scope or changed a classified shared contract. It does so before
building or writing shards. A combined invocation previously promoted the
cards and then failed its aggregate check. Use a foundation gate without
promotion, with exact pending-case declarations, followed by card-local
promotion after integration. For an incompatible coordinated IR boundary, use
the candidate and passed-report sequence above. After refreshing publication,
run systemic and full gates without promotion options. Do not count an expected
stale-publication failure as a successful foundation gate.

When publication must be refreshed at a shared-foundation boundary before its
consumers are promoted, repeat `--pending-set-case set.SET.case_id` on both
commands for every unindexed case in the worktree. The exact declarations are
validated by the corpus check and excluded from aggregate indexes only for
that invocation.

### 6.1 Cards whose cases are generated

`scripts/card_class_cases.py` generates set cases for bounded creature classes.
Planning and writing require the compiled whole-card shape, complete source-blind
rendering and current execution of linked foundations on a clean committed base.
Source keyword matching alone does not admit a card. The generator writes one
case for printed characteristics and substitutes the real card into each
applicable foundation template. Normal execution and promotion must pass before
the support record can cite those foundations and set cases as verified evidence.
The capability intake planner runs that admission at its exact accepted base
before taking coordinator transactions. It reports eligible consumers in
`inputs.class_candidates`, plans no-model template packets for them and keeps
uncovered parsed cards in implementation or review. A template packet's
execution proves each card again at its own base before it writes the
generated cases, and the integrator's gate and publication promote it. The
driver's `class_admission` setting chooses when the planner proves: `true` on
every plan, `false` never (promotion is then a manual bulk job), and
`on-change` once per digest of what decides class admission, so a published
batch that changes the registry, a template case, the class generator or the
class compiler re-promotes every covered candidate
(`card_agent_capability_preparation`). A sweep is one accepted-base checkout
and one request of printings: the child proves each Oracle card once and
renders each printing's cases for its own set. In the driver's loop the sweep
runs on a thread and the campaign reports `held` until it finishes, so
dispatch keeps ticking.

The sweep's template packets span sets (`card_agent_class_assignment.jobs`),
as foundation packets do. Each Oracle card is planned once, under the
earliest-released set that admitted it; the cards are taken in set-code then
collector-number order and fill a packet, named `class-TOKEN`, until one more
would pass a bound, so the same admitted printings make the same packets.
A native class job takes its own contract bounds (owner decision,
2026-09-24): 16 cards, 96 set cases, 96 foundation cases, 128 cases in its
result, and a grant of a case pair per set case, a shard per card and an
evidence file per set, 224 paths. Every model job keeps eight cards, 24, 24,
32 and 48, and a class assignment under a model profile is a model job. A
packet is never larger than the plan's card budget, so a campaign's last
cards still fit. A 2ED card, whose evidence file is outside the cases-only allowance,
never shares a packet with other sets' cards. Execution proves every card in
one checkout, writes each card's cases in its own set, runs `check` and
`gates` once, and `check` runs `check-card-increment.sh --set-code` once per
touched set with only that set's cards, declaring the later sets' new cases
pending. Packets planned per set before 2026-09-24 keep their
`<set>-class-TOKEN` ids.

A template asserts the outcome its keyword produces and whatever
distinguishes it from its mutant, and nothing else: no assertion about a prop
creature's survival, zone or tapped state unless that is the rule. First
strike asserts that the striker survives and the attacker dies, lifelink its
controller's life, trample the defending player's life, deathtouch the
attacker in the graveyard, the blocking templates the legal block, and the
tap, pump and damage shapes their stat, tap and life results. An incidental
assertion is broken by another keyword on the same card: the reach template
once asserted its 0/20 flyer's survival and a deathtouch reacher, Deadly
Recluse, killed it (2026-09-24).

Every family in `policy/proven-features.json` declares whether a class
template expresses it: `"template": "keyword"` for a keyword a creature prints
alone, `"shape"` for a whole-text shape with the entry's `"shape"`, or
`"none"` with a one-line `"template_reason"` (at most 240 characters).
`card_agent_proven_features` refuses an unknown kind, a `none` without its
reason or a reason on another kind, `shape` without a registered shape,
`keyword` without keywords, and a substitutable `none`. The foundation gate
(`card_agent_foundation_template`) reads the declaration rather than a list in
code: a family without a declaration is refused, one declared `keyword` or
`shape` with proof needs the template below and its exit check, and the
native review weighs a `none` a packet declares against the family's pending
cards (`card_agent_foundation_opt_out`). A foundation that adds or splits a
family classifies it in the same edit. An entry from a registry older than the
field keeps the kind trusted tooling's own registry gives the same name, or
`UNMIGRATED` for the few names in-flight foundations registered before the
migration; the planner, which reads only the accepted base, claims templates
from declarations alone.

An unbuilt family may also carry `"hold"`, a one-line reason (at most 240
characters) not to plan it yet. `card_agent_proven_features` refuses an empty
or multi-line hold and a hold on an entry with proof; the planner plans no
foundation for a held family and no packet for a card that needs one
([card pipeline](card-pipeline.md)).

Declare templates in `policy/proven-features.json` with a subject role, stat
bounds (`minimum_power`, `maximum_power`, `maximum_toughness`), keyword
exclusions and `compatible_keywords`, the other templated keywords the case
was checked against. An exclusion is only for a keyword that changes the
asserted outcome or the legality the case relies on (fear on the flying
attacker, whose green blocker fear also rejects; reach on the flying
defender; flying on the reacher; deathtouch on a trample subject when the
template's blocker is still alive at damage), and the entry's `comment` says
which assertion it protects. A keyword missing from both lists keeps a card
out of the template, so a keyword whose template lands later cannot silently
decide an earlier case; `test_card_class_cases.py` requires every template to
decide every templated keyword, and `test_card_class_compatibility.py`
requires the compatible ones to be the ones the proof below runs. Plain
templates place the subject once, read no power, toughness, damage or life
in their expectations, and do not pay for the subject. A casting template (flash's, subject role `spell`) instead
places the subject in hand and casts it from a fixture mana pool of five of
each color, which pays a cost of generic and single-color symbols; a hybrid,
Phyrexian or colorless cost keeps a card out, since the adapter does not
choose among payments. Defender does not refuse a subject that is cast rather
than attacks. They must work for the admitted subject:
for example, an attacking flying template cannot cover a flying defender, nor
a creature with fear, whose green blocker fear also rejects. A stat bound
protects an assertion the same way: the first-strike template's 20/1 attacker
must kill a striker without first strike (toughness at most 20), and the
deathtouch and lifelink subjects' power stays under 20 so the 0/20 prop or
the defending player outlives the damage the case reads. A template row may
serve only some of its feature's keywords (`for_keywords`): each basic
landwalk has its own case and land.

A template is valid only when its case depends on the keyword and holds with
each keyword it claims compatible. `card_class_cases.py mutations
[KEYWORD...]` runs each template as written, where it must pass; with the
keyword removed from its generic subject, where it must fail; and with each
compatible keyword added to that subject, where it must pass again, so a
compatibility claim is executed rather than declared. Named keywords select
their templates with every claim, plus every other template's claim of them.
`--card SET:NAME` also runs a card's generated template cases. A family
foundation's `template-check` and `check` run the same three for the family
(`card_agent_foundation_template.exit_check`) and report a failed claim by
template, keyword and assertion. Evasion templates make the other side immune
to every other evasion (a colorless artifact blocker with reach), so only the
template's keyword can reject the block.

A player-damage template (`player_damage`, trample's) derives the defending
player's life from the real card's power; the power must be positive and
leave that player alive. A life-gain template (`life_gain`, lifelink's)
derives the subject controller's life the same way; it asserts that life
alone, which lifelink raises by every point the subject deals wherever
trample or deathtouch assigns it, so neither keyword is excluded; a row
declares one derivation. The intrinsic Rampage class permits bounded numeric
parameters. Its closed `rampage_blockers` contract must match the fixture's
one to three blockers; `card_class_numeric` derives only the subject's typed
power/toughness assertions and rejects signed-integer overflow. Admission
also requires the one-blocker and expiry foundations. Extra abilities or
combined keywords such as trample need interaction evidence before widening
the class. Extend `Coverage` and `CLASSES` for another bounded ability;
retain ordinary `.mtg`/`.check` output and the existing runner rather than
adding a separate expectation language.

A shape template covers a creature, a land or an instant or sorcery whose
whole text is one non-keyword sentence with typed parameters, such as `{R}:
This creature gets +1/+0 until end of turn.` or `Target creature gets +3/+3
until end of turn.` The shape is declared in `scripts/card_class_shapes.py` and
registered with `"shape": NAME` in place of `keywords`; the class compiler
decodes the compiled ability and admission requires its parameters to equal
the text's. The template's generic subject pays from a stated mana pool, and
`card_class_numeric` rewrites that pool and the subject's stat assertions for
the real card. The first version requires the shape to be the whole text
(see [expansion consolidation](expansion-consolidation.md), "Shape
templates").

Generated files carry the tag `class:generated` and are never edited by hand;
`card_class_cases.py check` (run by the engine test lane) fails when one
differs from its foundation case, and `card_class_cases.py refresh` rewrites
those a template change left stale. To promote, on a host that can build the
adapter: `write SET...`, run the corpus with `--pending-set-case` for each
written case and `--json-report`, `card_promotion.py --passed-report` with the
printed `--promote` arguments, `seed SET...` to list the cards for publication,
then `scripts/update-publication-artifacts.sh` and the full gate.

## 7. Run the focused and batch gates

During implementation, run the narrowest Rust test by exact name and the new
compliance case by exact ID. Before committing a card or shared foundation, run
the focused card gate with every affected case ID or a glob that selects the
intended cases:

```text
scripts/check-card-increment.sh --set-code SET \
  --promote ORACLE_ID=foundation.effects.example,set.SET.example \
  foundation.effects.related_regression
```

The gate checks formatting, corpus syntax, architecture, the vertical-slice
cardpack, an ephemeral set cardpack assembled from current support and
evidence shards, complete canonical and effective rendering for every verified
card in that ephemeral cardpack, Clippy and unit tests for the rules crates,
and the selected cases through the production adapter. Every filter must
select at least one case. Exact Oracle comparison gaps remain visible in
`rules-text-report`; they do not hide an incomplete render.

Promotion declarations are deduplicated into one persistent adapter run. The
gate prints the elapsed evidence time for each promoted card from that run;
copy those values into the batch close report instead of timing another suite.

For a classified card-local increment, the focused gate limits exhaustive
Clippy and library tests to runtime content, the content compiler, and
compliance; building and running the production adapter still compiles the
engine used by the selected cases.
Systemic mode adds exhaustive engine, wire, boundary, client, and protocol
tests. This keeps ordinary composition cards fast without weakening the
periodic full-gate boundary.

Pass `--framework` for compliance grammar, schema, runner, typed-fact, or
adapter changes. Pass `--systemic` when the change crosses a systemic boundary
that path classification cannot identify:

```text
scripts/check-card-increment.sh --set-code SET --systemic CASE_FILTER...
```

Systemic mode adds boundary-crate tests, protocol and client checks, transcript
checks, and WASM provenance checks. It does not replace the full repository
gate.

For effect-creation changes, include a no-op followed by a successful creation
in the same transaction. Stale recipients and prohibited changes must not
consume an arena identity that the next committed event needs. Use existing
foundation cases where they prove that sequence; native ownership assertions
do not replace the portable compliance corpus.

Also cover removal followed by creation when composing replacement plans.
Predict identities from the preceding allocator changes, including reused slot
generations, not just the number of planned creations.

Long command-created test setup may become an exact validated snapshot. Audit
its full checkpoint first, and snapshot only a quiescent boundary before the
command under test. Continue restoring every tested decision and work yield,
checking exact retries and complete state/event equality with unsliced execution.
Finish by replaying the original setup history plus the tested suffix. The
continuation fixtures' `SetupSnapshot` helper follows this pattern. Do not
snapshot unfinished work or drop assertions to meet a test budget.

For a systemic change to a runtime work family, build one immutable release
`performance-harness` artifact and run the affected section 2.5 workload in
uninstrumented timing mode. Run the same fixture with `runtime-profiling` when
structural counters are required. On this Darwin reference machine, use
`/usr/bin/time -lp` through `scripts/runtime_performance.py`; retired
instructions are the primary before/after signal and p95/p99 wall time remains
the product budget. Do not compare timing-mode wall time with an instrumented
diagnostic binary. Pass identical explicit query and replay sample counts to
the before and after runs; harness defaults are not a comparison contract and
may change independently. Follow the exact commands in
[Verification Lanes](test-lanes.md#diagnostic).

Record which process each hardware counter measures. Darwin `time` retired
instructions cover the launched process, not its descendants. A shell, Python
runner or Cargo counter cannot establish instructions executed by Rust test
or adapter children. Measure an immutable adapter directly with prepared batch
frames when profiling the adapter; measure the Python command when profiling
the runner. Keep those scopes separate. RSS for a compiler or test process
does not replace the allocation fixture's match-owned peak and retained bytes.

Finish builds under your control before collecting runtime comparisons or
test-budget evidence. Record competing worker builds when you cannot isolate
the machine; an overlapped test run can prove correctness but does not
establish an isolated timing regression.

Keep independent worktrees' writable Cargo targets separate for before/after
measurements. A shared target can report an older executable as fresh after a
source-path switch. Capture each binary's hash and build source before running
it; investigate identical hashes when the expected executable behavior differs.

For an ad hoc gate reproduction, copy the command and environment from its
verification JSON. Keep the all-feature Clippy target in `target/verify-checks`
instead of preparing another check cache in the default target.

For a resident-boundary change, retain both current-pack and 10,000-definition
reports for small and large state. Exercise hit, miss, and restore. A restore
fixture that accepts more than one checkpoint envelope must assert the
canonical output for each admitted input instead of assuming that output bytes
equal input bytes.

Separate fresh resident commits from exact command retries. The fixture must
assert a new revision, a non-replayed result and committed events before using
that row to describe ordinary action latency. Keep reseeding outside the timed
core section and report its time. Process-level instructions and peak memory
still include reseeding; they cannot establish fresh-command instruction cost
or retained resident-only heap. Compare complete response and checkpoint bytes
with the native fixture, and assert zero pack/checkpoint identity bytes on the
fresh hit. `--resident-operation fresh` exercises this contract; `resident`
retains the exact-retry measurement.

Run batch verification at the first of these boundaries:

- eight newly verified cards;
- the end of a coherent shared-mechanic cluster;
- any systemic or publication change; or
- before publishing or merging the batch.

The default is `scripts/verify.sh`. The isolated optimization integrator can use
`scripts/verify.sh --scope card --base TARGET` under the
[conditional selection and publication contract](card-build-validation-optimization.md#conditional-validation-selection).
It retains every native engine and required analysis test, uses the optimized
development adapter for native conformance, adds affected consumer checks, and
expands to the full suite for foundation core, host/wire/Protobuf interfaces,
platform-specific source, build/tooling and other consumer changes. The publisher verifies its exact
target independently. Production rollout still requires the optimization plan's
product-validation and measurement evidence.

At a systemic runtime boundary and at full product certification, run
`scripts/verify.sh --reference-budgets` on the pinned local reference machine.
It builds the quick O2 probe as preparation, then enforces reducer, query, and
replay budgets during test execution. The full capacity, allocation, and
adversarial matrix remains a phase-close or affected-runtime command; it does
not belong in every ordinary card gate.

Between those production-integration boundaries, use
`scripts/verify.sh --fast` before pushing a non-systemic shared foundation or
other multi-crate implementation commit. The fast lane runs the complete
correctness inventory through the optimization-level-1 development adapter. It
does not replace the default release-adapter lane at any boundary listed above.

At batch close, fill the scaffolded report with the representation-review start
and each card's measured focused-evidence time. Record Route A-E medians along
with full-gate test-only, build, and publication times; do not infer missing
times from commit timestamps.

Preserve enough evidence for the delivery plan's final audit. Record the
immutable start and end heads, cache state, failed or repeated gates, merge or
rebase repair, and a source for each duration. Split verification into
build/preparation and test execution. Record `unavailable` at batch close when
a measurement was not captured; do not replace it with an estimate.

The 120-second cold/reference limit applies only to stages classified as test
execution. Compilation, linting, typechecking, adapter construction, fixture
preparation, and performance-artifact construction are reported separately and
must not be moved under the test timer. A build taking more than 120 seconds is
not by itself a test-budget failure.

Use `scripts/verify.sh --warm` only for an unchanged-worktree repeat. If the
managed Cargo caches exceed 20 GiB in aggregate, or free space falls below both
16 GiB and 5 percent, inspect `scripts/prune-build-cache.sh --dry-run --json`.
Once the reported caches are idle, rerun without `--dry-run` and recheck
`scripts/check-build-cache.py` before another build. Cleanup refuses busy reader,
check and Cargo locks and reports open cache files with their process IDs. It
preserves the original lock files, `target/release`, `target/fast`, generated
inputs and verification evidence. It never stops another worker. The reported
allocated bytes removed and actual filesystem free-space change are separate;
snapshots or open files can prevent immediate space recovery. See the
[cache cleanup contract](card-build-validation-optimization.md#build-cache-cleanup) for scope and recovery.

If the Rust test inventory changes intentionally, run:

```text
python3 scripts/accept-rust-test-selection.py
```

Review the added and removed test names before accepting the fingerprint.

The required runner reuses a process for bounded groups of exact test names.
Each test still owns its fixture state and cleanup; do not depend on another
test's globals or execution order. The runner records individual harness
start/result timings, retains the two-second ceiling and checks the complete
selection. Use `scripts/run-rust-tests.py --run-only MANIFEST
--process-mode isolated` to investigate process-local state or compare runner
costs without rebuilding. Keep process startup in the stage total and preserve
the separate native end-to-end measurement.

Keep preparation commands on the canonical workspace feature graph when they
share its artifacts. The native transcript example uses `--workspace
--all-features`; narrowing that build to its package invalidates client-core and
its native test dependents. Inspect Cargo fingerprint diagnostics before
introducing another target directory to handle repeated builds.

Keep the release compliance adapter's source compiler above its runtime
dependencies. Use the shared `CatalogCompiler` for cold base/overlay preparation
and the typed runtime admission constructor for finished catalogs. Retain the
verified base pack for empty overlays. Do not serialize a catalog to pass it
between these packages or repeat verification to recover a lost base-pack cache.
Preserve complete rendering for base/publication input and the explicit
synthetic-overlay policy for local test definitions.

The dependency-policy gate checks the adapter's normal Cargo graph for direct
and transitive compiler dependencies under runtime crates. For build-graph
changes, also inspect the actual release adapter's Cargo timings after a
compiler edit. An unchanged normal engine check or an all-feature workspace
graph does not establish this adapter's rebuild behavior. Compare immutable
adapter output and input identities and exercise cached verifier reports and
runtime admission failures before retaining a preparation-boundary change.

## 8. Commit and close the increment

Prefer this commit shape when a card needs new engine behavior:

1. reusable typed foundation and characterization;
2. Oracle compiler consumer, native retirement, and card cases; and
3. one integration publication refresh for the accumulated batch.

A parser-only admission usually needs one consumer commit. Keep each commit
coherent and run its focused gate before moving to the next one.

Before handing off or merging, record:

- cards promoted and any clauses still pending;
- whether the change was composition, typed extension, refactor, subsystem
  rewrite, or systemic publication;
- semantic primitives and stable tags added;
- state, event, continuation, projection, and version contracts changed;
- foundation and set case IDs;
- focused and full gate results; and
- runtime work-family classification, affected workload/counter results, and
  any deliberate behavior-hash changes;
- accepted Rust test-inventory additions or removals;
- generated publication work left for the integration lane.

When fixing an escaped defect, reduce it to the earliest foundation or set case
that should have caught it. Do not create a generic regression directory.

A card reaches `verified` only when every executable clause compiles, all
required capabilities are present, its typed program verifies, and its support
record names passing foundation and set evidence. Its canonical and
unmodified-effective rules text must render completely through the ephemeral
set gate. Compiler acceptance alone is import progress.
