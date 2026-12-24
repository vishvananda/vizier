# Card-scale rules cleanup

Status: implemented

Updated: 2026-08-30

The completion audit confirms all C0-C7 acceptance gates. Unlimited publishes
292 parsed definitions and zero native operations; the checked architecture
inventory reports no runtime card debt or card-shaped compiler debt. The
760-case corpus and production characterization pass, the lifecycle scheduler
uses typed boundaries, and suite policy owns routine persistence while concise
mana setup remains available. The release capacity gate builds and validates
10,000 definitions within budget, representative matches perform zero full-
catalog scans, and the four-worker 100-card onboarding drill merges in either
order without shared-file repair.

## Objective

Make adding the next 10,000 cards primarily a content-authoring operation. An
ordinary card should compose existing rules concepts, compile to verified typed
IR, and require no engine dispatch branch, persisted-state variant, format
version, or aggregate generated-file edit.

This is a structural cleanup. Existing rules behavior remains authoritative.
Each migration starts with characterization evidence, preserves production
replay behavior, and separates representation changes from semantic fixes.

The cleanup has five goals:

1. move card-scale variation out of Rust control flow and into data plus typed
   IR;
2. model phase, step, turn, event, duration, and delayed work as general rules
   concepts rather than card callbacks;
3. remove the shared version and generated-file hotspots that make independent
   card branches conflict;
4. make the Oracle compiler recognize semantic grammar and lower it through one
   compositional path; and
5. restore short compliance cases whose setup and assertions say only what the
   case proves.

The concise compliance `mana A = { ... };` form is intentionally retained. It
is useful elaboration-only test sugar when mana production and provenance are
not the subject of a case.

## Architectural constraints

This plan applies the requirements in [Architecture](spec.md), especially the
typed-rules-first model, the rule extension ladder, the single production
pipeline, and the prohibition on card-scale runtime variation.

- Card identity ends at content lookup and source diagnostics. Runtime rules
  code operates on typed characteristics, abilities, queries, actions,
  durations, and continuations.
- Most cards compile to characteristics plus typed effect IR. A trusted native
  operation represents a reusable semantic operation, not an Oracle identity
  or a complete card.
- Exact Oracle wording may select a parser production. It must lower to
  identity-independent semantic nodes and must not create a matching
  card-specific hash, linker, evaluator, or reducer path.
- Cards may instantiate registered phases, steps, layers, events, durations,
  and choices. They may not create new global kinds to describe one card.
- Format versions describe incompatible byte or public-contract changes.
  Content additions change content and ruleset hashes, not codec versions.
- Human-authored compliance conveniences lower into the same `AbilitySpec` and
  command model as Oracle content. They do not add test-only rule behavior.
- A second concrete user of a narrow representation is a mandatory refactoring
  point. The shared rule concept is extracted before the second card is
  promoted.

## Current-state audit

The completed Unlimited cardpack is a useful stress test. It reached full set
coverage, but its implementation shape will not scale linearly.

### Runtime and content specialization

The current main branch has the following structural inventory:

| Measure | Current value |
|---|---:|
| Unlimited Oracle identities | 292 |
| Identities reported as native coverage | 232 |
| Identities reported as parsed coverage | 60 |
| Typed IR `Operation` forms | 17 |
| Native operation IDs | 133 |
| Compiler `AbilityAst` variants | 180 |
| Compiler `EffectSpec` variants | 134 |
| Engine `ProgramEffect` variants | 81 |
| Compiler implementation modules | 57 / 15,518 lines |
| Card- or worker-wave-named compiler modules | at least 23 / 2,397 lines |
| Plainly card-named engine modules | 16 / 4,712 lines |

“Native coverage” does not mean 232 independent native handlers; multiple
cards reuse some operations. It does show that the escape path has become the
dominant representation. The 17-operation public IR delegates much of normal
Magic behavior to a 133-ID native switch, while the same concept is often
repeated through this ladder:

```text
Oracle clause
  -> card-shaped AbilityAst variant
  -> card-shaped or composite EffectSpec variant
  -> numeric native operation
  -> ProgramEffect variant
  -> engine module / reducer path
```

Examples include `NaturalSelection`, `RagingRiver`, `Camouflage`,
`WordOfCommand`, `Balance`, and `IllusionaryMask` variants in the compiler;
card-named native IDs in the evaluator; and card-named production modules.
Other native IDs avoid a card name but still combine several reusable actions,
such as gain-life-then-damage, grant-keyword-and-destroy, or
destroy-chosen-Mountains-then-mass-damage.

The compiler has also accumulated full-clause constants and card/wave modules.
The final-lane compiler, for example, matches four whole Oracle paragraphs and
then introduces four matching AST variants, four effect variants, four native
IDs, and four hash tags. This proves identity-independent matching at the
Oracle-ID level, but it is still a one-production-per-card semantic pipeline.

### Lifecycle specialization

The state model already contains useful generic pieces: `Duration`,
`ScheduledPart`, `DelayedTriggerEffect`, and `ScheduledEffect`. The engine does
not yet route all lifecycle work through them.

Current examples of fragmented boundary handling include:

- `turn::enter_end_step` calling `sirens_call::end_step_mutations` directly;
- that Siren's Call collector delegating again to Berserk and delayed-sacrifice
  collectors;
- end-of-combat delayed destruction using a separate collector and reserved
  program ID;
- the generic step-trigger collector calling marked-land upkeep code directly
  and checking Nether Shadow by native identity; and
- separate cleanup loops for combat effects, end-of-turn effects, player
  designations, damage, mana expiry, and until-next-turn effects.

These paths encode the card or the first observed boundary instead of the rules
concept. They also make it easy for two equivalent durations to expire through
different code.

### Version and merge-conflict specialization

Since 2026-08-24, 84 commits touched `crates/vizier-content-magic/src/artifact.rs` and
advanced the cardpack format from its initial value to 85. The current cardpack
has one global section version, currently 84, even though it contains four
independent sections. A representative Berserk increment advanced both format
numbers while adding a new native ID and semantic hash tag; the existing
`NativeCall` byte shape did not change.

The same period produced these shared-file touch counts:

| Shared path | Commits touching it |
|---|---:|
| Cardpack artifact version | 84 |
| Aggregate Unlimited playtest source | 83 |
| Content public re-exports | 83 |
| Aggregate candidate source | 82 |
| Aggregate evidence file | 82 |
| Generated tracker and suite/coverage indexes | 82 each |
| `AbilityAst` model | 82 |
| Semantic program hash table | 81 |
| Generated browser card manifest | 81 |
| Central compiler dispatch | 73 |

Across those 84 commits, the median commit changed 54 files, the 90th
percentile changed 86, and the mean was 62.7. These are not inherently large
features; the delivery process makes each card regenerate and edit shared
aggregates. Parallel workers therefore conflict even when their rules work is
independent.

The closeout also found a Balance/Illusionary Mask effect-tag collision during
integration. Manual tag allocation across card-shaped hash branches and native
registries makes this class of error likely as the catalog grows.

### Compliance drift

The output side is in good shape. The direct typed-fact `.check` grammar is
small, and the current median check file has four lines. It should remain the
only expected-output format.

The input and execution side has grown substantially:

| Measure | Current value |
|---|---:|
| Total cases | 760 |
| Foundation cases | 518 |
| Set cases | 242 |
| Median `.mtg` physical lines | 39 |
| Foundation median `.mtg` physical lines | 41 |
| Set median `.mtg` physical lines | 32 |
| Cases with explicit `checkpoint` | 565 |
| Cases with explicit `assert_replay` | 575 |
| Cases using `disconnect` / `resend` | 0 / 0 |
| Local ability statements | 495 |
| Distinct exact local ability forms | 166 |
| Exact forms used at most twice | 100 |

Operands make some exact forms legitimately distinct, so the last two numbers
are not a count of semantic operations. They are still a warning: the local
definition language has repeatedly gained narrow phrases alongside cards.
Examples include card-composite operations such as `berserk_target`,
`drain_power`, and grant-keyword-and-destroy-next-end-step.

Checkpoint and replay are important production properties, but spelling them
as ordinary actions in most card cases obscures the behavior each case proves.
The corpus also repeats edge cases between foundation mechanism tests and set
card tests. The test layer owning a rule should carry its interaction matrix;
the canonical-card layer should prove that Oracle compilation composes those
rules correctly.

## Target architecture

### One compositional content path

Both Oracle content and compliance-local definitions should converge before
linking:

```text
Oracle source                         compliance local definition
     |                                          |
semantic grammar fragments             typed authoring fragments
     +--------------------+---------------------+
                          v
                 compositional AbilitySpec
       costs + timing + targets + choices + triggers
       conditions + ordered actions + durations
                          |
                          v
              verified, versioned rules IR
                          |
             +------------+-------------+
             |                          |
       core typed actions       registered rule extensions
             |                          |
             +------------+-------------+
                          v
              proposals / decisions / events
```

`AbilityAst` may remain as a source-parser AST, but its nodes must describe
grammar and rules concepts rather than cards or complete abilities. `EffectSpec`
becomes an ordered composition of small actions and expressions. Compiler
metadata, reference discovery, hashing, artifact encoding, and validation each
consume that shared structure once.

### Rule actions instead of card programs

The IR needs first-class forms for the high-frequency actions currently hidden
behind native IDs. The exact Rust shape is an implementation decision, but the
semantic vocabulary must cover at least:

- read/query/select/validate;
- choose/order/divide and resumable continuation;
- pay and modify costs;
- deal/prevent/redirect damage and change life;
- draw, discard, reveal, search, shuffle, and move between zones;
- create/copy/modify objects and continuous effects;
- add, remove, and inspect counters and designations;
- propose/replace/prevent an event;
- schedule an action or trigger at a typed boundary; and
- branch, repeat over a bounded collection, and return a typed result.

A native extension remains appropriate when a reusable mechanic cannot be
expressed safely or boundedly with these operations. It registers a semantic
descriptor containing its stable ID, input and output schema, suspension
schema, visibility needs, item/fuel bounds, and owning rules concept. It does
not require central evaluator imports or a card-named `ProgramEffect`.

No currently card-specific native path is presumed permanent. Even unusual
cards are reviewed as compositions first:

- Chaos Orb is choose up to one permanent, conditionally destroy it, then
  destroy the source;
- Balance is an ordered APNAP equalization procedure over typed object
  selectors;
- Illusionary Mask is an alternative face-down casting method plus typed reveal
  replacements;
- Word of Command is temporary decision authority plus a constrained play
  procedure; and
- Camouflage and Raging River are combat-declaration replacement procedures
  with typed partitions and randomness.

