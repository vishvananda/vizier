# Oracle lowering reset

Status: active

Owner direction, 2026-12-11: rebuild Oracle lowering so that each AST node
type lowers once and emits verified effect IR directly. Treat the work as a
reset of the lowering system and build the target design.

- Catalog, program, state and event hashes may change.
- Pre-reset IR versions, cardpacks, checkpoints, replays and recipient
  exports get no migration, upcaster or retained evaluator.
- Each lowering packet keeps its engine path optimized. It removes the
  duplicate representation it replaces and proves that its work scales
  linearly, in the same change.
- Lowering and card verification are two passes. The reset makes cards
  compile. A card enters the verified pack only in the
  [second pass](#second-pass-card-verification), after its AST is checked
  and it has card-specific compliance coverage.

This page is the plan and the contract. The
[lowering tracker](oracle-lowering-backlog.md) records progress and keeps
the capability records of the matcher pipeline as acceptance inventory.
`MUST`, `MUST NOT`, `SHOULD` and `MAY` are normative.

## Why

The numbers below come from the schema 240 audit and report of 2026-12-07
at `b3f856897e`: 39,245 cards, 11,367 admitted catalogs, 27,878 refusals.

Missing forms are not what blocks most cards.

- The inventory lists 4,193 forms. 1,696 have an admitted witness, 1,988
  occur only on refused cards and 509 do not occur in the corpus.
- Only 50 of 162 `Operation` variants lack an admitted witness. The largest
  is `CreatePerpetualEffect` with 252 cards; the next has 44.
- 21,010 refused cards have a bound first refused ability. In 16,582 of
  them (79%) every form already lowers on some admitted card.
- Those 21,010 abilities are 19,298 distinct ASTs. Only 1,002 are shared
  by two or more cards.
- 20,564 cards receive the same diagnostic, "unsupported Oracle AST
  operands". The audit cannot name the refusing node.

Support is attached to whole abilities, so it does not transfer.

- `compiler_oracle_grammar*` is 288 modules and about 103,000 lines of
  ordered `Option` chains over whole abilities. `ObjectFilter` variants are
  destructured in 194 of those modules and `PlayerRef` in 246.
- The chain emits `EffectSpec`, which has 313 variants. 118 separate
  `lower_effect` functions and 363 compiler modules then build IR by hand.
- The engine vocabulary follows the same shapes: 270 `ActionKind` entries,
  106 `QueryKind`, 64 `SelectorKind` and 48 `ContributionKind`. About
  twenty filter and selector structs encode "which objects".
- `rules_text` decodes typed programs back into canonical text by program
  shape, in about 126,000 lines. Catalog admission requires that decoder
  to cover every program.

A comparison over the 21,012 cards refused for syntax shows what the unit
of support buys. A card is closed when every unit it contains already
occurs on an admitted card. The greedy columns repeatedly add the unit that
is the sole missing unit of the most cards.

| Unit of support | Closed cards | Cards after 100 new units | After 800 |
|---|---:|---:|---:|
| Whole ability frame or whole instruction | 1,173 | 580 | 2,264 |
| Grandparent form, parent form, slot, child form | 7,746 | 1,325 | 3,756 |
| Parent form, slot, child form | 11,271 | 1,492 | 4,439 |

The first row is the granularity of the matcher pipeline. The closed
counts in the other rows are ceilings: an operand that lowers inside one
matcher is not yet a reusable lowering. The last matcher packet admitted
18 cards.

Method, for reproduction: decompose each face AST without presentation
wrappers. A frame is a program ability with its instruction list removed;
an instruction is one element of that list; a static ability contributes
its frame and each change. A node unit is the nearest enclosing enum
variant, the field path below it and the child variant. Compare the units
of each refused card with the union over admitted cards.

## Decisions

1. **One lowering per AST node type.** Operand, instruction and frame
   lowerings compose. No lowering matches a whole ability.
2. **Emit IR directly.** Oracle lowering produces `ProgramIr` and catalog
   definitions. It does not pass through `AbilityAst` or `EffectSpec`.
3. **Behavior is the acceptance contract.** Hash equality with the matcher
   pipeline is not required.
4. **No compatibility with pre-reset formats.** See [reset rules](#reset-rules).
5. **Engine cost and duplication are part of each packet.** See the
   [work and performance contract](#work-and-performance-contract).
6. **Admission is not verification.** A catalog that compiles is admitted.
   Promotion to the verified pack needs card-specific cases and an AST
   check for that card. Use as a foundation witness does not promote a
   card.
7. **Magic has one authoring AST.** A source that is not Oracle text
   builds the Oracle AST. A narrow engine test may build `ProgramIr`, and
   that definition is never published. `AbilityAst`, `AbilitySpec` and
   `EffectSpec` are deleted. See
   [sources other than Oracle text](#sources-other-than-oracle-text).
8. **Planar and Scheme cards are out of scope.** They leave the gap with
   the other excluded layouts. They MAY be added after the reset closes.
9. **Rules text comes from the Oracle AST.** The pack stores a display
   template per ability, made at pack build. The engine does not decode
   programs into text. See [rules text](#rules-text).

## Target pipeline

```text
oracle_ir face AST (pinned schema)
  -> frame lowering      ability kind, announcement, event, cost, limits
  -> body lowering       ordered instructions over typed bindings
  -> operand lowering    one owner per AST type
  -> ProgramIr + catalog definitions
  -> verifier -> linked catalog -> cardpack
```

### One owner per AST type

Each AST enum has exactly one lowering owner in the compiler. Every other
lowering reaches that type through its owner.

| AST type | Typed result |
|---|---|
| `ObjectFilter` | Object predicate tree |
| `ObjectSet`, `EarlierObjects` | Object-set value from a region, binding or predicate |
| `ObjectRef` | Object value from a capture, target, result or relation |
| `PlayerRef`, `PlayerSet` | Player value or player set |
| `Expr`, `Count`, `Comparison`, `GameValue` | Integer or boolean value |
| `Condition` | Boolean value |
| `Duration`, `TurnWindow` | Duration operand |
| `EventSpec`, `ObjectEvent`, `PlayerEvent`, `PairEvent` | Trigger or replacement subscription: event kind, predicates and captures |
| `CostPart` | Cost operand |
| Announcement targets and modes | Target specifications and mode declarations |
| `Change`, `RuleChange` | Continuous contribution or rule effect |
| `Operation` | Instruction emitter |
| `Ability` | Frame |
| `SubType`, `CounterName`, `CardType` and other vocabularies | Registry IDs from one table per vocabulary |

- An owner MUST match its enum exhaustively and name every handled or
  refused variant. It MUST NOT use a wildcard arm. A new grammar variant
  then forces a review when the pin moves.
- An owner accepts a variant for every consumer whose slot admits its
  typed result. A consumer MAY restrict a slot only by result type or by
  a recorded slot restriction.
- An owner MUST NOT inspect its parent, a sibling instruction or another
  ability to decide what a node means. Cross-node facts arrive through
  the binding environment.

### Refusals

Lowering returns a typed refusal that names the AST form, the consumer
slot, the node path and the missing capability. The compiler continues
past a refused ability and reports every refusal on the card. The
diagnostic "unsupported Oracle AST operands" is retired.

If the exported node has the wrong meaning, follow the
[reference bug process](oracle-grammar-cutover.md#report-a-reference-bug).
Keep producer defects separate from missing lowerings. The coordinator
tracks the upstream issue and the local regression test.

### Bindings

Body lowering carries one typed environment: the source, controller and
owner captures, announced targets and modes, variable values, trigger
event captures, instruction results and chosen values. `ObjectRef`,
`PlayerRef` and `Expr` resolve references against it. An instruction
that produces a value binds it once, and later instructions read the same
register. The existing continuation model retains live bindings across a
suspension.

### Frames

Spell, triggered, activated, static, replacement and casting frames each
lower once and accept any body their binding rules permit. A frame
declares which bindings it supplies. A body that reads a binding its
frame lacks is a refusal at the reading node.

### Structured operands

Predicates, value expressions, references and durations are typed operand
trees stored with the program. They are not open-coded as register
sequences. The verifier bounds their work from their structure, the
evaluator selects an index from their conjuncts, and the recipient export
maps a closed vocabulary.

### Sources other than Oracle text

`compile_structured_card`, fixture definitions and the compliance adapter
build the Oracle AST, or supply Oracle text for the pinned grammar to
parse. Both enter node lowering where a printed card does.

A narrow engine or verifier test MAY build `ProgramIr` directly. That
definition passes the verifier and the linker like any other. It proves
nothing about lowering, and it MUST NOT enter a published pack.

Prefer Oracle text, then the Oracle AST. No Magic source adds a form to
`AbilityAst`, `AbilitySpec` or `EffectSpec`. When the last source has
moved, delete `EffectSpec` and the fixture grammar that builds these
types.

`AbilityAst` and `AbilitySpec` live in `vizier-content-text` so that
another game can share them under the
[shared backend](shared-backend-transition.md) decision. Owner decision,
2026-12-11: the reset removes that crate. In vizier, the matcher pipeline
and the program decoder account for nearly all of its use, and both go.
[Phase 3](#3-retire-the-matcher-pipeline) lists the pieces that move. A
game that pins a vizier commit takes over what it still needs when it
moves its pin.

### Sharing with another game

The reset changes where a second game shares Magic's work.

- Lowering adds no `EffectPrimitive` variant, and the
  [effect porting pass](shared-effect-porting.md) stops.
- The [placement rubric](shared-backend-transition.md#placement-rubric)
  still applies. Predicate evaluation, aggregates, batch proposals and the
  subscription index are procedures over the state-access traits. Their
  game-neutral parts belong in `vizier-engine`, with operand types in
  `vizier-rules`. Magic supplies vocabulary rows.
- The Oracle AST is the shared input for a game that accepts Oracle-style
  abilities. Such a game depends on `oracle-ir` and lowers the nodes its
  rules support.
- Operand owners are written for Magic. They keep AST traversal separate
  from Magic vocabulary: an owner reaches a subtype, counter kind, query
  or action through its vocabulary table. The owners for filters,
  references, expressions, conditions and durations can then be made
  generic over a game's vocabulary when a second game needs them.

### Rules text

A visible object shows its effective rules text. The text changes when
the object gains or loses an ability or keyword, becomes a copy, changes
name or is under a text-changing effect. Changes to color, type, power and
toughness are characteristics. The projection carries them outside the
text.

Owner decision, 2026-12-11: effective text comes from the Oracle AST at
pack build. The engine does not decode a program into text, and it does
not raise IR to an AST.

- Every ability an object can have is a catalog definition, and every
  definition lowers from one AST node. That holds for a quoted ability
  that another card grants, a token's ability and a mode. The frame owner
  records the node.
- At pack build, each recorded node becomes a display template: an
  ordered list of the existing `RulesTextToken` values. The tokens come
  from the node's Oracle source text where it has one, and from a verified
  Oracle Grammar print otherwise. A token that spells a color word, a land
  type, a creature type or the card's own name carries its registry ID and
  its inflection, so the formatter can print another value in its place.
- Each ability definition stores its template in its `display` field, so
  catalog selections and merges carry it. The catalog hash excludes the
  field. Mode templates join the field when node lowering emits modes.
- At run time the engine joins the templates of the effective ability and
  keyword IDs, maps the substitutable tokens through the object's ordered
  text-word substitutions and writes the current name. The cost is one
  lookup per ability and one pass over its tokens. The projection, cache,
  wire tokens and provenance of
  [effective rules text](oracle-rerendering.md) do not change.
- The linker checks that the color and type atoms of each template are the
  ones its program reads. Display and behavior then change together under
  a text-changing effect.
- A definition built from IR has no text. It is a test fixture and is
  never published.

This removes the program decoder in `rules_text`, about 126,000 lines in
the runtime content crate. It also removes the rule that a program shape
needs a decoder before its card can be admitted.

The alternative was to raise IR to the Oracle AST and print that AST at
run time. It was rejected for three reasons.

- Raising is the inverse of lowering. It needs a second owner per AST
  type and a canonical choice wherever two ASTs lower to one program. The
  optimizer could then emit only programs that raise.
- The Oracle Grammar printer searches spellings and parses each candidate
  to verify it. That suits a pack build. It does not suit a projection on
  the server or in the browser's rules WASM.
- No rule needs it. A text-changing effect replaces color words, land
  types and creature types (CR 612). Every other change to an object's
  text adds, removes or copies whole abilities.

The decision gives up one property. Text decoded from a program shows what
the engine executes, so a wrong lowering can surface as wrong text. The
[second pass](#second-pass-card-verification) carries that check.

Templates need to know which tokens spell which AST leaf. Oracle Grammar
0.21.0 supplies this. `Engine::display_source` attributes byte ranges of a
face's Oracle source to the leaves of a selected reading. Each attributed
range has a role: a color word, basic land type or creature type with its
value and form, the source's own name, a protected name, a label or
reminder text. `FaceTemplate::at` selects one ability or mode.
`Engine::print_display_ability` prints a verified node that has no source
text, within fixed work bounds.

Status, 2026-12-11: when a card compiles through node lowering, the
compiler attributes the source of each ability it admits. Reminder text
drops. Symbols become symbol tokens. The source name becomes a
self-reference. A color word, basic land type or creature type becomes a
display word with its value, form and linked article. The catalog builder
resolves names and subtypes to registry IDs, and the artifact refuses a
word that does not spell its value. A text-changing effect respells color
words and basic land types and makes a linked article agree (CR 612).
Creature types keep their identity for a later creature-type
substitution. A card whose text does not attribute waits for the matcher,
and so does a basic land type whose number the grammar leaves
unresolved. No node without source text is lowered yet. The linker check
that a template's words match its program's operands is open.

Exact Oracle text remains the source display.

### Optimization

Recognizing a multi-instruction idiom is an optimization over emitted IR.
It runs after verification and its output is verified again. It MUST NOT
be what makes a card admissible.

### Legacy pipeline during the reset

Node lowering runs first. While cross-ability bundling still belongs to the
matcher chain, a refusal defers the whole card to that chain. The audit
records the selected path and fallback reason even when an ability emits
no program. A printed line can cover several AST nodes, and one node can
emit several programs. Count all the programs of a fallback card when
checking remaining matcher uses. A legacy module with no
remaining hits is deleted with its `EffectSpec` variants, `lower_effect`
function, action kind, evaluator module, renderer and recipient mapping.

No change may add a matcher, an `EffectSpec` or `AbilityAst` variant, a
shape-specific renderer or a card-shaped action, query or selector.

## Engine vocabulary

The engine keeps one representation per semantic kind.

### Object predicate

One predicate tree replaces the selector chain and the parallel filter
structs. Its nodes are conjunction, disjunction, negation and typed atoms:
card type, supertype, subtype, color, keyword, controller, owner, zone,
tapped state, token, name, numeric comparison of a characteristic,
relation to a bound object and membership in a bound set.

- One selection operation evaluates a predicate over a candidate source.
  It visits each candidate once, short-circuits and builds one result.
- The evaluator chooses the narrowest candidate source the conjuncts
  permit: a bound set, a zone, a controller's permanents or a type index.
- Targets, static affected sets, trigger and replacement subjects,
  searches, counts and costs use this predicate.
- `SelectorKind` twins such as `ObjectsInSetWithKeyword` and
  `ObjectsInSetWithoutKeyword` are retired as their consumers move.

### Aggregates

Counts, sums, maxima and distinct counts are one aggregate over a
selection through `vizier-engine::query_aggregate`. Count queries such as
`ControlledPermanentCount`, `ControlledCreaturesWithCounterCount` and
`ObjectOtherBattlefieldSubtypeCount` are retired. `NumberQuery` in costs
and target numerics evaluates through the same aggregate.

### Typed IDs

The linker resolves subtypes, keywords, counter kinds and names to
registry IDs. A program carries no vocabulary string. `ConstSubtype` with
a string value and per-object `id_for` lookups in `object_has_subtype`
and `object_has_keyword` are removed under
[spec §2](spec.md#2-typed-fact-continuity) and
[§4](spec.md#4-frozen-ruleset-composition-and-versioning).

A text-word substitution maps IDs while the predicate is evaluated. It
does not rebuild the predicate.

### Batches

An effect over a set lowers to one proposal batch. `ForEach` over
single-object proposals is permitted only when the rules require the
events to be sequential. Trigger collection, state-based actions and
replacement selection cost at least one pass per batch, so a loop of
singletons multiplies board-sized work by the set size.

### Subscriptions

Trigger and replacement candidates come from an index keyed by event
kind, built from subscription declarations as
[spec §8](spec.md#8-rules-evaluation-and-extension-points) requires. Zone
trigger collection currently derives every battlefield permanent on each
zone-change batch and then tests each source against each observed
change. The index replaces that scan. Checked mode compares the indexed
candidates with the complete scan.

### Actions

An action is one rule-level operation whose operands carry everything
that varies between cards. A sequence the compiler can order is lowered
as a sequence. Actions that bundle steps, such as
`DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount`, are
retired when node lowering covers their cards.

### Vocabulary budget

| Vocabulary | 2026-12-11 | Direction |
|---|---:|---|
| `EffectSpec` variants | 313 | To zero; the type is deleted |
| `compiler_oracle_grammar*` modules, tests excluded | 286 | To zero |
| `ActionKind` | 270 | Decreases |
| `QueryKind` | 106 | Decreases |
| `SelectorKind` | 64 | Decreases |
| Filter and selector structs | about 20 | To one predicate |
| `rules_text` program decoder | about 126,000 lines | To zero |

[`policy/vocabulary-budget.json`](../policy/vocabulary-budget.json)
records the counts, and the
[architecture check](../scripts/check-card-scale-architecture.py) enforces
them through `scripts/vocabulary_budget.py`. A count rises only with a
growth record that names the variant, the rule-level operation and the
consumers that cannot compose existing parts. `EffectSpec` and the legacy
modules never grow. After a removal, `check-card-scale-architecture.py
lower-budget` writes the count down.

## Work and performance contract

Every packet that adds or changes a lowering, operand or engine operation
states the following in its tracker record.

1. **Retired owner.** The duplicate representation, matcher family or
   action it replaces, or why none exists.
2. **Work bound.** Candidates examined, allocations and proposals as a
   function of set size. The bound is linear in the candidates unless the
   rules define a larger domain.
3. **Scaling evidence.** A fixture at 50, 200 and 800 candidates whose
   structural counters grow linearly, plus the affected rows of the
   [workload matrix](runtime-performance-optimization.md#workload-matrix).
4. **Reference check.** Checked mode compares an index, cache or fused
   path with the complete evaluation.

The verifier enforces program-level rules.

- A selection or aggregate over a game collection MUST NOT sit inside an
  iteration over a game collection unless the inner candidate source is
  bound by the outer item, such as its attachments or its controller's
  permanents. Hoist an invariant inner value above the loop.
- A proposal inside an iteration MUST declare the rule that requires
  sequential events.
- Every operand tree has a structural work bound.

Lowering itself is one pass over the AST. Dispatch is by enum variant. No
lowering depends on the order of alternatives.

Verified current costs to remove:

- `evaluate_objects_in_set_by_keyword` and its siblings make one pass and
  one allocation per predicate atom.
- `object_has_subtype` and `object_has_keyword` perform a registry lookup
  by name for every object examined.
- `trigger_sources` scans the battlefield for every zone-change batch.
- Counts have three evaluators: IR queries, cost values and target
  numerics.

Characteristic derivation is memoized, so chained selectors repeat passes
and allocations and do not repeat derivations. Measure count-scaled static
contributions on an L200 board before assuming how often they recount.

## Reset rules

- The reset starts a new IR baseline. Tags for actions, queries,
  selectors, contributions and operations are assigned for the target
  vocabulary. Tags of removed pre-reset entries are not reserved.
- Every serialized boundary keeps an explicit version. A reader rejects
  any version it was not built for. Pre-reset cardpacks, checkpoints,
  replays and recipient exports are rejected, never reinterpreted.
- There is no upcaster, hash adapter or retained evaluator for a
  pre-reset version. Published packs, evidence, behavior baselines and
  census files are regenerated.
- During the reset, a version constant moves once per integration batch
  that changes its boundary. Per-step migration records and compatibility
  tests against a predecessor are not required. Reset close records one
  entry per boundary.
- The hosted service and other consumers pin a vizier commit. They move
  by re-pinning after a batch closes. Matches in progress stay on their
  pinned runtime.

These rules stay in force:

- determinism, canonical hashing and replay equality within one version
  tuple;
- fail-closed admission and typed diagnostics;
- [PlayerView admission](agents/card-worker.md#playerview-admission-on-the-unified-base)
  with exhaustive recipient mappings and paired Native and PlayerView
  evidence;
- [printed-card compliance](real-card-compliance.md) for every claim; and
- the work, memory and latency budgets of
  [spec §12](spec.md#12-execution-modes-budgets-and-performance).

The gates enforce the superseded rules today. Change them before the
first reset packet: the serialized-boundary obligations in
[`policy/serialized-boundaries.json`](../policy/serialized-boundaries.json),
the byte-identical and hash-adapter acceptance of the
[migration lane](migration-lane.md), and the hash rows of
`policy/card-scale-behavior.json`. The
[card editor](agents/card-worker.md) and
[integrator](agents/integrator.md) pages restate what the gates enforce,
including the shared-owner rule for `EffectPrimitive`. Update them in the
same change as the gates.

## Acceptance

For a scope the matcher pipeline already admits:

- every card in the scope compiles through node lowering;
- every compliance case that touches those cards passes in Native and
  PlayerView;
- rules text renders for every visible ability and mode, and a difference
  from the pinned Oracle text is reviewed; and
- no admitted Oracle ID is lost at batch close, except a card whose
  matcher behavior was wrong, recorded as a finding with its witness.

For new scope, the existing evidence rules apply: a printed foundation
for each distinct interaction, the template gates for equivalent cards,
and the recipient proof for any new shape.

A foundation case proves the lowered form. It does not verify the printed
card it uses. That card stays outside the verified pack until the
[second pass](#second-pass-card-verification) covers it. A card already in
the verified pack keeps its card-specific cases, and they pass on every
batch.

A form is **verified** when its owner accepts the whole variant, every
operand it reads is verified or carries a recorded restriction, and a
printed case exercises it. Support no longer depends on the consuming
ability, so a partial form can close.

## Phases

Each phase ends on a combined audit and the paired corpus.

### 0. Measurement and gates

- The audit continues past the first refusal and emits every refusing
  node with form, slot, path and capability.
- The report ranks blockers by the cards for which a unit is the sole
  blocker and by greedy cover. It lists legacy hits per module.
- Exclude non-card identities from the gap. 4,173 identities are layouts
  such as art series and tokens, and 1,507 have no published printing.
  The layout count includes 365 Planar and Scheme cards, which are out of
  scope.
- Land the gate and policy changes in [reset rules](#reset-rules) and the
  vocabulary budget.

Exit: one audit run names every blocker of every refused card.

Status, 2026-12-11: done. Node lowering lives in the compiler's
`oracle_node` module. Each `oracle-grammar-audit` row carries a `node` field
with every printed refusal and a `lowering` field with the actual card path.
The `legacy` list names programs emitted by matchers or the separate dungeon
compiler. Only rows with `catalog_hash` count as admitted.
`scripts/oracle_reset_report.py` writes the ranked tables.
The `reset` entry of `policy/serialized-boundaries.json` opens the
[reset rules](#reset-rules) in the gates.

```sh
cargo build --locked --profile fast -p vizier-content-magic-compiler --bin oracle-grammar-audit
target/fast/oracle-grammar-audit target/oracle-lowering/ordinary-sources.jsonl \
  --published-faces research/snapshots/oracle-faces.jsonl.gz --jobs 32 > audit.jsonl
python3 scripts/oracle_reset_report.py audit.jsonl \
  target/oracle-lowering/ordinary-sources.jsonl report/ \
  --previous previous.jsonl --matchers matchers.jsonl
```

Freeze `matchers.jsonl` once with the same audit command and
`--matchers-only` before removing any legacy families. Save the last accepted
normal audit as `previous.jsonl`. For an initial inventory omit both flags.
The report rejects incomplete or duplicate ID sets, catalog errors and lost
admissions. Review path and hash changes in `changes.tsv`, including cards
whose linked definitions changed.

The first run covers 33,565 cards in the gap. The matcher pipeline admits
11,367 of them through 1,669 syntax families. Node lowering lowers no frame
yet, so it admits only the 367 cards without abilities. The frames that
block the most cards alone are `Spell` (5,318), `Triggered` (4,651) and
`Activated` (3,579).

### 1. Operand owners and the body

- Add the owners for references, players, expressions, conditions,
  durations and vocabularies, the binding environment and the body
  sequencer.
- Add the predicate tree, the single selection and the aggregate in the
  engine, with typed IDs. Move targets and static affected sets onto the
  predicate.
- Lower the instructions that already have rule-level actions: damage,
  draw, life change, counters, tap state, zone moves, destruction,
  sacrifice, discard, mill, token creation and mana.

Exit: spells whose body is a sequence of those instructions compile
through node lowering, and the selector twins and count queries they
replaced are deleted.

### 2. Frames, control flow and continuous effects

- Triggered and activated frames with the subscription index, costs,
  limits and intervening conditions. About 2,900 refused cards lack only
  a frame.
- `If`, `Optional`, `PayCost`, modes and reflexive triggers over the
  binding environment.
- `CreateContinuousEffect` and static abilities over `Change` and the
  predicate. This operation occurs in 4,244 first refused abilities.
- [Rules text](#rules-text) for everything node lowering emits.

Exit: the legacy hit report covers less than half of admitted abilities.

### 3. Retire the matcher pipeline

On 2026-12-15 all 525 remaining cards moved to node lowering. The compiler
now selects the node or dungeon path and refuses unsupported inputs. The
matcher modules and forced compilation modes have been removed. The frozen
audit remains available for comparisons. Structured fixtures, shared
`EffectSpec` builders and program decoders still have callers. Track those
dependencies separately from the completed card transitions.

#### Historical migration order

Use the [matcher node queue](oracle-lowering-backlog.md#node-lowering-and-card-review)
to choose work until the matchers are retired. Only admitted, in-scope
cards that still take the matcher path create demand. Prioritize nodes
shared by distinct consuming forms and their required operands. Include
binding and slot extensions and whole-card fallback reasons. Keep new
admissions as outcomes of shared changes. Defer unrelated grammar work to
phase 4.

Rerun the normal audit after each integration batch. Check that prior
admissions survive and track matcher exits, outstanding contracts and
missing form witnesses separately. Use legacy hits to identify families
ready for removal. Reproduce each family's capability record with its
printed foundations and delete the family when its last use is gone.

Move `compile_structured_card`, fixture definitions and the compliance
adapter to the Oracle AST or to IR.

Remove `vizier-content-text`, which is 3,872 lines without tests.

- Delete what only the matcher pipeline and the program decoder use:
  `AbilityAst`, `AbilitySpec`, `EffectPrimitive`, the mode records, the
  syntax registry and its evidence, the clause shapes, the selection
  algebra and `ProgramDecoder`.
- Move each piece that still has a vizier consumer into the crate that
  uses it. The candidates today are `AbilityKind`, `define_vocabulary!`,
  the definition index builder, the catalog admission sequence, the
  text token builder and `evidence::format_hash`, which
  `vizier-effect-templates` also calls. Check each one at removal.
- Change the dependency policy, the architecture check, the porting
  report and the worker prompts that name the crate in the same change.

Exit: no `compiler_oracle_grammar*` matcher, no `AbilityAst`,
`AbilitySpec` or `EffectSpec`, no `vizier-content-text` crate and no
program decoder in `rules_text`.

### 4. Burn down blockers

After matcher retirement, work the remaining full-scope blocker report
in order.

- Vocabulary tables: counter names, subtypes and creature types are
  registry rows. Keyword counters need their placement timestamp for
  layer 6 and stay a separate item.
- Keyword packages: 1,249 cards, led by Seek, Partner and its variants.
- New operations last: perpetual effects, then the other digital forms,
  stickers and attractions.

### 5. Close

Record the reset entry per boundary, regenerate packs and evidence, and
re-pin consumers.

## Second pass: card verification

The reset measures catalog admission. The verified pack grows in a
separate pass over the admitted cards, set by set. The pass can start for
a card as soon as node lowering admits it, and it does not block a reset
phase.

A card enters the verified pack when all of the following hold.

1. **The AST is correct.** Review the pinned AST of every face against the
   printed Oracle text and rulings: each clause, operand, reference,
   timing and choice. A wrong or incomplete reading is an
   [Oracle Grammar finding](oracle-grammar-cutover.md#oracle-grammar-reference-findings)
   and keeps the card out of the pack.
2. **The card has card-specific compliance coverage.** Set cases or
   template instances bind this Oracle ID and exercise each of its
   abilities and their meaningful combinations, in Native and PlayerView.
   A foundation case that uses the card does not count.
3. **The compiled behavior follows the AST.** The cases assert outcomes
   authored from the rules, not from the compiled program.
4. **Rules text renders** for every ability and mode of the card, and a
   difference from the pinned Oracle text is reviewed.

Cards that share a lowered shape share a template. Each card still gets
its own instance, bound to its printed operands, and passes against its
complete printed card. The
[promotion gate](rules-development-process.md#6-promote-the-card-without-editing-aggregates)
records the evidence and requires at least one set case.

About 2,700 catalogs are admitted today outside the verified pack. Their
behavior is unpinned until this pass reaches them, so a reset packet may
change it when node lowering follows the AST. Record any card that leaves
admission.

## Parallel work

The operand owners and the binding environment are one shared contract
with one owner at a time. Once they land, instruction emitters, frames,
vocabulary tables and predicate atoms live in separate modules and
proceed in parallel. Dispatch is by enum variant, so no integrator
arbitrates matcher order.

An engine contract that changes a continuation family, an event proposal
or a recipient root keeps one owner. A lowering that only composes
existing engine contracts needs no foundation slot.

Card packets do the [second pass](#second-pass-card-verification): the
AST check, card-specific cases and template instances for cards that node
lowering admits. A card that needs new lowering returns `needs_foundation`
against the owner of the refusing node.

## Open decisions

None. Oracle Grammar 0.21.0 settled token attribution; see
[rules text](#rules-text).
