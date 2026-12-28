# Gate parity

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

The staging integrator's turn ends when its tree passes `--checks narrow` (about
16 minutes on Ralph) and `--checks full` (about 30 to 60 minutes), and the
batch then meets the handoff and publication with checks of their own. In the
week of 2026-09-21 a failure that appeared only in full, at the handoff or at
publication cost about an hour each time. The owner's rule, 2026-09-27:

> Every potential failure needs to show up to the integrator in turn and
> early. Stop adding failures that only happen at gate time.

## Invariant

A rule that full, the handoff or publication enforces ships in the same change
as its in-turn predictor (a narrow stage, or a `--checks plan` or `--checks
report` finding), or with a written reason here why it cannot run before the
gate. Narrow predicts; full, the handoff and publication decide. A predictor
may be cheaper than the rule it predicts as long as its verdict is the rule's
on the same tree; when it is not (it runs on the batch tree where the rule runs
on the normalized tree), the table says so.

## Where the minutes went

Batch 8037cbf1's round 1 (2026-09-26/27, Ralph, `card-integration` lane in
`full` mode) is the sample the timings below come from. Narrow took 22 minutes
(00:13 to 00:35). The first full attempt took 37 minutes and failed in
`validation-3` (`verify.sh --scope card`) 28 minutes in, on two conformance
cases (`foundation.mana.equip_target_cost_reduction`, `set.HOB.dwarven-mauler`,
both `cannot_pay`); the passing attempt took 27 minutes. Inside the gate:
`workspace-test-build` 298 s and `workspace-tests` 466 s (both warm on narrow's
build in the passing attempt: 95 s and 295 s), `clippy-all-features` 184 s
(warm: 1 s), `compliance-release-adapter` 137 s (warm: 0.3 s), `conformance`
150 to 245 s, `card-sets` 69 to 147 s, `verify-runner-self-test` 54 to 80 s,
`required-analysis-tests` 93 to 99 s. Outside the gate: `normalization-0`
(publication preparation) 204 s, `validation-0` (packet union) 178 s.

Neither failing conformance case was among the 59 cases the batch changed:
the batch's engine change broke cases it never touched. A changed-cases-only
predictor would not have found it; the whole corpus through the gate's adapter
would have, about 45 minutes earlier.

## The table

Status: **narrow** (narrow runs the rule or a faithful predictor), **plan** or
**report** (`--checks plan` / `--checks report` shows it), **partial** (a
predictor that misses named cases), **none** (with the reason it cannot run
early). "Closed" names the change that added the predictor.

### `--checks full` (`card_agent_integrator_preflight.full_attempt`)

