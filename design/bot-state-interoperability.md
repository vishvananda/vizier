# Bot state reconstruction across Vizier, Phase and Forge

Status: active

Scope: proposed design; comparative source review, 10 September 2026

The [internal/recipient engine transition](recipient-engine-transition.md)
supersedes this review's proposed history/checkpoint contract. Fresh Vizier
recipient checkpoints must be usable with complete rules context even when
optional observer memory is absent. Foreign adapters may still need full
observation history. The pinned source findings below are unchanged.

## Decision

Use one recipient-permitted semantic boundary and Vizier's production engine
for hypothetical transitions. Add source-specific observation and action
adapters for Phase and Forge. Do not adopt either engine's internal copier as
the bot's information boundary, and do not create a third Magic rules model.

The current Vizier observation is incomplete for arbitrary positions. The
internal models of Phase and Forge provide valuable coverage checklists, but
their display views are also insufficient as arbitrary resumable game states.
A full internal save, a recipient observation and an authored puzzle are three
different input contracts. Keep those contracts explicit even when their JSON
or class names resemble one another.

Reconstruction means constructing a state consistent with the observer's facts,
with equivalent supported future transitions. It does not mean recovering the
actual hidden hand, library order, random seed or private execution history.
There may be many consistent states. Search must keep decisions coupled across
states with the same information, rather than choose using each world's secrets.

## Review scope and pinned sources

Reviewed the local checkouts, not an assertion about upstream releases:

| Repository | Commit | Role |
|---|---|---|
| Vizier bot worktree | `9561c5ef6fe9e06441f5e029f8c6368c80b0118a` plus pending effect-capture work | Existing native semantic graph and production model |
| Phase | `21b8da1b21489a04d8f0a2e54f9388178852d41e` | Rust native state, persistence, viewer filtering, AI determinization |
| Forge | `c86308451651af63c1b4a69a2c47f9cd478d53f6` | Java runtime, trackable views, internal simulation copies, scenario import |

This review covers the major state families, selected nested types, visibility
boundaries, persistence/copy paths and their explicit limitations. It is not
an exhaustive proof over every foreign card script or every transition reader.
Foreign engines were inspected, not built or executed for this review. Field
presence and successful serialization alone do not establish equivalence.
The [source index](bot-state-interoperability-sources.md) makes the findings
reproducible. The [Vizier coverage ledger](bot-state-coverage.md) remains the
implementation authority; this document adds interoperability requirements.

## What the reference implementations establish

### Phase

`GameState` is a large native execution state generated alongside its raw
persistence fields from one macro declaration. It contains ordinary board
facts and extensive usage/history, effect, replacement, trigger and continuation
state. `ObjectIncarnationRef` explicitly separates storage identity from the
incarnation changed by a zone transition. `ResolutionFrame` models suspended
work as typed variants, including repeated payments, zone changes, counters,
coin flips and replacement draining.

`filter_state_for_viewer` deliberately turns that native state into a display
snapshot. It marks `viewer_projection`, clears resolution frames and several
pending execution carriers, clears product-knowledge authority, and resets RNG
metadata. The separately projected prompt remains useful for interaction.
The persistence test `raw_ingress_refuses_a_redacted_client_wire_projection`
explicitly rejects restoring such a projection. This is direct evidence that
reading the client `GameState` shape as a complete checkpoint would be wrong.

Phase's `determinize_opponents` starts from a real state clone and substitutes
opponents' unknown hand/library faces. It preserves the AI's own library and
leaves residual fields on substituted objects; absent deck knowledge leaves
original state in place. Its documented scope is a particular scoring path.
The inspected config contains zero determinization samples for defaults/tier
presets. This path therefore does not satisfy our independent construction
contract, especially the unknown order of our own library. These observations
concern this implementation path, not a claim about every Phase AI entry point.

### Forge

The authoritative runtime is `Game` with `Card`, `Player`, `Combat`,
`SpellAbility`, trigger/replacement handlers and related objects. Its state
includes timestamped layers, remembered objects, last-known information,
permissions and history that are not captured by a card's visible statistics.
`GameView`/`CardView`/`PlayerView` and `TrackableProperty` serve presentation.
For example, trackable `Remembered` is a string, while native remembered objects
are typed runtime references held in a `Set<Object>`.