If one of these still needs native Rust after the shared concepts exist, its
exception record must explain the missing IR capability rather than assert that
the card is unusual.

### General lifecycle scheduler

Every turn transition should produce an ordered list of typed boundary
occurrences. Examples include step start/end, phase start/end, combat end, turn
start/end, the next matching player's upkeep, and a named semantic event.

One lifecycle pipeline then:

1. derives the boundaries crossed by the transition;
2. expires mana and durations registered for those boundaries;
3. retrieves indexed scheduled actions and delayed triggers;
4. reevaluates typed intervening conditions;
5. materializes triggers in APNAP order; and
6. removes or rearms one-shot and recurring schedules.

The persisted schedule stores a boundary selector, recurrence, source policy,
predicate/program reference, captures, and duration. A card does not allocate a
new global `RuleTag` merely to mean “this card's next end step.”

The first migration should reuse the current persisted shapes where possible.
If the target representation requires new persisted fields, that change lands
as a separate systemic increment with an explicit codec/hash migration. It is
not mixed into a card migration.

### Conflict-free content ownership

Authoritative inputs become independently owned shards with deterministic
assembly:

- one source or support record per Oracle identity, or immutable upstream
  source snapshots plus a per-identity support record;
- one evidence record per identity;
- semantic compiler and native-extension registries split by stable rules
  domain; and
- fixture metadata as the source of suite and coverage membership.

Aggregate JSONL files, suite indexes, trackers, browser manifests, cardpack
bytes, test-selection fingerprints, and publication reports are derived
outputs. Workers do not refresh them in ordinary card commits. The integration
or release lane generates them once for a verified batch and checks canonical
ordering and reproducibility.

Stable numeric tags remain explicit at persisted boundaries. They are owned by
domain registries rather than one global append-only card list. Adding a new
rules domain is uncommon and may touch the root registry once. Adding an
operation to an existing domain changes only that domain. A collision check
loads all descriptors and rejects duplicate external IDs, numeric tags, or
incompatible schemas.

### Versions describe compatibility

Use stable constant names such as `CARDPACK_ARTIFACT_VERSION` and
`MTG_STATE_CODEC_VERSION`; do not encode the current number in every imported
Rust identifier.

Each compatibility boundary has one owner and one decision rule:

| Change | Expected identity change |
|---|---|
| Add or edit card source using existing schemas | source, compiler, catalog, cardpack, and possibly ruleset hashes |
| Add a registered native implementation with an already representable descriptor | ruleset/compiler hash; no state, event, public, or artifact codec bump |
| Add an IR operation or change serialized IR bytes | IR/cardpack section version, with compatibility test |
| Change persisted state shape | state codec and state hash profile when hash bytes change |
| Change semantic event shape | event codec and event hash profile when applicable |
| Change public viewer/command contract | public MTG schema and transcript fixtures |
| Change compliance document meaning | compliance language or adapter protocol version |
| Regenerate bytes with unchanged schema | artifact hash only |

The cardpack envelope and each section receive separate versions. Unchanged
sections retain their versions. A checked compatibility-impact test fails when
a source-only fixture changes a codec version, and fails when a schema fixture
changes bytes without the required version and migration record.

## Work plan

Each numbered increment is independently reviewable and pushed after its fast
gate passes. A persisted/public boundary change gets its own commit. Refactors
and behavior fixes do not share a commit.

Progress: C0 through C7 are complete. Behavior and
architecture debt are frozen; compatibility versions have stable owners; card
support, evidence, and worker outputs are independently owned; compliance
suites derive membership from case headers; publication is deterministic; and
native contracts plus compiler effect tags are owned by rules-domain
registries. Turn transitions emit typed boundary occurrences used by mana and
duration expiry, ordinary and delayed triggers, reusable trigger predicates,
recurring schedules, and next-player boundaries. Temporary power/toughness,
keyword, combat-restriction, self-animation, and source-bounded basic-land-type
effects, plus dynamic keyword removal from a source's attachment, now use the
typed `CreateContinuousEffect` action with captured objects, values, and
duration; their legacy resolution natives are removed. The generic
`WhileSource` duration also applies rule 611.2b when the source is already
last-known information at resolution. Triggered source self-sacrifice also
uses the typed zone-move proposal, with generic live-source validation and the
source owner's graveyard resolved at execution. These migrations preserve
production behavior and require no format-version change. The separately
versioned IR v3 and catalog section 87 now add an explicit `Permanent` duration
without changing the ruleset, manifest, or envelope sections. Permanent color
changes now use that duration with the same typed effect-creation action and a
captured color contribution; text-changing effects rewrite the captured color
generically, and the dedicated resolution native is removed. The five laces
therefore move from native to parsed support without another format change.
Static and temporary power/toughness contributions now carry their bounded
integer operands directly instead of calling the shared power/toughness native;
that removes another native descriptor and moves nine more Unlimited cards to
parsed support without a format change. Static and captured keyword
contributions likewise carry their keyword operand directly; that removes the
shared keyword native and moves seven more Unlimited cards to parsed support
without a format change. Protection contributions now carry a typed color and
boolean source-Aura exemption directly; that removes the protection native and
moves seven more Unlimited cards to parsed support without a format change.
IR v4's typed contribution discriminator now covers every migrated static and
captured characteristic contribution. Basic-land-type changes, controller
changes, basic-land animation, granted abilities, and the other-Aura
enchantment restriction no longer use native descriptors; the same increment
tags the earlier power/toughness, keyword, color, protection, unblockable,
captured animation, and keyword-removal programs explicitly. Five native
descriptors are removed and eight more Unlimited cards move to parsed support
without another format change. The remaining C3 action families follow.

The next safe migration boundary exposed a missing semantic discriminator:
several continuous contributions have identical operand types, so inferring
their meaning from register arity would let unrelated abilities decode as one
another. IR v4 therefore adds one typed `EmitContribution` operation whose
rule-level contribution kind owns an exact input contract. Catalog section 88
encodes that operation; older IR and catalog sections fail closed. This
foundation is isolated from the migrations that consume it and prevents a
return to native IDs or ad hoc operand-shape conventions. Its first consumer
migration is complete: every currently modeled characteristic contribution is
decoded by its explicit contribution kind rather than by register arity.

Generic linked-program scheduling now consumes the reserved typed
`ScheduleProgram` action. Combat-block delayed destruction captures its
subject, resolves the linked catalog program at the end-of-combat boundary,
and performs ordinary typed destruction through the normal trigger resolver.
The dedicated native descriptor, evaluator effect, reserved program, and
scheduled destruction branch are removed; Thicket Basilisk and Cockatrice
move to parsed support without a format-version change. Catalog validation
requires each scheduled reference to have exactly one non-intrinsic linked
program on the same face. Linked companion definitions are appended after
ordinary abilities and continuous programs so adding one does not renumber
unrelated dense IDs. The reviewed characterization refresh keeps every command
trace and every unrelated event chain unchanged; state hashes commit to the
new ruleset and catalog identity.

Entry-tap replacements now use the existing typed `SetObjectTapped` action in
a canonical replacement program. The declarative entry-tap native descriptor
and decoder branch are removed without adding an IR tag or changing a format
version. Nevinyrral's Disk and Time Vault retain their other native mechanics;
their entry behavior and the recorded command/event traces remain unchanged.

IR v5 adds a distinct typed `EmitRestriction` operation for declarative rule
restrictions that constrain legal actions, turn processing, or event handling
without changing object characteristics. Sixteen rule-level restriction kinds
own exact operand contracts, and catalog section 89 encodes them. This
compatibility foundation is isolated from the native migrations that consume
it; IR v4 programs and catalog section 88 fail closed.

IR v6 extends the existing `ApplyAction` vocabulary with three rule-level
actions: granting an extra turn to an explicit player, granting an explicit
viewer knowledge of a player's hand, and making an explicit player lose the
game. Catalog section 90, ruleset section 87, and manifest section 87 encode
the new action tags and capabilities. The foundation is isolated from the
native migrations that consume it; IR v5 programs and the prior affected
sections fail closed.

Extra-turn, hand-inspection, and directed-loss compilers now emit only those
typed actions. Native descriptors 110, 163, and 233, their evaluator effects,
and Lich's card-specific direct-loss dispatch are removed. Time Vault, Glasses
of Urza, and Time Walk move from native to parsed support, leaving the
Unlimited catalog at 203 parsed and 89 native cards. All 24 characterized
command traces and event chains remain unchanged; state hashes record only the
new ruleset, native-registry, and compiled-catalog identity.

IR v7 extends typed static restrictions with four zero-operand combat rules:
blockable only by Walls, must be blocked by all able creatures, attacking as
though no defender existed, and attacking as though the source had haste.
Catalog section 91 encodes the new restriction tags. This compatibility
foundation is isolated from the native migrations that consume it; IR v6
programs and catalog section 90 fail closed.

The four combat-rule compilers now emit only those typed restrictions. Native
descriptors 132, 133, 168, and 179 and the legacy shape decoder are removed;
the existing characteristic application and combat legality paths consume the
same rule-level meanings without card identity dispatch. Lure, Instill Energy,
Animate Wall, and Invisibility move from native to parsed support, leaving the
Unlimited catalog at 207 parsed and 85 native cards. All 24 characterized
command traces and event chains remain unchanged.

IR v8 extends the same typed restriction vocabulary with two general static
permissions: unlimited land plays and spending one mana kind as another. The
mana permission owns two integer operands and the land permission owns none;
catalog section 92 encodes both tags. This compatibility foundation is
isolated from the native migrations that consume it, and IR v7 programs plus
catalog section 91 fail closed.

The land-play and mana-spending compilers now emit only those typed
permissions. Native descriptors 192 and 117 and both legacy program decoders
are removed without another format change. Fastbond and Sunglasses of Urza
move from native to parsed support, leaving the Unlimited catalog at 209
parsed and 83 native cards. All characterized command traces and event chains
remain unchanged; state hashes record the smaller native registry and updated
compiled catalog identity.

The existing attack, block, untap, turn, draw, discard, hand-size, life-gain,
and life-loss restriction families now emit and decode only those typed
restriction kinds. Their compiler output contains no `NativeCall`, the static
restriction decoder rejects the former native shapes, and sixteen declarative
native descriptors are removed without another format change. Fourteen
Unlimited cards move from native to parsed support.

### C0. Freeze behavior and add architecture inventories

Produce checked, machine-readable inventories for:

- native descriptors and all card definitions that call them;
- card- or Oracle-identity names appearing in runtime types, modules, and
  dispatch;
- compiler AST/effect variants and full-clause productions;
- lifecycle collectors and their boundary semantics;
- format constants and the files importing them; and
- compliance action, directive, local-operation, and assertion usage.

