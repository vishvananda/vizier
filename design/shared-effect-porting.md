# Existing effect porting

Status: active

This is the existing-code pass in the [shared backend transition](shared-backend-transition.md#effectspec-the-basics-first-then-a-porting-pass).
New card work already follows the shared-owner rules. An authoring port and a
runtime extraction are separate deliverables: neither implies the other.

## Inventory and packet order

`scripts/shared_backend_porting.py` reports every defined effect against the
verified card-scale census. It reads primitive ownership from the shared enum
and runtime review from [the family registry](../policy/shared-effect-porting.json).
The registry records evidence paths and the intended boundary for each family.
An unlisted effect is explicitly unreviewed, not automatically extraction debt.
The runtime status describes the family as a whole; it does not certify each
individual variant's execution path.

Baseline `7a20b24228` has 287 defined effect verbs, 285 used by the 5,545-card
census. Two verbs are shared primitives. Of the remaining 285 game-owned
verbs, this first pass schedules 27 in six families; 258 other verbs still
need classification. Game-specific procedures and compound envelopes can
legitimately remain in Magic.

| Order | Family | Variants | Cards using the family | Runtime review |
| --- | --- | ---: | ---: | --- |
| Existing | Draw and damage | 2 | 782 | Partly shared; draw staging remains |
| 1 | Continuous stat modification | 7 | 1,129 | Shared arithmetic, game-owned selection and layers |
| 2 | Counters | 6 | 244 | Shared bags/deltas, game-owned mutation and entry policy |
| 3 | Prevention shields | 2 | 119 | Shared shield/interception procedures, game-owned predicates/riders |
| 4 | Keyword grants | 4 | 286 | Game-owned mutation; keyword rules stay game-owned |
| 5 | Zone moves | 6 | 195 | Shared transitions, game-owned selection and follow-ups |
| 6 | Life | 2 | 110 | Game-owned proposals, replacement and triggers |

Card counts are distinct within a family and overlap between families. Smaller
families stay cohesive rather than padding a packet to five variants. This
table is a dated baseline; the report computes current counts without editing
the census or changing worker state.

## First packet: stat operands

The exact initial set is `Pump`, `StaticPowerToughness`,
`CountScaledPowerToughness`, `PowerToughnessByCounters`,
`StaticDefinePowerToughness`, `SetBasePowerToughness` and `PumpObjectSet`.

Use neutral characteristic modification/definition operands in shared text,
with game-owned characteristic keys and expressions. Selectors are the base
[selection algebra](rules-text-grammar.md#selection) over game characteristic,
region and extension leaves, lowered to each game's existing encoding. Keep set and
add distinct, and preserve absent-characteristic behavior. Magic continues to
own power/toughness vocabulary, layer ordering, combat/color filtering and
keyword riders. In particular, copying `PumpObjectSet`'s Magic fields into the
kernel unchanged would not satisfy the placement rubric.

The first packet changes representation only. Every compiler adapter must
type-check; unavailable forms use an uninhabited leaf or an explicit admission
error. Admitting new card forms is a later caller change, not an excuse to
widen admission silently. Do not add a temporary second stat-effect
implementation. Neutral runtime procedures move separately when another game's
caller needs the seam.

Preserve each existing semantic tag and operand order through the Magic hash
adapters (`hash_program_effect_tail`, `hash_program_common_effect`,
`hash_program_static_effect`, `hash_program_combat` and the count-scaled
helper). Numeric leaves, recipient selection, duration and count timing must
remain identical. Do not combine this packet with a rules fix, new card support,
codec changes or runtime scheduling changes.

## Scheduling against live workers

The transition plan requires no in-flight foundation to construct or match a
selected variant. The read-only October 9 scan found three foundation overlaps
for packet 1:

| Candidate commit | Packet suffix | Variant |
| --- | --- | --- |
| `2158d480ea` | `0c9a501a3a4a6601362029b46bd89a36` | `Pump` |
| `4ab99f1809` | `a8f9d3a5836154a284f0b5ca2769d25d` | `Pump` |
| `7da8238ec8` | `b949267a199ba294fe8b0fcefeb3620e` | `StaticPowerToughness` |

The consumer candidate `d3d7f1d085` also changes a
`StaticPowerToughness` use. Counters, grants, moves and life have overlaps too.
The follow-up scan of 62 active candidates retained these overlaps and found
no candidate without an inspectable commit. Prevention had no observed
overlap. These are observations, not a live task queue or a reason to interrupt
workers. No effect variants were moved in the inventory pass; the stat family
remains first in the planned order.

Run locally for inventory only:

```sh
python3 scripts/shared_backend_porting.py > /tmp/shared-porting.json
```

On the staging host, add the live database and the repository containing its
candidate objects:

```sh
python3 scripts/shared_backend_porting.py \
  --staging-db "$HOME/vizier-optimistic-state-20260911-CvOziJ/staging.sqlite" \
  --candidate-repo "$HOME/vizier-optimistic-canary-20260909" \
  > /tmp/shared-porting-live.json
```

The report refuses stale or invalid census data. It scans added and removed
Rust lines in every active candidate, including consumer packets, and records
exact base/head commits. Bare variant tokens also count, so comments may
require manual dismissal. Running work, unavailable objects and unknown active
statuses remain unknown; they cannot produce a clear scheduling result. No
database argument means overlap was **not checked**, not that it is clear.
Report schema 2 keeps authoring status separate from overlap status: a ported
family still checks every member against candidates before landing. Schema 3
adds the explicit placement review below without changing those overlap checks.
Schema 4 separately records reviewed game envelopes that carry a shared operand.
They remain game-owned effects, retain their runtime status and still participate
in overlap checks; they are not counted as additional shared primitives.
When a port adopts a neutral name, the family records `legacy_names`; both
names are scanned and old-name hits still block the corresponding shared verb.

A no-overlap result is only a predictor: inspect aliases or indirect shared
helpers in changed files, check active worker work, and repeat at packet start
and landing. The command neither reserves a family nor fetches objects,
reconfigures workers, pauses the pipeline or submits a packet. Resume packet 1
when the overlapping candidates have landed, been released or been explicitly
coordinated out of the family, using their landed base.

## Acceptance for each representation-only packet

1. Capture the baseline compiled catalog/hash results for all supported cards
   and the focused cases for every selected variant, including zero-use
   registered variants. Retain the exact base and source inputs.
2. Move the neutral owner; update every constructor, match, walker and hash
   adapter. Remove the old owner. Keep enum boundary mappings exhaustive and
   reject unknown numeric wire tags as before.
3. Exercise the shared authoring contract without a game dependency. Check every
   compiler adapter and run the kernel/dependency gates. For a runtime seam,
   add engine-testkit contracts over game hooks, including suspension where
   applicable.
4. Recompile and compare baseline catalog/program hashes and encoded artifacts.
   A representation-only extraction must preserve them. Run affected native
   and PlayerView compliance cases on the same candidate, plus compiler
   round-trip/admission tests. Run the normal integration gates before landing.
5. Refresh census and source evidence through their generators. Review derived
   changes; only intended ownership/label changes are permitted. Update the
   family registry and report, recording runtime work separately.

If the new operand needs a format change, stop treating it as a representation
port and use [serialized boundary admission](serialized-boundary-admission.md).
Do not mask changed bytes by updating expected hashes.

## Prevention extraction, October 9

The first implementation packet takes the two prevention effects, which had
no observed overlap in the 62-candidate start scan, while stat foundations
were still in flight. The planned stat priority remains unchanged. A later
scan found active and queued rebases; landing clearance must be rechecked
after those unknowns can be inspected.

`PreventDamage` and `ReplaceDamage` now use the shared `EffectPrimitive<G>`
authoring vocabulary. Magic supplies its existing numeric, recipient, source,
kind and rider types. Tags 45 and 91 and their operand ordering are unchanged.
Runtime actions, admission and serialized boundaries are unchanged. Runtime
ownership remains partial in the family registry.

The generator reproduces byte-identical packs and source evidence for all
5,545 MTG cards. Census card rows are identical; only the source fingerprint
changes. There are now four shared primitives and 25 priority variants still to
port.

Implementation commit: `23be4cf997`. Validation includes 883 compiler/shared-text
tests, one existing ignored test and 307 kernel tests. Workspace checking, strict
Clippy, format, architecture and dependency checks pass.

All 9,964 native and the same 9,964 PlayerView conformance cases pass, with zero
failures, unsupported cases or engine faults. The case IDs, paths and expected
outcomes match each other and the previous validated baseline. This includes
1,405 expected-illegal cases. Both runs use the immutable adapter with SHA-256
`1e66fff76588a409a46f36259d0d45c75bbe22a3fbdd98f7082727f9a5a727ff`.
`paired-identity.json` binds both reports, the baseline identity comparison and
the source snapshot. All 55 changed Rust files match the snapshot exactly;
subsequent local changes are report, policy and documentation only.
The canonical backend Rust gate passes all 4,896 executed tests, with the same
seven ignored tests as the baseline and zero failures. The 5,099-test inventory
includes the separate 196-test bot lane, which is outside this backend gate.
`rust-backend-results.json` records every executed identity and result.
The accepted canonical inventory adds only the shared shield contract test,
with no removals. The normal gate's selection check matches the retained
execution against that generated inventory.

The post-test read-only scan still has no prevention overlap among inspectable
candidates. Its five running rebases were also inspected directly, including
untracked Rust sources and the foundation's extracted source-effect helper;
none constructs or matches either prevention variant. Thirty queued rebases
remain unknown to the automatic scan. This is a validated local packet,
not a completed main integration or a reservation against later worker changes.
Recheck current worker work immediately before landing. The other five priority
families, comprising 25 variants, remain to be ported.

## Stat operands: first five forms

The stat family remains seven effects. `Pump` and `StaticPowerToughness` still
overlap active work, so the next representation packet takes the other five:

| Existing Magic form | Shared node |
| --- | --- |
| `CountScaledPowerToughness` | `ScaleCharacteristics` |
| `PowerToughnessByCounters` | `ScaleCharacteristicsByCounters` |
| `StaticDefinePowerToughness` | `DefineCharacteristics` |
| `SetBasePowerToughness` | `SetBaseCharacteristics` |
| `PumpObjectSet` | `ModifyCharacteristicsOfSet` |

At packet start, the current candidate diffs, five running rebase worktrees
(including their untracked Rust files), and the original candidate diffs for
all thirty queued rebases have no observed use of these five forms. The active
foundation's moved source-effect helper uses `Pump` and object counters, which
remain untouched. These observations do not reserve the family; recheck before
landing. The two overlapping stat forms remain required follow-ups.

The shared `CharacteristicValues<K, V, N>` preserves ordered slots and missing
values with a game-owned key vocabulary. Magic fixes its two slots to power
and toughness; the neutral container and effect node also support other keys
and arities. Shared code neither evaluates nor normalizes the expressions.
Set/define and additive operations remain distinct. Color, combat-role and
object-set filters move to Magic's selector leaf, alongside its existing
keyword rider and count-source policy.

The five-form extraction is implemented and validated locally. Catalog bytes,
hash tags and operand order
are preserved. The census changes only the five names above and its source
fingerprint.

The generated census passes that exact comparison. The compiled packs and
source evidence are byte-identical to the validated prevention baseline.
The architecture baseline rekeys the three renamed effects it already recorded
(`StaticDefinePowerToughness`, `SetBasePowerToughness`, `PumpObjectSet`) and
regenerates only their `EffectSpec` name clusters. Its 229 registered effect
entries, per-effect card counts, other tiers and other debt remain unchanged;
this is a name migration, not a new representation allowance. The two other
renamed effects were absent from that older baseline. The architecture checker
itself and its rejection rules are unchanged.

Workspace checking,
strict Clippy, formatting, the shared contract tests and the architecture check
pass. Native and PlayerView conformance each pass all 9,964 cases. Exact case
IDs, paths and expected outcomes match each other and the validated prevention
baseline, including 1,405 expected-illegal cases. `paired-identity.json` binds
both reports to the immutable adapter and frozen source. Both kernel rungs
pass. The canonical backend gate passes 4,898 tests, with seven existing ignored
tests and zero failures. All 4,905 executed identities match the accepted
inventory; its separate 196-test bot lane remains outside this backend gate.
The inventory adds only the two game-free characteristic contract tests and
removes none. All 56 changed Rust files match the frozen validation source.

The final read-only review has no selected-form overlap among inspectable
candidates, four running worktrees (including their untracked Rust sources),
or the original candidates for 27 queued rebases. The newly running Exploit
foundation's lowering and changed helpers use counter/keyword forms retained
in Magic, not these stat forms. Unknown automatic statuses remain unknown;
the manual review is dated evidence, not a reservation. Main is still
`7a20b24228`; worker state and configuration are unchanged.

There are now nine shared primitives and twenty priority effects still to
port: two stat forms, six counter forms, four keyword forms, six zone moves
and two life forms. The remaining family overlaps and normal main integration
still need resolution. This packet does not complete the porting goal.

## Counter operands: player application and distribution

The counter family remains six forms. The next packet moves
`ApplyPlayerCounters` and `DistributeCounters` into `EffectPrimitive<G>`.
Their player selection, numeric vocabulary, allocation constraints and decision
timing remain game-owned. The counter-kind leaf is shared with counter-scaled
characteristics. This changes authoring representation, not proposal dispatch,
replacement processing, counter bags or the distribution continuation.

The source/object counter forms still overlap active foundations. Keep the
entry-counter forms together; entry timing and variable binding remain game
policy. Those four forms remain required work. The start review found no use
of these two selected forms in current inspectable candidates, four running
worktrees (including untracked Rust), or the original candidates of 27 queued
rebases. Repeat the review before landing; this observation reserves nothing.

The two-form extraction is implemented. Magic retains both existing hash tags
and operand order. The compiled packs and source evidence are byte-identical to
the stat packet; census card rows are unchanged, with only
the source fingerprint regenerated.

Strict workspace
Clippy, formatting, architecture, dependencies and both kernel rungs pass.
All 46 shared-text tests pass, including the new game-free counter contract;
the 13 porting-report tests also pass. Native and PlayerView conformance each
pass all 9,964 cases. Their exact IDs, normalized paths and expected outcomes
match each other and the stat baseline, including 1,405 expected-illegal cases.
`paired-identity.json` binds the reports to the immutable adapter and snapshot.
All thirteen changed Rust files match that frozen source.

The canonical backend inventory is covered by 4,899 passed tests and the same
seven ignored tests as the baseline. The initial full run timed out one Aura
test at its unchanged 300-second limit, leaving 21 later tests in that batch
unexecuted. An isolated diagnostic passed those 21 but timed out the Aura test
again. Reproducing the original 32-test batch with the same executable, order
and per-test limit passes every case; the Aura test takes 277.5 seconds versus
282.5 in the earlier baseline. No source, test or timeout changes were needed.
`rust-backend-results.json` retains the original failure and retry identities;
`canonical-selection.json` verifies their combined coverage against the accepted
inventory. This is packet evidence, not a successful initial full invocation
or a completed full repository integration gate.

The final read-only review has no selected-form overlap among inspectable
candidates, two running worktrees (including their untracked Rust sources),
or the original candidates for 26 queued rebases. The new Collect Evidence
helper delegates to the retained object-counter form, not either selected node.
Automatic unknown statuses remain unknown; this dated review does not reserve
the forms against later worker changes. Main remains `7a20b24228`. Integration
still requires a fresh overlap review and the normal full repository gate,
including browser and WASM checks. Worker configuration remains unchanged.

There are now eleven shared primitives and eighteen priority forms left:
two stat forms, four counter forms, four keyword forms, six zone moves and
two life forms. Runtime ownership remains separate and unchanged.

## Zone operands: selected sets and attached objects

The next packet extracts `MoveObjectSet` and `MoveAttachedObject`. The zone
family remains six forms. Target/source movement and resolution-object movement
retain active or queued overlaps; source-follow-up composition remains a game
envelope to review with source movement. Those four forms remain required work.

The start review on `181714b144` found no selected-form use in inspectable
candidates, two running worktrees (including untracked Rust), or the original
candidates of 26 queued rebases. This is dated evidence, not a reservation;
repeat the review before landing.

The shared nodes retain game-owned destination, selection and attachment-policy
leaves. `MagicMovementSetSelection` keeps the set filter and optional owner
reference together. `MagicAttachedMovementPolicy` keeps tapped entry and library
shuffling in Magic. Existing hash tags, operand order, selection timing, owner
queries, destination placement and incarnation rules must remain unchanged.
No runtime transition or admitted card form is added by this representation
change.

The extraction is implemented locally. The compiled packs and source evidence
are byte-identical to the counter packet; census card rows are unchanged, with
only the generated source fingerprint updated. The canonical test inventory
adds one shared movement contract test and removes none. Strict workspace
Clippy, formatting, architecture and dependency checks pass. Focused compiler,
shared-text, compliance and structured-content checks pass 899 tests,
with one existing ignored test and no failures. Both kernel rungs pass,
including all 307 kernel tests.

All 29 changed Rust files
match the frozen snapshot. Native and PlayerView each pass all 597 affected
cases, including all 47 registered cases for the 17 supported cards using these
forms. Their exact case IDs, paths and expected outcomes match each other and
the counter baseline, including 87 expected-illegal cases. The immutable adapter
has SHA-256 `2b54996db7f8486cd6dffb259007676513aef4fd95e8b85b8fa697ddfdf028ad`.
`paired-identity.json` and `commit-binding.json` bind this focused packet proof
to `329afe3d3c`; it is not a full-corpus or final integration pass. The earlier
full repository gate for `181714b144` was intentionally superseded after the
exact merged gate started. Its exit status is 130; its retained completed stages
do not constitute a full pass or certify subsequent changes.

The repeated read-only review still finds no selected-form overlap in
inspectable candidates, two running worktrees and the original candidates of
26 queued rebases. The running Exploit and Collect Evidence helpers use
retained counter and keyword forms. Main remains `7a20b24228`. These dated
observations do not reserve the forms or clear later integration. Worker
configuration remains unchanged.

There are now thirteen shared primitives and sixteen priority forms still to
port. This two-form packet does not shrink the six-form zone family or complete
the goal. Runtime ownership and the final integration gate remain separate.

## Main overlay integration, October 10

Main advanced to `8501eb239b` with append-only compliance overlays, two
regression tests and the corresponding characterization event chains. The
integration preserves the new overlay identity behavior alongside the shared
effect operands. The only merge conflict was the generated test count and
fingerprint; the canonical generator confirms the union of both parents at
5,105 tests, with no removals. The characterization changes come from main's
`0e7a4db469`; the extraction does not rewrite those expectations independently.

The regenerated census is identical to the movement packet, including its
source fingerprint. The compiled packs and source evidence
remain byte-identical to the validated packet baseline. The architecture
check passes. The full gate runs
on the exact merge commit. Earlier packet and full-gate results remain
bound to their own revisions. This integration does not clear the remaining
worker overlaps or change worker configuration.

### Combined gate and CPU-budget investigation

The exact merge commit `55a445c30b` passes all 35 correctness stages, including
the canonical backend Rust selection, both conformance modes, WASM, TypeScript,
web unit, product and browser checks. The source stayed clean. The selection
contains 4,909 backend test identities; the other 196 inventory identities
belong to the separate bot lane. Native and PlayerView each pass all 9,964
cases, including 1,405 expected-illegal cases, with matching IDs, paths and
outcomes against the prior baseline.

The overall gate nevertheless exits 1: seven native cases exceed the unchanged
6-second process-CPU limit, at 6.58–7.36 seconds. These are the first cases in
fresh adapter workers, which pay the lazy base-compilation cost. The original
report and failed audit remain in that evidence directory; this run is not a
successful integration gate.

The diagnostic evidence is retained separately. Four alternating trials
on exact merged and main adapters run the same eight cases in eight fresh
processes. All 32 pass within 4.73 CPU seconds; both versions have medians near
4.55 seconds. The containing `EffectSpec`, `AbilitySpec` and `AbilityAst` sizes
are identical. A full native replay with the same merged adapter then passes
all 9,964 cases and CPU budgets, with a maximum of 4.81 seconds. The replay
preserves the original case identities and outcomes. These results do not show
a port-related startup regression, but they do not erase the original failure.

The complete gate retry passes on unchanged `55a445c30b`, with the same
selection, limits and concurrency. Separate evidence is retained for the
retry. Both
`verify.status` and `audit.status` are zero. All 35 stages pass, and
`full-gate-identity.json` binds the clean source, canonical test selection,
immutable adapter and paired reports to that commit. The adapter SHA-256 is
`e7749bfdda610ffd4fe0c555804c1c2cfd94440f4a3a9dda25963587c175e72f`.

Native and PlayerView each pass all 9,964 cases, including 1,405 expected-illegal
cases. Their IDs, normalized paths and expected outcomes match each other and
the prior baseline. Maximum case CPU time is 4.76 seconds natively and 4.78
seconds through PlayerView, below the unchanged 6-second limit. All enforced
case and total-execution budgets pass. Reference-runner group targets remain
advisory in this local lane. No source, expectation or budget changes were
needed. The original failed run remains retained separately.

The final read-only worker review still finds overlap in every remaining
priority packet. `final-overlap-review.json` records the candidate identities
and variants in the retry evidence directory. Main remains `8501eb239b`;
24 rebases are queued and two are running. The running creature-type-choice
foundation does not construct or match the eleven newly ported forms. These
observations are dated evidence, not permission to mutate worker state or a
reservation for a later landing.

The current implementation is validated, but the porting goal is incomplete:
two stat, four counter, four keyword, four movement and two life forms remain.
No next packet is clear to start under the scheduling rule. Resume after its
overlapping candidates land, are released or are explicitly coordinated out
of the family, then refresh the overlap review against their landed base.

## Rebase onto advanced main, October 10

The implementation branch first rebased onto `66254be2c7`, incorporating the
dungeon/venture integration, card packets and publication repairs. Main advanced
during validation, so the final base is `6423915e45`, including the next card
batch and Plot/protection repairs. The original and intermediate tips are
retained on backup branches. Rust source merged without
conflicts. The two conflicts in each replay were the generated census
fingerprint and test-inventory count/hash; both were regenerated from the
combined source. The canonical inventory confirms 5,109 tests, with no additions
or removals from the resolved union.

The final regenerated census covers 5,642 supported cards and agrees with main after
the five intended stat-effect name mappings. The regenerated packs and source
evidence are byte-identical to main. Workspace compilation of all test
targets and features, formatting, architecture and all thirteen porting-report
tests pass. The focused canonical run covers shared text and the compiler
libraries: 854 tests pass, one existing test is ignored and none fail. Three
additional MTG tests covering Plot and equipment/protection pass. The first
diagnostic wrapper reused a closed process registry and skipped those three;
the retained runtime retry executes the same selection with a fresh registry.
These checks ran locally; final evidence is retained on Alpha alongside the
first rebase's evidence. This is rebase validation,
not a new full integration gate. The earlier full gate still certifies only
`55a445c30b`.

The final live review has five queued rebases and two running, down from 24 queued
at the previous review. Some old overlaps have landed, including the flying
consumer and self-return activation changes, but no remaining priority packet
is clear to start:

| Packet | Remaining observed overlap |
| --- | --- |
| Two stat forms | Reviewed candidates still use `Pump`; the running Soulbond foundation uses `StaticPowerToughness`. |
| Four counter forms | Reviewed candidates use object/source counters and `EntersWithCounters`; a queued original also uses object counters. |
| Four keyword forms | Four reviewed/consolidating candidates use `GrantKeyword`; retain the coherent four-form packet. |
| Four movement forms | Candidates still use target, source and resolution-object movement; keep source-follow-up composition with source movement. |
| Two life forms | Candidates use gain/loss, including the now-reviewed Bolster foundation; a queued original also uses life gain. |

The review includes exact candidate diffs, running tracked and untracked Rust,
and originals for the queued rebases. Representative overlaps were checked
as actual constructors or match arms, and the blocking candidate commits are not
ancestors of the final main base. The retained `porting-report.json` binds
the current inventory to a fresh read-only candidate snapshot; it does not
reserve a family or change worker configuration.

Main also adds `ResourcePayment` and `VentureIntoDungeon`. They remain explicitly
unreviewed in the placement report, rather than inheriting a classification from
their names. There are now 289 defined effects and thirteen shared primitives.
The sixteen remaining priority forms are unchanged; reviewing these two new
effects does not silently add them to the scheduled extraction scope.

## Main and worker review, October 12

Main now contains the complete implementation branch. Advancing from
`96be9daead` to `a4c4b9f32b` is a fast-forward of 288 commits, with no replay or
merge conflict. The previous tip remains on a backup branch. The verified
census now covers
6,174 cards and 294 effect forms; thirteen are shared primitives. The census
and architecture check and all thirteen porting-report tests pass. This review
does not rerun the full integration gate or certify new extraction code.

The live review finds a next movement slice with no observed overlap:
`MoveSource`, `MoveSourceThen` and `MoveResolutionObject`. Keep the source move
and its follow-up envelope together. Target movement can remain a separate
follow-up while its backend packet integrates. This supersedes the October 10
observation that source and resolution-object movement still had candidate
overlaps; it does not clear the entire movement family.

The snapshot includes 38 reviewed, eight consolidating, two reviewing, four
running and two queued packets. Candidate diffs contain no reference to the
three selected forms. Inspection of all four running worktrees, including
untracked Rust files, also finds none. The Meld worker changes target movement
and life; its nearby movement changes add a permanent-type parser case and a
Meld-specific object-choice path, without changing the selected authoring forms.
The other running foundation is draw/life composition. The two queued tasks
are new Revolt and regeneration-card proofs, with no prior candidate to inspect;
their current contracts do not require the selected movement forms. Changed
calls to the selected compiler helpers were checked as well. Automatic unknown
statuses remain unknown in the report; this manual review is dated evidence,
not a reservation. Repeat it when implementation starts and before landing.

Other overlaps remain, and some backend workers are doing part of the porting
already:

| Remaining work | Current observation |
| --- | --- |
| `Pump`, `StaticPowerToughness` | Five candidate overlaps, including the reviewed Soulbond foundation. |
| Four counter forms | Six candidate overlaps in source/object changes and fixed entry counters; retain the planned entry pair. |
| Four keyword forms | Two candidates construct `GrantKeyword`; retain the coherent four-form packet. |
| `MoveTarget` | Two candidates use it, and reviewed `dbd624c203` moves it into the shared primitive. Reuse and review that implementation after landing. |
| `LifeGain`, `LoseLife` | Three candidate overlaps, plus the running Meld work. Reviewed `b9f19899f5` already extracts `LifeGain`; do not duplicate it. |

Representative hits are actual constructors or matches. The candidate commits
in this table are not ancestors of the fetched main tip. The source-bound
report, exact candidate identities, running/queued inspection and helper review
are retained in the validation output. Worker configuration and
queues are unchanged. Sixteen priority forms remain unported on main; three
now have no observed scheduling overlap, and the rest retain the constraints
above.

There are seven effects awaiting placement review: `ResourcePayment`,
`VentureIntoDungeon`, `Exploit`, `ExploitPayoff`, `FlipSource`,
`OfferAttackingCopiesForOtherOpponents` and `SelfSpellCostReductionIfBargained`.
Their addition does not expand the original priority scope automatically.

## Source and captured-object movement, October 12

The completed packet implements `MoveSource`, `MoveSourceThen` and
`MoveResolutionObject` on `a4c4b9f32b`. The start review again finds no selected
form in current candidate diffs or the four running worktrees, including
untracked Rust. The queued contracts remain Revolt and regeneration-card proofs.
This is dated scheduling evidence, not a reservation or a landing approval.

`EffectPrimitive::MoveSource` owns a shared `SourceMovement<D>` operand.
Magic's `MoveSourceThen` retains conditional follow-up sequencing and carries
that same operand, rather than a second destination-only representation.
Its outer hash tag is preserved without inserting a nested primitive tag;
walkers continue visiting every follow-up. `MoveResolutionObject` uses
game-owned object-reference, destination and entry-policy leaves. Magic keeps
its capture index and optional entry counter; shared code does not resolve
incarnations or impose battlefield entry rules.

All constructors, matches, capture admission and hash adapters use the new
owners. Runtime procedures, proposal scheduling, encoded formats and supported
card text are unchanged. Ten hashes captured before extraction cover source
destinations, captured indices, absent versus zero entry counters, counter
kinds and ordered or empty follow-ups. A game-free authoring contract exercises
non-Magic identity and entry-policy leaves. The report tracks the shared-operand
envelope separately from the two new primitives.

There are now fifteen shared primitives and one extracted game envelope.
Thirteen priority forms remain: two stat, four counter, four keyword, one target
movement and two life forms. The backend's target-movement and life-gain packets
remain separate work to integrate and review.

Implementation `12f2c9410f` and the match-pattern lint correction `b46aaa8954`
are validated on a clean, frozen checkout of `b46aaa8954`. All 35 stages of
`scripts/verify.py --fast` pass, including strict workspace Clippy, Rust and
required analysis tests, native and PlayerView conformance, WASM, puzzle runtime,
web product and browser checks. The canonical inventory contains 5,154 tests:
two added, none removed. The backend gate selects 4,958 identities; the existing
196-test bot lane remains separate. All 15 porting-report Python tests pass.

Both conformance reports contain the same 10,984 case IDs, normalized paths and
expected outcomes: 9,423 legal and 1,561 illegal. Every case passes in each mode.
The retained adapter hash is
`f333549eef91968be46ff453cce56c399f265daab7cca16ea5618ade7cf7df7d`.
The audit binds the reports and unchanged adapter to the frozen source; no
conformance or catalog inputs changed from `a4c4b9f32b`. The compiled packs and
source evidence are byte-identical to that base, and all 6,174 census card rows
are unchanged apart from the compiler fingerprint outside those rows.

Evidence is retained in the validation output:
`full-gate-identity.json`, `verify.json`, `adapter-identity.json`, the paired
`full-native.json` and `full-player-view.json`, `artifact-proof.json`, and
`census-proof.json`. Earlier attempts retain the Node-path, lint and missing
ignored-snapshot failures; the successful run uses the pinned toolchain and
digest-verified research snapshots. Gate limits and expected outputs were not
relaxed. Reference-runner group timing advisories remain advisory locally.

This validates the extraction branch, not a later combined main candidate.
Worker configuration remains unchanged. Recheck live overlap and run a fresh
gate when integrating further backend or editor work.

## Remaining priority packets

Ten scheduled forms remain on `43c9a2fb34`. Card work moved three of the
thirteen left after the source and captured-object movement packet:
`LifeGain` (`b9f19899f5`), `MoveTarget` (`dbd624c203`) and
`ChangeObjectCounters` (`5a5474da28`). The following boundaries guide
implementation once their worker overlaps clear; this table is not scheduling
clearance or completed extraction evidence.

| Forms | Shared operand and retained game policy | Required regression focus |
| --- | --- | --- |
| `Pump`, `StaticPowerToughness` | Reuse characteristic slots for additive changes. Magic retains recipient/selector, static layers and the optional keyword rider. | Preserve numeric expressions, duration, layer placement and absent rider behavior. |
| `ChangeSourceCounters` | Reuse the counter kind and quantity operands of the shared `ChangeObjectCounters`. Keep source resolution expressions and the optional source cap distinct. | Signed removal, zero changes, capped additions and expression evaluation timing. |
| `EntersWithCounters`, `EntersWithVariableCounters` | Keep entry scheduling in Magic; carry counter kind and fixed or cast-variable quantity through a shared operand. Review with the counter-change forms. | Fixed zero, variable binding, replacement ordering and entry catalog admission. |
| `GrantKeyword`, `RemoveKeyword`, `RelatedObjectsGainKeyword`, `RemoveKeywordFromAttachedWhileSource` | Share grant/removal operands over game-owned keyword and subject vocabularies. Magic retains relation selection and attached/source lifetime. Keep all four in one packet. | Grant versus removal, target versus related objects, source departure and exact keyword hashes. |
| `LoseLife` | Mirror the shared `LifeGain` operands as a distinct decrease with game-owned numeric and recipient types. Magic retains proposals, replacements and triggers. | Zero and variable amounts, recipient selection, replacement and trigger ordering. |

`MoveSourceThen` no longer exists: `893cbae3be` folded its follow-up into
`MoveSource` as a game-owned operand of the shared source move.

For the entry envelopes, retaining the game-owned wrapper
is only acceptable when its portable operand actually uses the shared owner.
Changing the registry's classification alone does not complete the scheduled
form. Keep its existing outer hash tag and operand order rather than hashing a
new nested primitive tag. Walkers must still visit follow-up effects and granted
abilities. Preserve rejection of unsupported forms until a separate caller
change admits them.

Finish the current packet's proof before changing its frozen source. Recheck
worker candidates, running work and queued originals before each next packet;
use their landed base when the overlapping work has integrated. Main integration
requires a fresh full gate on the exact combined candidate. A successful gate
for an earlier commit does not certify later ports.

## Remaining effect placement

The [disposition registry](../policy/shared-effect-dispositions.json) reviews all
258 effects outside the priority families at `278b151d39`. Each named group
records its rationale and source evidence under the transition's placement
rubric. It is a placement decision, not a claim that its implementation has
already moved or that every runtime path has been audited.

| Disposition | Effects | Next action |
| --- | ---: | --- |
| Portable verb | 15 | Schedule neutral operands after the six priority families |
| Game envelope | 99 | Retain game selection/sequencing; compose existing or planned shared verbs |
| Game-specific rule | 113 | Retain Magic rule definitions over shared machinery |
| Separate runtime seam | 31 | Design and prove hooks, identity and suspension before extraction |

For example, readiness changes and bounded scalar choices admit neutral
operands. Land-filtered mana production retains a Magic selection wrapper,
while resource-pool production itself can use game-owned resource kinds.
Regeneration and phasing retain their Magic rules. Token creation, copying,
control changes and hidden-region choices need procedure and recipient-root
review; moving their AST nodes alone would not complete that work.

The report checks review names against the current census, rejects duplicate
assignments and missing evidence, and leaves newly added effects explicitly
unreviewed. `unclassified_effects` tracks missing placement decisions;
`unassigned_effects` still counts effects outside the scheduled families.
Runtime ownership remains a separate field and is not inferred from these
dispositions. Recheck the source evidence when scheduling each later group.
The six priority families remain the implementation scope of this porting pass;
the classification does not silently add another 258 extraction tasks.

The table above is the review baseline. Folds after October 14 removed 19
reviewed names and `MoveSourceThen` without updating the registries, so the
report refused to run. On `43c9a2fb34` the folded names are removed. A
successor the review did not cover inherits the group of the name it absorbed:
`ResetHands`, `SearchRegion`, `SpellCostReduction`,
`SelfSpellCostReductionIfBargained` and `ProduceResources`. Of the 288
game-owned effects, 10 are pending priority forms, 11 portable verbs, 83 game
envelopes, 110 game rules and 27 runtime seams; 47 effects added since the
review remain unreviewed.

## Stored choices and region operations, October 14

This follow-up explicitly schedules three reviewed portable forms beyond the
original six-family pass while the thirteen remaining priority forms overlap
live card work. It does not expand the packet to the other classified forms.
Base: `323535dbf11576b90ff97873b8fe021ec49cd246`.

- `ChooseStoredInteger` moves to shared text with typed subject and slot leaves,
  inclusive integer bounds and optionality. Magic retains source-only admission,
  chooser binding and decision timing; the entry wrapper stays game-owned.
- `ShuffleLibrary` becomes `ShuffleRegion`. Magic's narrow `MagicLibraryRegion`
  leaf supplies the player reference and cannot represent another region kind.
  The existing player encoding and shuffle tag remain unchanged.
- `ChangeResolutionObjectOwner` moves to shared text with game-owned captured
  object, owner and optional region references. Magic retains incarnation lookup,
  the region gate and ownership permissions.

These are authoring ports. They neither extract runtime procedures nor admit
new card forms.
The scalar decision family and the remaining ordered-region forms are separate
work. Keep the original four keyword forms together as previously planned.

The read-only start scan at 2026-10-14 06:17 UTC reviewed 57 active packets
(41 reviewed, eight consolidating, four running and four queued), including
candidate diffs, the four running worktrees and their untracked Rust files.
No selected form appeared. Shared-file changes in other packets concern target
movement, detach lowering and discard/surveil; they do not change these forms
or their helpers. The queued contracts cover mayhem, kicker entry counters,
convert/more-than-meets-the-eye and fabricate. Worker state was not changed.
This observation is dated evidence; repeat the scan before landing.

Frozen candidate `57b3f305242df5ccd8d0a5afe06e7d57c8c3b00d` preserves all fifteen
baseline semantic hash vectors and the compiled packs and evidence byte for
byte. Across 6,554 census rows, only five `ShuffleLibrary` labels change to
`ShuffleRegion`. The test inventory adds two tests and removes none.

All 35 gate stage commands passed, including strict Clippy, workspace tests,
WASM and browser checks. Native and PlayerView conformance each passed 11,569
cases with identical case identities and outcomes. The overall gate nevertheless
exited 1: eleven life-case CPU measurements exceeded the enforced six-second
limit. The failed report and limit remain unchanged. Two alternating comparison
rounds for the seven affected cases reproduce overruns on the exact pre-port
base in both modes: 17 of 28 baseline measurements and 15 of 28 candidate
measurements exceed the limit. This establishes a preexisting budget problem;
it does not turn the failed gate into a passing integration result.

The completion scan at 2026-10-14 13:14 UTC found a reviewed Eerie/Room packet
(`corpus-fnd-52450bf621e7f1b023d8075793f37d8c`, candidate `672f64fc7d4a`)
editing the same delegated hash-match line as `ChooseStoredInteger`, without
changing that form's semantics. Two reviewing consumer worktrees could not be
located; their candidate diffs were inspected. Landing is not cleared. The merge
preview against main `1f06fe7cdd` has only generated census/test-inventory
conflicts. Regenerate those files and review the packet overlap on integration.
Evidence is retained in the validation output.
