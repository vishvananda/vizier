# Independent targeted spells, V8

Status: active

See the [checkpoint handoff](bot-checkpoint.md) for current verification, known
failures and the ordered restart plan. The broader implementation remains unfinished.

The current budget-reservation resumption and completed shuffled duel are in
[the checkpoint](bot-checkpoint.md#current-resumption). The validation narrative
below records the earlier frozen V8 candidates.

Targeted-spell rules and corrected prototype policies v5/v6 pass all 24
native/WASM fixture cases. Shared reversible planning adds the real payment
regression and passes 1,138 native library tests. The shuffled duel reaches
decision 428, then fails because no root action finishes a scored horizon within
its budget. This candidate is parked; full-deck progress, latency and tactical
quality remain open. The [performance record](bot-search-performance.md) and
checkpoint retain exact current and historical validation separately.

This extends the verified [V7 tap-damage profile](bot-fixed-damage-profile.md)
with ordinary targeted instants and sorceries. The importer still constructs a
fresh production engine from permitted facts and explicit hypotheses. It never
receives a live checkpoint, hidden card order or authoritative object identity.

## Admitted mechanics

`DeclaredTargetedSpellsV1` is an explicit opt-in profile over both authorized
unordered starting decklists. Admission examines compiled typed IR, including
target rules, cost, operation and continuation shape. Fixed damage and ordinary
countering use the production cast, target, payment and resolution owners.
Card names do not dispatch behavior. Earlier profiles retain their stricter
admission rules.

The first content fixture includes real Lightning Bolt and Counterspell plus
an explicitly authored fixed-damage sorcery for timing coverage. This does not
claim coverage of all instants, counterspells, damage effects or Revised cards.

## Shared announcement contract

V8 replaces the creature-only stack and activation-only target choice with:

- `SimulationAnnouncement`: a physical spell card or a source/ability ordinal.
- `SimulationTargetChoice`: deciding player, announcement and permitted live
  candidates. Only the decision recipient receives this choice.
- `SimulationPayment`: announcement, already selected targets and selected mana
  activations in their original order.
- `SimulationStackKind`: physical spell or activated ability, each retaining
  its selected targets. An ability adds no physical card to the inventory.
- `SimulationPastSpell`: a snapshot-local past handle, definition, owner,
  controller and public selected-target references.

Past spells and past permanents share a separate past-handle domain. Their
hypothesis-owned continuity witnesses refer to already counted, fully known
graveyard cards. Matching uses owner/definition and samples ambiguous copies
without replacement across both past kinds. It never adds another physical
card or derives a witness from the live component allocator.

A counterspell can retain a departed spell as its target. Reconstruction must
preserve that old incarnation, recursively include its public target closure,
reject cycles or unresolved references, and use the production announcement
and zone-change owners. It must not invent earlier targets, paid-cost records,
effects or continuation programs. Reserving bootstrap mana must account for
all remaining announcements so an early generic payment cannot consume blue
mana required by a later counterspell.

Canonical handles also retain recipient-visible selected payment targets and
current-card endpoints of departed target chains. Two allocation-permuted,
otherwise identical creatures must not change the complete observation or the
next translated action. Reduced payment and recursive-counter regressions
failed before this correction and pass afterward. The target-chain walk uses
the existing visibility owner before reading last-known choices and stays
within the declared stack/history bounds.

## Concrete mana choices

The new generic-cost counterspell regression exposed an older portability bug:
production `AutoPay` can break otherwise equal choices using local object IDs.
The live and independently constructed engines can therefore spend different
colors for the same convenience action, even with identical permitted facts.
Historical joint mana reconstruction alone does not fix future action parity.

V8 retires independent `AutoPay` for every admitted profile. Its protobuf tag 8
and name remain reserved; an injected old action is rejected. Bots use explicit
`PaySource` decisions followed by `CommitPayment`, retaining production payment
validation and original transaction identity. Enumeration reports an incomplete
action set when it omits the available convenience action. Normal production
AutoPay remains available to human clients and trusted fixture setup.

Explicit source selection also exposed a search loop: an extra staged source
can tie with commitment because the search can cancel and reconstruct an
equally good payment. Fresh searches then repeat those detours. The prototype
orders commitment first on tied values. The engine retains all manual sources,
overpayment and cancellation; the prototype policy prunes known unneeded basic
sources. Pending planning-cycle certification preserves
exact target and ordered source choices, so an identical
pending decision cannot count as new progress. A deliberately wasteful payment
must still be cancellable when a different plan preserves more mana.

A future bounded payment-plan action could bundle named sources, but it would
need an explicit production command contract. No such macro or Game ABI change
is introduced here.

Prototype policy v5 groups currently offered interchangeable
basic-land sources. Each group retains the printed definition, complete public
permanent/readiness facts, exact activation option and typed one-unit output.
It keeps one canonical action from that group for the current decision; after
staging it, the remaining copies become candidates again. Distinct colors and
the existing ordered payment prefix remain separate. Native legal actions keep
every source, while policy omissions set `complete=false`. This provides no
transposition-table equivalence or permission to skip a filtered decision.
Production-typed remaining requirements also exclude known basic outputs that
cannot pay the remaining cost. Unclassified source kinds remain available.
The same explicit policy keeps one visible cast copy per definition, favors
opponent-directed targets when offered, and orders Pass first only while
awaiting stack resolution. These are incomplete heuristics, not rules or
proofs of strategic equivalence. Cancellation remains available. A nonempty
bounded prefix is preserved if pruning would otherwise empty it.

The current policy v6 additionally avoids repeated pay-then-cancel branches
after its own certified reversible basic-mana selections. Fresh decision roots
and newly announced payments retain cancellation. Its path context participates
in both policy cache identities; full native actions and ordered payment facts
are unchanged. Four focused regressions pass, including a reduced previously
unscored Treefolk payment. Broader v6 validation is in progress in the
[performance record](bot-search-performance.md#avoiding-repeated-payment-cancellation-in-prototype-policy-v6).

Eight grouping and eight cast/target metadata regressions cover live binding,
repeated colored payments, residual mana, prefix bounds and hidden-state twins.
Five additional policy regressions cover repeated payment, generic colors,
bounded-prefix preservation, cast copies, opponent/own-only targets and
unclassified sources. The complete 146-test simulation and 35-test search
gates pass. The current optimized and portable results are recorded below.

## Bounds and compatibility

Observation schema 8 and simulation ABI 6 advance together. The authoritative
Game ABI remains 10. V1 facts, V2 analysis and historical V3–V7 protobuf sources
remain frozen. Old simulation modules must reject V8 before importing it;
their ordinary game hosts must remain usable.

The transport bounds stack entries at 256, combined past objects at 256,
selected targets at one per announcement, and live target candidates at 514
(256 permanents, 256 stack entries and two players). Existing byte, card,
mana, counter and search-work ceilings remain in force. Native admission owns
cross-reference, timing, ownership and typed-mechanic validation.

## Validation status

The earlier native simulation gate passes 146 focused tests, including retained
payment, knowledge and ability cases. Two targeted-IR admission tests
cover the real spells, the authored sorcery, renamed equivalents and rejected
cost/target/continuation shapes. Generalized multi-spell reconstruction passes
present, departed and recursive target cases, mixed spell/ability stacks,
combat response windows, private-history twins and physical-card conservation.
Fresh-root search completes a two-mana cast using two of three available lands;
a separately overpaid payment still chooses cancellation and a better plan.
Strict TypeScript compilation and the card-scale architecture
check pass. The current portable library gate passes 249 wire tests and 34
GameCore tests, including shared spell announcements, retired AutoPay rejection
and explicit-source dispatch into the original live transaction. The complete
portable fixture matrix now passes all 24 cases through native/WASM/TypeScript
host comparisons. Worker deadlines and complete-duel success remain open. The final combined
library gate before the cycle-coverage correction passes 1,121 tests (838 MTG,
249 wire and 34 GameCore), including
the native input-bound guards, canonical target roles, typed action metadata
and policy v5. That combined log is
`/tmp/vizier-v8-policy-v5-combined.log`. Strict TypeScript and session lifecycle
checks, 48 formatting roots, architecture, dependency policy (235 packages) and
WASM source-package checks and workspace Clippy with warnings denied pass.

In the frozen policy v3 baseline, at 256 nodes and 10,000 rules-work units per
world, all 14 earlier fixtures score a root action. Eight of the ten new spell
fixtures exhaust that budget without completing a scored root candidate.
Those runs establish transport/reconstruction inputs, not useful bot choices.
The trusted host rejects an unscored result, and the
release profiler and explicit fixture budget overrides will measure the next
payment-search improvement before the V8 portable gate is declared complete.
Policy v5's targeted fixtures explicitly use 1,024 nodes / 40,960 work per
world. Retained fixtures keep their budgets. This does not change browser
deadlines or kernel defaults; the [performance record](bot-search-performance.md)
separates diagnostic policy experiments from optimized measurements.

The optimized policy v5 matrix passes 23 of 24 native fixtures. `spell-payment`
remains unscored at 158 nodes / 1,320 work, below its configured budget. A
fresh-root targeted-spell duel stops at decision 178 with another unscored
payment after nine nodes / 80 work. Both are real gate failures; the host
rejects the unscored output, and the duel has no heuristic fallback. Frozen
logs, binaries, source hashes and diagnostic timings are recorded in the
performance document. The interaction between omitted actions and planning
cycle exhaustion was isolated by reduced generic and native regressions. Its
correction passes 17 planning tests and the native pending-payment case at the
same budget, followed by all 1,126 combined library tests (843 MTG, 249 wire,
34 GameCore) and workspace Clippy. The original fixture, full duel and V8 WASM
reruns remained pending after the reduced tests. The corrected optimized matrix
now passes all 24 original fixtures at unchanged budgets, including
`spell-payment` at depth one with 1,204 total nodes / 9,800 work. The full-duel
rerun reaches decision 222/turn nine, then exhausts its real node budget at
another payment. All 24 corrected native fixtures now also pass the search-wire,
dedicated WASM and TypeScript host checks. V3–V7 rejection, retained V2 analysis
and ordinary Game ABI smoke checks pass. Default worker/session deadlines fail
for three larger spell cases; complete-duel and latency gates remain open. The performance
record owns the frozen corrected archive, per-case manifest and both failure
traces.

Reachable tests must cover damage/counter casts, target cancellation and
payment resumption, mixed spell/ability stacks, departed spell targets,
recursive counterspell targets, strict prior/profile checks and hidden-state
twins. Native, dedicated WASM and TypeScript host reports and resulting live
dispatch state must agree. The retained profile fixtures must pass under V8,
and old modules must fail closed on its new facts.

The [search-performance investigation](bot-search-performance.md) runs against
frozen V7 fixtures while this extension changes the native contract. Its
optimizations require separate exact-result and work-accounting checks.

The native matrix can be reproduced in the hosted service with a frozen
optimized executable:

```sh
node scripts/check-simulation-fixture-matrix.mjs \
  target/release/examples/simulation_fixture /tmp/vizier-v8-new-candidate
```

The output directory must not exist. The runner pins a copied executable,
requires all 24 cases and their mode-specific prior/commit files, stores
per-case logs and hashes, and distinguishes a
complete sweep from a passing sweep in `native-matrix.json`. Its first actual
run against the coverage correction passes all 24 cases. Syntax validation,
mode-specific file/hash counts, and both runner/native rejection of existing
directories pass. Direct fixture invocation requires a new directory whose
parent already exists.
