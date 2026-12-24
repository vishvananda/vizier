# Shared backend transition

Status: active

Owner decision, 2026-10-09: card workers implement in the combined backend,
so that as many Magic-style abilities as possible run in another game without
a second implementation. This page is the operator's plan for moving the card
pipeline onto the merged tree, the rules the workers follow from the first
pin on it, and the porting pass that follows. The shared owners themselves
are described in [code structure](code-structure.md) and the extraction
record in [kernel extraction](kernel-extraction.md).

## Lowering reset

Owner direction, 2026-12-11: the
[Oracle lowering reset](oracle-lowering-reset.md#sharing-with-another-game)
moves Magic's lowering off `EffectSpec` and `EffectPrimitive`. Lowering
adds no primitive, and the porting pass at the end of this page stops.
The reset removes `vizier-content-text` in its
[phase 3](oracle-lowering-reset.md#3-retire-the-matcher-pipeline), so the
text test of the rubric no longer has a base crate to place code in. A
game that pins a vizier commit takes over what it still needs when it
moves its pin.
The [placement rubric](#placement-rubric) still decides where a new
procedure lives. The shared-owner rule for `EffectPrimitive` under
[rules from the first pin](#rules-from-the-first-pin) stays enforced until
the gates change in reset phase 0.

## The merged tree

The integration worker merges three lines in a separate worktree: backend
`main`, the editor backend and the shared rules branch. The pipeline moves its
base only to a descendant of the current base and the integrator targets
`main`, so the merged tree is landed by fast-forwarding `main` to it once it
contains `main`; nothing in the pipeline's configuration changes.

Gating the shared-rules commit `e184c87e05` on alpha before alignment finished
found what the final tree must fix: two design links to files outside this
repository (the structure gate is fatal for every editor on that base), the new
`scripts/tests/test_card_evidence_v1.py` missing from
`policy/python-test-lanes.json`, and derived set audits regenerated with the
shared census names (`EffectPrimitive::Draw` for `EffectSpec::Draw`) in 201
of 210 sets. Format, the card-scale architecture check and workspace clippy
(130 s on alpha) pass on it.

## Landing

Pause only for the mechanical landing; merge work never holds the pause.

1. The pause watcher is armed on the open batch. When it submits, staging
   pauses; the batch still publishes and no new batch starts.
2. Catch-up merge of whatever `main` gained since the merged tree's base, with
   derived artifacts regenerated. It starts from the batch's submitted head as
   soon as `integration-submitted` appears, before publication. If it is not
   clean within thirty minutes of the pause, staging resumes and the next
   boundary is the target instead.
3. In the pause: receipt, structure, engine lane and the integrator's narrow
   preflight on the merged tip; push; fast-forward `main`; switch the runtime;
   advance the base; resume. The full gate runs right after, in parallel with
   the first batch's own preflight.

## In-flight packets

A deterministic triage merges every reviewed candidate onto the new base and
runs its cases natively and through PlayerView. Against `e184c87e05`, 28 of 47
reviewed candidates were classified when this page was written: 6 clean, 18
conflicting, 3 failing their own cases natively, 1 failing to build; the card
packets were the clean ones and the foundations the rest.

- Clean candidates integrate unchanged. Those implemented Magic-only
  mechanics in Magic-only places, which stays legitimate; porting them later
  costs less than a second model turn now.
- A conflicting, non-building or failing candidate is superseded with
  `rebase-reviewed`: the successor starts on the new base from a three-way
  rebased draft, and its editor works under the rules below. Admissions hold
  until those successors are dispatched, so the backlog does not grow while
  it is converted.
- Running editors finish and their candidates are triaged the same way;
  queued and parked packets are released and planned again on the new base.

## Rules from the first pin

[card-worker.md](agents/card-worker.md#shared-owners) states
them for editors and reviewers; the foundation job specification and the
review prompt repeat them, and the editor's `gates` runs
`scripts/check-kernel.sh` whenever a kernel crate changes. The dependency
policy (`scripts/check-dependencies.py`, in the editor's kernel gate stage,
the integrator's fast tier and the full gate) rejects a kernel crate that
depends on a game crate or whose Rust names a Magic type.

- A game-neutral procedure is implemented once in `vizier-engine`, generic
  over the state-access and rule-hook traits, with a contract test in
  `vizier-engine-testkit`; `vizier-magic` supplies Magic's hook and vocabulary.
- A game-neutral effect is a shared `EffectPrimitive` variant in
  `vizier-content-text`, reached by Magic as `EffectSpec::Primitive` with its
  hash tags and operand encodings kept, so committed hashes and wire bytes do
  not move. No new Magic-only `EffectSpec` variant for a neutral verb.
- Magic's combat, mana, phases, layers, state-based list, keywords, Oracle
  recognizers and decoders stay Magic's.
- The integrator keeps the shared owner when two candidates add the same
  thing in different places and names any Magic-only owner review let through
  in the merge commit, for the porting pass.

## Placement rubric

Workers decide with the one-sentence test in card-worker.md: if another game
could call it unchanged, it is shared; if it names a Magic concept, it is
Magic's. Reviewers, the integrator and the porting pass apply the same test
as an ordered list when the sentence does not settle a case; the first test
that decides wins. It is also the rubric for a game that ships from its own
repository: base is what that repository's CI builds and tests with no Magic
crate checked out.

1. **Substitution.** Strip every Magic term from the code. If what remains
   still names its subject (a region, a resource unit, a cost component, a
   trigger, a counter kind, a decision), it is base. If it only means
   something as a zone name, a step, mana, a combat role or a keyword, it is
   Magic.
2. **Procedure versus vocabulary.** Algorithms over the state-access and
   rule-hook traits (zone-change batches, payment planning, trigger
   placement, replacement, the state-based fixpoint, projection, query
   aggregation) are base. Closed enums and tables (zones, steps, resource
   kinds, action and query kinds, keyword lists) are the game's rows in
   base's registries. Base owns the registry; games own the rows.
3. **Dependency direction.** Base never depends on a game crate; a game
   reaches base only through public API. If base needs a `pub(crate)` from a
   game, or a game needs one from base, the line is in the wrong place. The
   dependency policy enforces the first half in the turn; the repository
   boundary enforces it structurally after the split.
4. **Build cost.** Base builds and runs its own tests with no game present:
   `check-kernel.sh` rung 1 with the reference game, under thirty seconds.
   Anything that pulls a game-sized dependency into base's test build is
   misplaced, whatever it is called.
5. **Serialization.** A type that appears in a game's wire or checkpoint
   encoding belongs to that game's version ledger, unless it is the shared
   envelope (recipient checkpoint header, knowledge, history, the
   `PlayerView` envelope with its per-game arm). A base codec change is a
   format step for every game, which is a reason to keep base's serialized
   surface small.
6. **Text.** Framework (segmenter, syntax-form registry, decoder core, token
   builder, coverage, round-trip report), clause shapes, envelopes, the
   selection algebra and its layered parser, and gap diagnostics are base;
   base holds no phrases. Every dialect owns the rows that spell a shape,
   such as Magic Oracle; another game's dialect is that game's table even
   where it copies Magic wording. See
   [shared rules-text grammar](rules-text-grammar.md).
7. **Tests.** The contract kit and the reference game are base; each
   conformance corpus is its game's. A base change is proven by the kit;
   game suites are landing gates, not base's development loop.

The grey zones resolve the way the integration already resolved them:
`vizier-rules` splits into generic IR and verifier (base) and Magic's
action, query and restriction vocabularies (Magic namespace tables);
`vizier-content-magic` into artifact codec (now `vizier-content-codec`), hashes,
registries and catalog compiler (base) and the face schema, layout and target predicates (game,
selected by the game-module descriptor); `vizier-game-core` into the
PlayerView host, session, transport and WASM ABI (base) and the
`MagicEngine` construction (game); compliance into syntax, framing and fact
grammar (base) and parse, fixture, execute and observe (game); search into
the algorithms (base) and `SearchPosition`, evaluator and features (game).

The porting pass below happens before any split, while everything is one
tree. The continuous predictor that the split stays an extraction is the
dependency policy's Magic-identifier check on the kernel crates: a kernel
procedure that needs `ZoneKind`, `PhaseKind`, a `Mana*` type or another
Magic type has not been made generic, and the check names the line in the
editor's turn.

## EffectSpec: the basics first, then a porting pass

The shared branch moved `Draw` and `DealDamage` out of Magic's `EffectSpec`
(263 variants) into `EffectPrimitive<D, R, N, T, K>` behind one new arm,
`EffectSpec::Primitive`, with Magic's hash adapters matching the primitive and
keeping the existing tags. The only derived change was census names. That is
the mechanism, and it lands with the merged tree; the one hot "split" of
`EffectSpec` into a neutral core and a game extension is replaced by it.

The remaining variants move afterwards in groups of five to ten by family,
each group one packet through the normal integrator, each representation-only
with tags preserved, in this order: continuous stat modification, counters,
prevention shields, keyword grants, zone moves, life, then the rest. A group is scheduled when no in-flight
foundation constructs or matches its variants (a search of the reviewed
candidates' diffs answers that), and the first groups follow the rebase wave,
when in-flight foundations are fewest. Only a primitive that needs operand
kinds Magic lacks touches codec tag space; that case is batched into a
declared format step under
[serialized boundary admission](serialized-boundary-admission.md).

The same pass moves game-neutral procedures that landed in `vizier-magic` into
`vizier-engine` by seam, when another game needs them; the card-scale
census should report, per registered family, whether its engine owner is
shared and its effect is a primitive, so the backlog is a number.

The [existing effect porting plan](shared-effect-porting.md) now supplies the
initial six packets and their acceptance checks. Its read-only report joins
the verified census with actual primitive ownership and reviewed runtime
families, retaining unreviewed effects explicitly. It also checks candidate
diffs before scheduling. The first stat packet currently overlaps reviewed
foundations; use a fresh scan after their rebase/landing wave.