Add no-new-debt checks:

- reject new card names in runtime operation IDs, state/event variants,
  `ProgramEffect`, and engine module names;
- reject a new native descriptor without a semantic owner, schema, bounds,
  callers, tests, and rationale;
- reject a second caller of a card-named or composite native operation;
- reject content-only changes that bump codec versions; and
- report, without initially failing, native count, card-shaped compiler count,
  and compliance grammar growth.

Capture representative production command/event/state hashes for every
specialized cluster before moving it. Existing 760 compliance cases remain the
public behavior baseline.

Acceptance:

- the inventory is reproducible and checked in;
- adding a deliberately card-named native operation fails the architecture
  check;
- a source-only cardpack rebuild proves unchanged format versions; and
- no runtime behavior or published bytes change in this increment.

### C1. Remove version and generated-output conflict hotspots

First stabilize constant names and separate compatibility versions from content
revisions. Then shard authoritative card support/evidence inputs and make every
aggregate generator consume shards in a canonical order.

Change suite and coverage selection to derive ordinary membership from fixture
headers. Keep small suite descriptors only for policies that cannot be derived.
Move tracker, audit, browser-manifest, `.vzc`, and test-fingerprint refreshes to
an integration/publication command. That command must be deterministic and
must have a read-only check mode.

Split native and semantic tag registries by rules domain. Replace central
per-operation re-exports and giant `matches!` registries with descriptor-driven
lookup. Establish domains before parallel card work resumes, so workers add
shared operations to an existing owned file rather than allocate ranges in a
global list.

Acceptance:

- rebuilding from shards produces byte-identical current cardpacks and
  manifests;
- adding a source-only card leaves every codec/schema version unchanged;
- two synthetic worker branches can add different card records, evidence, and
  cases and merge without a textual conflict;
- an ordinary content-only commit does not touch aggregate manifests,
  cardpack bytes, central model files, or version declarations; and
- a batch publication produces the same canonical aggregate regardless of
  shard traversal order.

### C2. Centralize boundary and duration handling

Introduce the boundary-occurrence and schedule APIs around the existing turn
machine. Route mana expiry and generic duration expiry through the same
transition description before changing delayed-trigger representation.

Migrate one lifecycle family at a time:

1. end-of-turn and end-of-combat continuous-effect expiry;
2. ordinary step/phase triggers;
3. next-end-step delayed destroy/sacrifice;
4. Berserk and Siren's Call predicates;
5. marked-land and graveyard/upkeep conditions; and
6. recurring and next-player-boundary schedules.

After each migration, remove the corresponding direct call from `turn.rs` or
the generic trigger collector. Boundary tests cover creation before, during,
and after the named occurrence; extra turns; skipped steps/phases; source
departure; and checkpoint/replay.

Acceptance:

- `turn.rs` and the generic step collector contain no card-module or
  card-native checks;
- all delayed triggers are retrieved by boundary plus predicate rather than by
  a chain of card collectors;
- one generic test schedules the same action at step end, phase end, end of
  combat, end step, cleanup, and a captured player's next upkeep; and
- refactor-only migrations preserve the recorded command, event, and final
  state hashes.

### C3. Promote core native behavior into typed IR actions

Define a small orthogonal action vocabulary in one systemic IR/cardpack
increment. Do not add one operation per current native ID. Batch only the
serialized foundation needed for several migration clusters, advance the IR or
affected cardpack section once, and document decode compatibility.

The foundation uses rules-program IR v1 and catalog, ruleset, and manifest
section version 85. It adds verified action contracts for typed inputs, bounded
work, visibility, and suspension, while reserving later effect and scheduling
actions until their runtimes are available. Version 0 programs and version 84
affected sections fail closed; authoritative source is recompiled to migrate
them. Proposal capabilities are explicit and no longer borrow native-mechanic
IDs.

Before migrating the reserved zone, counter, token, continuous-effect, and
schedule families, complete one corrective operand foundation in IR v2. IR v1
cannot construct a region or duration, omits the counter kind from counter
proposals, and omits the count from token proposals. IR v2 adds typed region
resolution and duration constants, makes zone moves carry the destination
controller, and completes the counter and token proposal signatures. Catalog,
ruleset, and manifest section 86 fail closed against section 85; authoritative
source is recompiled. Do not reinterpret the incomplete v1 signatures in
place, and do not add another format increment for the migrations enabled by
this batch.

Permanent effects require one later, isolated compatibility increment because
IR v2 has no permanent duration value. IR v3 adds only that duration and
catalog section 87 encodes it; IR v2 programs and catalog section 86 fail
closed. Ruleset, manifest, coverage, and envelope layouts remain unchanged.
This foundation is committed separately from its first behavior migration.

Continuous contributions require a separate isolated compatibility increment.
IR v4 adds a typed `EmitContribution` operation and a bounded set of
rule-level characteristic contribution kinds with exact operand contracts;
catalog section 88 encodes the operation. IR v3 programs and catalog section
87 fail closed. This replaces ambiguous shape-based decoding and is committed
separately from all native migrations that consume it.

Static restrictions require a separate semantic discriminator because they do
not contribute object characteristics. IR v5 adds `EmitRestriction` plus exact
contracts for the existing attack, block, untap, turn, draw, discard, and loss
restriction families; catalog section 89 encodes it. IR v4 programs and catalog
section 88 fail closed. The foundation is committed separately from the native
migrations that consume it.

IR v8 adds the later land-play and mana-spending permission pair to that same
restriction operation. They share one compatibility increment because both
are declarative static rule permissions with existing generic consumers; the
following migration removes their two legacy native descriptors without
another format change.

The next action foundation uses IR v6 to add explicit-player extra-turn,
explicit-viewer hand-inspection, and explicit-player directed-loss actions.
The action tags are encoded by catalog section 90 and by ruleset and manifest
section 87. Older IR and affected sections fail closed, and authoritative
source recompilation is the migration path. The three runtimes share the
existing bounded `ApplyAction` verifier and do not add persisted state, event,
checkpoint, or public-wire shapes.

Migrate high-fanout operations first:

1. life, mana, draw, discard, counters, tap state, and zone movement;
2. damage, destruction, prevention, redirection, and regeneration;
3. continuous characteristic contributions and durations;
4. target/group selection, ordering, division, and bounded iteration; and
5. effect creation, delayed scheduling, and replacement proposals.

Use dense semantic handler tables after link time. Remove the corresponding
native IDs, evaluator match arms, registry imports, `ProgramEffect` variants,
and compiler special hashes together.

Acceptance:

- the native count decreases in every migration commit and never increases
  without an approved descriptor record;
- ordinary core actions no longer cross `NativeCall`;
- evaluator dispatch is by typed operation/action kind rather than card or
  Oracle identity; and
- verification covers bounds, suspension, visibility, replay, and duplicate
  semantic tags for each remaining extension.

### C4. Make the compiler semantic and compositional

Split source recognition from semantic lowering:

- normalize self-references such as a card's own name into a typed source
  reference before clause parsing;
- organize productions by grammar/rules family, not by card or worker lane;
- parse costs, targets, recipients, conditions, triggers, duration phrases,
  and ordered effects into reusable fragments;
- construct `AbilitySpec` directly from those fragments; and
- hash, validate, link, and lower the resulting structure through one shared
  implementation.

Migrate card/wave modules in semantic clusters. A unique Oracle sentence can
retain a focused parser production when necessary, but its output must be a
composition of shared nodes. Parser tests substitute source names, numbers,
colors, types, controllers, and supported duration phrases to prove the
production is not tied to one identity.

The fixed-entry, combat-participation, captured-damage, upkeep-payment,
death-history, and counter-cost productions now share one
`compiler_source_counters` family. The Clockwork, Living Artifact, and
Scavenging card-named compiler modules and dispatch branches are removed. A
publication refresh proves the refactor preserves every generated artifact,
support classification, format version, and compiled program byte.

Static land-play, hand-size, discard-placement, life-total, and life-gain
rules now parse in the shared static permission/replacement family. Land-play
and life-rule triggers parse in the shared trigger family, and their
`AbilitySpec` construction is owned by the generic replacement and trigger
modules. The Fastbond, Library of Leng, and Lich card-named compiler modules
and dispatch branches are removed. Deterministic publication checks prove the
refactor preserves every generated artifact, support classification, format
version, and compiled program byte.

The deterministic nontargeting permanent-choice activation and the
opponent-chosen-land upkeep payment now parse in the shared activated and
trigger families. Their existing generic AST, specification, and lowering
paths are unchanged. The Chaos Orb and Demonic Hordes card-named compiler
modules and dispatch branches are removed, with byte-identical vertical-slice
and Unlimited publications.

Variable entry counters, counter-backed self-prevention, and upkeep source-
counter activation now share `compiler_source_counters` with the other entry,
captured-damage, death-history, and counter-cost productions. The Rock Hydra
card-named compiler module and its dispatch branches are removed. Focused
compiler tests and deterministic publication checks preserve the same AST,
specification, program bytes, support status, and format versions.

Compiler modules, `AbilityAst`, `EffectSpec`, rules `Operation`, runtime
`ProgramEffect`, syntax keys, mechanic keys, and semantic hash tags are now
card-name free. The architecture gate scans dotted compiler metadata and
rejects card-shaped keys while explicitly distinguishing shared rules terms
such as regeneration and sacrifice. It also inventories long compiler string
productions and rejects any without an identity-independent sibling test; all
41 current productions are covered.
The static and optional-skip replacement families now exercise all eight exact
productions through fictional source identities while retaining canonical-card
vertical-slice coverage.
The copy family likewise exercises its parameterized entry-copy form, exact
spell-copy clause, and composite entry/upkeep clause through fictional source
identities.

The C4 acceptance audit is complete. New exact productions must preserve these
invariants in the fast architecture gate.

Remove card-shaped `AbilityAst` and `EffectSpec` variants as their clusters
migrate. The same change removes the corresponding exact effect hash and
special linker branch. A parser-only card admission must modify source/evidence
and parser tests, not engine runtime code.

Acceptance:

- no `AbilityAst`, `EffectSpec`, compiler module, syntax key, mechanic key, or
  hash tag is named for a card or implementation lane;
- Oracle and compliance-local inputs that describe the same ability produce
  equivalent `AbilitySpec` and IR;
- every exact full-clause production has an identity-independent sibling test;
  and
- adding a card composed only of known grammar changes no production Rust.

### C5. Retire composite and exceptional native paths

With the shared actions, scheduler, decisions, and compiler in place, migrate
the remaining composites in increasing-risk waves:

1. ordered-zone and search/shuffle procedures;
2. copy, alternative casting, and text-word changes;
3. APNAP equalization and multi-player choice procedures;
4. combat declaration replacements and partitions;
5. player-control and constrained action procedures; and
6. ante and any remaining historical mechanics.

IR v9 introduces separate typed actions for choosing up to one object from an
explicit source region and moving it to an explicit destination, and for
shuffling an explicit player's library. The search action owns its bounded
typed continuation and private candidate visibility. Catalog section 93,
ruleset section 88, and manifest section 88 encode the new tags and
capabilities; older affected artifacts fail closed and recompile from source.
The runtime consumer accepts the typed sequence. Unrestricted library search
now compiles to those actions; native 181, its evaluator effect, and the
engine's native-ID inspection are removed without another version change.

IR v10 adds a reusable typed sacrifice-object action. Animate Dead's linked
leaves trigger now emits that action, native 235 and its bespoke resolution
branch are removed, and the generic trigger resolver owns the resulting zone
change. Catalog section 94, ruleset section 89, and manifest section 89 encode
the action once for later sacrifice migrations.

IR v11 separates top-of-region ordering from an optional library shuffle.
Natural Selection now compiles to those two typed actions; native 238 and the
composite evaluator effect are removed, while the existing bounded hidden-zone
decision consumer operates on the action sequence. Catalog section 95,
ruleset section 90, and manifest section 90 publish the new capabilities.

IR v12 represents an optional draw as a reusable typed action with an explicit
player, bounded count, and typed continuation. Spell-cast draw triggers now use
that action; native 186 and the evaluator's native dispatch are removed, while
the generic optional-resolution decision resumes the same draw proposal.
Catalog section 96, ruleset section 91, and manifest section 91 publish the
action.

IR v13 adds an explicit player-set value, active-player-first selection, and
bounded finite iteration over players, plus one typed action for simultaneously
discarding the selected players' hands. Wheel of Fortune composes that action
with ordinary per-player draw proposals; native 167 and the composite hand-reset
evaluator path are removed. Catalog section 97, ruleset section 92, and manifest
section 92 publish the new value and action contracts.

IR v14 establishes one compatibility foundation for the next native-retirement
wave. Five typed public state queries expose object mana value, object
toughness, player hand size, controlled basic-land count, and player damage this
turn. A separate player-set action moves hand and graveyard contents to their
owners' libraries in one simultaneous pre-shuffle zone-change batch. Catalog
section 98, ruleset section 93, and manifest section 93 publish the new query
and action contracts; card migrations can now compose them without advancing
another format version.

Timetwister now composes the IR v14 player selection and simultaneous
hand-and-graveyard library move with ordinary per-player shuffle actions and
draw proposals. Native 180, its composite evaluator effect, and the dedicated
hand-reset dispatch module are removed without another format change.

The same IR v14 foundation now replaces five state-derived native operations.
Sacrifice queries the sacrificed creature's controller and mana value before a
typed resource action. Creature Bond queries last-known controller and
toughness, Karma queries the active player's controlled basic lands, Black
Vise queries hand size and applies floor-zero subtraction, and Simulacrum
queries the controller's damage history before ordinary life and damage
proposals. Natives 135, 146, 158, 182, and 202 and their composite evaluator
and planning paths are removed without another format change. Zero-valued
resource additions are generic no-ops, and source-aware basic-land text
substitution occurs before the typed land-count query.

IR v15 adds two more reusable public state queries: an object's count for a
typed counter kind and the number of creatures put into graveyards from the
battlefield during the current turn. Catalog section 99 encodes the new query
tags; ruleset and manifest capabilities are unchanged. This compatibility
foundation is isolated from the source-counter migrations that consume it.

The IR v15 foundation now replaces the fixed, captured-damage, bounded, and
current-turn death-history source-counter native operations. Ordinary typed
counter-change proposals own the mutations. Bounded additions query the
source's current counter count and compose floor-zero subtraction to compute
the lesser of the requested addition and the remaining capacity; death-history
additions query the reusable turn statistic. Natives 189 and 190 and their
dedicated evaluator effects are removed without another format change, while
the generic resolver preserves resolution-time choices, missing-source no-ops,
and counter-removal flooring.

IR v16 adds reusable public queries for a live target object's current
controller and current power. Catalog section 100 encodes the new query tags;
ruleset and manifest capabilities are unchanged. The foundation is isolated
from the compound exile-and-life migration that consumes it.

The IR v16 foundation now replaces the composite exile-target-and-gain-life
native operation. The program validates its creature target, queries current
controller and power, floors negative power to zero, then emits an ordered zone
move followed by an ordinary life-change proposal. Native 130, its evaluator
effect, and the dedicated spell-resolution helper are removed without another
format change. Invalid target-derived values propagate through typed integer
operations so a departed target fizzles instead of faulting, and the generic
spell planner stages a proposed zone move before later life mutations.

IR v17 extends typed static restrictions with spell-cost and activated-ability
cost increases. Each kind owns its exact color, permanent-type where relevant,
and positive generic-cost operands, and both require the existing cost
calculation capability. Catalog section 101 encodes the new tags; ruleset and
manifest capabilities are unchanged. This compatibility foundation is
isolated from the native cost-increase migration that consumes it.

The IR v17 foundation now replaces both declarative cost-increase natives.
Gloom's spell and activated-ability clauses compile to typed restrictions with
the same color, permanent-type, and generic-cost operands, and the existing
generic cost calculator decodes those shapes directly. Natives 183 and 184 are
removed without another format change.

IR v18 adds a typed replacement action for putting a specified counter kind
and count on an incoming permanent. The action is available only to replacement
programs, takes an explicit incoming target and bounded integer operands, never
suspends, and is publicly observable. Catalog section 102, ruleset section 94,
and manifest section 94 publish the action and capability. This compatibility
foundation is isolated from the fixed and chosen-X entry-counter migration.

The IR v18 foundation now replaces both entry-counter native operations.
Fixed-count replacements bind the incoming permanent and encode the counter
kind and positive count directly; chosen-X replacements additionally bind the
spell's announced X as a typed integer parameter. The static entry decoder
accepts only those canonical action shapes, so existing permanent, copy, and
aura entry paths continue to consume ordinary entry metadata. Natives 188 and
203 are removed without another format change.

IR v19 adds a reusable public state query for the chosen basic land type
designation on an object. It accepts a live or last-known object reference,
returns the typed land-type bit used by existing contributions, and requires
the existing state-query capability. Catalog section 103 encodes the new query
tag; ruleset and manifest capabilities are unchanged. The foundation is
isolated from the chosen-type continuous-contribution migration that consumes
it.

The IR v19 foundation now replaces the chosen-basic-land-type continuous
native. The intrinsic program queries the source object's designation and
feeds that value into the existing typed `SetBasicLandType` contribution; the
static decoder accepts only that exact object-query/contribution shape. Native
195 is removed without another format change. Phantasmal Terrain retains its
separate resumable entry choice while its continuous rule is fully typed.

The existing object-mana-value query now also replaces the attached-artifact
animation native. Animate Artifact queries the affected artifact's mana value
and feeds it to both operands of the existing typed animation contribution,
with the color operand explicitly unchanged. Native 177 is removed without an
IR or format change.

IR v20 adds a reusable public state query for rules-level characteristic
counts relative to a live source object. The typed selector covers same-name
battlefield creatures, controlled non-Wall creatures, controlled Swamps, and
the attacking creature's defender-controlled Forests. Catalog section 104
encodes the new query tag; ruleset and manifest capabilities are unchanged.
This compatibility foundation is isolated from the characteristic-defining
power/toughness migration that consumes it.

The IR v20 foundation now replaces the characteristic-defining count native.
Each program passes its typed count selector and live source object to the
shared query, then emits the returned value as both power and toughness through
the existing contribution kind. Native 134 and its legacy decoder shape are
removed without another format change.

IR v21 extends typed static event-handling restrictions with counter-backed
self damage prevention. The restriction owns one counter-kind operand and
describes the reusable rule that each counter can replace and prevent one
point of damage to the source. Catalog section 105 encodes the new tag;
ruleset and manifest capabilities are unchanged. This compatibility foundation
is isolated from the native prevention migration that consumes it.

The IR v21 restriction now replaces the counter-backed self-prevention native.
The source-counter compiler emits the counter kind through the typed
restriction, and the generic damage-prevention candidate collector consumes
that declarative rule without native dispatch. Native 204 and its legacy
decoder shape are removed without another format change.

IR v22 adds two reusable typed integer expressions: comparison across the six
ordered relations and checked division with explicit toward-zero, floor, or
ceiling rounding. The verifier owns their exact integer and boolean contracts,
and the generic evaluator propagates invalid query values, rejects division by
zero, checks overflow, and executes the resulting typed branch. Catalog
section 106 encodes the new operation and enum tags. This compatibility
foundation is isolated from the conditional and rounded-count continuous
contributions that consume it.

The IR v22 foundation now replaces both remaining continuous-domain natives.
Conditional source buffs query the source controller and that player's typed
basic-land count, compare the count with zero, and conditionally emit an
ordinary power/toughness contribution. Attached half-count effects reuse the
same queries and explicitly divide the count with floor rounding for power and
ceiling rounding for toughness. Natives 159 and 174, their legacy decoder
shapes, and the now-empty continuous native registry are removed without
another format change.

IR v23 adds reusable object-owner and player-life-total runtime queries plus
checked integer negation. Owner lookup accepts live and last-known object
references, while life totals are read at program evaluation time. Catalog
section 107 encodes the two query tags and unary operation. This compatibility
foundation is isolated from the source-owner rounded-life-loss migration that
consumes it.

The IR v23 foundation now replaces source-owner rounded life loss. The trigger
program resolves the source's live or last-known owner, reads that player's
current life total, clamps it at zero, divides it by two with ceiling rounding,
negates the result, and proposes an ordinary life change. Native 207, its
evaluator effect, and the dedicated trigger-resolution branch are removed
without another format change.

IR v24 permits a replacement program to propose a typed life change. This
supports replacement effects whose instructions perform an ordinary life
event while retaining the existing prohibition on damage and other event
proposals in that context. Catalog section 108 publishes the expanded verifier
contract, and older IR and catalog sections fail closed. This compatibility
foundation is isolated from the entry-life migration that consumes it.

The IR v24 foundation now replaces entry-time loss equal to a player's current
life total. Entry processing discovers event-producing replacement programs by
their typed contract, supplies the entering permanent's controller, and applies
their ordinary life-change effects after the zone change. Native 229, its
`StaticOperation` variant, the cardpack predicate, and the dedicated permanent
resolution branch are removed without another format change.

