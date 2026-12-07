# Unlimited Throughput Cleanup

Status: implemented

## Objective

Reduce the cost of adding Unlimited Edition mechanics and cards while keeping
the production rules path, typed state, replay, checkpoints, and portable
compliance corpus authoritative.

The implementation and Aura pilot measurements are recorded in
[Aura Pilot Results](plan.md). The later
[verification check optimization](plan.md)
records the tracker and protocol-check profiles.

Finish this work before resuming the
[Unlimited support plan](../unlimited/plan.md). The cleanup must remove repeated
semantic implementations, derive mechanical corpus indexes, and prove the new
workflow with a multi-card Aura batch. After the pilot, update the normative
[Rules Development Process](../rules-development-process.md) and the Unlimited
plan to describe the workflow that the repository supports.

## Baseline

Commit `789718f` supports 117 of 292 Oracle identities. The tracker has 175
pending cards.

The four preceding feature intervals show the throughput problem. Git commit
times include all work between commits, so they measure the development loop
rather than test execution alone.

| Feature | Interval | Cards promoted | Files changed | Line churn |
|---|---:|---:|---:|---:|
| Chosen X | 68 min | 1 | 84 | 2,542 |
| Chosen-X life gain and pump | 52 min | 2 | 47 | 1,885 |
| Mass damage | 33 min | 2 | 42 | 1,406 |
| Typed land zone-change triggers | 52 min | 2 | 57 | 1,766 |

The complete warm verification lane takes about 30 seconds. Cardpack checks
take less than one second each. More verification tuning cannot recover most
of each feature interval.

Ten recent feature commits changed the same compiler, AST, hashing, compliance
parser, suite, coverage, and generated-artifact files. Each also changed
`compliance/example_adapter.py`. Those commits added 1,276 lines and removed
153 lines from that Python file. It now contains more than 4,200 lines even
though `compliance/README.md` defines it as a model for portability seed cases.

The importer audit reports these broad pending clusters:

| Gap | Diagnostics |
|---|---:|
| Enchant | 42 |
| Regenerate | 11 |
| Banding | 3 |
| Protection keyword metadata | 2 |

Raw clause counts understate shared engine work. Upkeep triggers, tap triggers,
damage prevention, discard, search, and token creation appear as many distinct
sentences that need a smaller set of typed primitives.

## Constraints

- New cases must execute through the production content compiler, rules
  engine, commands, event reducer, and observation path.
- State-changing mechanics must retain checkpoint and replay evidence.
- Runtime code must match typed values and semantic IDs. It must not inspect
  card names, Oracle IDs, set codes, rendered text, or diagnostic strings.
- The compliance corpus must remain usable by another engine. An adapter may
  report a typed `unsupported` result for capabilities it has not implemented.
- Generated indexes and artifacts must remain deterministic and checked.
- Refactors must preserve existing behavior through focused cases and the
  required repository gate.
- Each shared representation must have concrete users in the selected card
  cluster. Do not add unused selectors, events, effects, or durations.

## Target development loop

1. Read a machine-readable importer gap report and select a prerequisite that
   blocks several cards.
2. Define the smallest typed primitive set needed by the cluster.
3. Add one foundation matrix for the shared semantics and set cases for
   distinct card behavior.
4. Implement the primitives once in the production engine and compiler.
5. Rerun the importer against all 292 Oracle identities.
6. Promote every card whose complete behavior matches passing evidence.
7. Regenerate suite indexes, coverage links, tracker output, cardpacks, and the
   browser manifest with one command.
8. Run the focused production gate for the cluster. Run the full gate at the
   batch or systemic boundary.

A parser-only admission that composes existing primitives should not require a
new rules-engine branch, Python rules implementation, hash dispatcher, or
suite-list edit.

## Phase 1: Restore the reference adapter boundary

Create a named portability seed suite that covers:

- input parsing and typed expectation matching;
- legal, illegal, choice, replay-directive, and partial-assertion results;
- single and persistent batch transports; and
- capability negotiation and typed `unsupported` results.

Run the complete card corpus through the production adapter. Run the Python
reference adapter against the portability seed suite. The focused card gate
should invoke the reference adapter only when `--framework` selects this
portability work.