Card visibility and face visibility are separate checks. `canBeShownTo` may
allow a public card object while `canFaceDownBeShownTo` still hides its face.
Neither display check is a certificate authorizing every nested runtime field.
This review does not establish the safety/completeness of every Forge network
serialization route; the adapter needs its own explicit recipient contract.

`GameCopier` and `GameSnapshot` work from internal games. In the inspected AI
copier, `PRUNE_HIDDEN_INFO` is false, and `GameSimulator.COPY_STACK` is false.
The copier has outstanding notes for attack/cast history, exiled-with links and
controller timestamps. Its optional evaluation-score comparison cannot prove
future transition equivalence. `GameSnapshot` is another internal-copy path,
not an observation importer; do not transfer the AI copier's limitations to it
without a separate test.

Forge's separately named `GameState` is a text scenario/puzzle loader and dumper.
It supports zones, counters, attachments, remembered links and precast/stack
setup instructions. It is useful for authored fixtures, but it is not a general
serialization of an arbitrary suspended Java execution. Importing a scenario
can use declared initial conditions; importing a live position cannot invent
missing history under the same defaults.

## State-family comparison and required treatment

“Native” below means the authoritative representation has relevant carriers;
it does not certify a complete recipient projection or compatible semantics.

| Family | Phase evidence | Forge evidence | Vizier requirement / present gap |
|---|---|---|---|
| Rules and content | Format/match config, printed faces and registries | Game rules, PaperCard/CardFactory, script definitions | Pin rules, format, content and extension versions. Name matching alone is insufficient. |
| Identity | CardId, ObjectId, incarnation references | Card IDs, game/layer timestamps, copy/LKI maps | Separate physical card, current incarnation, historical snapshot, stack occurrence and source ability. Existing graph is partial. |
| Players and resources | Player life, mana, counters, usage and elimination | Player state, mana, game outcome | Preserve starting/current life, restricted mana and provenance, costs, teams and decision control. Do not infer original life from current life. |
| Zones | Ordered player vectors, public zones, special decks | PlayerZone and special zones | Preserve rules-bearing order, public counts, membership and knowledge epochs; sample unknown assignments. Include ante and outside-game holdings where supported. |
| Card representation | Base/derived characteristics, faces, perpetual modifications | CardState, copy states, changed traits, stickers and permissions | Preserve base/copiable values and effects separately. Printed, transformed, face-down, token and merged identities require explicit support. |
| Permanent state | Tapped, damage/deathtouch, counters, attachments/pairing | Damage, attachments, timestamped control and relationships | Current appearance cannot establish control age, damage provenance or a departed attachment/source. |
| Turn and authority | Phase, priority passes, extra/skipped turns/steps, seat order, controlled decisions | PhaseHandler, turn order, stage and control | Export relative chronology, scheduling and correct actor. A phase label alone cannot restore priority or expiry. |
| Combat | Bidirectional blocks, declaration history, incarnation pins and assignments | Bands, damage ordering, combat LKI, first-strike participants | Preserve became-blocked and first-strike history after creatures leave. Replaying visible arrows is insufficient. |
| Stack and payment | StackEntry, paid facts, trigger firings, pending cast | SpellAbilityStackInstance, SpellAbility targets/subabilities | Bind original or granted ability semantically; preserve modes, X, divided damage, paid choices and source LKI. Never repay or refund historical costs. |
| Ongoing effects | Transient effects, static gates, replacements and restrictions | StaticEffect, changed-value tables, replacement handler | Typed captures, source, recipients, lifetime, timestamp ties and dependency order. Shared native mappings exist; general permitted effect export does not. |
| Triggers and scheduling | Deferred/delayed triggers, tracked sets and firing counts | TriggerHandler delayed queues, remembered objects | Preserve multiplicity, firing context, linked objects and once-per-turn usage. Recreating a source alone cannot recreate the queue. |
| History and LKI | Incarnation LKI, cast/draw/damage/zone-change ledgers | Last battlefield/graveyard, damage LKI, history and remembered links | Carry only required permitted semantic facts, with explicit retention/forgetting. Raw logs are neither sufficient nor safe substitutes. |
| Pending decisions | WaitingFor plus private ResolutionStack and resume records | Controller interactions and ability execution, internal copies | Rebuild supported semantic continuations through production machinery. A prompt and its legal buttons are not the continuation. |
| Knowledge | Reveals, private looks, ProductKnowledgeState and library epochs | mayLook, face visibility, AI revealed-memory references | Observer memory differs from current visibility. Unknown position after shuffle must not retain a stable hidden-slot link. |
| RNG and bookkeeping | Native RNG/persistence position, revision and interaction IDs | Internal game/host execution and tracker state | Fresh independent RNG/allocators/journal. Keep semantic ordering; discard private numeric gaps and transport tokens from policy input. |
| Special games | Commander, planar/scheme/dungeon and match state | Variant zones/rules, subgame and match state | Capabilities must cover topology and variants explicitly. Two-player Revised fixtures do not certify these. |
| Derived caches/UI | Layers dirty, indexes, projection flags, autopass settings | Trackable properties, cached constraints/evaluation | Recompute engine caches. Keep presentation/preferences outside rules state unless they actually change decision authority. |

