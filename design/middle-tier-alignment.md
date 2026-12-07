# Middle-tier alignment plan

Status: implemented

Updated: 2026-09-01

All six phases are complete. The three Phase 3 batch preflights are published.

## Objective

Align the compiler's middle tier on parameterized, composed abstractions
before the remaining Arabian Nights and Antiquities identities and any later
set are imported. The middle tier is everything between clause recognition and
the IR: `AbilityAst` in `crates/vizier-content-magic/src/model.rs`, `EffectSpec` in
`crates/vizier-content-magic/src/ability_spec.rs`, and the card-shaped remainder of
`ActionKind` in `crates/vizier-rules/src/model.rs`. Consolidate that tier in
one coordinated boundary, convert clause recognition from whole-sentence
templates to grammar productions over typed clause parts, widen the
replaceable-event set, pay down the engine and kernel costs that scale with
state and catalog size, and then update the card import process so later
milestones run against stable abstractions.

This plan is the project-owner response required by the
[milestone 1 review](early-expansions.md). Milestone 2 batch
A of the [early-expansions plan](early-expansions.md) was held until phases 1,
2, and 6 completed and their gates passed. Phases 1, 2, 4, 5, and 6 are
complete. Phase 3 and all three milestone 3 grammar preflights are also
complete.

## Why now

Every consolidation deferred past a card import multiplies its later cost.
Reshaping a serialized or evidence-bearing representation regenerates
compiled evidence across the supported catalog; milestone 1 batch D showed
that this regeneration is affordable exactly once, in the integration lane,
and painful when repeated. Today the catalog holds 331 verified identities:
Mountain is shared by Unlimited and Arabian Nights. After the early-expansions
plan it holds 454, and the card-scale target is
10,000. The same argument applies to the rules-text renderer: canonical and
effective rendering from typed definitions is now part of the card gate, so
every bespoke ability variant is also a bespoke rendering case, while
composed forms render through shared paths.

The milestone 1 review also showed that the audit predicted Route A for 32 of
40 cards while post-implementation review found 17. The gap was not parser
templates; it was middle-tier and foundation work that the presence of a
likely primitive concealed. Aligning the middle tier is therefore the highest
lever on both throughput and route predictability.

External evidence supports the direction. A 2026-08-31 survey of the phase.rs
engine, which parses roughly 85 percent of 34,000 cards with no per-card
code, found its coverage comes almost entirely from small composable clause
algebras: typed sub-parsers for subjects, targets, quantities, conditions,
durations, and object filters that multiply combinatorially. The same survey
found that its lack of fail-closed per-card verification left about 4,700
"supported" cards with known semantic misparses. The conclusion for Vizier is
to keep the verification spine unchanged and import the composition
economics.

## Current debt census

Measured at the milestone 1 boundary:

| Tier | Type | Count | Debt shape |
|---|---|---:|---|
| Source AST | `AbilityAst` | 166 | 30 `Activated*` monoliths beside the composed `ActivatedEffects` form; whole-sentence variants such as `GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn` and `AnteDiscardHandDrawSeven` |
| Spec | `EffectSpec` | 157 | a damage-and-prevention family of roughly a dozen variants whose scope, subject, and rider axes are enumerated instead of parameterized; mirrors of one-card rule actions |
| IR actions | `ActionKind` | 71 | single-consumer opcodes named in the card-scale cleanup, including `EqualizeLandHandCreatureCounts`, `PartitionDefendersAndRestrictBlocks`, and `ControlPlayerToPlayChosenHandCard` |
| Recognition | syntax and mechanic identifiers | ~600 | whole-clause `strip_prefix`/`strip_suffix` templates (147 `strip_prefix` calls across `compiler_*.rs`) and 41 registered full-clause constants in `policy/card-scale-architecture.json` |

The IR instruction set (32 operations), event vocabulary, and runtime remain
compact and are not part of this consolidation. The composed forms
`ActivatedEffects`, `TriggeredEffects`, and `SpellEffects` already exist and
lower through `ability_spec/composed.rs`; this plan migrates the monolith
variants onto them rather than inventing a new representation.

## Delivery rules