IR v25 adds a reusable typed restriction for redirecting unblocked combat
damage from a player to the effect's source. The zero-operand rule describes
event handling independently of any card, and catalog section 109 encodes its
tag. This compatibility foundation is isolated from the native combat-damage
redirection migration that consumes it.

IR v26 adds reusable selectors for bounded objects in a region, including
card-type and basic-land-type filters over current characteristics. Object sets
can be iterated by the existing finite-collection operation or passed to a
typed simultaneous-destruction action with an explicit regeneration policy.
Catalog section 110 and ruleset and manifest sections 95 encode the new tags
and capability. This compatibility foundation is isolated from the mass-
destruction native migrations that consume it.

Mass destruction now composes IR v26's current-characteristic region filters
with the typed simultaneous-destruction action and an explicit regeneration
policy. Native descriptors 105 and 129, their selector constants, evaluator
effects, and printed-definition resolver scan are removed. Armageddon,
Flashfires, Nevinyrral's Disk, Tranquility, Tsunami, and Wrath of God move from
native to parsed support without another format change.

IR v27 adds composable filters for objects with or without a keyword in their
current characteristics and permits ordinary damage proposals to consume live
objects produced by bounded iteration. Catalog section 111 encodes the two
selector tags and expanded damage contract. Ruleset and manifest sections are
unchanged because the existing candidate-selection and damage-proposal
capabilities own the behavior. This foundation is isolated from the shared
mass-damage native migration that consumes it.

Shared mass damage now composes battlefield creature selection, optional
current-keyword filtering, bounded object and player iteration, and ordinary
damage proposals. Native 118, its composite evaluator effect, and the generic
resolver scan are removed without another format change. Earthquake, Hurricane,
and Pestilence move from native to parsed support. Volcanic Eruption retains
native 222 for its ordered chosen-Mountain destruction procedure; its private
follow-on damage helper is narrowed to that remaining caller.

IR v28 adds a generic conversion from an addressable player or live object to
the common target-reference value plus a typed action for creating a bounded
damage-prevention shield. The conversion does not perform rules targeting;
`ValidateTarget` remains the sole targeting-legality operation. Catalog section
112 and ruleset and manifest sections 96 encode the new operation, action, and
capability. This compatibility foundation is isolated from the prevention
native migrations that consume it.

The IR v28 foundation now replaces explicit-target, source-relative, and
controller-relative prevention-shield natives 141 and 151. Targeted programs
retain validation, while controller-relative programs use the nontargeting
address conversion before applying the same typed action. Conservator, Samite
Healer, and Rock Hydra move from native to parsed support. Guardian Angel keeps
only its distinct repeatable-payment permission native; its initial shield is
the typed action.

IR v29 adds three nonresumable rule-level actions: create a repeatable-payment
prevention permission, prevent combat damage for the turn, and redirect a
bounded amount of damage from an affected target to an explicit player. The
runtime redirection primitive no longer decides that player's relationship to
the affected object. Activation definitions also declare whether the source
controller or source owner has activation authority, so the engine need not
infer authorization by inspecting a native operation ID. Catalog section 113
and ruleset and manifest sections 97 encode the new actions, authority field,
and capability hash. This compatibility foundation is isolated from the
prevention native migrations that consume it.

The IR v29 foundation now replaces prevention natives 142, 162, and 206.
Guardian Angel composes the ordinary shield and repeatable-payment permission
actions; Fog applies the global combat-damage prevention action; and Personal
Incarnation queries the source owner before applying explicit-player damage
redirection. Its activation declares source-owner authority directly, removing
the engine's native-operation inspection. The three cards move from native to
parsed support without another format change, and the structured compiler
represents redirection recipient and destination independently.

IR v30 adds three typed continuation actions for decisions made while creating
damage effects: chosen-source prevention with explicit color and life-gain
policy, chosen-source redirection to an explicit affected target, and bounded
unblocked-combat prevention. Each action owns candidate-selection and player-
decision capabilities plus a typed continuation slot. Catalog section 114 and
ruleset and manifest sections 98 encode the new action tags and capabilities.
This compatibility foundation is isolated from the four resumable prevention
natives that consume it.

The IR v30 consumer migration removes prevention natives 160, 161, 169, and
205. The five Circles of Protection, Reverse Damage, Forcefield, and Jade
Monolith now compile to the typed continuation actions. Runtime source-choice
discovery reads the action kind and its generic operands instead of native IDs;
color, life-gain, affected-target, and unprevented-damage policy remain explicit
in the program. The eight cards move from native to parsed support without
another format change.

IR v31 adds public typed continuation actions for choosing a text-word
substitution on a target and choosing whether a target becomes tapped or
untapped. The target and text-word domain are explicit generic operands, and
the actions own player-decision capability and typed continuation slots.
Catalog section 115 and ruleset and manifest sections 99 encode the new action
tags and capabilities. This compatibility foundation is isolated from the two
object-decision natives that consume it.

The IR v31 consumer migration removes object-decision natives 149 and 242.
Twiddle, Magical Hack, and Sleight of Mind compile to the public typed
continuation actions, while the evaluator retains the existing generic
decision effects and persisted continuation stages. Phantasmal Terrain remains
on native 194 because choosing a basic land type as an object enters is a
replacement-time characteristic decision, not a text-word substitution. The
three migrated cards move from native to parsed support without another format
change.

IR v32 adds public typed continuation actions for replacement-time entry
decisions that designate a basic land type or an opponent. Both actions are
zero-operand replacement rules, own bounded candidate-selection and player-
decision capabilities, and suspend through typed continuation slots. Catalog
section 116 and ruleset and manifest sections 100 encode the new action tags
and capabilities. This compatibility foundation is isolated from the entry-
decision natives that consume it.

The IR v32 consumer migration removes declarative entry-decision natives 194
and 201. Phantasmal Terrain and Black Vise compile to the typed replacement
actions, and entry metadata decoding recognizes only their canonical action
shapes instead of native IDs. Both cards move from native to parsed support
without another format change.

IR v33 adds three public typed continuation actions for policy-driven copying:
an optional entry copy with permanent-type, additive-type, color-copy, and
retained-companion operands; a target spell copy with explicit color-
replacement and target-rechoice operands; and an optional become-a-copy action
with color-copy and source-ability-retention operands. Catalog section 117 and
ruleset and manifest sections 101 encode the new action tags and capabilities.
This compatibility foundation is isolated from the copy natives and engine
native-ID inspections that consume it.

The IR v33 consumer migration removes copy natives 197, 198, and 199. Entry
metadata, optional-resolution classification, retained companion discovery,
spell-copy resolution, and permanent recopy now consume the typed action kinds
and their explicit policies instead of inspecting native IDs. Clone, Copy
Artifact, Fork, and Vesuvan Doppelganger move to parsed support without another
format change. Runtime copy effects preserve color replacement, target
rechoice, and source-ability retention as reusable operands rather than card
branches.

IR v34 adds a public typed continuation action for countering a target stack
object unless its controller pays a generic mana amount. Independent boolean
operands specify whether an unpaid choice taps that player's lands with mana
abilities and whether it empties that player's mana pool, so the action models
the reusable rules procedure rather than one card. Catalog section 118 and
ruleset and manifest sections 102 encode the action tag, payment and decision
capabilities, policy operands, and continuation contract. This compatibility
foundation is isolated from the native counter-payment migration that consumes
it.

The IR v34 consumer migration removes counter-payment native 220. Counter
clauses now compile from a generic amount plus explicit unpaid policies, and
the payment continuation reconstructs that typed action through the ordinary
evaluator rather than inspecting a native ID. The same grammar accepts an
ordinary fixed generic payment with both side-effect policies disabled, while
Power Sink enables land tapping and mana-pool emptying and moves to parsed
support without another format change.

IR v35 adds two public typed actions that independently tap lands controlled
by a targeted player and empty a targeted player's mana pool. The land action
has an explicit mana-ability-only policy so the same rule-level operation can
represent both unrestricted land sweeps and narrower mana-land sweeps without
encoding a card identity. Catalog section 119 and ruleset and manifest sections
103 encode the two action tags and their bounded public contracts. This
compatibility foundation is isolated from the Mana Short native migration that
will compose both actions.

The IR v35 consumer migration removes Mana Short native 173. Oracle and local
compliance input now describe a generic target-player mana policy, which
expands into independent land-tap and mana-pool `EffectSpec` fragments and then
the two typed actions. The evaluator and resolution planner no longer inspect
the native ID, and the shared land helper takes an explicit mana-ability-only
policy so Power Sink's unpaid procedure and Mana Short use the same bounded
engine operation. Mana Short moves from native to parsed support without
another format change.

IR v36 adds two public typed combat-assignment actions. One removes and
optionally reassigns a targeted defending blocker through a bounded public
continuation; the other applies the rule-level permission and requirement for
a targeted creature to block every attacker it can. Catalog section 120 and
ruleset and manifest sections 104 encode their action tags, target operands,
visibility, continuation, and capability contracts. This compatibility
foundation is isolated from combat natives 143 and 144 and the engine native-ID
checks that will consume it.

The IR v36 consumer migration removes combat natives 143 and 144. The shared
combat-assignment compiler now emits target validation followed by the typed
blocker-reassignment or force-block action, and the evaluator dispatches both
by `ActionKind`. False Orders' resumable context also discovers the typed
action rather than a native ID; both cards move to parsed support without a
further format change.

IR v37 corrects the remaining scheduling operand overload: `ScheduleProgram`
now consumes a typed schedule boundary rather than a continuous-effect
duration. The first boundary values represent the beginning of the next end of
combat step and the beginning of the next end step; both use the generic
boundary-occurrence and delayed-trigger registry. Catalog section 121 and
ruleset section 105 encode the new value type, constant operation, and action
contract. Manifest section 104 is unchanged because its schema and capability
vocabulary do not change. Existing end-of-combat linked programs recompile to
the explicit boundary, while the next-end-step value is isolated from the
native migration that will consume it.

The IR v37 consumer migration removes delayed-keyword native 165. A generic
multi-effect lowering captures the targeted object once, creates an
until-end-of-turn keyword contribution, and schedules its linked typed destroy
program for the beginning of the next end step. The contribution carries its
keyword as a compiled rules operand, so only the object capture crosses the
schedule boundary. Stone Giant moves from native to parsed support without a
further format change, and the dedicated evaluator effect, reserved delayed
program, and runtime helpers are removed.
All 24 characterized command traces remain unchanged. State hashes record the
smaller native registry and recompiled catalog identity; Cockatrice's event
chain also records the shifted scheduled-program identity, while the other 23
event chains remain unchanged.