The highest-priority omissions are effects plus historical references, complete
turn/combat usage, knowledge over time, and resumable decisions. Exotic variants
add breadth, but these first four already matter for ordinary monster decks.

## Adapter design

```text
Source engine + recipient visibility authority
    -> versioned permitted observation + permitted event deltas
    -> Phase / Forge / Vizier adapter
    -> shared semantic facts + knowledge constraints + capability report
    -> independent sampler
    -> atomic production-engine construction
    -> production choices and transitions -> search/evaluation
    -> source action bridge -> source engine revalidation
```

### Input modes and provenance

Every input declares source engine/build, schema, rules/content fingerprint,
match and observer scope, sequence/revision, input mode and completeness.
Use three modes: `live-observation`, `authored-scenario`, and
`privileged-test-checkpoint`. The last is exclusively a differential-test
oracle, never a source of hidden facts for live policy. A native snapshot can
feed a source-side visibility exporter; it cannot bypass that exporter.

Classify each required fact as public, recipient-known, content-derived,
independently sampled, or unsupported. Distinguish known-empty from omitted,
unknown and redacted. Attach semantic provenance and knowledge validity, not
private allocator IDs. Do not fill absent fields with plausible defaults.

An observation stream may reconstruct history absent from a single snapshot.
Require contiguous deltas or a complete permitted resynchronization snapshot.
A reconnect gap cannot silently reset land usage, source links or remembered
knowledge. Action logs without all relevant outcomes are not enough for replay.

### Identity and content bridge

Map source-local identities into session-scoped handles with incarnation and
knowledge epochs. Preserve equality and relative order when rules require them;
allocate fresh local engine IDs. Maintain the private mapping back to source
commands outside the policy-visible graph. Forget correlations when required.

Resolve card identities through a versioned content manifest. Keep Oracle
identity, printing/artwork identity and finish distinct. Rules execution uses
Vizier's pinned compiled definitions. A foreign display name or ability index
cannot identify a transformed, copied, text-changed or granted ability reliably.
Map face/ability origin and occurrence to a validated semantic definition.

Foreign resolved-ability structures, Java objects, string parameters and SVars
are not portable Vizier programs. A supported effect maps through existing
production typed operations and constructors. Unsupported semantic operations
need a compiler/engine capability extension, not ad hoc interpretation inside
the bot. Rule-version or errata differences must be reported before comparing
outcomes; Oracle identity alone cannot establish equivalent behavior.

### Continuations, effects and construction

Normalize effects through production types with typed operands and shared
reference closure. Preserve activation/trigger captures, duration anchors,
source LKI, target incarnation, occurrence multiplicity and timestamp ties.
Do not flatten a temporarily pumped 5/5 into a printed 5/5.

