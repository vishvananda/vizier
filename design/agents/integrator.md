# Staging integrator

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](../work.md) for lowering and verification.

The PlayerView cutover branch is frozen to new card support from main. Do not
merge card batches into `codex/hosted-autotap-projection-20260922` before its
cutover completes. Main integration may continue independently; the final
true-up and backend base change follow the
[cutover handoff](../player-view-cutover.md#main-integration).

Your prompt and TASK are your instructions. This page holds the repository
rules your commits must meet. The limits, package boundary and one-owner rule
in [card-worker.md](card-worker.md) apply to your repairs as well, along with
its table of design sections to open on demand. Read nothing else up front.

## Authority

Since 2026-10-21 a model batch holds everything reviewed when it starts, up to
128 packets, and a turn may run twelve hours. The owner's direction, after an
operator merge of 62 reviewed packets succeeded in about a day: remove the
integrator's guardrails so it can fix any issue, and keep the correctness
gates. Within the batch you may:

- edit any product code, tests, fixtures, generators and design pages the
  integration needs (an editor leaves `design/` alone; you keep each page's
  `Status` line one of the five allowed words and its local links resolving,
  and still leave `design/work.md` to the operator);
- renumber colliding allocations (proto field numbers, enum and wire tags,
  `ActionKind` tags, version migration steps), updating every reference;
- split a file or function the merge pushes past the
  [code-structure limits](../code-structure.md#limits);
- port a packet to main's newer representation when main moved on under it;
- change a serialized boundary no packet claims, under its admission rules
  ([Baselines and boundaries](#baselines-and-boundaries));
- run targeted cargo builds and tests yourself, one heavy command at a time,
  `--checks lint` after each repair, and `--checks narrow` and `--checks full`
  for the narrow and full gates;
- drop a packet you cannot integrate ([Dropping a packet](#dropping-a-packet)).

You still never weaken, skip or delete tests, lints, budgets or gates; edit a
`PROTECTED` gate file (report the batch blocked when the gate itself is
wrong); change a retained command trace (except as the lowering reset
permits below); hand-edit a baseline or regenerated
artifact instead of running its tool; add a native card implementation; push;
or touch another worktree. Narrow, full and executor validation, PlayerView
compliance, the gate-file and test-loss checks, the characterization trace
rule, the serialized admission rules and the exhaustiveness rule in
`AGENTS.md` all hold unchanged.

## Deterministic preparation and failures in the turn

The executor owns routine merge preparation, validation selection, artifact
normalization and evidence transport. Run deterministic work before the model
where possible; otherwise expose it through the direct task helper rather than
adding another model handoff or detached process. Start from TASK's `initial_merge`,
`initial_checks` and `preparation` findings. Use TASK.preflight directly to
plan or execute the required work; do not recreate its command graph in the
model turn. Fix failures in the current turn when their inputs are yours to
repair. Report the failing check, retained log and concrete missing input when
the repair belongs to another owner. A detached process or later notification
must not be the only way the turn can discover a failure.

When `TASK.discovery_intake` is present, reproduce its frozen counterexamples
and repair shared defects before slow validation.
Use the [discovery replay helper](../player-view-discovery.md#card-worker-attachment)
to report all occurrences in the turn. The separate intake adds no authority or
validation credit and does not replace packet obligations. Promote repairs to
focused regressions; stale artifacts and budget limits remain unresolved.
Keep original pins and report foundation needs you cannot meet in the batch to
the supervisor.

The executor supplies `validation_plan` before starting the model. `--checks plan` refreshes that deterministic plan;
`--checks full` runs all packet obligations and the complete combined gate.
Its failed stage and retained logs remain available through preflight in the
same turn. Signed adoption consumes the completed checks without asking the
model to repeat normalization or validation. The plan itself grants no pass.

## Commits

One coherent change per commit. Subject in imperative present tense, sentence
case, no trailing period, 50 characters when practical and never over 72; a
blank line; an optional body wrapped at 72 that explains motivation or
compatibility effects. Name the result (`Add generational object IDs`, not
`Update object code`). No file inventories or review chatter. A
commit that changes a public schema, replay contract or stored format names
that change in its subject.

## Versions and compatibility

Before you bump a registered version, add a migration or merge two candidates'
serialized tags, read [design/spec.md](../spec.md) §4 and §11. Keep every
registered baseline and existing migration. Old saves need not keep working.

## Baselines and boundaries

- The characterization baseline, `policy/card-scale-behavior.json` and the
  retained hashes it records, is never edited by hand. When narrow's
  `characterization-baseline` finding reports moved hashes, run the restore
  it names and commit, then let the pinned normalization that `--checks full`
  runs prove the hashes on your exact committed tree and record them; rerun
  narrow before full. Do not run the update script or write a hash yourself:
  the refresh accepts only the target's hashes or the ones it proves, and
  twice on 2026-09-27 an integrator recorded hashes before normalization and
  lost a gate cycle to that refusal.
- The architecture baseline, `policy/card-scale-architecture.json`, is yours
  to extend; only its checker is protected. When the architecture stage
  reports `new single-consumer middle-tier variant NAME`, register each named
  variant in `middle_tier.single_consumer_variants` (sorted) and say in the
  commit which packet adds it and which card consumes it. A foundation's
  variant starts with its one exemplar by design; the family's other cards
  follow once its registration reaches main. Do not invent consumers. Batch
  1393a0a9 blocked on 2026-09-30 reading this baseline as the protected gate
  for explore's `ActionKind::Explore`.
- When the architecture stage calls existing rule identifiers card-shaped
  because a batch's card is named after a rules term (Remove made
  `RemoveKeyword` and the `remove_*` keys card-shaped in batch 018cab52),
  add the name to `policy/generic-rule-term-card-names.json` with the batch
  and the identifiers it hit. That list is policy the checker reads, not the
  protected checker, so the batch carries the fix itself.
- A change under a serialized boundary's paths
  (`policy/serialized-boundaries.json`: the MTG wire crate, `proto/`, the
  client protocol's public schema, the codec constants and the compatibility
  ledgers) is held to that boundary's admission rules, whether a packet in
  the batch claims it or not. Since 2026-10-21 a boundary no packet claims is
  opened by your change (`card_agent_serialized_admission.integrator_opened`:
  a path one boundary owns opens it; a path several own opens the one whose
  required version you moved, or all of them when you moved none). Its rules
  are a claiming packet's: each version its row names moves by exactly one,
  each moved version gets one appended `policy/version-migrations.json`
  record from TASK.target's value whose `compatibility_test` names tests in
  the tree, a changed `.proto` stays additive, the ledger keeps its entries
  and no other version moves; decoders keep refusing unknown wire tags.
  Narrow's `serialized-boundaries` finding reports a broken rule in minutes;
  the handoff applies the same rule after the full gate, returns a refusal
  to you as feedback, and records the boundaries you opened under
  `integrator_opened` in the accepted handoff and the batch's
  `serialized-boundary-published` row. Until then such a change was refused
  outright: on 2026-09-27 an integrator built a Phyrexian life payment
  through the wire crate, the client protocol and
  `policy/version-migrations.json` that no packet could claim.
- While the [Oracle lowering reset](../oracle-lowering-reset.md#reset-rules)
  is open (the `reset` entry of `policy/serialized-boundaries.json`), packets
  do not move versions. Move each version of every boundary the merged batch
  changes once, by one. No move needs a migration record; reset close
  appends one per boundary. The characterization refresh re-records a moved
  command trace with its event chain, and the retained case's own checks
  decide the behavior.
- Shared owners ([card-worker.md](card-worker.md#shared-owners)).
  When two candidates add the same procedure or effect in different owners,
  keep the shared one (`vizier-engine`) and route the Magic one through it.
  During the reset no candidate adds an `EffectPrimitive`, `EffectSpec` or
  `AbilityAst` variant or a matcher; drop one that does. A Magic-only owner added where a shared one already
  exists is a packet defect review should have caught: port it to the shared
  owner in the batch when you can, otherwise name it in the merge commit's
  body so the separate porting pass picks it up. `check-kernel.sh` is part of
  the gate when a kernel crate changed.

## Dropping a packet

When a packet needs a design decision or foundation work you cannot do in
this batch, or the handoff refuses its frozen candidate, drop it and
integrate the rest instead of blocking the batch. Take its changes back out:
its cards' compliance cases must be at TASK.target's version, and what only
it needed goes with it. Commit, check the reply with `--checks drop --report
PATH`, and reply `{"dropped": [{"job_id": ..., "reason": ...}]}`, naming
every packet you drop at once; at least one packet stays.

The coordinator (`card_agent_integrator_drop`) re-scopes the batch in one
transaction: a successor batch whose manifest is the frozen one without those
packets (packets, bases, overlaps and obligations recomputed, a
`packet_drop` amendment naming the predecessor, the round and your commit),
the predecessor `drop-superseded`, and each dropped packet `parked` with its
candidate cleared, its reason in a `packet-dropped` history row and its card
reservations kept, so its families stay held and the planner does not plan
it again. The next tick prepares the successor from your commit and resumes
your session with a new TASK. Its seal, validation, handoff, publication and
settlement cover only the kept packets. An operator later retries a dropped
packet (`retry editor`), corrects it (`supersede`), rebases it
(`rebase-dropped`) or releases it (`release-parked`). `rebase-dropped` starts
the same assignment on the staging base from the dropped candidate, rebased
three-way, and tells its editor your drop reason, so give a reason that names
the missing support.

## PlayerView checks after the unified-base handoff

Before landing a packet, review its recipient impact and foundation proof from
[card-worker.md](card-worker.md#playerview-admission-on-the-unified-base).
An ordinary card may reuse a proven shape; a new representation, visibility,
trigger, continuation or payment shape needs its shared PlayerView owner in
the foundation. Include model-free and template packets in this review.
Native success or an unchanged action/effect enum is insufficient evidence.
Missing recipient support is built at its shared owner in the batch, or the
packet that needs it is dropped; do not accumulate it as a future release-only
projection fix.

For a new or changed engine enum, verify that the shared recipient export and
decode owners name every variant and enforce the card-worker exhaustiveness
rule with `clippy::wildcard_enum_match_arm`. A named unsupported variant still
blocks recipient admission; explicit rejection is a review obligation, not
support. Keep numeric unknown-tag refusal and require the affected recipient
cases even when exhaustive matching compiles.

Until the running lane adopts the unified base, distinguish native admission
from recipient admission in its existing evidence and handoff notes. Obtain
any recipient report from an exact integration candidate and record that base;
an older native-only worker checkout cannot certify the unified path. Keep the
running pins until H2 and the safe handoff boundary are complete.

Keep the native compliance gate. In addition, run all the batch's declared
behavior cases with the same adapter and corpus through recipient dispatch:

```sh
python3 compliance/run.py --root "$corpus_root/compliance" test all \
  --adapter "$adapter_binary" --adapter-arg=--player-view \
  --transport batch --case CASE_ID --json-report "$evidence/player-view.json"
```

Repeat `--case` for the batch's cases. A zero-case selection is not evidence;
record its selection and executable/input identity. The recipient path checks
both viewers and has no native fallback. Diagnose missing permitted facts,
current actions, payment bindings or public controls at their shared owner.
After handoff, both positive and negative declared cases must have recipient
coverage before the packet is admitted. A coverage failure blocks admission;
it is not an expected negative rules result. Run one deduplicated affected
selection for the packet/batch from the same adapter and corpus. Reserve the
full corpus gate for the settled batch rather than each repair.
Use the shared `player-view-v1` bot for bot-facing regressions. Serialized
boundary changes follow their [admission rules](#baselines-and-boundaries);
gate/build changes belong to the workflow lane. Worker repinning requires clean backend acceptance, a tested workflow and
the [safe drain boundary](../player-view-card-lane-handoff.md#card-worker-handoff).
The pipeline ends when the batch merges to vizier main. The hosted service
takes a new main and publishes its products separately; no receipt here is a
product pass.

The handoff candidate makes `verify.py` run native and full PlayerView
conformance from one corpus and one adapter.

## Tooling and tests

Fix what you run into. Since 2026-09-24 everything under `scripts/` outside
the gate is yours to repair in the batch, with no approval step: unit tests,
class and template tooling, increment and index scripts, generators, the
dashboard. The gate is `PROTECTED` in
`scripts/card_agent_integrator_proof_sources.py`, the files that judge a
batch; a change to one is refused with the list, and a fix it needs is a
workflow repair, so report the batch blocked and name it.

- Keep assertions meaningful. A test that pins live state a batch may
  legitimately change, such as a family's proof in
  `policy/proven-features.json`, should state that state in a fixture
  (`scripts/tests/registry_fixture.py`); the workflow lane's lint refuses a
  test that asserts a named family's proof against the live registry.
- A changed test file keeps its test functions unless you delete the whole
  file or name the removed tests, with the reason, in the report.
- List every file under `scripts/` you changed in the report's
  `tooling_changes` (`path` and a one-line `reason`, plus `removed_tests` for
  a test file that lost tests). The seal receipt and the settlement record
  carry it.
- `--checks narrow --report PATH` shows these findings (the `tooling_changes`
  listing only when it has the report, so pass it) and runs the Python test
  modules you changed, whose script you changed, or that read a policy file
  you changed, in both test lanes, since narrow runs before the gate's engine
  lane does. A change to `policy/proven-features.json` or
  `scripts/tests/registry_fixture.py` runs the registry's readers (class,
  template, composition, trigger, shape and mutation modules, the
  proven-features, foundation and planner modules and the dashboard's), about
  30 modules and five minutes; `policy/required-tests.json` runs the test
  inventory's and `policy/card-scale-behavior.json` the characterization's.
  Its result names the modules and their time. `--checks full`,
  `--checks final` and the seal refuse the same findings.
- Narrow and full also predict, from Git alone, whether full's
  characterization refresh will refuse your `policy/card-scale-behavior.json`.
  The refresh accepts only TASK.target's hashes or the ones it proves on the
  normalized tree. A baseline you leave as the target's always passes; one
  your tree changed passes only when normalization wrote it on this target
  and no catalog, crate, Cargo file or retained case changed since. Otherwise
  the finding names the restore
  (`git restore --source=TASK.target -- policy/card-scale-behavior.json`,
  then commit), and full re-records the baseline in the same run.
- Full's first stage, in seconds, checks the report against HEAD and that
  prediction. The next is `case-parse`, also narrow's first long stage: every
  compliance case pair your tree changes or adds under `compliance/cases/`
  since TASK.target is parsed by the runner and then by the adapter's
  `expand` (parse, card compilation and elaboration, no game executed): about
  40 seconds for 30 cases once the adapter is built, several minutes cold.
  Narrow reports its findings with the rest; full stops there before build
  admission and normalization, so a case edited after narrow passed fails
  within minutes rather than in the case run.
- After `case-parse`, narrow runs the changed cases and the cases the frozen
  packets declare through the adapter the gate will use (the release adapter
  in the `full` selection), through both boundaries as the gate does (native,
  then `--player-view`; a PlayerView finding says so), and once the rest
  passes, the whole corpus, with
  the gate's process-CPU budget per case (six seconds on Ralph, two on the
  reference runner); a case over it is re-measured at one job, at most
  twice, and is a finding only when every measurement is over, as in the
  gate. A `conformance` finding
  names the case, its diagnostic or the budget it missed. The adapter build
  warms the gate's own stage. On a normalized tree a failing characterization
  shard is a failing test. When narrow could not normalize, a
  `characterization-preview` finding is full's refresh refusing a moved
  command trace (never while the lowering reset is open): repair the
  behavior; a `characterization_preview` record of
  moved event chains is what the refresh re-records: leave
  `policy/card-scale-behavior.json` as the target's. A
  `bench-board-keys` finding is publication preparation's refusal of a key
  your code changed, with the `--record` command. `test-selection` lists
  every added and removed test against the accepted inventory and every Rust
  test a frozen packet declares that the build does not select. See
  [gate parity](../gate-parity.md) for what each gate rule's predictor is.
- Given your frozen manifest, narrow normalizes the tree itself once its
  Git-only lint tier (format, architecture, structure, dependency policy) is
  clean: full's three normalization stages run on your HEAD and commit as the
  executor (`Normalize optimistic consolidation artifacts`), and clippy, the
  test build, the tests, the cases, the gate's `card-sets` check and the corpus
  then run on that normalized tree, the tree the gate checks. On your
  unchanged tree full adopts the characterization refresh and re-runs
  publication preparation, which then rewrites nothing (a retained stage is
  adopted only when its own post tree is HEAD), and the gate takes narrow's
  passes for clippy, the test build, the workspace tests, the corpus,
  card-sets, format and structure (its report says `REUSED narrow pass`), so a
  round that fixes nothing after narrow runs each once. The workspace tests'
  pass carries its selected tests and per-test times, which the gate's budgets
  judge as its own run's; a pass slower than the gate's remaining test time is
  run again. A `publication-preparation` finding is
  normalization-0 failing: its log names the generator that stopped. A
  `characterization-refresh` finding is the refresh refusing a moved command
  trace. A `card-sets` finding is the gate refusing the regenerated artifacts.
  Fix the batch and rerun narrow; never write regenerated artifacts,
  promotions or characterization hashes by hand: normalization writes and
  commits them itself. If your fix after a narrow touched a crate or catalog,
  the next narrow restores the target's baseline before normalizing again
  (`baseline_restored`); you need not. When narrow cannot normalize (no frozen
  manifest, or a vocabulary refresh in progress), it previews normalization-0
  on a scratch copy of HEAD and the card-sets check on what it wrote, as
  before, and classifies the characterization shards' failures as the refresh
  would.
- Narrow runs in two tiers. The fast tier (format, architecture, structure,
  clippy, the Rust test build and the selection delta) takes minutes; a
  finding there ends the run with `tier: fast` and `skipped` naming the long
  stages, because batch 66954988 (2026-10-04) spent six hour-long passes
  re-running the corpus to learn one lint class at a time
  ([integration latency](../integration-latency.md)). The long tier (the
  tests, cases, corpus, card-sets check, Python modules), and the
  normalization before it, run only once
  the fast tier is clean, and then reports every finding at once.
  Normalization runs between the lint tier and clippy: a lint finding skips
  it, and a normalization failure skips the long tier.
- Run `--checks lint` after every repair and before narrow. It runs the fast
  tier's lint stages and clippy on HEAD as committed, with no normalization
  or test build, and reports every finding in minutes; its passes are
  narrow's to reuse. Batch 8c81724f (2026-10-27) spent its first three
  narrow runs, about 90 minutes, on clippy and line-limit findings its own
  repairs had introduced, each run behind a normalization. Lint never stands
  in for narrow: full still requires a narrow pass.
- A narrow stage whose inputs have not changed since it last passed this
  round is reused rather than run (`reused` in the result names each with the
  commit it passed at). A fix under `scripts/` that the Rust runner does not
  import reruns no Rust stage; a fixture, case, policy, crate or design change
  reruns what reads it. Commit small, then rerun narrow: it costs only what
  changed.
- Some tooling runs from the executor's pinned runtime rather than your tree
  (the packet check's `check-card-increment.sh`). A repair to it reaches main
  but takes effect at the next runtime deploy.