| Check | Fails at | In turn | Status |
|---|---|---|---|
| Report against HEAD: target is HEAD, manifest digest, obligations preserved, overlap resolutions, no remaining duplication (`card_agent_optimistic_proposal.check`) | seconds | `--checks report`; full's first stage | report |
| Every packet's foundation registration and class template committed (`committed_proof`, `committed_templates`) | seconds | `--checks report` | report |
| Report scope (`report_scope`) | seconds | `--checks report` | report |
| Gate files unchanged, keys of `policy/required-tests.json`, test loss, `tooling_changes` listing (`card_agent_integrator_authority.findings`) | seconds | narrow with the request and report; full's first stage | narrow |
| Characterization boundary: identities, order, domains, retained cases, registered versions and migrations (`characterization.boundary`) | seconds | `--checks report` | report |
| Characterization baseline stale (`characterization_staleness.finding`) | seconds | narrow, plan | narrow |
| Changed cases parse in the runner and the adapter (`case_parse`) | 1 to 2 min | narrow's first long stage | narrow |
| Capacity lease held, build admission (disk, cache) | 2 min | plan names the admission command; the lease is the executor's | plan |
| Main advanced (`current_target`) | any | plan, report, narrow's live context | plan |
| Vocabulary refresh (legacy admission) | 5 min | plan shows the authority; the refresh needs the diagnostic checkout | none: legacy path, one batch in September |
| `normalization-0`: promotions of the batch's proven cards, `update-publication-artifacts.sh` generation, and the bench board key refresh (`bench_board_keys.refresh`) | 5 to 8 min | narrow runs this exact stage on the batch tree itself and commits it once its lint tier is clean (2026-10-16; `card_agent_integrator_preflight.normalize_tree`), reporting its failure as `publication-preparation`; a full attempt on the unchanged tree runs the stage again and it rewrites nothing, since a retained stage is adopted only at its own post tree and the refresh commits after it. Without a frozen manifest or under a vocabulary refresh narrow previews it on a scratch worktree of HEAD instead (closed 2026-09-28 after batch fbcca4fd's deck catalog failure); the bench key refusal is also predicted from narrow's `the_bench_boards_keys_are_what_they_were` failure | narrow |
| `normalization-1`: test inventory extension (`card_agent_test_inventory.extend`: accepted inventory consistent) | 8 min | narrow's `test-selection` reads the same policy | narrow |
| `normalization-2`: characterization refresh (`integrator_characterization.refresh`): probes of target and candidate, command traces unchanged, no unproven hash | 15 to 25 min | staleness predicts the unproven hash, and narrow restores the target's baseline itself when its own earlier normalization wrote HEAD's and an input changed since; narrow runs the refresh on its normalized tree (2026-10-16), so the hash shards run against the re-recorded baseline and a `characterization-refresh` finding is the refusal of a moved command trace; a full attempt on the unchanged tree adopts this stage, the last one committed. When narrow could not normalize, the shards' failures in its `workspace-tests` are classified as re-recorded (event chain only) or refused (command trace) (closed 2026-09-27) | narrow |
| `characterization_evidence` / `require_refresh` on the normalized tree | 25 min | the same proof, re-read | narrow (via the two above) |
| `validation-0`: packet union (below) | 25 to 30 min | see the packet union table | partial |
| `validation-1`: test inventory command | 30 min | narrow's `test-selection` | narrow |
| `validation-2`: consolidation architecture check on the normalized tree | 30 min | narrow's `card-scale-architecture --publication-membership` | narrow |
| `validation-3`: `verify.sh --scope card` (below) | 30 to 60 min | see the gate table | partial |
| Changed Python tests on the normalized tree | 55 min | narrow runs them on the batch tree (both lanes' policy readers) | narrow |
| Final report check, vocabulary unchanged | 60 min | the same checks as the first stage | report |
| `review_job`: evidence items within the reviewer's bound (16) | 60 min | none; the receipt does not exist before normalization | none: needs the receipt; the bound is a constant a change to the receipt shape must respect |

### Packet union (`card_agent_packet_union`, `validation-0`)

| Check | In turn | Status |
|---|---|---|
| Job contracts, duplicate jobs, assigned cases exist (`check_assigned_cases`), promotion specs, pending cohort cases | the frozen manifest is fixed; the handoff findings in narrow's live context read the same jobs | narrow |
| `cargo fmt --check`, corpus `check`, candidate architecture | narrow `format`, `case-parse` (runner parse of the changed cases), `card-scale-architecture` | narrow |
| Declared exact Rust tests pass (`check_exact_rust_tests`) | narrow runs the whole primary lane, which contains them once accepted; the declared names are checked against the built selection (closed 2026-09-27) | narrow |
| Declared cases pass through the debug adapter, `--transport batch`, `--case` per declared case | narrow runs the changed cases and every case the candidates' jobs declare, then the whole corpus, through the gate's adapter (closed 2026-09-27) | narrow |
| Promotion (`card_promotion.py`), assigned cardpack check, whitespace of new files | normalization-0 runs the union's promotions and cardpack refreshes first and commits them (`card_agent_packet_union.promote`), so the union finds nothing left to write; its source check stays as the rule (closed 2026-09-28 after batch fbcca4fd's four unpromoted Food cards) | narrow |
| Source unchanged by the checks (`require_source`) | none | none: a property of the checks, not of the tree |

### `verify.sh --scope card` (`validation-3`)

The lane's selection (`card_agent_validation_scope.describe`) is `native` or
`full`; the stages below are the `full` selection batch 8037cbf1 ran, less the web,
browser and service stages that moved with the hosted service.

