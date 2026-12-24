# Card editor and packet reviewer

Status: normative

Your prompt and the job helper's `task` output are your instructions. This page
holds the repository rules the gates enforce on your change, and says when a
design section is worth opening. Read nothing else up front.

Routine preparation and validation belong to deterministic job helpers. Run
that work before a model handoff when possible; otherwise expose it through
a direct tool instead of adding another external process. Use
the helper's task, check and diagnostic commands directly, and fix their
findings within the current turn when possible. Keep the failing check and
retained evidence visible to that turn; an external watcher must not be its
only failure report. Leave command selection, normalization and evidence
transport to their existing owners so the model spends its turn on rules
reasoning and repairs rather than reconstructing the pipeline.

## Rules the gates enforce

| Scope | Hard limit |
|---|---:|
| Rust source file, tests included | 1,500 physical lines |
| Function or method | 200 lines |
| Function parameters | 7 |

The function and parameter lints are `forbid`: they cannot be suppressed, so
split the code at a semantic boundary instead. Do not split one operation into
numbered fragments to satisfy a count. Put large test data in fixtures.

`vizier-content-magic` owns the runtime card model, codec, validation, hashing and
rules-text rendering, and the engine crates depend only on it.
`vizier-content-magic-compiler` sits above it and owns Oracle parsing, lowering and
authoring types. Compiler dependencies must not leak into `vizier-content-magic`.
`AbilityAst` and `EffectSpec` each have exactly one source owner. When you move
a module, delete the old file: Cargo does not type-check an unreferenced copy.

A rule has one owner. Extend the typed owner that already expresses the nearest
behavior before adding a new one, and never key behavior on a card name or
Oracle ID.

### Oracle lowering reset

The [Oracle lowering reset](../oracle-lowering-reset.md) is open while
`policy/serialized-boundaries.json` has a `reset` entry.

- Oracle AST lowering lives in `oracle_node` in the compiler. Each AST type
  has one owner, and the owner matches its enum exhaustively with no wildcard
  arm. An owner lowers a variant or records a typed refusal.
- Do not add a matcher, an `AbilityAst`, `EffectSpec` or `EffectPrimitive`
  variant, a shape-specific renderer, or a card-shaped action, query or
  selector. The reset deletes these types.