Remove Python rules-model branches that serve no portability seed case. Keep
the adapter independent of Vizier Rust crates and generated engine state. Its
job is to prove that another implementation can parse the public fixtures and
satisfy the adapter protocol.

Acceptance:

- `scripts/check-unlimited-increment.sh` runs selected card cases through the
  production adapter without requiring duplicate Python card semantics.
- `--framework` proves the independent parser and adapter protocol in single
  and batch modes.
- The required conformance lane retains the seed portability cases.
- `compliance/example_adapter.py` contains no implementation added only to
  emulate an Unlimited card mechanic outside the seed suite.

## Phase 2: Derive corpus indexes and refresh outputs

Make fixture metadata and coverage records the canonical inputs for mechanical
indexes:

- derive foundation membership and levels from case paths and metadata;
- derive Comprehensive Rules case links from each case's `covers` field while
  retaining the pinned numbered-rule inventory and pending status;
- derive set-suite selection from explicit per-card verification records and
  set-case paths; and
- keep one generated occurrence of each case ID in each resulting suite.

Add one update command for a completed increment. It should:

1. validate the corpus and pinned source inventory;
2. run the importer audit and emit typed status changes;
3. regenerate suite indexes and coverage case links;
4. render the Unlimited tracker;
5. refresh candidate and playtest sources, evidence, cardpacks, and the browser
   manifest; and
6. report remaining diffs and required version changes.

Provide an explicit command for accepting a changed Rust test-selection
fingerprint. The command must print added and removed test names before it
writes the checked fingerprint.

Acceptance:

- Authors no longer add one case ID to three suite manifests.
- Authors no longer copy a fixture's numbered rules into a second case map.
- One checked command refreshes all derived Unlimited outputs.
- `check`, `--check`, and repository verification reject stale generated data.

## Phase 3: Consolidate semantic ability construction

Introduce a compiler-owned `AbilitySpec` assembled from reusable typed parts:

- ability kind and activation costs;
- targets, choices, and controller-relative references;
- an optional trigger or static condition;
- ordered effect operations with typed operands; and
- typed duration data for effects that persist.

Oracle parsers and fixture-local definitions should lower into the same
`AbilitySpec`. Card-facing parser nodes may remain as short-lived convenience
values, but the compiler must not maintain separate per-card-family hashing,
reference discovery, metadata, and lowering paths.

Generic code should validate and hash costs, selectors, conditions, effects,
and durations. It should derive required capabilities and referenced semantic
IDs from those parts. The existing verified rules `Program`, `TypedValue`,
target specifications, and native operation registry remain the execution
boundary unless a concrete cluster exposes a missing concept.

Split compiler and compliance code by semantic family before central modules
reach their file limits. Remove obsolete AST variants and parser experiments
after their replacements pass existing cases. The repository has no public
content API compatibility requirement, so migrations should delete superseded
representations in the same batch.

Acceptance:

- A card composed from existing costs, targets, triggers, and effects adds no
  central enum-dispatch branches for hashing, linking, metadata, or lowering.
- Oracle and fixture-local inputs produce equivalent verified programs through
  one semantic builder.
- Existing supported cards retain their compiler status and semantic output.
- Clippy and structure checks pass without local lint suppressions.

## Phase 4: Add cluster and iteration tooling

Extend the importer audit with a stable machine-readable report. Group failures
by semantic gap, normalized Oracle template, and blocked Oracle identity. Rank
candidate clusters by:

- cards blocked on the gap;
- implemented prerequisites they can reuse;
- new state, protocol, or rules primitives required; and
- exceptional interactions that need separate evidence.

Add a cluster scaffold command that creates case-pair templates and explicit
card-verification entries without writing expected results. The author must
still choose the assertions, rules, and semantic evidence.

Use three iteration scopes:

- Inner loop: one named Rust test and exact production compliance case IDs.
- Cluster gate: formatting, corpus validation, affected Rust crates, selected
  production cases, audit, tracker, and generated-output checks.
- Repository gate: `scripts/verify.sh` after eight promoted cards, a completed
  cluster, or a systemic schema, protocol, dependency, WASM, or browser change.

Commit each verified increment after its cluster gate passes. After each
repository gate passes, push the accumulated batch before starting another
batch.