- Apply the milestone 1 review's reservation discipline to every phase: name
  one serialization owner, inventory every needed version tag before work
  starts, and publish one coordinated boundary that consumer lanes rebase
  onto. No phase may advance an unpublished IR, catalog, ruleset, or wire
  boundary more than once.
- Changes that alter compiled evidence for existing cards regenerate that
  evidence exactly once per phase, in the integration lane. Card-lane commits
  never touch aggregates, trackers, cardpacks, or browser manifests.
- Fail-closed verification is not negotiable. No phase may relax complete-card
  promotion, compliance evidence, canonical and effective rendering gates, or
  the prohibition on runtime card identity.
- A one-card representation may survive consolidation only with a written
  representation decision recorded in the phase report, following the
  exception rule in the
  [rules and card development process](rules-development-process.md).
- Each phase lands with the focused gates it names and finishes at a full
  `scripts/verify.sh` boundary.

## Phase 1: measure the middle tier

Status: complete. The checked census and ratchet are recorded in the
[phase 1 report](middle-tier-alignment.md).

Extend `scripts/check-card-scale-architecture.py` and
`policy/card-scale-architecture.json` so middle-tier debt is counted, checked,
and ratcheted the same way native operations and full-clause constants
already are.

- Derive a cards-per-variant census from recorded card coverage: for every
  `AbilityAst`, `EffectSpec`, and `ActionKind` variant, the number of verified
  Oracle identities whose compilation uses it.
- Flag sibling clusters: three or more variants sharing a name root or
  differing only along a scope, subject, duration, rider, or comparator axis.
- Register today's single-consumer variants and sibling clusters in the
  policy file as named debt, exactly as `full_clause_constants` registers
  clause templates. The check rejects new entries; the lists only shrink.
- Report the census in the same place the audit reports set readiness so
  batch planning can see which variants the next cards would touch.

### Phase 1 acceptance

- The census, cluster detection, and ratchet run inside the existing
  `card-scale-architecture` verify stage with no new gate wiring.
- The policy file names every current single-consumer variant and sibling
  cluster; the working tree passes with zero unregistered debt.
- Adding a synthetic sibling variant in a scratch branch fails the check.

## Phase 2: one composition boundary

Status: complete. The coordinated versions, representation decisions, final
census, compatibility results, and verification timings are recorded in the
[phase 2 report](middle-tier-alignment.md).

Consolidate the registered debt from Phase 1 onto the composed forms in one
coordinated boundary owned by the integration lane. This is the critical
change of the plan; card import waits for it.

- Migrate the 30 `Activated*` monolith variants onto `ActivatedEffects` with
  parameterized `EffectSpec` parts. Migrate whole-sentence trigger and spell
  variants onto `TriggeredEffects` and `SpellEffects` compositions.
- Parameterize the `EffectSpec` damage-and-prevention family along its scope,
  subject, and rider axes. Keep each parameterization axis inside one rules
  domain; unify cross-domain behavior at the effect or filter layer, not the
  leaf.
- Re-express the single-consumer `ActionKind` opcodes compositionally where
  existing queries, selectors, actions, durations, and ordered effects can
  carry the rule, completing the intent of the card-scale cleanup. An opcode
  that genuinely cannot compose keeps a written representation decision and
  stays registered as debt.
- Reserve the catalog and IR tags for the whole boundary up front. Ordinary
  variant migration must not bump formats; retiring `ActionKind` opcodes
  rides the one reserved IR boundary.
- Regenerate evidence and publication artifacts once. All 331 verified
  identities must remain verified, all compliance cases must pass unchanged,
  and canonical plus unmodified-effective rendering must remain complete for
  every supported card.
- Migrate compiler emitters in staged commits behind the boundary; the
  recognition layer is untouched in this phase except where an emitter's
  output type changes.

### Phase 2 acceptance

- The Phase 1 census shows zero `Activated*` monoliths, zero whole-sentence
  `AbilityAst` or `EffectSpec` variants without a representation decision,
  and a strictly smaller registered-debt list.
- Exactly one coordinated version boundary was published, with the tag
  inventory and serialization owner recorded in the phase report.
- The full repository gate, the three-set publication checks, and the
  rendering gates pass; no support record regressed from verified.

## Phase 3: grammar productions over typed clause parts