- When node lowering refuses your card, return `needs_foundation` and name
  the refusing form and path from the audit
  (`oracle-grammar-audit`'s `node` field).
- When the grammar gives the wrong meaning, include the failing input,
  control, AST path, required operand and references in the handoff. Use
  the [reference bug process](../oracle-grammar-cutover.md#report-a-reference-bug).
  The coordinator checks for duplicates and files the issue.
- A foundation does not move a serialized version and adds no migration
  record. The integrator moves each changed boundary's versions once per
  batch. `check` and `audit` refuse a packet that moves one.
- A retained characterization case may move its command trace. `gates`
  notes it, and the integrator re-records it. The case's own checks decide
  whether the behavior is right.

A serialized format is a foundation's to change. `check` and `audit` refuse a
tree that changes the MTG wire crate, `proto/`, the state codec constants or
the compatibility ledgers unless the job claims the serialized boundary that
owns them (`card_agent_contract.BOUNDARY_PATHS`); a card packet claims none.
When your cards need such a change, return `needs_foundation` naming the family
the refusal names instead of `completed`. A foundation that claims a boundary
must meet what `task` prints under "Serialized boundary obligations": the
version constants the claim implies move by exactly one, each with one appended
`policy/version-migrations.json` record whose `compatibility_test` names tests
in the tree, no other version constant moves, and a changed `.proto` keeps
every existing field and enum value with its number. `check` and `audit` refuse
the tree otherwise (`policy/serialized-boundaries.json`). While the
[lowering reset](#oracle-lowering-reset) is open, the version move belongs to
the integrator instead.

The cardpack versions in `crates/vizier-content-magic/src/artifact.rs` are the
integrator's, set once per batch when it recompiles the packs. A new catalog
variant changes the encoding in `artifact/`, not those constants, so leave
`CARDPACK_ARTIFACT_VERSION` and the section versions alone. A version moved
there makes every checked-in `.vzc` unreadable (no older version is accepted),
and your gates then fail on fixtures only publication can regenerate.

Permanent types the engine does not model are fenced at cardpack admission,
not left to each card: `cardpack_permanent_types.rs` refuses any catalog with a
Battle card or token, so no admissible game holds one. "Any target" and other
target domains are complete without battles; do not extend a case with a
Battle (it cannot load) or return `needs_foundation` for one.

Leave `design/` alone except a design note your change makes wrong, and do not
edit `design/work.md`. The staging integrator's wider authority is in
[integrator.md](integrator.md#authority).

## Shared owners

Magic runs on a game-neutral engine kernel and rules-text framework that any
game can build on
([code structure](../code-structure.md), [kernel extraction](../kernel-extraction.md)),
so the one-owner rule spans every game. The test for any new procedure or
effect: if another game could call it unchanged, it is shared; if it names a
Magic concept, it is Magic's.

- A game-neutral procedure (zone changes, damage, draws, costs and payments,
  trigger placement, counters and designations, state-based batches,
  decisions, target filtering, query aggregation, prevention) is implemented
  once in `vizier-engine`, as a generic function over the state-access and
  rule-hook traits, with a contract test in `vizier-engine-testkit`.
  `vizier-magic` supplies Magic's hook and vocabulary and keeps its own storage.
  Extend the engine owner that exists before adding one; a second
  implementation of the same procedure in `vizier-magic` is a defect.
- During the [lowering reset](#oracle-lowering-reset) an effect is a node
  lowering owner that emits IR over rule-level actions. `EffectPrimitive`,
  `AdditionalCostSpec`, `NumberExpr` and `ModeSpec` in `vizier-content-text`
  get no new variant: the reset removes that crate.
- Magic's own rules stay in `vizier-magic`, the compiler and `rules_text`:
  combat, mana and autotap, phases and steps, the seven layers, the Magic
  state-based list, keywords, Oracle recognizers and decoders.
- Rules text: `vizier-content-text` owns shapes, envelopes, the selection
  algebra and selector grammar, and gap diagnostics, and holds no phrases.
  During the reset, add no form, selector or dialect row to it: the Oracle
  AST is the parse, and display text comes from
  [templates](../oracle-lowering-reset.md#rules-text).
- The shape of a foundation's edit does not change: leaf modules plus
  insertions into the dispatch hubs. A kernel crate never depends on a game
  crate (`check-dependencies` refuses it) and names no Magic concept; a game
  reaches the kernel only through its public API.
- `gates` runs the tree's `scripts/check-kernel.sh` whenever the diff touches
  `vizier-core`, `vizier-engine`, `vizier-engine-testkit`,
  `vizier-content-text`, `vizier-compliance-core` or `vizier-search`: rung 1
  is the kernel's format, lints and tests with the contract kit, in seconds;
  rung 2 type-checks `vizier-magic`. `gates --lint` runs rung 1 alone.

Existing Magic-only owners are ported into shared ones separately, in small
representation-only moves, not inside a card packet. When your packet has to
change such an owner anyway, move it while you are there.

## PlayerView admission on the unified base

At packet authoring and review, identify the recipient impact before declaring
the work complete. Record it in the existing review note: does the card only
compose supported shapes, or does it introduce or change a representation,
zone visibility, designation, trigger capture, pending continuation, cost,
action or rules-text shape? Name the shared owner and the positive/negative
case IDs that exercise it. Check the initial view and each affected suspension,
zone change and resolution boundary; a final battlefield observation alone
does not prove recipient support.

A new mechanic's foundation owns its PlayerView support in the same packet.
Its proof must include both recipients, a serialized view round trip, an
independent recipient root and the issued action/payment continuation. A card
packet that needs a new shared or serialized shape returns `needs_foundation`
instead of adding its own projection repair. Reusing an existing native effect
does not prove that its new composition or continuation is recipient-safe.

Counterexamples from the [separate discovery intake](../player-view-discovery.md)
are retained by the integration owner. They do not replace paired compliance
or grant a card editor foundation scope. When a new packet exercises a shared
gap, name it in `needs_foundation` and reuse its retained reproducer instead of
building a special deck or a card-specific projection patch.

The PlayerView foundation owner must use exhaustive matches over engine enums
in recipient export, admission, decode and independent-root construction. Ban
`_ =>` and catch-all bindings such as `other =>` at these mappings; name every
handled or rejected variant, including fallback cases for guarded arms. Add
`#![forbid(clippy::wildcard_enum_match_arm)]` to each owned mapping module so
strict lint prevents a catch-all from being restored. A new enum variant must
force a mapping decision on merge rather than silently become a generic
coverage refusal. Do not sidestep that decision with `if let` or `matches!`
chains in an otherwise complete dispatcher. Numeric wire-tag decoding retains
its unknown-tag refusal. Exhaustiveness proves the vocabulary was reviewed;
it does not prove visibility, bindings or continuations, so keep the recipient
cases and foundation proof above.

On the unified base, run every new mechanic or
card behavior fixture through the compliance adapter's `--player-view` mode as
well as its native mode. Use the same compiled adapter and materialized corpus.
The recipient path wire-round-trips both players' permitted views, binds the
issued action handles and uses the recipient payment planner; it has no native
fallback. Include positive and negative fixtures from the declared suite.
Recipient admission may reject before the native rules diagnostic, but missing
knowledge, unsupported vocabulary, export faults and exhausted search budgets
are coverage failures. Keep native cases and replay checks as the reference.
Record the exact base, case selection and source-bound PlayerView report in
the packet evidence. Do not postpone a new shape's recipient proof until the
final batch or release gate. Run the packet's affected cases during development;
the settled batch owns the broader corpus check.

When a later fixture action needs an untapped mana or convoke source, name the
earlier payment explicitly. Legal autotappers can choose different sources;
fixtures must not depend on alias order or an unspecified payment tie-break.
Keep payment permutations in separate payment-search tests. Privacy twins
should replay the same fixed choices.

Supported typed features need no card-specific projection change. A new
feature must export its permitted facts and current continuation and provide
public UI, bot/action and manual/automatic payment bindings as applicable.
Check both recipients, hidden-state redaction, stale decision/handle refusal
and wire round trips. Missing support returns `needs_foundation` for its
shared owner; do not add card-name adapters, hidden IDs, omniscient fallback or
a separate Adventure bot. The [handoff](../player-view-card-lane-handoff.md)
describes the admission and repinning procedure.

Backend verification runs primary and required engine analysis tests. Bot
search, planning and learning regressions have their own
[independent lane](../bot-test-lane.md); run relevant bot checks when a new
shape affects bot decisions. Preserve recipient legality, payment, privacy,
checkpoint and replay tests in the backend gate. New tests enter the complete
canonical inventory as usual; a card packet must not change the protected
`separate_lanes` ownership policy.

## Open a design section only when your change needs it

All in [design/spec.md](../spec.md); read the one section, not the document.

| You are about to | Read |
|---|---|
| add a typed operation, action kind, restriction kind or other IR variant | §5.1 and §6 |
| carry a fact across zones, objects or turns, or look one up later | §2 and §3 |
| add or change a serialized tag, codec field or semantic hash | §4 and §11 |
| change events, decisions, choices or replay | §7 |
| add a continuous effect, replacement or other rules-evaluation hook | §8 |
| put a procedure or effect in a shared owner | the shared text and engine owners in [code structure](../code-structure.md); when the one-sentence test does not settle it, the [placement rubric](../shared-backend-transition.md#placement-rubric) |