| Stage | In turn | Status |
|---|---|---|
| `toolchain`, `build-cache`, `dependency-policy`, `research-provenance` | seconds each; deterministic on the tree | none: cheap and not tree-shaped; a failure here is host state. Candidates for a narrow stage if one ever fails a batch |
| `format`, `card-scale-architecture`, `structure`, `clippy-all-features` | narrow's four cheap stages | narrow |
| `verify-runner-self-test` (engine-lane Python tests, 54 to 80 s) | narrow runs the modules the batch changed or touched, and both lanes' readers of a changed policy file | partial: a module that reads changed data indirectly is missed; running the whole engine lane in narrow would cost 80 s and is the fallback if this misses again |
| A frozen `template` conversion's bytes against the tree's class generator (`test_committed_generated_cases_are_current`, `test_committed_template_instances_are_current`, and `check_outputs` on the frozen hashes) | before any round: the integrator re-derives every conversion member on the target tree with the target's own generator when it composes a batch and when main moves under one (`card_agent_conversion_drift`), and releases a member the target renders differently or refuses, dissolving the batch at a retarget (closed 2026-10-17 after incident 3ea1c23d: a conversion frozen on 2026-10-15's generator met the typed template bindings of 2026-10-16 at retarget and could neither keep nor regenerate its bytes) | narrow: the predictor runs earlier than narrow, on the target before the batch holds the member |
| `card-sets` (support records, generated indexes, trackers, set packs, supported catalog) | narrow runs the gate's whole `check-card-sets.sh` on the tree it normalized and names a refused support record with its repair; that pass (`card-sets-gate`) stands in for the gate's stage. When narrow could not normalize it runs normalization-0 on a scratch worktree of HEAD and the check on that (closed 2026-09-28; batch 6e3c76b1 met "C13 support record is stale" 45 minutes into full, and the set update was made to settle in one run the same day) | narrow |
| `workspace-tests` that compile in an artifact normalization rewrites (`include_bytes!`/`include_str!` of, for example, `fixtures/cards/supported-playtest.jsonl` or `fixtures/client-kernel/transcript-v1.json`) | narrow's workspace tests run on the tree it normalized (2026-10-16), so these run there like every other test; when narrow could not normalize, its `card-sets` preview normalizes a scratch copy and maps every rewritten file to the Rust test targets that compile it in (a library module's tests filtered by its file stem, an integration test by its target), runs them there, and reports a failure as `normalized-tests` (closed 2026-09-29 after batches ae266d4d and a6df59f5 passed narrow and failed full's verify three times: the retained client transcript's schema stamp, and the supported pack's ruleset pin) | narrow |
| `unlimited-tracker` | none | none: it checks the Unlimited tracker the normalized tree regenerates; the scratch-copy normalization above is where a predictor would run if it ever fails a batch |
| `cardpack`, `unlimited-playtest-cardpack`, `supported-playtest-cardpack` | none | none: verify the regenerated packs |
| `workspace-test-build`, `workspace-tests` | narrow `rust-test-build`, `workspace-tests` (every failure, `--keep-going`) | narrow |
| `required-analysis-tests` | narrow, once otherwise passing | narrow |
| `protocol-minimal-check`, `client-transcript-build`, `client-transcript`, `wasm-abi` | none | none: `full` mode only; builds of feature gates clippy already compiles under `--all-features`; the WASM ABI check is main's |
| `compliance-release-adapter` (or `compliance-fast-adapter` in `native` mode) | narrow builds the lane's adapter in the shared target, so the gate's stage is warm (closed 2026-09-27) | narrow |
| `conformance`: whole corpus through the lane's adapter, `--transport batch`, native and `--player-view` boundaries | narrow runs both boundaries (the PlayerView pass closed 2026-10-05: batch c5a3cbb0 failed ten cases there an hour after narrow's native-only corpus passed); it runs once otherwise passing; until 2026-09-27 the stage ran only when `target/fast/` held an adapter, which the `full` lane never builds, so on Ralph it had never run (closed 2026-09-27) | narrow |
| Per-case CPU budgets (compliance cases, 2 s process CPU), per-test wall budgets (Rust tests), the analysis lane's limits (`budget_failures`, `analysis_lane.read_report`) | narrow's conformance stages read the runner's measurement file as the gate does and apply `verify.local_budget_failures` (closed 2026-09-27); narrow and the gate both re-measure a case over its limit with the same command at one job, at most twice, and refuse it only when every measurement is over (`compliance_budget_remeasure`, 2026-10-18: batch 16c32c0137 failed narrow on a 2 s case measured at 8.295 s under load 85); the Rust runner enforces its per-test limit as the kill timeout in narrow's own run, and narrow's analysis stage reports the lane's limits with `--report-only` | narrow |
| Test-selection fingerprint: count, sha256, required present, added and removed accepted tests (`selection_failures`) | narrow's `test-selection`, now with the whole delta and the accept command, and the declared tests of the frozen jobs (closed 2026-09-27) | narrow |
| Analysis report present and within budget | narrow's `required-analysis-tests` (`--report-only` reports the budget without refusing) | partial: narrow reports, the gate refuses; the numbers are the same |
| `verification changed the worktree` | none | none: a property of the stages on the normalized tree |

### Handoff (`card_agent_optimistic_handoff.proof`, and `step_publish`)