Record cards promoted, semantic primitives added, hand-edited nonfixture files,
schema versions changed, gate time, and total interval for each cluster.

Acceptance:

- The audit prints a ranked queue without parsing rendered diagnostics.
- A parser-only card admission uses the inner loop and one cluster refresh.
- The cluster gate does not run the Python rules model for new card semantics.
- The full repository gate allows 120 cumulative seconds of actual test
  execution on a local cold/source-edited run. Compilation, linting,
  typechecking, artifact preparation, and other checks are timed and reported
  separately but do not consume that limit. The warm test-execution limit
  remains 60 seconds, and the restored-cache CI/reference test-execution limit
  remains 120 seconds.

## Phase 5: Prove the approach with an Aura cluster

Use the 42 `Enchant` diagnostics as the first concrete migration. Implement the
base Aura model once:

- Aura spell targets and enchant predicates;
- attachment identity and legality;
- attached-object queries for static and activated abilities;
- attachment cleanup when either object changes zones; and
- checkpoint, replay, state hash, and viewer projection where the state shape
  requires them.

Promote the first static and keyword batch:

- Holy Strength
- Unholy Strength
- Weakness
- Lance
- Flight
- Burrowing
- Web

Then reuse the attached-object recipient for:

- Blessing
- Firebreathing
- Holy Armor

Foundation cases must cover casting legality, attachment cleanup, static
power/toughness changes, granted keywords, and an activated effect on the
enchanted object. Set cases must cover each distinct Oracle behavior. Cards
with protection, control changes, upkeep triggers, or other missing mechanics
remain pending after gaining only the Aura prerequisite.

Acceptance:

- At least eight listed cards reach `verified` in one cluster.
- The importer admits all cards whose complete Oracle behavior uses only the
  Aura model and implemented effect primitives.
- The cluster uses one state or protocol version change per affected boundary.
- The measured interval and file-touch report meet the targets below or record
  a concrete blocker for the next cleanup step.

## Phase 6: Correct the operating documents and resume Unlimited

Update `design/rules-development-process.md` after Phases 1 through 5 pass. It
must describe:

- the portability seed scope of the reference adapter;
- semantic-gap clustering and full-set importer audits;
- the canonical `AbilitySpec` construction path;
- generated suite, coverage, tracker, and artifact updates;
- inner, cluster, and repository gates; and
- throughput evidence required at cluster close.

Rewrite `design/unlimited/plan.md` where its per-behavior loop, importer work,
representation guidance, prerequisite queue, and required checks conflict with
the implemented workflow. Refresh its supported-card baseline and add the Aura
representation decision proven by the pilot.

Mark this cleanup complete in `design/work.md`, return Unlimited support to the
current position, and retain a link to this plan as the basis for its iteration
process.

Acceptance:

- Both documents describe commands and artifacts that exist and pass.
- Neither document requires the Python seed adapter to implement the full card
  corpus.
- The Unlimited plan resumes with an ordered, machine-supported cluster queue.

## Throughput targets

- A shared primitive should unlock at least five cards unless it is a recorded
  prerequisite for a larger cluster.
- A card that uses existing primitives should take no more than ten minutes
  from failing audit to passing focused evidence.
- A cluster should promote at least eight cards within two hours after its
  representation review finishes.
- A routine cluster should touch fewer than fifteen hand-edited nonfixture
  files. Cases and generated outputs do not count toward this limit.
- A cluster should run one full repository gate unless a failing gate exposes
  a fix that requires another run.

Treat these values as regression signals. Record the reason when a cluster
misses one, then improve the owning tool or representation before repeating the
same cost in the next cluster.

## Completion gate

This work completes when:

1. The reference adapter serves a named portability seed suite instead of the
   full evolving card corpus.
2. One command derives corpus indexes and refreshes Unlimited artifacts from
   canonical metadata.
3. Oracle and fixture-local abilities share a compositional typed semantic
   construction path.
4. The importer emits a ranked, machine-readable semantic-gap report.
5. The Aura pilot promotes at least eight cards and records throughput.
6. Focused, framework, and full repository gates pass.
7. The rules-development process and Unlimited plan match the proven workflow.
8. `design/work.md` marks this item complete and restores Unlimited support as
   the current work item.