IR v38 adds a typed state query for the number of times an explicit ability of
an explicit source object has been activated during the current turn. The
query consumes `Object` and `Ability` values and returns an integer under the
existing state-query capability; it does not infer either operand from the
resolving card. Catalog section 122 encodes the new query tag. Ruleset and
manifest sections remain unchanged because their schema and capability
vocabulary do not change. The generic activation tracker now owns the runtime
count, and this compatibility foundation remains isolated from the Dragon
Whelp native migration that will consume it.

All 24 characterized command traces and event chains remain unchanged. State
hashes record only the IR-version and recompiled-catalog identity change.

IR v39 adds a typed action for creating a repeatable life-paid mana permission.
The action names the player receiving the permission, positive life cost,
mana kind, positive mana amount, and duration explicitly; it does not infer
those policies from a card or native operation. Catalog section 123, ruleset
section 106, and manifest section 105 encode the action tag, contract, and
capability hash. This compatibility foundation is isolated from the native
permission migration that will consume it.

The IR v38 consumer migration removes delayed-sacrifice native 171. Oracle and
compliance-local input now converge on a generic `ActivatedEffects` source node
containing an ordered source pump and an activation-count condition. Shared
lowering creates the temporary continuous effect, queries the explicit source
and ability, compares the count with the compiled threshold, and conditionally
schedules a linked typed `SacrificeObject` action at the beginning of the next
end step. Only the source object crosses the schedule boundary; constant
power/toughness operands remain in the contribution program. The card-shaped
AST and effect variants, native descriptor and evaluator effect, reserved
delayed program, rule tag, and dedicated engine module are removed. Dragon
Whelp moves to parsed support, leaving Unlimited at 268 parsed and 24 native
cards without another format-version change.

All 24 characterized command traces remain unchanged. Dragon Whelp's event
chain records the typed schedule and sacrifice path, Cockatrice's records the
shifted linked-program identity, and the other event chains remain unchanged.
State hashes record the smaller native registry and recompiled catalog
identity.

The IR v39 consumer migration removes life-paid-mana native 221 and the now
empty mana native registry. Oracle and concise compliance-local input converge
on one parameterized permission spec, which lowers the explicit player, life
cost, mana kind, mana amount, and duration into the typed action. The runtime
stores those policies in the existing query-effect controller, duration, and
typed captures; payment and action projections read the stored operands rather
than restoring Channel-specific defaults. This changes no persisted shape or
format version. Channel moves to parsed support, leaving Unlimited at 269
parsed and 23 native cards.

All 24 characterized command traces remain unchanged. Channel's event chain
records the typed permission operands, while the other 23 event chains remain
unchanged. State hashes record the smaller native registry and recompiled
catalog identity.

IR v40 adds a typed boolean state query for whether an explicit object attacked
during the current turn. The query consumes an `Object` value, treats a
last-known reference as not currently eligible, and returns `Bool` under the
existing state-query capability. Catalog section 124 encodes the new query
tag; ruleset and manifest sections are unchanged. This compatibility
foundation is isolated from the delayed-destruction migrations that will
consume it.

The IR v40 consumer migration removes conditional delayed-destruction native
187. Oracle and concise compliance-local input now converge on a generic
`SpellEffects` source node containing an ordered current-target-power pump,
keyword grant, and conditional next-end-step destruction. One typed
`CreateContinuousEffect` action can materialize every contribution attached to
the ability, so the pump and trample layers no longer require separate runtime
dispatch. The linked program queries the captured object's attack history and
conditionally applies the ordinary destroy action. Berserk's card-shaped AST,
effect, evaluator result, engine module, reserved program, and rule tag are
removed without another format-version change. Berserk moves to parsed
support, leaving Unlimited at 270 parsed and 22 native cards.

All 24 characterized command traces remain unchanged. Berserk's event chain
records the typed continuous effects and catalog-backed schedule; Cockatrice
and Dragon Whelp record shifted linked-program identities. The other 21 event
chains remain unchanged, and state hashes record the smaller native registry
and recompiled catalog identity.

IR v41 adds the shared attack-requirement foundation. A typed action now
creates an explicit player-or-object “attack if able” requirement for an
explicit duration. New typed queries expose the active player and whether an
object has remained under one player's control since the turn began, while a
bounded selector filters an existing object set by current controller. These
operations describe rules concepts independently of Siren's Call or Nettling
Imp and reserve no card-specific runtime path. Catalog section 125, ruleset
section 107, and manifest section 106 encode the new tags, contract, and
capability hash. Consumer migration remains separate from this compatibility
foundation.

The first IR v41 consumer migration removes targeted attack-requirement native
164. Nettling Imp now lowers to an ordinary activated-effects composition: a
validated target receives a typed until-end-of-turn attack requirement, the
same locked object is scheduled at the next end step, and the linked program
uses the existing attack-history query to destroy it only when it did not
attack. The card-shaped AST, effect, evaluator result, reserved program and
rule tags, special delayed-trigger registration, and compliance-local
`attack_or_destroy` phrase are removed without another format-version change.
The four foundation cases now instantiate the canonical card instead of
restating its implementation. Nettling Imp moves to parsed support, leaving
Unlimited at 271 parsed and 21 native cards. All 24 characterization command
and event traces remain unchanged; state hashes record the smaller native
registry and recompiled catalog identity.

IR v42 adds bounded subtype values to the general selection vocabulary. A
verified program can create a nonempty bounded subtype constant and filter an
existing object set either for or against that subtype. The runtime resolves
the semantic name through the cardpack subtype registry and evaluates current
characteristics; the selector is neither targeting nor tied to one card.
Catalog section 126 encodes the new value, operation, and selector tags.
Ruleset and manifest sections are unchanged.

The IR v42 consumer migration removes mass attack native 139. Oracle input now
lowers to an ordered `SpellEffects` composition: the active player receives the
typed until-end-of-turn attack requirement, and a linked catalog program is
scheduled for the next end step. That program selects battlefield creatures by
current type and controller, excludes Walls through the typed subtype filter,
checks continuous control and attack history for each bounded object, and emits
ordinary typed destruction. The card-shaped AST and effect, native descriptor
and evaluator effect, dedicated attack requirement and delayed-program tags,
special schedule registration and resolver, and compliance-local composite
phrase are removed without another format-version change. The four foundation
cases now instantiate the canonical card instead of restating its
implementation. Siren's Call moves to parsed support, leaving Unlimited at 272
parsed and 20 native cards.

All 24 characterization command traces remain unchanged. Siren's Call records
the typed schedule and destruction path; Berserk, Cockatrice, and Dragon Whelp
record shifted linked-program identities, while the other 20 event chains
remain unchanged. State hashes record the smaller native registry and
recompiled catalog identity.

IR v43 adds bounded selection of the top objects in an explicit ordered region.
The selector takes a typed region and count, rejects counts beyond its declared
work bound, and returns existing objects from top to bottom without exposing
them to a player decision. Catalog section 127 encodes the selector tag and
operands. Ruleset and manifest sections are unchanged. This compatibility
foundation is isolated from the ordered-zone native migrations that consume
it. All 24 characterization command and event traces remain unchanged; state
hashes record the recompiled IR v43 catalog identity.

IR v44 adds an explicit bounded simultaneous block for typed zone-move
proposals. The block may compose the existing pure data, selection, branch, and
finite-iteration operations, but rejects other externally visible effects and
emits its resulting moves as one zone-change batch. This keeps sequential
zone-move programs ordered while allowing rules that explicitly move several
objects simultaneously to say so without a card-shaped action. Catalog section
128 encodes the block tag, bound, and nested operations. Ruleset and manifest
sections are unchanged. This compatibility foundation is isolated from its
first ordered-zone native consumer. All 24 characterization command and event
traces remain unchanged; state hashes record the recompiled IR v44 catalog
identity.

The IR v43 and v44 foundations now replace the each-player top-library ante
native. The compiler selects participating players in turn order, resolves
each owned library, selects up to its top object, and proposes all resulting
moves to the shared ante region in one explicit simultaneous block. Native 137,
its evaluator effect and dedicated resolver, and the compliance-only composite
phrase are removed without another format-version change. The foundation case
now instantiates the canonical card instead of restating its implementation.
Demonic Attorney moves to parsed support, leaving Unlimited at 273 parsed and
19 native cards.

IR v45 adds a singular `DiscardHand` core action with an explicit player
operand. It preserves the existing plural `DiscardHands` action as the
simultaneous multi-player operation used by Wheel-style effects, while letting
ordinary "discard your hand" and "target player discards their hand" clauses
compose a controller or target directly. Catalog section 129 encodes the new
action tag, ruleset section 108 publishes its capability, and manifest section
107 commits to the changed capability hash. This compatibility foundation is
isolated from Contract from Below, its first consumer.

Contract from Below now composes the IR v45 singular discard action, explicit
controller library and shared ante regions, bounded top-card selection, an
ordinary zone-move proposal, and a draw proposal. Native 136, its evaluator
effect and dedicated resolver, and the compliance-only composite phrase are
removed without another format-version change. The foundation case now
instantiates the canonical card instead of restating its implementation.
Contract from Below moves to parsed support, leaving Unlimited at 274 parsed
and 18 native cards.

IR v46 adds a `ChangeObjectOwner` core action with explicit target and player
operands. Its runtime planner emits the existing per-component ownership
events through one shared helper; ante-prize ownership and the retained
Darkpact native now use that same helper instead of duplicating component
mutation logic. Catalog section 130 encodes the new action tag, ruleset section
109 publishes its capability, and manifest section 108 commits to the changed
capability hash. This compatibility foundation is isolated from Darkpact, its
first typed-program consumer.

Darkpact now validates its ordinary ante-card target, applies the IR v46
ownership action, selects up to the top object of its controller's library,
and proposes the exchange in one IR v44 simultaneous zone-move block. Native
138, its evaluator effect and dedicated resolver, and the compliance-only
composite phrase are removed without another format-version change. The three
foundation cases now instantiate the canonical card instead of restating its
implementation. Darkpact moves to parsed support, leaving Unlimited at 275
parsed and 17 native cards.

IR v47 completes the existing typed `LegalTargets` selector by materializing
the current ability's selected targets that remain legal at resolution. The
result is a bounded `TargetSet` that programs can count and iterate directly;
target-set size is a pure runtime-value query and does not claim a state-query
capability. Catalog section 131 encodes the new query tag while the existing
target-set value, selector, and loop encodings remain stable. Ruleset and
manifest sections are unchanged. This compatibility foundation is isolated
from Fireball, its first consumer.