Prefer decision-boundary exports with a defined semantic continuation. For a
mid-resolution choice, supply the permitted announcement, completed semantic
steps/choices and retained values sufficient to resume using the production
interpreter. This is not permission to export a private cursor. If the source
cannot expose enough permitted context, reject that root until the boundary is
extended; do not resolve the spell on behalf of the player to simplify import.

Stage the full state, relationships, effects and pending work before derived
queries, state-based actions or triggers run. Reuse `SemanticSetup` and ordinary
production validation/reducers. Import must not generate historical ETB/cast
triggers, repeat payments or expose a half-constructed invalid battlefield.

### Knowledge and action translation

Sample all genuinely unknown identities/order, including our own library,
subject to permitted deck knowledge, reveals and inventory constraints. Do not
fall back to real hidden records if a prior or mapping is unavailable. Other
players' private knowledge is represented consistently within each hypothesis,
not copied from the server's actual private history.

The action bridge binds source opportunities to semantic choices: actor,
source/ability, modes, variables, ordered targets, divisions, costs and optional
choices. Check revision/decision freshness before submission. Regenerate source
legal offers and reject stale or ambiguous translations. A matching display
label is not sufficient. Legal-action disagreements are diagnostic failures,
not an invitation to silently remove inconvenient branches from search.

Return structured admission failures with the family, missing fact and source
path: for example `missing-history`, `unsupported-continuation`,
`content-mismatch`, `identity-ambiguity`, `observation-gap`, `rules-mismatch`,
`action-mismatch` or `budget-exceeded`. These are proposed categories, not a
claim that a transport enum has already been implemented.

## Implementation and validation plan

1. Finish Vizier's permitted root first, using the existing coverage and effect
   audits. Turn the family ledger into field/variant classifications tied to
   projection and construction owners. Add a required classification when a
   rules-bearing field/variant changes. Keep runtime caches separately derived.
2. Define source envelopes, content manifests, capability reports and action
   bindings. Keep transport DTOs in adapters; reuse native semantic types below
   the boundary. Follow the existing 800-line target/1,500-line hard file limit,
   80/200-line function limits and focused fixture/helper layout. Do not grow a
   single interop module or duplicate engine types for each source.
3. Implement Phase's source-side permitted exporter and observation stream
   adapter. Its typed incarnation and continuation owners are a useful first
   integration target. The existing filtered UI snapshot is input evidence,
   not a resumable save. Add explicit semantic exports for missing contexts.
4. Implement Forge's exporter at the runtime/visibility boundary plus an action
   bridge. Separately support its authored scenario format for fixtures. Do not
   parse Java debug strings or depend on the AI copier to make a public root.
5. Begin with supported two-player monster/starter positions, then grow by state
   capability. Include spells, activated abilities and nonempty stacks from the
   outset. Publish refusals and coverage; do not claim all Phase/Forge cards or
   configurations are supported because an adapter loads a simple battlefield.
6. Compare source and reconstructed states after identical semantic actions:
   recipient observations, complete legal choices, costs, events, expiry and
   outcomes. Use fresh reconstruction at each decision. Diagnose rule-version
   differences separately from importer defects. A shared material score or
   screenshot is insufficient evidence.
7. Run hidden-state twins, identity-renumbering tests and observation-gap tests.
   Hidden twins must yield identical permitted inputs and action distributions
   under the same sampling seed. Include shuffle/reveal/reconceal, bounce/recast,
   departed ability sources, ordered graveyards, first strike, removed blockers,
   restricted mana, paid X, layered pumps, prevention shields, delayed triggers,
   extra turns and a mid-resolution choice. Pair every refusal with a supported
   neighboring case so tests cannot pass by rejecting everything.
8. Finish coupled information-set search, unchanged full monster/starter duels,
   WASM/native parity, memory and end-to-end deadline gates. An interop adapter
   does not relax the existing portable or strength acceptance criteria.

No adapters or new compatibility claims are shipped by this review. The clear
end state is one rules engine and one reconstruction contract, with three
source adapters and explicit, tested semantic coverage.