| Check | In turn | Status |
|---|---|---|
| Batch status, receipt contract, manifest digest, policy, expected main, bases are ancestors, final tree | none: about the sealed receipt | none: written by the seal, from a passing full and final |
| `manifest_proof`, `require_history`, `require_proposal` | narrow's live context (`handoff_findings` calls `candidate_proofs`, which starts with `manifest_proof`) | narrow |
| `proposal_proof`: report target, manifest digest, obligations, no remaining duplication, resolutions, `report_scope`, review scope | `--checks report` runs `check`, the same rules | report |
| `packet_proof` for every frozen candidate: job contract, packet row and digests, exact review event and its order, review receipt role, bundle digest and heads, tree, ancestry, path grant, template descriptors, native and no-model review requirements, Oracle reservations | narrow's live context and plan (`handoff_findings`) | narrow |
| `boundary_proof`: the serialized-boundary rule under the review that saw it, else grandfathered | in `packet_proof`, so narrow's live context | narrow |
| `obligations_proof`: a frozen candidate's claimed boundaries' version and migration obligations | in `packet_proof`, so narrow's live context | narrow |
| `merged_proof`: the consolidated proposal's diff from the target within the union of its packets' claims, with the obligations | in progress on `codex/narrow-boundary-obligations-20260927` (a narrow finding on the merged tree) | narrow (that change) |
| `committed_templates` of a no-model foundation packet on the proposal | `--checks report` | report |
| `validation_proof`: three normalization steps, gate report proof, packet union report | none | none: the evidence full produces; full's own `check_normalized` applies the same `require_report` |
| Preflight adoption history, vocabulary verify | none | none: about full's own receipt |
| `settlement_proof` | none | none: reads the publication's receipt |

### Publication (`step_publish`, `card_agent_optimistic_publication`)

| Check | In turn | Status |
|---|---|---|
| Publication hold (parallel lanes), main still the target else `advance` | none: main moves after the turn | none: a retarget is the pipeline's answer, not a failure to predict |
| `binding`: a new delivery (commit differs from main), ancestry | none | none: written from the accepted handoff |
| `require_authority`: legacy cohort fence per packet, lane lease, turn owner, ledger identity | none: about the legacy coordinator's state at publication time | none: no tree change repairs it; a failure blocks and the operator recovers |
| `publisher._publish`: push to the remote, receipt, `retain_event` | none | none: transport |
| `record_grandfathered`, `record_published` | none | none: bookkeeping of an accepted handoff |
| `settle`: reservations released, next base | none | none: after publication |

### Submission (`card_agent_optimistic_integrator.accept`) and the seal

| Check | In turn | Status |
|---|---|---|
| Attestation (`card_agent_integrator_attestation.require`): the submitted report is the one full and final bound | `--checks final` | report |
| Adoption of the in-turn preflight (`require_submission`, `require_groups`: every retained normalization stage ran in an executor-owned process group) | none | none: about the executor's own process census. Batch 8037cbf1's round 1 met it when a stage the model had run by hand was adopted; `card_agent_normalization_reuse` now adopts only stages the executor itself ran |
| Submitted commit contains the request head, target and every candidate; report target is the commit | `--checks report` | report |
| `seal`: `require_proposal`, `check` | `--checks report` | report |

## Closed on 2026-10-05

- **The PlayerView boundary in narrow.** The gate's `conformance` stage
  passes `--player-view` to `run-conformance.sh`, so every case runs through
  the native and the PlayerView boundary; narrow's changed-case stage and
  corpus stage ran the native boundary only. Batch c5a3cbb0 passed narrow's
  corpus (8086 cases) at 02:42 and failed ten cases in the gate's PlayerView
  pass at 04:00 (`Graph(IncompleteKnowledge)` on ascend, surveil and two set
  cards). Both narrow stages now run both boundaries; a PlayerView finding
  carries `boundary: player-view` and says so in its message.

## Closed on 2026-09-27

- **Conformance in narrow.** `card_agent_integrator_conformance` builds the
  adapter the lane's gate will run (`release` for the `full` selection, the
  `fast` profile for `native`) in the round's shared Cargo target, runs the
  cases the batch changed and the cases its frozen jobs declare right after
  `case-parse`, and the whole corpus once narrow is otherwise passing, both
  through `compliance/run.py test all --transport batch` on the corpus
  `prepare-compliance-corpus.py` derives, with the per-case CPU budgets read
  from the same measurement file the gate reads. Failures name the case, its
  diagnostic and the budget it missed. The adapter build warms the gate's
  `compliance-release-adapter` stage, so the round pays for it once. Measured
  on Ralph (cow worktree, `nice -n 15`, 4 Cargo jobs): see the section below.
