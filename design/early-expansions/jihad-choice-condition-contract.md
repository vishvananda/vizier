# Jihad choice and condition contract

Status: implemented

Start head: `61824b1da`. All three implementations and their affected
performance evidence are complete. Jihad's shared foundation passes the full
repository gate, and all three cards passed admission. See the
[handoff](../early-expansions.md) for the remaining coordinated M5-B publication.

The [entry-value results](../early-expansions.md) record the implemented
choice foundation and its checks. The
[earlier-layer results](../early-expansions.md) record the typed
inputs for permanent-set predicates. The
[condition results](../early-expansions.md) record their implementation,
the migrated consumers, admission evidence, and the remaining publication gate.

## Scope

Implement the pinned Oracle clauses through entry choices, stored typed values,
a permanent-set condition, an ordinary static modifier, and a state trigger.
Do not introduce a Jihad dispatch path or a combined color/opponent card effect.
Keep the existing M5-B catalog/manifest 187/161, IR/ruleset 89/150, public 38,
and state/event/hash 42/32/30 boundaries unpublished. Record concrete new tags
in the migration ledger before implementing their wire encodings. The subgame
worker retains ownership of its lifecycle changes.

## Entry choices

The first foundation replaces `EntersChooseOpponent` with
`EntersChooseValues { choices }`. Each list element names one value domain.
Keep the existing opponent action tag 34 and add `ChooseEntryColor` at action
tag 86 with the same public, replacement-only typed-decision contract. Bound
the sequence at 16 choices and assign consecutive continuation slots. A
single opponent retains its existing program and semantic-hash encoding;
other sequences use compiler semantic tag 180. Register the renamed effect
in the architecture policy without growing the variant allowance.

The runtime continuation will store the selected typed prefix in private
in-flight stage field 43. Its length identifies the next declaration. Reserve
decision-stage tags 32-47 for the 16 successive choices within the existing
256-wide transaction stride. Store chosen colors under designation kind 7;
opponents retain kind 4. Repeated choices use per-domain ordinal slots.
These tags do not overlap the subgame lane's lifecycle events or semantic
tags 190-191. ModeSelectionRequest field 4 carries repeated ModeOptionLabel
records (mode ID at field 1, display label at field 2). Labels are optional
presentation metadata; nonempty lists must label every offered mode exactly
once. Replies still contain only authoritative opaque mode IDs. Ordinary
unlabeled modes retain the existing display fallback.

Replace the single-opponent compiler effect and runtime terminal handler with
an ordered entry-choice description. Color and opponent are value domains,
not a special pair. Lower each choice through a typed decision action; the
entry-program decoder must consume the complete bounded sequence. Preserve
Black Vise and The Rack as single-opponent consumers. Do not enumerate the
Cartesian product of all choices or identify the sequence by its arity.

Keep progress in one resumable entry-choice continuation: the resolving object,
current choice ordinal, and previously selected typed values. Reuse the existing
public choice surfaces where they convey the value domain. A pending color
choice must display colors, not unexplained integers. No priority window or
battlefield entry occurs between the choices. Commit the completed facts on
the new permanent through the existing designation mechanism.

Validate the entire continuation against the pinned entry program on restore.
Reject an unavailable opponent, invalid color, duplicate or stale answer,
wrong decision subject, and incomplete or inconsistent progress. Decision
identities must distinguish successive choices even when their domains repeat.
Leaving and returning creates a new incarnation with new choices; changing
control does not replace earlier choices. Tests must cover both single-choice
consumers and a differently named composed consumer.

## Permanent-set conditions

Use one typed selector and existence condition for the static modifier and the
state trigger. It must distinguish a constant value from a value chosen on the
source and express current controller, color membership, and nontoken status.
An empty set is the negation of existence, not another card-shaped predicate.
Review the existing permanent selectors before adding another filter structure.

Apply the ordinary white-creature +2/+1 contribution only while the condition
holds. The affected creatures are not restricted to Jihad's controller. Inspect
Kird Ape's source buff as the second conditional-static consumer and consolidate
its specialized basic-land guard if the shared representation covers it.

Condition evaluation must use current control, type, and color, including
continuous changes and phasing. Full characteristic derivation while applying
a power/toughness contribution can recurse into that same contribution. Add a
shared earlier-layer query where necessary; do not break recursion by returning
false, ignoring static effects, or checking printed color. Measure L200 and C4
when that derivation path changes.

### Lowering boundary

Reuse the compiler's `ObjectSetSelector` for both clauses. Extend its typed
value references with a chosen-player slot and a constant-or-chosen color;
retain its existing type, subtype, controller, nontoken, and expansion filters.
Lower battlefield conditions to one runtime permanent-set predicate with
registry IDs. The runtime predicate is the lowered form of that selector, not
a second authoring language. Existing target predicates include targeting
legality, while static affected-object selectors include attachment and source
relations; neither describes this untargeted condition on a separate set.

Attach an optional set condition to `StaticContribution` and a separate optional
observation condition to `TriggerDefinition`. Use existence and its negation.
Keep `condition_program` and `intervening_condition` for their existing
observation-and-resolution contract. Admit the new static guard for P/T
contributions, whose inputs the earlier-layer query can supply, and admit
observation-only predicates on state triggers. Reject unsupported combinations
at pack load. The existing catalog 187 reservation covers these additions;
record the field order and value tags before changing its codec.

Express Kird Ape and Sedge Troll with `EffectSpec::Conditional` around the
ordinary source-only static modifier. Move Dandân, Drop of Honey, and City in a
Bottle to the same set predicate at observation. Preserve their trigger queue
deduplication and each resolution action. Apply source text substitutions to
constant color and subtype words in predicates; chosen values retain their
stored meaning. Limit candidate permanents to the source's game instance for
the subgame integration.

## State-trigger observation

The absence clause is not an intervening-if clause. Once its trigger exists,
restoring a matching permanent does not stop the sacrifice. A waiting or
stacked instance prevents duplicate triggers, but a countered trigger can occur
again if the condition still holds.

The current `condition_program` is tested at observation and resolution, and
some existing state conditions occupy `intervening_condition`. Separate a
trigger's observation condition from an intervening condition. Audit Dandân,
Drop of Honey, and City in a Bottle while making that change; do not silently
change every conditional trigger to observation-only semantics. Preserve the
state-trigger queue's existing deduplication, placement, and replay behavior.

## Evidence and admission

Keep compliance cases short and behavior-focused. Reuse existing casting,
choice, object mutation, and assertion operations. Put malformed continuation,
codec, and exhaustive combination evidence in native tests.

Required card cases cover complete entry choices; the global white-creature
bonus; token, color, controller, and phased-out exclusions; changing the last
matching permanent; and sacrifice despite a match returning before resolution.
Native evidence adds source leave/return, changed control, repeated state
conditions, invalid replies, checked/production equivalence, checkpoint/resume,
and replay. Canonical and effective rendering must account for every clause
without Oracle-text access.

Build and verify coherent foundations, then admit the complete consumer. Run
the affected L200/C4 and choice/heap checks with immutable artifacts before
publication. Retain preparation and test times separately, commit and push at
passing boundaries, and leave the unchanged capped reference probe alone.