Fireball now selects the current ability's legal targets as a typed set,
counts that set, divides chosen X by the count with explicit floor rounding,
and proposes the resulting damage through a bounded target iteration. The
zero-target branch skips division. Native 145, its evaluator effect and
dedicated resolution module are removed without another format-version
change. Fireball moves to parsed support, leaving Unlimited at 276 parsed and
16 native cards.

IR v48 adds a typed optional source-counter removal and life-gain action. The
contract names the deciding player, counter kind, bounded removal count, and
life amount; it owns its player-decision continuation and candidate check
without embedding a card identity. Catalog section 132 encodes the action,
ruleset section 110 publishes its capability, and manifest section 109 commits
to the changed capability hash. This compatibility foundation is isolated from
Living Artifact, its first consumer.

Living Artifact now compiles its upkeep choice to the IR v48 typed action,
including the deciding player, vitality-counter kind, one-counter removal, and
one-life result. Native 191 and its evaluator adapter are removed without
another format-version change. Living Artifact moves to parsed support,
leaving Unlimited at 277 parsed and 15 native cards.

IR v49 activates the catalog's existing trigger-condition program slot and
adds two reusable rules primitives: a source-relative count of ordered objects
above a live object filtered by card type, and a resumable optional object move
with explicit decider, object, destination, and controller operands. Condition
programs are verified separately, published alongside their resolution
programs, checked both when a trigger is created and when it resolves, and do
not rely on a native-operation identity. Catalog section 133 encodes the query
and action, ruleset section 111 publishes their capabilities, and manifest
section 110 commits to the new ruleset hash. Nether Shadow publishes the first
typed condition. Its consumer increment now resolves through the same typed
optional object-move action, removes native 237 and the duplicate native-only
ordered-graveyard condition adapter, and leaves Unlimited at 278 parsed and 14
native cards.

IR v50 adds bounded nontoken filtering over an existing object set and a typed
choose-and-sacrifice-or-lose action with explicit player, candidates, and
count. Lich composes those operations for its loss replacement, removing
native 232 and the card-named runtime resolver. Unlimited moves to 279 parsed
and 13 native cards.

IR v51 adds a typed duration-bearing replacement that marks an explicit target
creature so a battlefield-to-graveyard move is replaced by exile and
regeneration cannot replace its destruction. Disintegrate composes that action
with an ordinary chosen-X damage proposal, removing native 208 and the
card-named runtime module. Its Oracle clause now lowers to ordered generic
effect nodes, and the three foundation cases use the canonical card instead of
a compliance-only composite operation. Unlimited moves to 280 parsed and 12
native cards.

Drain Life now reaches that same compositional source path: its Oracle clause
lowers to ordered damage and damage-derived life-gain effects, and the
compliance-only `bounded_damage_life_gain` phrase is removed. Native ID 224 is
now the rule-named damage-domain extension
`NATIVE_DAMAGE_AND_GAIN_LIFE_BOUNDED_BY_RECIPIENT`, rather than a card-named
procedure. Its reviewed exception record documents the remaining IR gap:
resolved damage proposals cannot yet return their post-prevention amount to a
later operation. The extension can be retired when proposal results become
typed IR values. The four foundation cases now use canonical Drain Life and
retain only the setup needed for mana restriction, prevention, and recipient
bound behavior.

IR v52 now provides the missing reusable dataflow foundation: a damage
proposal may publish a typed result, and a later typed action may consume that
post-prevention amount with the damaged recipient's pre-damage bound. The
evaluator links the two effects by an opaque result register instead of
encoding a card identity. Variable-mana restrictions are also explicit ability
metadata, so payment code no longer discovers the actual-black-X rule by
inspecting a native operation. Catalog section 136 encodes the new operation,
value, action, and ability metadata; ruleset section 114 publishes the action;
and manifest section 113 commits to the new capability hash. This compatibility
foundation remains isolated from the native 224 consumer migration, leaving
Unlimited at 280 parsed and 12 native cards until that next increment.

The IR v52 consumer migration now removes native 224. Drain Life compiles its
ordered effects to a result-bearing damage proposal followed by the typed
bounded life-gain action. Resolution dispatch validates the shared result and
target identities before entering the generic damage-result resolver; the
native evaluator effect, damage registry, operation descriptor, and exception
record are removed. Unlimited moves to 281 parsed and 11 native cards, and the
reviewed native-extension exception file is empty.

IR v53 adds a pure object-in-region query and a typed optional single-object
destruction action. The action takes an explicit deciding player, bounded
candidate set, and regeneration policy, and owns one public typed
continuation. Catalog section 137 encodes the query and action, ruleset section
115 publishes the action capability, and manifest section 114 commits to the
new capability hash. This compatibility foundation is isolated from the Chaos
Orb migration that will compose source presence, battlefield selection,
optional destruction, and ordinary source destruction before removing native
196.

The IR v53 consumer migration now removes native 196. Chaos Orb lowers its
Oracle clause to two conditional generic effects guarded by the same
object-in-battlefield query: the typed optional destruction action over the
battlefield set, followed by ordinary source destruction. The engine discovers
the continuation from the action kind rather than a native or card identity;
declining, choosing the source itself, and a source that leaves before
resolution remain deterministic. The three foundation cases now use canonical
Chaos Orb with concise mana setup, and the compliance-only composite activated
operation is removed. Unlimited moves to 282 parsed and 10 native cards.

IR v54 adds a typed attached-object move with explicit source, destination,
and controller operands. The action preserves the source attachment across the
object's zone-change successor without naming an Aura, card, or destination.
Catalog section 138 encodes the action, ruleset section 116 publishes its
capability, and manifest section 115 commits to the new capability hash. This
compatibility foundation is isolated from the Animate Dead migration that will
remove native 234 and the card-shaped linked-reanimation dispatch.

The IR v54 consumer migration now removes native 234. Animate Dead's two
zone-change triggers compile through the generic triggered-effects shape: one
applies the typed attached-object move and the other binds the attached object
to the existing typed sacrifice action. Runtime dispatch follows the emitted
action rather than a native or card identity, and the generic zone-move planner
owns battlefield entry handling. The card-shaped compiler variants and linked-
reanimation resolver are removed. Unlimited moves to 283 parsed and 9 native
cards; characterization retains every command and event hash, with only the
catalog/ruleset-dependent state hashes changing for IR v54.

IR v55 adds a typed public action for a player to optionally attach an explicit
object to one object from a bounded candidate set. The action carries the
deciding player, attachment source, and candidates directly, and owns one typed
continuation without naming an Aura or trigger. Catalog section 139 encodes the
action, ruleset section 117 publishes its capability, and manifest section 116
commits to the new capability hash. This compatibility foundation remains
isolated from the Kudzu consumer migration, leaving Unlimited at 283 parsed and
9 native cards until that next increment.

The IR v55 consumer migration now removes native 236. Kudzu's tap trigger
compiles as generic triggered effects: ordinary destruction of the captured
attached object followed by the typed optional-attachment action over a bounded
battlefield land set. The permanent-tap collector captures its attached subject
from trigger metadata, and resolution discovers the typed action recursively
instead of inspecting a native ID. The card-shaped AST/effect variants and the
specialized attachment module name are removed. Unlimited moves to 284 parsed
and 8 native cards; all 24 characterization command traces and event chains are
unchanged, while their state hashes advance only with IR v55 and its published
catalog/ruleset.

IR v56 adds reusable sorcery activation timing and a controller-private action
for optionally casting a creature card face down from a bounded candidate set.
The action carries the deciding player and work bound explicitly; the
activation's paid X remains the eligibility context for the alternative cast.
Catalog section 140 encodes both additions, ruleset section 118 publishes the
action capability, and manifest section 117 commits to the capability hash.

The IR v56 consumer migration now removes native 243. Illusionary Mask parses
as the ordinary `ActivatedEffects` shape, and its resolution applies the typed
face-down-cast action. Activation legality uses generic sorcery timing instead
of inspecting a native ID; decision recovery discovers the action and its
bound recursively from the verified program. The card-shaped AST, native
descriptor, and native evaluator branch are removed. Unlimited moves to 285
parsed and 7 native cards; all 24 characterization command traces and event
chains are unchanged, while state hashes advance with IR v56, its catalog and
ruleset, and the smaller native registry.

IR v57 adds a typed resource-equalization action over an explicit bounded
player set. The action owns the ordered land, hand, and creature choices and
their public typed continuation without naming Balance or relying on a native
marker. Catalog section 141 encodes the action, ruleset section 119 publishes
its capability, and manifest section 118 commits to the capability hash.

The IR v57 consumer migration now removes native 250. Balance parses as the
ordinary `SpellEffects` shape, selects participating players in turn order,
and applies the typed equalization action. Resolution discovers the action and
its bounds recursively from the verified program; the card-shaped AST, native
descriptor, and native evaluator branch are removed. Unlimited moves to 286
parsed and 6 native cards. The APNAP and discard-replacement cases retain every
command and event hash, while state hashes advance with IR v57, its catalog and
ruleset, and the smaller native registry.

IR v58 adds a typed bounded action for forcing a target player's land mana
abilities and transferring the resulting mana pool. The action carries the
target and maximum eligible-land work explicitly and owns one rules-authority
typed continuation. Catalog section 142 encodes the action, ruleset section
120 publishes its capability, and manifest section 119 commits to the
capability hash. This compatibility foundation is isolated from the Drain
Power consumer migration.

The IR v58 consumer migration now removes native 223. Drain Power parses as
the ordinary `SpellEffects` shape, targets a player, and applies the typed
forced-mana-transfer action. Resolution discovers both the action and its
eligible-land bound recursively from the verified program; the card-shaped
AST, native descriptor, and native evaluator branch are removed. Unlimited
moves to 287 parsed and 5 native cards. The characterization command traces
and event chains remain unchanged, while state hashes advance with IR v58,
its catalog and ruleset, and the smaller native registry.

IR v59 adds typed actions for marking a land with a counter-backed basic land
type and for creating persistent cleanup of the source's marked-land history.
The actions carry the target, counter kind, and basic land type explicitly and
use public or rules-authority non-suspending contracts according to their
observable effects. Catalog section 143 encodes action tags 58 and 59,
ruleset section 121 publishes both capabilities, and manifest section 120
commits to their capability hashes. This compatibility foundation is isolated
from the Cyclopean Tomb consumer migration.

The IR v59 consumer migration now removes native operations 152 and 153.
Cyclopean Tomb's activation and source-death trigger parse as ordinary
`ActivatedEffects` and `TriggeredEffects`, and the concise compliance grammar
lowers to those same generic shapes. The card-shaped AST variants, two native
domain registries, and both native evaluator branches are removed. Unlimited
moves to 288 parsed and 4 native cards. The marked-land characterization keeps
its command and event hashes unchanged, while state hashes advance with the
smaller native registry.