Status: complete. The M3-A, M3-B, and M3-C grammar preflights and their
completed waves and measured recognition gains are recorded in the
[phase 3 report](middle-tier-alignment.md), and the remaining
domain gates are part of the [milestone 3 procedure](early-expansions.md#milestone-3-high-reuse-foundations-40-cards).

Convert clause recognition from whole-sentence templates to productions over
typed sub-parsers, in the direction the
[Oracle compiler design](oracle-compiler.md) already specifies. Productions
emit the composed forms from Phase 2.

- Build or extract typed sub-parsers for the recurring clause parts: subject
  phrases, target phrases, quantities and computed amounts, conditions,
  durations, and object filters. Each sub-parser produces existing typed AST
  parts and rejects ambiguity as an error, per the compiler design.
- Rewrite recognition domains as productions composed from those parts,
  starting with the domains whose registered full-clause constants block the
  most remaining ARN and ATQ identities according to the audit's ranked
  semantic clusters.
- Each converted domain retires its full-clause constants and template
  matches from the policy registry. The registry only shrinks; new
  recognition code uses productions from the first line.
- A production that emits an unchanged AST for an already-verified card is
  evidence-neutral; prove this with the deterministic cardpack comparison in
  the set gates rather than re-verifying cards by hand.
- Re-run the checked audit after each converted domain: productions widen
  Route A, and the batch queue in the early-expansions plan should be
  re-ranked on the new numbers.

### Phase 3 acceptance

- Before each milestone 3 batch starts, its complete recognition domain is
  converted or rechecked against the batch: damage and prevention for M3-A,
  upkeep and counters for M3-B, and temporary and static characteristics for
  M3-C. Wave 1 satisfies the upkeep/source-counter core and only the
  counter-backed prevention and animation subsets; it does not satisfy the
  other two batch gates.
- The full-clause constant registry and `strip_prefix` census are strictly
  smaller after every wave, and the audit shows a measured increase in
  Route A identities among the remaining 123 cards.
- No recognition change altered any verified card's compiled evidence except
  through an explicitly reviewed correction.

## Phase 4: replaceable-event coverage

Status: complete. The blocker inventory, representation decisions, and complete
serialization reservation are recorded in the
[phase 4 report](middle-tier-alignment.md).

The six `ProposalKind` members (damage, life change, zone move, draw, counter
change, token creation) bound everything a replacement or prevention effect
can intercept, and `ensure_event_proposal_resolved` guarantees interception
only for events that flow through proposals. Widen that set before the
replacement-heavy milestone 4 batches need it.

- Audit the remaining 123 identities' blockers for replacement-shaped
  clauses and enumerate the event families they intercept. Tap and untap,
  discard, and as-enters choices are the expected first wave.
- Route each new family through the proposal pipeline with its own
  `ProposalKind`, reserving all needed tags as one coordinated extension per
  the delivery rules.
- Teach the audit classifier to recognize replacement-shaped clauses over
  unproposed events and classify their first consumer conservatively, the
  same way it now emits `random:outcome` and `visibility:hidden-zone`.

### Phase 4 acceptance

- Every replacement-shaped clause in the remaining ARN and ATQ audits either
  names an existing `ProposalKind` or a scheduled one; none is classified
  Route A on the strength of an unproposed event.
- Foundation cases prove interception, ordering, and the unconsumed-effect
  failure path for each added kind.

## Phase 5: engine and kernel cost alignment

Status: complete. The audit, format reservation, implementation increments,
measured results, and full boundary verification are recorded in the
[phase 5 report](middle-tier-alignment.md).

Independent engine and host work that removes costs which scale with state
or catalog size. Nothing here gates card import; schedule it alongside card
milestones as capacity allows.

- Dependency-aware layer ordering. `LayerPart` already records
  `depends_on`, `reads`, and `writes`, but characteristic derivation sorts by
  layer and timestamp only. Implement the dependency ordering within each
  layer per CR 613.8 while the continuous-effect population is small, and add
  a per-object applicability index or dirty tracking so derivation stops
  scanning every effect in the state for every object.
- Interpreter internals. Replace the `BTreeMap` register file in the program
  evaluator with a dense vector sized from the verifier's register count, and
  charge the deterministic work units at runtime that the
  [effect IR design](effect-ir.md) and `design/spec.md` section 6 already
  require, using the verifier's static work model as the price list.
- Kernel fast path. `vizier_game_run` restores the cardpack and checkpoint
  and revalidates the full state on every command. Add a resident fast path
  to the game-core ABI keyed by cardpack and state hash that reuses the live
  kernel when the caller's expected hashes match and falls back to full
  restore otherwise; the stateless contract survives because restore always
  remains available. Split full-state validation into the checked execution
  mode that `design/spec.md` section 12 defines, keeping cheap invariants in
  the production path. The Merkle hash profile from the
  [hash benchmark](hash-merkle-benchmark.md) stays parked and joins this
  phase only if measured replay or hashing time misses its budget.

### Phase 5 acceptance

- Layer ordering has foundation cases exercising a dependent pair in both
  timestamp orders; derivation no longer scans unaffected effects, shown by
  the transition profiler.
- The evaluator passes the existing program fixtures with the vector register
  file, and a hostile-length `ForEach` exhausts its runtime work budget in a
  test.
- The resident kernel path replays the browser transcript suite with
  byte-identical outputs to the restore path, and the per-command transition
  profile shows the decode and validation cost removed from the fast path.
- All spec section 12 latency and replay targets still pass on the pinned
  reference environment.

## Phase 6: card-import process update

Status: complete. The automation, process decisions, M2-A measurements, and
full boundary verification are recorded in the
[phase 6 report](middle-tier-alignment.md).

Update the import workflow after the critical changes so the remaining 123
identities and every later set are added against the aligned abstractions.
This phase completes the process fixes the milestone 1 review started.

- Automate promotion. Extend `scripts/check-card-increment.sh` so that when a
  card's cases pass, the tool writes the support shard and syncs the evidence
  shard itself, fail-closed: it records only what it just proved, and a hand
  edit is no longer part of the ordinary card loop.
- Update the [rules and card development process](rules-development-process.md):
  new middle-tier variants require a failed composition attempt against the
  Phase 1 census plus a registered representation decision; parser additions
  are productions over the Phase 3 clause parts; the route table sends
  unproposed replacement events through Phase 4 machinery.
- Carry the milestone 1 review's measurement obligations into the tooling:
  scaffold records require route and delivery scope before work starts, and
  batch close reports record representation-review start and per-card focused
  evidence time so per-route medians exist from milestone 2 onward.
- Validate with milestone 2 batch A. The parsed fast-path batch runs through
  the updated process against the aligned representation, measuring the
  Route A cost the composition boundary was meant to buy. Running it before
  Phase 2 would validate a representation about to change and pay the
  evidence churn twice; that is why this plan holds it.

### Phase 6 acceptance

- A dry-run scaffold and merge-order test pass for milestone 2 batch A under
  the updated process, with no hand-edited shard in the loop.
- The process document, the early-expansions plan, and the active tracker
  agree on commands, gates, and ownership; per-route timing fields are
  present in the batch close template.
- Milestone 2 batch A publishes with per-route timings recorded, and its
  Route A median cost is at or below the milestone 1 batch A level
  (3.6 minutes per card), demonstrating the fast path on the aligned
  representation.

## Measurement

Track these across the plan and report them in each phase report:

| Question | Measure |
|---|---|
| Is the middle tier converging? | Variant counts and registered-debt list sizes per tier, cards per variant distribution |
| Is recognition generalizing? | Full-clause constants and `strip_prefix` census, Route A share of the remaining 123 identities after each Phase 3 wave |
| Did alignment buy throughput? | Per-route minutes per card and files per card in milestone 2 versus milestone 1 |
| Did consolidation stay safe? | Verified-card count, compliance pass rate, rendering completeness, escaped defects after each boundary |
| Did engine costs improve? | Transition profiler percentiles, replay events per second, per-command decode and validation cost on the kernel fast path |

## Commit and push cadence

Follow the cadence in the [early-expansions plan](early-expansions.md):
foundation commits with their cases first, consumer commits second, one
generated publication commit per boundary, full verification at every
systemic boundary, and an immediate push after each verified publication
commit. Phases 1 and 2 are systemic boundaries; Phase 3 waves and Phase 4
extensions are foundation boundaries; Phase 5 items are ordinary engine
increments; Phase 6 lands with the milestone 2 batch A publication.