- **Characterization refresh preview.** When narrow's `workspace-tests` fail
  in `characterization_tests::specialized_paths_preserve_production_hashes_*`,
  the shard's printed characterization is compared with the target's baseline.
  Cases whose command trace moved are the refusal full's refresh would make
  ("repair the behavior, do not re-record"), and stay failures under
  `characterization-preview`. Cases whose event chain alone moved are what the
  refresh re-records from the target's baseline; their shard failures are
  removed from narrow's verdict and reported under `characterization_preview`,
  with the instruction to leave `policy/card-scale-behavior.json` as the
  target's. A baseline the batch edited still gets the staleness finding.
- **Selection delta and declared tests.** Narrow's `test-selection` reports
  every added and removed test against the accepted inventory with the accept
  command, names a removed test's test-loss rule, and checks that each Rust
  test the frozen jobs declare is in the built selection, which is what
  `card_agent_test_inventory` and the packet union's `check_exact_rust_tests`
  need.
- **Bench board keys.** When narrow's `workspace-tests` fail in
  `the_bench_boards_keys_are_what_they_were`, narrow measures the keys the
  tree's code computes for the target's pack (`bench_board_keys.measure`). Keys
  that match the target's record are the supported pack moving them, which
  publication preparation re-records, and the failure is reported as such;
  keys that differ are the refusal publication preparation would make, with
  the `--record` command and its condition.

## Measured added narrow time

Ralph, 2026-09-27, `afb74f8b8d` in a cow worktree snapshotted from the
2026-09-19 base (so every build below is colder than a live round's), wall
clock at `nice -n 15` on 32 cores with 4 Cargo jobs and `CARGO_INCREMENTAL=0`:

| Step | Seconds | In the live gate |
|---|---:|---:|
| Release adapter, no `target/release` | 238 | 137 (`compliance-release-adapter`, batch 8037cbf1) |
| Release adapter after an engine crate edit | 179 | |
| Debug adapter after the same edit (case-parse's) | 46 | |
| 59 cases, release adapter, batch transport, 4 jobs | 37 | |
| 59 cases, debug adapter | 68 | |
| Whole corpus, 5,345 cases, release adapter (`fast-prebuilt`) | 219 | 150 to 245 |
| `bench_board_keys` example, warm test build | 51 | |

No case of the 5,345 exceeded its two-second process-CPU budget; the slowest
took 0.81 s. So a narrow run that changes engine crates pays about three
minutes for the adapter, which the gate then does not pay, and 40 s for the
changed and declared cases; a passing narrow pays another three and a half to
four minutes for the corpus. A narrow that fails earlier pays only the
adapter and the changed cases. Batch 8037cbf1's narrow would have gone from
22 to about 29 minutes and reported the two `cannot_pay` cases at 00:42
instead of the gate's 01:22.

## Open

- Publication preparation (`update-publication-artifacts.sh`) has no
  predictor. It rewrites the tree, so a predictor is a run in a scratch copy
  of the committed tree (about 200 s) whose generated diff is discarded; the
  bench key refresh would then be predicted exactly rather than from the
  test's failure. Take it when a generation failure next costs a round.
- `bench_board_keys.refresh` refuses a batch that changes what the key reads
  and also grows the pack, even after `--record`: the record made for the
  batch's pack is not the grown pack's, and the code no longer computes the
  target's keys for the target's pack. The justification needs the proposal
  commit's pack as a third reference. Narrow's finding says so.
- `verify-runner-self-test` runs the whole engine lane; narrow runs the
  changed and touched modules. If a module fails the gate that narrow did not
  select, add the lane to narrow (80 s) rather than widening the selection by
  hand.

## Narrow's cost

Narrow is the predictor of everything above, so its cost is paid on every fix. On 2026-09-28 it took about 25
minutes on Ralph (Rust chain 12.6, whole corpus 5.3, changed Python tests 2.6, the scratch-copy normalization
about 4.5, case parse and changed cases 2.3), and batch fbcca4fd ran it eight times in one round. A stage now
reuses its last pass in the round when HEAD differs from the commit it passed at only in paths it does not read
(`card_agent_integrator_narrow_reuse`): a tooling fix the Rust runner does not import reruns no Rust stage. The
rules are written from what each stage reads on the tree, and are conservative: a stage that runs the tree's own
tooling reads the import closure of its entry scripts, and anything not shown to be ignored counts as read.