IR v60 combines the final parallel lanes' reserved action ranges in one
compatibility boundary. Tag 60 carries a bounded target set into generic
destruction-count mass damage; tags 64 through 66 cover defender partitioning,
random-pile block-declaration replacement, and constrained controlled play.
Catalog section 144 encodes their operands and bounds, ruleset section 122
publishes the capabilities, and manifest section 121 commits to the combined
capability hash. Camouflage, Raging River, and Word of Command now consume the
independent-lane actions and remove natives 240, 239, and 241, moving Unlimited
to 291 parsed and 1 native card. Volcanic Eruption remains the isolated
consumer for the destruction-count action.

The IR v60 Volcanic Eruption migration composes an ordinary Mountain target
group with the typed destruction-count action and removes native 222. The
action carries only the resolution-legal target set and its explicit bound;
the rule-shaped runtime destroys those targets, counts the resulting graveyard
moves, and damages creatures and players from that count. The card-shaped AST,
effect, native-program helpers, native registry module, evaluator branch, and
card-named production runtime are removed. Unlimited now has 292 parsed cards
and no native cards. All characterization command and event hashes remain
unchanged; state hashes advance with the empty native registry and compiled
catalog identity.

The closeout renames the last card-shaped production module to the generic
target-player mana family and teaches the inventory to distinguish the rules
term “sacrifice” from the card of that name. The refreshed baseline contains
zero native operations, runtime card debt, card-shaped compiler modules,
card-shaped compiler variants, and card-shaped compiler metadata keys.

The IR v25 restriction now replaces unblocked-combat-damage redirection native
127. The compiler emits the rule-level restriction, and the combat engine
discovers redirecting permanents through the shared static-restriction decoder.
The legacy `StaticOperation` shape and native descriptor are removed without
another format change, moving Veteran Bodyguard from native to parsed support.

For every retained native extension, add an exception record containing:

- semantic operation name and Comprehensive Rules ownership;
- every current and expected caller;
- why bounded typed IR cannot express it;
- input, output, visibility, continuation, and persisted-state schemas;
- deterministic resource bounds;
- foundation and production-path conformance cases; and
- the condition under which the extension can return to IR.

Acceptance:

- no engine path asks whether an ability definition contains a particular
  card-native ID;
- no retained native extension is named after a card or contains a complete
  card resolution when reusable suboperations exist;
- the exception file is empty or contains only reviewed rule-level extensions;
  and
- the 292-card cardpack retains full coverage.

### C6. Simplify compliance authoring and ownership

Progress: complete. Suite policy owns routine final checkpoint and replay
checks; explicit persistence remains in 20 uniquely tagged foundation cases.
Language/profile 2 removed unused transport directives and language/profile 3
unified combat actions. Concise fixture operations remain available, while
their implementation lowers to generic typed fragments rather than card-shaped
compiler variants. Across the original 760-case corpus, median/p90 semantic
lines fell from 30/43 to 28/41, median/p90 authored actions fell from 4/10 to
2/8, and total authored actions fell from 3,621 to 2,433. See the
[compliance authoring cleanup](compliance-authoring-cleanup.md).

Preserve the direct fact grammar and concise mana setup. Simplify the source
language and corpus in this order:

1. remove the unused `disconnect` and `resend` directives, reserving their
   schema tags;
2. move routine replay and checkpoint modes to runner/suite policy so fixtures
   do not spell them as game actions;
3. retain explicit persistence coverage only in the small foundation suite
   whose subject is suspension, restore, reconnect, or replay;
4. consolidate duplicate action forms such as shortcut and explicit combat
   declarations into one canonical form with optional typed details;
5. replace card-composite local ability phrases with the same orthogonal
   `AbilitySpec` fragments used by the Oracle compiler; and
6. remove duplicated semantic edge matrices from set cases after the owning
   foundation cases cover them.

Test ownership after migration:

| Layer | Owns |
|---|---|
| Compiler unit tests | Oracle phrase recognition and exact `AbilitySpec` lowering |
| Rules/engine tests | primitive invariants, reducers, bounds, ordering, and failure cases |
| Foundation compliance | the smallest portable public behavior and important interactions for one rule concept |
| Set compliance | concise proof that the canonical card composes the already-tested concepts |
| Persistence/replay integration | checkpoint, restore, replay, projection, and version migration |

A set case should not repeat a full mechanism edge suite or assert internal
events. It uses canonical cards, minimal opposing objects, concise mana when
incidental, production actions, and only the final facts needed to witness the
card's composition.

Run a representative migration pilot before freezing a revised grammar. The
pilot includes simple spells, activation/payment, combat, delayed effects,
replacement choices, hidden information, and multi-player/APNAP behavior. Set
line and action-count budgets from that evidence rather than making cases
shorter by hiding relevant state.

Acceptance:

- no set case contains explicit `checkpoint` or `assert_replay` directives;
- runner directives appear only in persistence-owned foundation/integration
  cases;
- there are no unused accepted directives or card-named local operations;
- each generic interaction matrix has one owning layer;
- median and 90th-percentile semantic lines and authored actions fall from the
  recorded baseline without reducing asserted behavior; and
- every migrated case still crosses production commands, decisions, and the
  direct typed-fact observation boundary.

### C7. Prove 10,000-card capacity and parallel onboarding

The 2026-12-15 [release gate](../scripts/check-cardpack-capacity.sh)
builds 10,000 distinct definitions across 20 supported semantic families.
It parses every source with the bundled Oracle Grammar and checks 100,000
indexed lookups. The [capacity policy](../policy/cardpack-capacity.json)
retains the 8 MiB pack limit. Cardpack v106 stores equal syntax and mechanic
sets once, reducing the fixture from 8,418,168 to 8,239,668 bytes with the
same catalog hash.

Two release runs with Oracle Grammar 0.22.3 measured the following costs.
Stage times use thread CPU. RSS is sampled after the lookup stage.

| Measure | First run | Second run | Limit |
| --- | ---: | ---: | ---: |
| Live source compilation | 87.077 s | 88.655 s | 110 s |
| Independent card evidence | 1.652 s | 1.606 s | 2.1 s |
| Process RSS | 638,828 KiB | 638,588 KiB | 768 MiB |

The previous matcher budgets allowed 2 s for compilation, 1.5 s for
evidence and 256 MiB for the process. A separate cold-load probe grew
from 23,192 to 424,388 KiB before the first card. The new limits include
grammar loading and attribution. Link, codec, validation and lookup
budgets are unchanged. Use these limits to detect growth while measuring
compiler and runtime performance separately.

Derived indexes removed the three runtime catalog scans found by the audit.
A four-branch drill added 100 worker-owned cards, produced the same tree in
either merge order and performed one publication refresh.

Add a deterministic capacity fixture containing at least 10,000 definitions
and representative abilities, references, tokens, and registries. Measure
compile, link, encode, decode, validation, memory, and selected-definition
lookup separately. Establish checked budgets from repeated warm and cold
measurements after the first baseline; do not hide compile cost in a runtime
startup metric.

Instrument representative matches to assert that normal actions do not scan
the full card catalog or every extension. Keep the architecture specification's
complete-scan verification mode for indexes, but run it only in verification.

Perform a parallel-onboarding drill: four independent branches add at least
100 definition-only cards using existing semantics. Their union must assemble
deterministically, merge without hand-resolving a shared content/version file,
and require one integration publication refresh.

Acceptance:

- 10,000 definitions compile, link, encode, decode, and validate
  deterministically within the measured budgets;
- the same inputs in different filesystem orders produce identical hashes and
  bytes;
- representative match actions perform zero full-catalog scans;
- the parallel drill merges cleanly; and
- the drill changes no engine, compiler model, codec, schema, or format version.

## Delivery and verification cadence

Keep cleanup commits narrower than the old card increments. A typical commit
owns one registry move, one lifecycle family, one IR action family, one compiler
grammar family, or one compliance migration family.

For every increment:

1. record the before inventory and characterization tests;
2. make the smallest structural change;
3. run formatting plus the directly affected crate/unit tests and exact
   compliance cases;
4. run the architecture inventory/check and deterministic artifact check;
5. run the lightweight production-path gate appropriate to the changed paths;
6. commit and push the passing increment; and
7. monitor CI asynchronously while starting the next independent increment.

Run `scripts/verify.sh` at every C0-C7 phase boundary, before publishing a
generated batch, and for any persisted/public schema, dependency, toolchain,
WASM, or repository-gate change. Do not combine unrelated fixes merely to wait
for a large gate. A CI failure stops the next push at its nearest safe boundary
and is fixed on top of the failed increment.

Parallel workers begin after C1 establishes independent ownership. A shared
semantic primitive lands and is rebased by dependent lanes before those lanes
add cards. Workers do not independently add competing variants or numeric tags
for the same rule concept.

For the final native-retirement split, the primary lane owns Drain Power,
Cyclopean Tomb, and Volcanic Eruption and reserves action tags 57 through 63.
The independent lane owns Camouflage, Raging River, and Word of Command and
reserves action tags 64 through 70. The combat-partition pair remains in one
lane so the workers do not concurrently edit its compiler or runtime family.

## Completion criteria

This cleanup is complete when:

1. an ordinary known-semantics card changes only independent content/evidence
   shards, compiler recognition data when needed, and focused compliance cases;
2. runtime types, modules, dispatch, and persisted tags contain no card or
   worker-lane identities;
3. `turn.rs` and trigger collection use one typed lifecycle/schedule path;
4. the native registry contains only documented reusable rule extensions and
   all ordinary actions execute as typed IR;
5. content additions do not advance artifact, state, event, hash, public wire,
   or compliance versions;
6. aggregate publication outputs are deterministic batch products rather than
   worker-owned edits;
7. compliance set cases are concise composition proofs, replay/persistence is
   owned by its integration layer, and concise mana remains available;
8. all 760 current behavioral cases and the production replay corpus pass;
9. the 10,000-definition capacity and zero-runtime-catalog-scan gates pass; and
10. the four-worker onboarding drill merges without shared-file repair.

## Non-goals

- Do not reinterpret Oracle text at match runtime.
- Do not replace typed operations with string commands, dynamic callbacks, or
  unbounded scripts.
- Do not preserve current public or persisted bytes by silently accepting two
  meanings for one version.
- Do not rewrite every native path in one commit.
- Do not remove concise fixture mana or make unrelated payment setup explicit.
- Do not weaken compliance assertions to reduce line counts.
- Do not mix behavior fixes discovered during characterization into structural
  migrations; land them as separately specified rules fixes.
