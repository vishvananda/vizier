# Card pipeline architecture

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

This page is the entry point for the current card pipeline. Each topic below
has one governing document; superseded designs and operational logs remain for
history and stable links.

## Current architecture

- [Mainline convergence](card-pipeline-mainline.md) owns reconciliation with
  incoming `main`, integrator repair authority, gate selection, publication,
  and recovery from mainline movement.
- [Optimistic card cutover](card-optimistic-cutover.md) owns isolated card
  execution, reassessment, authenticated transfer, integration, settlement,
  resource recovery, and cache recovery.
- [Independent card lanes](card-independent-lanes.md) owns lane generations,
  cohort budgets, source and packet admission policies, retirement, and
  refill after publication.
- [Card build validation optimization](card-build-validation-optimization.md)
  owns test selection, build slots, preflight adoption, packet-union checks,
  source publication prerequisites, cache cleanup, and performance targets.
- [Pipeline consolidation](card-pipeline-consolidation.md) records the code and
  document consolidation that established these owners.

## Stable contracts

Paused workers resume through their existing job, receipt, checkpoint, and
SQLite schemas. Compatibility launchers retain deployed command paths while
Python callers use importable modules. Coordinator, driver, packet reviewers,
integrator and repair supervision pin one executor commit and one matching
workflow receipt. Engine-only batches reuse that receipt instead of running
workflow tests. Luna (`gpt-6-luna`) implements packets on Ralph. Sol
(`gpt-6.1-sol`) reviews and fixes each complete packet on Ralph before it can
enter a batch. The integrator uses Sol to consolidate only reviewed packets and
performs a semantic audit of its combined diff before the exact-tree gate. A
passing gate publishes without another independent review. Batches are
composed by kind: packets that change only cases are frozen together and
integrated without a model turn, the rest go to the model together, with the
settings and anti-starvation rule in
[the cutover design](card-optimistic-cutover.md#cases-only-batches-integrate-without-a-model). The opt-in
`parallel_lanes` setting runs one cases-only batch beside the model batch
([two lanes](card-optimistic-cutover.md#a-cases-only-lane-beside-the-model-lane)), and
staging admission bounds each lane's packets on its own
([admission capacity by lane](card-optimistic-cutover.md#admission-capacity-by-lane)). The repair
supervisor also uses Sol. These are deployment bindings, not receipt policy:
the execution binding file and each service's configuration select them.

Foundation work uses a stronger editor. On September 22 the owner decided
that foundation packets set the shared design that hundreds of later cards
build on, so Sol at high effort edits them under the `sol-foundation-edit`
role. That covers reviewed `typed-foundation` jobs and the capability
planner's family foundations: one packet per scheduling family the feature
registry does not reference with proof, whose job is to build that rule once
and register it with its foundation cases, shown on a few of the simplest
cards that need it. The family's other cards wait for the registration to
reach the base and then follow as Luna consumer packets
([expansion consolidation](expansion-consolidation.md#p4-rank-work-by-runnable-consumers)).
An unbuilt family's entry may carry `"hold"`, the owner's one-line reason
(at most 240 characters) not to plan it yet: the planner gives it no
foundation packet, a card that needs it is neither an exemplar of another
family nor a consumer, and the dashboard lists each held family with its
reason and waiting cards. Proof ends a hold, so an entry with proof cannot
carry one. On September 25 the owner held `trample-over-planeswalkers`:
planeswalkers are not implemented, and attacking one needs a public protocol
change that no card packet may make. The planeswalker card type
(`planeswalker-card-type`) is held for the same reason, and the saga layout
(`layout-saga`) until a clean exemplar lets it be planned deliberately; both
are registered so gap discovery folds their gaps into the holds. On October
5 the owner lifted both: the saga layout and the planeswalker card type are
each built as a foundation. The planeswalker foundation builds loyalty
abilities and attacks on planeswalkers together, because a planeswalker is
correct only when it can be attacked, and claims the public protocol
(`state-schema`) as other foundations have since; the frontend's defender
choice ships with the next coordinated release, since a main push deploys
neither product. `trample-over-planeswalkers` and `enchant-planeswalker` stay
held until that foundation's proof lands. On September
27 the owner held `partner` (with `Partner with` in the same family) until
commander is in scope: the keyword only modifies commander deck construction,
so a foundation has no proved rule to register. An unbuilt family whose rule
changes a serialized format lists the boundaries in `"boundaries"`
([serialized boundary admission](serialized-boundary-admission.md)); besides
the hybrid and Phyrexian mana costs, the split, transform, modal double-faced
and adventure layouts claim the snapshot codec and state schema, because each
carries a chosen face through a zone change in the object's face state.
Each family's registry entry declares whether a class template expresses it:
`"template": "keyword"` for a keyword a creature prints alone, `"shape"` for a
whole-text shape (`card_class_shapes`, `card_class_triggers`), or `"none"` with
a one-line `template_reason`. For a family the accepted base declares
`keyword` or `shape`, the planner's packet claims `template:NAME` and the
editor also adds that template, so the family's keyword-only or shape-only
creatures need no model: the driver's `on-change` class admission turns them
into no-model template packets once the registration is published.
[Template composition](card-template-composition.md) plans the next step:
cards whose text is several templated keywords, shapes and activation
riders, verified by executed pair runs, and land, artifact, Aura and spell
subjects.
Families also come from shared compiler gaps no registered family names: the
planner discovers them at plan time, proposes each one's template kind, and
their foundation registers them
([gap discovery](expansion-consolidation.md#gap-discovery)).
A shape foundation also adds the class compiler's decoder for the compiled
ability; its `check` refuses an exemplar the compiler does not report. When a
creature prints the shape, the foundation also opts every template row into
composition, and its `check` runs the pairs the pending composed cards need
([stage B](card-template-composition.md#stage-b-as-built-2026-09-25)). Template
packets' editors run outside the model slots: dispatch classes a template
packet's edit as `class` work with its own bound,
`card_agent_fleet_resources.CLASS_EDITORS` (two, a cargo build's share beside
the validators), and its fleet reservation holds a `class` build slot, never a
`model`. The job's template assignment identifies it
(`card_agent_class_assignment.native`), not its id. Since 2026-09-24 the
sweep fills template packets across sets, up to 16 cards under the native
class job's own contract bounds, and names them `class-TOKEN`
([generated cases](rules-development-process.md#61-cards-whose-cases-are-generated)).
Until 2026-09-24 `card_agent_foundation_template` held that classification in
code, which editors cannot change, so a foundation that split a family into
new names stopped in review until a runtime change classified them. Now a
foundation declares the kind of every family it builds, adds or splits in the
same registry edit, and the gate checks consistency: a `keyword` or `shape`
family with proof carries its template and passes the exit check below, a
`none` family gives its reason, and an entry with no declaration is refused.
The native review also weighs each `none` the packet declares against the
pending cards its family holds (`card_agent_foundation_opt_out`): when more
than half of them, and at least ten, are keyword-only creatures or whole-text
shape matches, it fails and asks for the template or a stronger reason. That
read of the pending pool takes about fifteen seconds, so it runs once before
the runner starts, is recorded in the review evidence and is not repeated at
handoff; a model reviewer repairing a failed foundation gets the same
measurement as guidance.
The planner records the role in the job's `execution_profile`, so the job
digest, the editor's lane receipt, review and the integrator all show it.
Luna (`luna-edit`) edits everything else, mostly consumer packets whose rules
already exist, and compiler clusters. A foundation packet gets no separate
model review. Its review keeps the stage's deterministic checks: the scope,
grant, diff and receipt checks, the registration of every family it builds,
the template classification of every family the registry names and the class
template of every family declared `keyword` or `shape` it builds or adds with
proof, then `check`,
`gates` and the authority audit on the candidate's exact tree. That `check`
also runs each claimed template as written, without its keyword on the
generic subject (it must fail), with each keyword its contract claims
compatible on that subject (it must pass), every other template that claims
the new keyword compatible with it on its subject (it must pass), and each
covered exemplar in its place. A template asserts the outcome its keyword
produces and what distinguishes it from its mutant, and nothing else; a
compatibility claim is proven by that run, not declared. The runner performs
these checks without a model, and the packet goes to the integrator. The integrator also runs on Sol and runs the full gates. The
review receipt names `native-foundation-review` and the reason
`foundation-editor`. Luna packets keep the Sol model review. The bindings
file must name the foundation role: when it is missing, that role's packets
fail at launch and do not fall back to another executor.

A packet's `gates` runs the package tests of the crates it touched, and
`vizier-compliance` holds the characterization hash shards, which compare 24
retained cases with `policy/card-scale-behavior.json` as the base recorded it.
A Rust change can legitimately move a retained event chain, and the integrator
re-records event chains at validation while refusing a moved command trace
(`card_agent_integrator_characterization`), so `gates` recomputes the baseline
first (`card_agent_gate_characterization`): event chains alone moved, the
recomputed file stands in while the tests run and the base's copy is restored
after, with a note that this is not a `needs_foundation` result; a moved
command trace or case identity fails the gate naming its cases. Ascendant
Evincar's reviewer returned `needs_foundation` on those shards on 2026-09-23,
before this existed.

A codec or hash-profile bump moves every bench board key, and the integrator
re-records `fixtures/bench/board-keys.txt` from narrow's `bench-board-keys`
finding, so `gates` measures the keys too when the diff tests `vizier-magic`
(`card_agent_gate_bench_keys`): moved keys stand in while the tests run and
the base's record is restored after, with a note to explain the change. The
WOE Celebration foundation parked a finished draft as `needs_review` on
2026-10-20, before this existed.

## Gates after the integrator's turn

Owner decision, 2026-09-25: every gate that judges the batch tree or its frozen
manifest runs inside the integrator's turn, through the same function the
later step calls. Batch edd316af passed its turn, full preflight and
validation, then failed `validated-handoff` three times on its enters-gain-life
foundation candidate's review and blocked. A failure after the turn is a
retry, a hold or a retarget when it depends on live state, a new integrator
round when the tree can repair it, and a block only when neither can.

| After the turn | Check | In the turn | When it refuses |
| --- | --- | --- | --- |
| Seal (`accept`) | attestation, signed preflight, ancestry, `require_proposal`, `proposal.check` (report contract, registrations and class templates, scope, `require_report`) | `final`; `report`, `full` and `final` run `proposal.check` | rejected: the next round's feedback |
| Validation or adoption | normalization, `check_normalized` (characterization, packet union, gate); `inspect_result` | `full` runs the same; `final` runs `inspect_result` | validation reopens the batch; adoption holds for a live producer |
| Adoption, handoff | `validation_proof` (normalization chain, logs, gate command and proof) | `final`, through `inspect_result` (since 2026-09-25) | block |
| Handoff | `manifest_proof`, `packet_proof` of every frozen candidate (review receipt and role, native class and foundation reviews with their template and classification checks, bundle, grant, reservations) | `candidate_proofs` in the authority context: `plan`, `narrow`, `report`, `full`, `final` (since 2026-09-25) | block; in the turn it says to report the batch blocked, since no tree change repairs a frozen candidate |
| Handoff | `proposal_proof`; each foundation's class templates on the proposal (`committed_templates`) | `proposal.check` | `ProposalRefused`: the batch reopens with it as feedback (since 2026-09-25) |
| Handoff | history, adoption record, vocabulary refresh | `require_history`; `full` runs `verify_refresh` | block |
| Publication | legacy lane lease or turn | live | hold (since 2026-09-25) |
| Publication | main moved, fence, ledger intents, push | live | retarget on the next tick; the rest block for reconciliation |
| Settlement | delivery on main | live | accepted when main moved past it (since 2026-09-25) |
| Next runtime's workflow lane | Python workflow modules | `narrow` and `full` run the modules the batch changed, that name a script it changed, or (since 2026-09-25) that read a policy file it changed | the turn fixes them |
| Retarget | staging or owner pause, prior stage owners | live | hold (pause since 2026-09-25) |
| Waiting round | main moved under a batch whose integration request nobody claimed, or whose no-model round is between its checks | live | retarget at the next tick, before any round runs (since 2026-10-17); a claimed round finishes and supersedes at its submission |

`validating` interrupted and operational validation failures (disk, locks)
still block for the repair supervisor.
