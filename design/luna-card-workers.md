# Scaled Luna Card Workers

Status: active

Updated: 2026-09-03

Parents: [Rules and Card Development Process](rules-development-process.md),
[Arabian Nights and Antiquities delivery](early-expansions.md), and
[Rust Build-Time Optimization](build-time-optimization.md)

## Decision

Run as many as twelve isolated Luna card-edit attempts, but do not run twelve
uncoordinated engine lanes or twelve Cargo gates. Put a capability-aware
scheduler in front of the workers, a small measured pool of fixed-path build
and test slots behind them, and one deterministic promotion queue after them.

The unit of work is a semantic mini-batch, not one arbitrary card. A typical
twelve-attempt wave has:

- eight to ten Route A card-local jobs, each containing several cards that use
  the same existing compiler domain;
- at most two independent Route B or C foundation jobs with exclusive semantic
  and source ownership; and
- no parallel Route D or E implementation until its representation and public
  boundaries have been reviewed.

The scheduler may use fewer than twelve slots when it cannot construct twelve
nonoverlapping jobs. Idle capacity is cheaper than two subtly different
implementations of the same rule.

Keep this workflow in the core repository. Card compilation, rules,
compliance, and promotion change atomically, unlike the separately versioned
frontend. Isolation comes from detached worktrees, bounded tools, immutable
candidate bundles, and fresh verification. Splitting card code into a second
repository would make atomic rules changes harder.

This is workflow orchestration, not a conversational subagent tree. A durable
coordinator owns jobs, leases, attempts, validation slots, and promotion. Each
Codex invocation receives one immutable mini-batch, produces one terminal
result, and can disappear without losing queue state. An interactive parent
agent may inspect the first canaries, but it is neither the scheduler nor the
record of correctness. On `ralph`, run the same coordinator as a service and
scale independent Codex processes separately from the smaller validation pool.

## The Dark local canary

The first prototype lives on `codex/luna-card-workers`, based on an immutable
main commit, and creates disposable detached worktrees outside every developer
checkout. It never rebases, pushes, or edits the active main worker's tree.

The pinned DRK snapshot contains 119 Oracle identities. Twenty-two already
compile through the typed parser and 97 remain unsupported. Start with two
four-card parsed-consumer jobs:

1. Squire, Goblin Hero, Scarwood Goblins, and Bog Imp exercise vanilla and
   flying combat cases without compiler changes.
2. Apprentice Wizard, Brothers of Fire, Coal Golem, and Sisters of the Flame
   exercise existing activated mana, sacrifice, targeting, and damage forms.

The prototype permits only Route A, card-local changes: one `.mtg`/`.check`
pair and the runner-produced support/evidence shards for each Oracle identity.
Any compiler, IR, engine, protocol, policy, aggregate, or publication change
must return `needs_foundation`. The runner pins the base commit, renders a
versioned prompt, invokes Luna/max with a native durable goal, repeats the
card-local candidate gate and authority audit, then creates an immutable
candidate commit and bundle without publishing it. Every assigned card also
carries a short explicit behavior proof. The case must demonstrate that proof;
merely loading or attacking with a keyword card is insufficient.

For the first two observations, agent-loop and executor checks reuse the
attempt worktree's warm target. This measures prompt and tool behavior without
pretending the production validation broker exists. The next iteration moves
verification into stable fixed-path slots and reconstructs each bundle there
before any concurrency trial.

### Initial prompt trials

The first three local attempts found runner defects before producing a
candidate. Retain them as evaluation fixtures rather than treating them as
failed card implementations:

1. Prompt v1 authored the intended eight case files and correctly escalated
   when DRK had no loaded suite, but returned an invalid result shape. It spent
   659 seconds and 150,207 tokens, largely exploring gate implementations and
   replaying dirty-worktree diffs.
2. The next attempt did no card work because Codex rejected a per-turn output
   schema on a thread that already had a native goal. Result validation now
   happens after the turn instead of trying to install both contracts.
3. Prompt v2 corrected an initially malformed `.mtg`/`.check` split and passed
   all 919 corpus cases plus the authority audit. The broad focused gate then
   failed 12 unrelated 2ED characterization shards, so the agent safely
   restored its worktree and returned `needs_foundation`. It spent 656 seconds
   and 98,546 tokens. The wrapper also incorrectly required a completed goal
   for this valid terminal classification.
4. Prompt v3 completed the four-card creature batch on its first edit. Its
   explicit per-card proofs produced three exact printed-damage cases and a
   genuine illegal ground-block case for Bog Imp. The model-side candidate
   gate passed 4/4 cases; the executor's warm repeat took 18 seconds and
   reproduced 16 owned case, support, and evidence paths in an immutable
   bundle. The durable goal used 54,204 tokens over 334 seconds.
5. The activated-ability canary proved Brothers of Fire, but Apprentice Wizard,
   Coal Golem, and Sisters of the Flame stayed illegal through six case
   revisions. Luna kept searching and retrying rather than recognizing that a
   parsed card can still lack a usable action or payment path. The operator
   stopped the attempt after 12 minutes. Prompt v4 prohibits raw repository
   exploration, limits the agent to three candidate checks, and requires
   `needs_foundation` after two informed corrections of the same behavior.
6. The first read-only DRK cluster investigation stayed within its sandbox and
   found the destroy compiler, typed target predicates, and existing
   foundation cases, but timed out after 600 seconds. Most wasted calls came
   from guessing paths, asking for 180 instead of 160 lines, and searching a
   directory where the helper accepted only files. The helper now supplies one
   ranked `owners` census, accepts bounded directories, clamps reads, and lets
   `locate` derive terms from the job. The prompt caps discovery at ten helper
   calls. It also requires a mixed cluster to return a card partition for
   re-investigation rather than forcing Route A and a typed-foundation change
   into one implementation grant.
7. A deterministic 14 KiB source dossier replaced repository exploration. The
   first dossier run classified Scavenger Folk as Route A in 133 seconds, but
   returned path-shaped test names and placeholder ownership. Contract
   validation rejected the result before a code worker could receive it.
8. The next two Scavenger Folk runs exposed broad ownership and shared-test
   bottlenecks. The contract now rejects generic `oracle` ownership and the
   shared `rules_text_tests.rs` hotspot for Route A. The dossier ranks the
   relevant parser functions and requires a narrow `compiler.<domain>` claim.
9. Prompt v3 produced an admissible Scavenger Folk handoff in 97 seconds and
   14,371 goal tokens. It selected `compiler.activated`, limited the patch to
   `compiler_activated.rs` and its test module, and named separate recognition,
   near-miss, Oracle-to-render roundtrip, foundation, and set evidence.
10. A five-card restriction cluster returned `needs_review` in 138 seconds and
    partitioned all five cards by typed owner. `split-review` can now replace
    that queue item with five one-card investigations without releasing an
    Oracle identity for duplicate work.
11. Review stopped the first Scavenger Folk implementation before edits because
    its prose contract confused source sacrifice with selection of another
    permanent. The dossier now states the existing `sacrifices_source`
    representation, and contract validation rejects that mismatch. This keeps
    semantic review between investigation and code execution even when the
    model returns valid JSON.
12. One follow-up overcorrected to Route C despite the existing cost parser.
    The dossier now records two facts derived from the inspected base: the cost
    parser already lowers source sacrifice to `sacrifices_source`, and the
    activated parser already composes costs with target destruction. The next
    run returned the intended Route A owner in 77 goal seconds and 13,358 goal
    tokens. It named only `compiler_activated.rs` and its domain test module,
    required recognition and near-miss tests, and required exact
    source-to-typed-to-rendered and artifact roundtrips. Its reviewed result
    materializes to a six-path implementation grant. The contract checker also
    now distinguishes “do not use” a wrong representation from proposing it.
13. A Blood Moon investigation initially ignored the pinned selector fact,
    called a nonexistent representation Route A, and returned an invalid
    implementation kind. Route-specific result skeletons and an explicit
    nonbasic-selector fact corrected the route on the next attempt.
14. The corrected Blood Moon run selected Route B and named hashing, artifact,
    rules-text render/decode, migration, compiler, runtime, foundation, set,
    and roundtrip evidence. It used 24,982 goal tokens over 260 seconds. The
    deterministic materializer still rejected the handoff: it named one dead
    source file, a directory instead of a concrete codec file, and omitted the
    foundation `.check` companion. The dossier now includes the actual selector
    struct, both reference censuses, and exact serializer examples; the
    materializer rejects directory grants and unpaired cases.
15. The first Scavenger Folk code worker found the intended five-line parser
    change and authored full-clause, exact-output, near-miss, rules-text
    fixed-point, artifact roundtrip, and canonical behavior tests. It reached
    the first check after about five minutes without broad repository search.
    The retained historical base then failed an unrelated ARN tracker guard,
    so it could not generate its support shards. It correctly refused to claim
    success, but spent 100,737 tokens and returned invalid non-completed patch
    claims without restoring the tree. The helper now has a grant-bounded
    `abandon` command, and every editing prompt requires `abandon` plus `clean`
    before requesting an exact non-completed result skeleton.
16. Three more Blood Moon handoff canaries exposed independent contract gaps:
    a complete selector constructor census exceeded the 24-owner metadata
    bound; one result substituted unrelated existing land regressions for a
    direct foundation case; and another omitted the affected `l200` workload.
    The bounds now align at 48 paths, Route B/C requires a paired direct
    foundation case, and characteristics/static-effect changes require
    `l200`. The final run materialized a 34-path typed-foundation grant with
    only its six new case/shard outputs required. Runs 16 through 19 used
    27,858/323, 22,590/225, 21,221/200, and 21,154/198 goal tokens/seconds.
17. A four-process DRK investigation canary completed Angry Mob, Blood Moon,
    and Hidden Path and escalated Knights of Thorn. It proved that one shared
    read-only base checkout can serve concurrent investigators, but found two
    more handoff defects. Ranked searches included Rust files no longer linked
    from their crate, and the prompt incorrectly treated one card reaching two
    existing typed owners as a split candidate. The dossier and reviewer now
    admit only compiled Rust modules and keep one Oracle identity indivisible;
    several existing compiler domains become one Route A job. A repeated
    four-process run then classified Knights of Thorn that way and structurally
    materialized Blood Moon and Hidden Path foundation grants. Human review
    caught that Hidden Path can already compose the color selector with the
    zero/zero keyword-grant operation, so the dossier now states that fact and
    points to its focused test owner. Angry Mob found one more refactored
    runtime submodule missing from the grant policy. Active runtime
    modules are now eligible while public/projection/hash boundaries remain
    forbidden, and characteristics submodules require `l200`. A set-specific
    source index also replaces concurrent scans of the compressed Oracle
    snapshot. The workflow tests complete in about five seconds on the loaded
    local host after these changes.
18. The repeated four-process run used 87,777 goal tokens total. Individual
    investigations completed in 102 to 342 goal seconds; running them together
    bounded elapsed model time by the 342-second tail instead of 849 serial
    seconds. All four passed structural materialization after active-owner and
    exact-test-owner fixes. Semantic review approved Blood Moon and Knights of
    Thorn, redirected Hidden Path to the existing selector plus zero/zero
    keyword-grant composition, and held Angry Mob because its turn-relative
    power/toughness contract also introduces a new opponent-controlled-land
    number operand. This is why a twelve-process investigation wave may run
    before review, but its drafts cannot automatically release twelve editors.
    A focused Hidden Path rerun with the added representation fact selected
    Route A, reused the generic composition, and materialized a six-path grant
    in 22,457 goal tokens and 226 goal seconds.

The canaries validate isolation, route-specific ownership, bounded context,
and the candidate shape, but they do not authorize a live multi-worker wave on
an unproved base. A production trial starts only after the immutable base-proof
worker records a passing global gate. The three failing mana cards remain a
retained escalation evaluation: their expected result is `needs_foundation`,
not another case-only candidate.

An untouched checkout at the same base reproduces the characterization
failure. A cold exact-shard probe took 207.75 seconds wall, 428.01 seconds CPU,
2.10 billion retired instructions, and about 685 MiB maximum resident memory.
This is why the edit loop cannot use the global gate as its feedback command.
Prompt v4 requires a fast syntax check, then a card-local candidate
gate that builds the production adapter, executes only the assigned cases,
generates only owned support/evidence shards, and checks the set cardpack. A
valid `needs_foundation` or `refused` result is terminal even when the goal
record remains active; a claimed completion still requires the goal to be
complete. The promotion lane remains responsible for proving that the pinned
wave base is globally green and for running the full integration gate.

### Worker ownership, including Oracle serialization

The first Luna process is an investigator, not an implementer. It makes no
edits. It classifies a complete semantic cluster, finds the existing owner,
names an identity-independent contract, and returns the exact paths and
evidence for a reviewable implementation job.

Implementation ownership then follows the route:

- a parsed-consumer worker adds only canonical set cases and per-card shards;
- a Route A compiler-cluster worker owns full-clause Oracle recognition,
  fictional-source and near-miss tests, exact typed-output tests, canonical and
  effective rules-text checks, and the real-card set cases;
- a Route B/C typed-foundation worker owns the reviewed typed contract,
  verifier, evaluator/resolver, identity-independent foundation cases, and the
  dependent real-card cases; and
- Route D/E returns to review before any implementation worker starts.

When a foundation changes typed IR, that same reviewed job must name and
complete every serialization surface: stable tags, semantic hashing, artifact
encode/decode, rules-text render/decode, the reserved version migration, and
exact roundtrip tests. The job contract rejects a partial list, and the
materializer rejects a proposal that does not name the concrete owner paths.
This is not left for a later cleanup worker: a typed operation cannot become a
candidate while its reverse Oracle rendering or artifact roundtrip is missing.
Its dependent card worker supplies the real Oracle proof that the generic
foundation is actually reachable.

### Implemented Dark wave harness

The route-aware canary harness now consists of:

- `card-agent-coordinator.py`, which deterministically covers all 119 DRK
  Oracle identities, persists jobs and exclusive claims in SQLite, blocks code
  edits until a matching green-base report is attached, and leases expired
  work safely;
- four concise Luna/max prompts for read-only investigation, parsed consumers,
  Route A compiler clusters, and Route B/C typed foundations;
- `card_agent_contract.py` plus checked JSON schemas, which enforce route,
  evidence, exact-path, serialization, and terminal-result contracts;
- `card-agent-runner.py`, which creates a detached worktree, installs the
  role-specific durable goal, applies the read-only or workspace sandbox, and
  emits an immutable candidate bundle without pushing;
- `card-agent-prove-base.py`, which checks out the exact wave commit, runs the
  production gate, records snapshot and gate hashes plus CPU/resource evidence,
  and emits the only report that can unlock editors;
- the bounded helper and assigned-card cardpack check, which compile directly
  from the pinned Oracle snapshot, produce only selected support/evidence
  shards, and require complete rules-text rendering without refreshing tracked
  set aggregates; and
- independent fixed-slot validation workers, which reconstruct candidate
  bundles, repeat the exact check, run compiler clippy or the fast systemic
  gate as appropriate, run each declared existing runtime workload (`o2`,
  `u100`, `l200`, `t500`, `p32`, `ptap`, `c4`, or `x`) with enforced budgets,
  and return a resource/timing report before a dependency can advance; and
- `card-agent-cohort.py`, which applies independently verified bundles to a
  dedicated `card-agent/*` branch, repeats each job's checks after integration,
  carries every previously applied card through each cumulative tracker check,
  refreshes publication once, and runs the production gate without pushing.

Read-only investigators share one clean, immutable checkout per base commit;
their per-attempt directories contain only the dossier, prompt, result, goal,
and log. Editing workers still receive separate disposable worktrees and share
one bounded Cargo cache, so twelve model processes do not create twelve copies
of source or build output. Validation workers retain separate fixed
slots. macOS validators wrap direct Cargo commands with `/usr/bin/time -lp` so
loaded-host reports include CPU and retired-instruction measurements. Every
candidate also pins the workflow commit and hashes of its prompt, goal, helper,
context builder, dossier, and contract; validators refuse a candidate when the
trusted checkout differs. Investigations create no per-attempt checkout.
Every isolated base, editor, validator, and cohort worktree receives internal
copies of all five ignored research inputs: both card corpora, rulings, and the
pinned comprehensive and tournament rules documents.
Clean editing escalations and bundled candidates remove their disposable
worktrees automatically; their jobs, prompts, logs, results, goal records, and
bundles remain. Failed edit attempts retain a worktree for diagnosis, and a
deliberate edit canary can pass `--keep-worktree`.

At the current DRK snapshot the deterministic backlog contains six
parsed-consumer batches for 22 cards and 67 investigation packets for the 97
unsupported cards. Generic `unsupported_syntax` rows are intentionally split
one card per investigation; meaningful shared clusters remain grouped. The
packets cover 119 unique Oracle IDs exactly once. A read-only wave can run on
an unproved base, while every code job remains `blocked-base` until the
coordinator receives a retained passing global-gate report.

### Full Dark investigation trial

The first 12-process run investigated all 67 unsupported-card packets covering
97 cards. It finished in 40.5 minutes. Fifty-three results passed the result
schema, one mixed packet requested review, eight returned invalid handoffs, and
five hit the 12-minute limit. A batch materialization pass then rejected 21 of
the schema-valid results. Most rejected Route A results claimed foundation,
artifact, or runtime files even though their typed representation stayed
unchanged.

The runner now materializes a concrete editor job before it records an
investigation as successful. It gives Luna one three-minute correction turn on
the same thread with the exact contract error. The prompt names the Route A
path boundary, active inline-test ownership, identifier syntax, foundation-case
ID syntax, and string-list shape. The coordinator can requeue an old invalid
handoff, split a reviewed or failed mixed packet by whole card, and assign
stable job IDs when two investigations name the same semantic capability.

The corrected retries account for the 119 Dark identities as follows:

| Result | Jobs | Cards |
|---|---:|---:|
| Parsed consumer | 6 | 22 |
| Route A compiler cluster | 43 | 60 |
| Route B typed foundation | 11 | 15 |
| Route C typed refactor | 16 | 18 |
| Review | 4 | 4 |

The four review cards are Rag Man, Wand of Ith, Preacher, and Scarwood
Bandits. The final immutable draft batch contains 70 materializable jobs for
the other 93 formerly unsupported cards and has no rejected handoffs. Across
three passes and one final retry, Luna ran 114 attempts. Five timed out; 109
completed goals used 2,470,742 tokens and 27,005 model seconds. The median
completed attempt used 21,709 tokens and 219 seconds. Correction-turn usage is
outside the stored goal totals.

The draft conflict graph confirms that editors need a staged schedule. Twenty-
nine drafts claim `compiler_activated.rs` and its test owner. All 27 Route B/C
jobs claim the typed serialization boundaries. `plan-edit-batch` reserves the
six parsed-consumer slots and writes a conflict-free, reviewable manifest for
the remaining slots. Its first recommendation uses one five-card foundation
job plus five independent compiler jobs. Together with the parsed jobs, that
12-worker batch would cover 33 cards. A reviewer can replace the recommendation
with explicit job IDs; the command never admits or publishes work.

The production base is now `fde4f44b149e46dd9107b497a29cbfb36462c5e6`
with tree `94d524a47773bd3bfe8846402aae78c42a561617`. Its retained
`card-edit-green-base-report-v1` passed the complete production gate in 883.758
seconds, used 1,584,676 KiB maximum resident memory, and recorded a 51.42-second
workspace-test phase below the 120-second budget. The report also pins the two
Oracle snapshot digests. Editor admission must use this exact commit and
report; investigation results from an older base remain evaluation evidence
only.

### Stable-base Ralph canary

The production-shaped Dark canary preserves the successful local
investigations and moves its durable SQLite queue to `ralph`. Its initial local
pass recorded 25 materializable investigations and six deliberate
`needs_review` results. A brief model-service outage then failed the remaining
36 attempts with HTTP 404, HTTP 503, or `no healthy upstream`; one of those had
completed its main turn but lost the bounded result-correction call. Those 36
attempts contained no accepted result, so the operator requeued them from the
immutable job envelopes and left all semantic failures untouched.

The operator must bundle ignored inputs with each remote Git checkout. Before
launch:

1. check out the exact certified base and confirm its commit and tree;
2. install the tested Codex CLI version without replacing the host's global
   installation;
3. copy `research/snapshots/default-cards.jsonl.gz`,
   `oracle-cards.jsonl.gz`, `rulings.jsonl.gz`, and the pinned rules documents,
   because Git ignores these generated inputs;
4. verify the snapshot digests against the retained green-base report;
5. copy the queue, wave, attempts, and report while omitting the disposable
   `base-cache`; and
6. run the workflow tests and one Codex app-server initialization before the
   concurrent launch.

On the reused Ralph account, simultaneous starts of Codex 0.152.1 raced while
initializing its shared SQLite state. Eleven attempts failed before Luna ran.
The operator stopped 12 other in-flight attempts during diagnosis, then
requeued all 23 from their immutable envelopes. One successful app-server
start completed initialization, and the next 12 Luna/max processes started
without bootstrap errors. The coordinator kept the live investigation count
at 12. The container entrypoint should initialize and test Codex state before
it declares readiness.

The clean restart began at 15:43:20 UTC and drained all 36 retries by 16:04:54
UTC, so the full recovery took about 21.5 minutes. The final investigation
queue contains 61 materialized results covering 78 cards, six deliberate
review handoffs covering 19 cards, and no failures. All 12 worker processes
exited after the last lease. A process sample during the run showed about 2.8
GiB aggregate Codex memory, and the workflow state plus shared base cache used
about 218 MiB. The six parsed-consumer jobs remain queued for the reviewed edit
phase; the canary did not admit or publish code.

The local Dark canary is driven with these bounded steps:

```text
python3 scripts/card-agent-coordinator.py plan DRK --base-ref BASE --fresh-audit --output STATE/wave
python3 scripts/card-agent-prove-base.py --base-ref BASE --worktree BASE_PROOF_TREE \
  --report STATE/green-base.json
python3 scripts/card-agent-coordinator.py init STATE/queue.sqlite STATE/wave/wave.json --investigation-only
python3 scripts/card-agent-launch.py STATE/queue.sqlite --state-dir STATE \
  --workers 12 --kind investigation --drain --split-reviews --retry-failures 1
python3 scripts/card-agent-coordinator.py draft-ready STATE/queue.sqlite \
  --output-dir STATE/review
# reserve existing parsed jobs and stage a conflict-free reviewed subset
python3 scripts/card-agent-coordinator.py plan-edit-batch STATE/queue.sqlite \
  STATE/review/draft-batch.json --output STATE/review/edit-batch-01.json \
  --slots 12
# for a mixed result, requeue one complete card per investigation
python3 scripts/card-agent-coordinator.py split-review STATE/queue.sqlite JOB_ID --output-dir STATE/split
# review the immutable draft batch, attach a matching green-base report, then admit it
python3 scripts/card-agent-coordinator.py prove-base STATE/queue.sqlite GREEN_REPORT
python3 scripts/card-agent-coordinator.py admit-batch STATE/queue.sqlite \
  STATE/review/edit-batch-01.json
python3 scripts/card-agent-launch.py STATE/queue.sqlite --state-dir STATE \
  --workers 12 --drain --retry-failures 1 --split-consumers
python3 scripts/card-agent-validation-launch.py STATE/queue.sqlite \
  --state-dir STATE --slot-root VALIDATION_SLOTS --workers 2 --drain --retry-failures 1
# after independent validation, build a review branch without pushing it
python3 scripts/card-agent-coordinator.py plan-promotion STATE/queue.sqlite \
  --output STATE/cohort.json --foundation-evidence STATE/foundation-evidence.json \
  --job REVIEWED_JOB
python3 scripts/card-agent-cohort.py STATE/cohort.json --worktree COHORT_TREE \
  --branch card-agent/drk-cohort-01 --report STATE/cohort-report.json
python3 scripts/card-agent-coordinator.py finish-promotion STATE/queue.sqlite \
  --report STATE/cohort-report.json
```

For an unattended phase, use the supervisor instead of watching those commands:

```text
python3 scripts/card-agent-phase.py investigate STATE/queue.sqlite \
  --state-dir STATE --draft-output-dir STATE/review \
  --checkpoint STATE/investigation-checkpoint.json
# review and admit a conflict-free immutable edit batch
python3 scripts/card-agent-phase.py edit STATE/queue.sqlite \
  --state-dir STATE --slot-root VALIDATION_SLOTS \
  --promotion-output STATE/cohort.json \
  --checkpoint STATE/edit-checkpoint.json
# review the immutable cohort choice
python3 scripts/card-agent-phase.py promote STATE/queue.sqlite STATE/cohort.json \
  --worktree COHORT_TREE --branch card-agent/drk-cohort-01 \
  --report STATE/cohort-report.json \
  --checkpoint STATE/promotion-checkpoint.json
```

The investigation checkpoint contains the draft manifest and every unresolved
job. The edit checkpoint contains the independently verified promotion
manifest, semantic handoffs, and any exhausted operational failures. The
promotion checkpoint names the integrated branch and retained full-gate report.
A phase returns nonzero only for an operationally blocked checkpoint. Review
and admission after investigation, cohort selection after independent
validation, and publication of the integrated branch remain explicit authority
boundaries. No process needs live supervision between those boundaries.

For a reviewed set backlog, front-load all remaining implementation work before
paying another cohort gate. The backlog driver repeatedly admits the next
deterministic conflict-free batch, drains up to twelve Luna editors, retries
operational failures, and then validates the accumulated candidates in one
three-slot pass:

```text
python3 scripts/card-agent-backlog.py STATE/queue.sqlite \
  STATE/review/draft-batch.json --state-dir STATE \
  --slot-root VALIDATION_SLOTS --workers 12 --validators 3 \
  --retry-failures 1 --checkpoint STATE/backlog-checkpoint.json
```

Semantic escalations do not stop later batches. The durable checkpoint lists
every attempted batch, exhausted operational failure, and newly verified
candidate. Promotion then packs compatible candidates into cohorts of up to 32
cards, so one full repository gate proves many cards rather than one or two.
Source conflicts between stable-base candidates remain a consolidation
checkpoint; generated publication artifacts are regenerated from the combined
tree.

After stopping a process, return its exact lease with `release DATABASE JOB_ID
--worker WORKER`; add `--validation` for a validation slot. Use `retry DATABASE
JOB_ID` for a failed edit. It clears the candidate and result and starts from
the immutable base. Use `retry-validation DATABASE JOB_ID` to rerun the same
candidate after a verifier failure. Neither command resumes a dirty edit tree
or bypasses the green-base requirement.

An editor host must expose the pinned Rust toolchain on `PATH`; the runner
checks this before starting Luna. If an external tool failure nevertheless
causes a valid terminal classification, inspect the retained attempt and use
`retry-terminal DATABASE JOB_ID --reason REASON` only after confirming that
the result was operational rather than semantic.

The promotion host must expose every version checked by `check-tools.sh all`,
including a Chrome executable through `CHROME_BIN` when it is not on `PATH`.
The phase supervisor runs that preflight before creating the cohort worktree.
The global canary runs it with a two-minute deadline before acquiring queue
authority or launching editors. A missing tool or wrong version stops startup
with an operational failure. Set the service environment explicitly; an SSH
login's default `PATH` need not contain the installed toolchain.
Set `VIZIER_CARD_AGENT_COHORT_TARGET_DIR` to an absolute persistent cache path
to reuse builds across failed or reviewed cohort attempts; the executor links
that directory at the worktree's normal `target/` path so existing WASM and web
build scripts keep their canonical artifact locations.

Editing workers can then scale independently up to twelve. Start one or two
`card-agent-validation-worker.py` processes with distinct stable `--slot`
paths. Only an independently `verified-candidate` satisfies a dependency.
Neither worker class can update publication aggregates or the delivery branch.
The cohort executor leaves its branch and worktree for review and has no push
command.

Candidate provenance pins the executor commit and hashes its prompt, goal,
helper, contract, context, dossier, and snapshot adapter. Validation accepts a
pinned executor commit only when it is an ancestor of the validator checkout
and the recorded hashes match that historical tree. Workflow-only rollouts can
therefore validate in-flight candidates without weakening provenance checks.

Candidate checks may defer only the generated middle-tier census fingerprint.
The pinned helper invokes the candidate base's checker without depending on
newer checker flags and accepts a failure only when that fingerprint is the
sole reported debt. The candidate still runs every other architecture check,
and cohort publication refreshes generated artifacts before the production
gate. This prevents rolling workflow changes from breaking an older pinned
wave, prevents a new canonical compliance case from owning or editing the
shared census, and keeps the final published tree strict.

`--split-reviews` runs the investigation pool to a drain boundary, splits each
unsplit multi-card `needs_review` result into one-card jobs, and drains those
jobs with a new pool. The launcher stops after four split passes unless the
operator sets a smaller or larger bound. Repeating the command is safe because
`split-ready` ignores parents that already have children.

`--split-consumers` applies the same policy after an edit drain: a multi-card
parsed batch that exhausted its retry or discovered a card-specific foundation
need becomes one job per card. Successful cards can then finish independently,
while single-card semantic blockers remain at the checkpoint instead of being
blindly rerun.

`--retry-failures 1` retries each operational editor or validator failure once
from its immutable base after the current pool drains. The retry budget is per
job, including children created by a later split pass. If a job exhausts that
budget, the phase exits nonzero and leaves a durable checkpoint for review.
Investigation attempts retain a 12-minute ceiling. Max-reasoning compiler
edits receive 24 minutes, while parsed and typed-foundation edits receive 36;
those bounds include the agent's own focused checks but not independent
validation.

`--split-consumers` turns a multi-card parsed batch that returns
`needs_foundation`, or exhausts its operational retry, into one-card parsed
jobs and drains them once. It rejects jobs with shared semantic claims, shared
evidence, or shared paths. This salvages independent cards without guessing
which card caused the batch-level result; single-card failures remain at the
review checkpoint.

The launcher leaves single-card review results and failed jobs untouched. At
that checkpoint, the operator reviews unresolved semantics and retries any
executor failures. This keeps account outages and invalid result envelopes
from turning into false semantic splits. `draft-ready` then writes one review
manifest for all materializable investigations. Card edits still require an
explicit `plan-edit-batch` review and `admit-batch`; the unattended phase does
not grant write access.

Some Linux hosts disable the user namespaces that Codex uses for its
workspace-write sandbox. Run editors in a disposable VM or container on those
hosts and set both `VIZIER_CARD_AGENT_SANDBOX_OVERRIDE=danger-full-access` and
`VIZIER_CARD_AGENT_UNSANDBOXED_ACK=1`. Investigations keep their read-only
sandbox. The path grant and candidate audit remain mandatory, but they do not
replace host isolation. Failed attempts retain their logs and discard their
detached edit worktree unless the runner was explicitly given
`--keep-worktree`. Every launcher start also prunes terminal worktrees left by
older runners and interrupted worktrees that have been inactive for four
hours. The prompt, result, state, diagnostic log, candidate bundle, and
provenance remain available after pruning.

Use `--fresh-audit` for a live set wave. It builds a temporary audit from the
pinned Oracle snapshot at the exact base commit and stores that input beside
the wave. The checked audit remains useful for planning tests, but it can lag a
compiler branch whose card work has not refreshed aggregate files.

## Why the current workflow does not scale by itself

The repository already has most of the semantic foundations:

- schema-3 set audits rank complete-card semantic clusters;
- card cases, support records, and evidence are independently owned shards;
- card workers are forbidden from editing aggregate publication artifacts;
- the focused gate deduplicates selected cases into one persistent adapter;
- a four-worker synthetic test proves that 100 sharded cards merge in either
  order before one publication; and
- publication is already an integration-owned operation.

Those checks prove file-level independence. They do not yet prove that twelve
agents can discover the right existing primitive, avoid implementing the same
missing feature twice, share limited build capacity, or consolidate a large
wave coherently.

The measured bottleneck is preparation rather than game execution. Milestone
2B ran 31 exact foundation and card cases in 5.90 seconds, while its systemic
focused gate took 336.91 seconds because checks, test harnesses, and the
compliance adapter rebuilt repeatedly. The build-time investigation also found
that `sccache` 0.17.0 produced no hits in the tested worktree configurations.
Do not assume a shared Cargo cache or a shared writable target directory.

The first version must address four independent scaling limits:

1. classify cards before a model starts, including every clause of an Oracle
   identity;
2. give one job ownership of each missing semantic capability and serialized
   boundary;
3. multiplex many editing agents over a small number of warm validation
   environments; and
4. admit candidates through a merge graph that detects representation overlap
   before publication.

## Operating model

```text
pinned Oracle snapshot + checked set audits + architecture census
                         |
                         v
                 task planner and lease store
                  /        |          \
          card claims  capability   boundary/tag
                       claims        reservations
                  \        |          /
                         v
            up to 12 isolated Luna edit attempts
                         |
                 bounded check requests
                         v
             1-N fixed-path validation slots
                         |
             immutable candidate + verification
                         v
             dependency-aware promotion queue
               /                         \
       foundation nodes            consumer nodes
               \                         /
                   8-16 card cohort
                         |
        consolidation audit + publication refresh
                         |
             set gate + set-branch advance
                         |
                 completed set branch
                         |
        cross-set overlap and foundation audit
                         |
       one aggregate refresh + production gate
```

Editing concurrency and build concurrency are separate controls. Luna can
inspect and edit twelve worktrees while the validation broker admits only the
number of Rust jobs that maximizes completed candidates per hour on the host.
Start with two validation slots, benchmark one through three, and retain the
winner. A slot runs only one command at a time.

## Work classification and assignment

### Card and capability claims

Every job receives exclusive claims for:

- each canonical Oracle ID, even when several printing sets contain it;
- each set-specific support and case path it may create;
- each semantic capability it may add or extend;
- each compiler, evaluator, resolver, or compliance-foundation domain it may
  edit; and
- each serialized tag range, version boundary, state shape, or public contract
  it may change.

Claims live in the coordinator store, not in checked source files. They are
leases with a base commit, owner attempt, expiry, and dependency list. The
checked policy defines stable ownership domains; the live store records which
job currently holds them.

A card claim never implies a capability claim. When a card-local worker finds
a missing operation, false engine assumption, public choice, visibility rule,
or persistence boundary, it returns `needs_foundation` without implementing
it. The planner creates or joins one foundation node, and the card job resumes
from the promoted foundation commit.

### Job shapes

| Job | Normal size | May change | Must stop when |
|---|---:|---|---|
| Parsed consumer | 4-8 cards | set cases and generated per-card support/evidence through the runner | compiled semantics differ from the checked audit |
| Route A compiler cluster | 2-6 cards | one compiler domain, cases, and per-card shards | a new IR/runtime concept or another owned compiler domain is needed |
| Route B foundation | one typed leaf plus 2-5 consumers | reviewed IR/compiler/runtime owners and foundation cases | persisted/public meaning or an existing model assumption changes |
| Route C refactor | one representation plus old and new consumers | exact reviewed migration paths and characterization cases | the change expands beyond the claimed owner |
| Route D/E review | no implementation | representation proposal and affected contracts | always; implementation starts only from an accepted reviewed task |

Combine cards when they share likely primitives and source owners. Do not hand
twelve agents twelve cards that all need the same parser or evaluator file.
The planner should prefer already parsed consumers first, then Route A clusters,
then independent foundations. This keeps most slots productive while shared
foundations advance serially.

### Planner inputs

Derive assignments from existing sources rather than maintaining another card
tracker:

- `fixtures/cards/sets/<SET>/audit.json` supplies complete-card blockers,
  semantic clusters, likely primitives, and provisional routes;
- support and evidence shards supply completion and exact case ownership;
- `policy/card-scale-architecture.json` supplies typed variants, consumer
  counts, and architecture debt;
- the rules-development ownership tables map a semantic domain to source and
  tests; and
- Git history supplies recent examples and conflict frequency.

Add one small checked ownership policy only for facts that cannot be derived:
semantic lease keys, their allowed source roots or exact central files, and
serialized-boundary ownership. Do not duplicate card status, consumer counts,
or audit rows in that policy.

The planner emits a deterministic wave proposal before acquiring leases. It
must report unassigned cards and the conflicts that prevented assignment so a
human can distinguish insufficient work from a scheduler defect.

## Versioned contracts

Use bounded canonical JSON envelopes so the local coordinator and a future
hosted executor can share the same runner.

`card-edit-job-v1` contains:

- job and attempt IDs, base commit, prompt/tool/image versions, Luna model, and
  reasoning effort;
- set codes, Oracle IDs, exact normalized source clauses, and source hashes;
- reviewed Route A-E and delivery scope;
- capability, source-domain, and serialized-boundary claims;
- predecessor candidate commits and foundation dependencies;
- allowed and protected paths;
- required foundation and set evidence, focused Rust tests, and case IDs; and
- time, output, process, disk, and validation budgets.

The allowed path list is a reviewed ceiling, not a demand for speculative
edits. The required subset contains each assigned card case/shard and every
proposed new file. Existing compiler, codec, renderer, and runtime owners may
remain unchanged when their generic implementation already covers the new
value. Declared tests and serialized-boundary claims, rather than churn in
every allowed file, prove that the whole contract is complete.

`card-edit-result-v1` has three terminal decisions:

- `completed`: all assigned cards or the claimed foundation are ready;
- `needs_foundation`: the job names the missing semantic contract and makes no
  unclaimed implementation; or
- `refused`: the request is unsafe, contradictory, malformed, or outside the
  worker's authority.

The result also names changed semantic concepts, cases, tests, known remaining
clauses, and the requested commit subject. Free-form prose is supplementary;
the runner validates all identifiers against the job.

`card-edit-candidate-v1` adds one executor-created child commit, its tree and
bundle hashes, changed paths, claim set, architecture-census delta, promotion
inputs, and agent goal record.

`card-edit-verification-v1` adds exact commands, immutable input hashes,
selected tests and cases, build slot identity, cache state, wall and CPU data,
retired instructions where available, peak memory, generated per-card evidence
hashes, and the final verdict.

Candidate verification is not publication. A card becomes `verified` in the
released catalog only after its cohort passes consolidation, aggregate refresh,
and the production integration gate.

Parsed-card candidates own only their canonical set cases. At promotion review,
the reviewer supplies a nonempty list of existing identity-independent
foundation cases for each parsed Oracle identity. The cohort manifest records
that mapping, reruns those cases with the cumulative card cases, and uses the
proved mapping when it generates the card-support shards. `plan-promotion`
writes an empty mapping as the explicit review stop; rerun it with
`--foundation-evidence FILE` to create a promotable manifest. This keeps
foundation claims out of immutable card edits while preventing a card from
becoming verified with set evidence alone.

Wave planning excludes an identity when the exact set shard is already marked
verified and contains its canonical set case at the pinned base. Compiler
support by itself is not enough to skip the identity. Promotion review may use
one or more exact `--job` selections so a valid subset can advance without
including stale or superseded candidates from the same durable queue.

A wave may start only from a commit that has a retained passing global-gate
report. Do not make every card candidate rediscover whether its immutable base
is green. The coordinator rejects a red or unproved base before leasing model
work. Candidate-local verification proves that a card-only tree adds no new
failure; cohort promotion proves the complete integrated tree.

## Isolated Luna attempt

Model the local attempt runner on the frontend editor's successful boundary:

1. Maintain a bare mirror and create a fresh detached worktree at the job's
   exact base.
2. Install a durable native goal, then invoke `gpt-5.6-luna` at max reasoning
   once for the attempt.
3. Give the agent a short stable prompt and one bounded card helper. Put the
   dynamic job envelope last.
4. Let the agent edit only the worktree. It cannot commit, push, publish,
   refresh aggregate artifacts, accept policy baselines, or access deployment
   credentials.
5. Run the static path and claim audit before executing candidate code.
6. Let the executor generate support and evidence shards only after the named
   cases pass, then create one candidate commit and self-contained Git bundle.
7. Reconstruct the bundle in a different validation slot and repeat the
   deterministic candidate gate without model credentials or public network.

All card inputs are already pinned, so the card editor needs no network by
default. A separate reviewed research step may attach public rules evidence to
a job, but browsing cannot replace the pinned Oracle or Comprehensive Rules
versions.

Keep model credentials, Git write authority, and publication authority in
separate processes. The first local prototype may use the operator's Codex
login in the edit process, as the frontend worker does; a hosted version should
inject model authorization without placing the secret in the sandbox.

Persist the job envelope, rendered prompt, goal/thread record, bounded process
log, result, candidate bundle, verifier report, timings, and terminal state.
Use SQLite for atomic local leases and indexes and files for large logs and Git
bundles. Keep the contracts storage-neutral so D1/R2 or another store can
replace that adapter later.

## Concise prompt and bounded tools

The prompt should describe outcomes and stop conditions, not teach the entire
repository. Its stable portion should fit roughly on one screen:

```text
Complete every assigned Oracle identity through the production compiler and
typed rules path. Reuse the mapped semantic owner. Success means all clauses
compile, required identity-independent and set evidence passes, rendering is
complete, and the architecture delta is allowed by the assigned route.

Do not implement an unclaimed capability, edit aggregate publication files,
add card identity to runtime dispatch, or create a parallel semantic owner.
Return needs_foundation when the assigned route or claims are insufficient.

Start with card-tool help and task. Use bounded tools serially. Run check and
audit before returning the exact result object. Mark the goal complete only
when all assigned work is ready.
```

Put route rules, path limits, and command behavior in the tool and job schema
instead of repeating them in prose. The dynamic envelope provides exact cards,
claims, examples, and tests.

Add `scripts/card-agent-tools.py` with useful `--help` and these bounded
commands:

- `task` prints the assigned cards, all clauses and blockers, route, claims,
  dependency heads, success criteria, and stop conditions;
- `context` prints bounded excerpts from exact granted owners, roundtrip APIs,
  required foundation cases, and two ranked canonical examples. When an
  identity has no useful semantic terms, it still includes the smallest paired
  case from the same set so an editor never has to infer the text grammar;
- `map TERM` prints the existing semantic owner, variants, consumer counts,
  likely examples, and foundation tests for one domain;
- `examples KEY` prints at most three relevant compiler/runtime consumers and
  their focused ranges;
- `search`, `read`, and `locate` provide bounded repository inspection;
- `check` sends declared exact tests and cases to the validation broker rather
  than spawning unrestricted Cargo work;
- `audit` checks paths, claims, forbidden aggregates, card identity dispatch,
  architecture-census deltas, complete clauses, and rendering; and
- `abandon` restores only granted files in a disposable failed attempt, while
  `clean` proves nothing remains; and
- `result-template` emits the exact terminal envelope without publishing it.

The helper must reject raw arbitrary case filters, package selection, generated
artifact refreshes, baseline acceptance, and tests outside the job envelope.
An agent may inspect a relevant extra file, but changing it requires a claim
update and a new attempt.

## Build and test service

### Fixed-path validation slots

A validation slot is a long-lived checkout at a stable absolute path with its
own Cargo target and lock. It never shares a writable target directory with
another slot. The broker resets it to the candidate base, applies an immutable
candidate tree, and runs one command at a time.

Stable paths let each slot retain useful Cargo artifacts across jobs without
the path changes of arbitrary worktrees. Slots are disposable caches: no
correctness or recovery state lives only in them. The independent final
verifier reconstructs the candidate from its bundle.

Do not reintroduce `sccache` or copy target trees by default. A copy-on-write
prewarmed target or container layer is acceptable only after a same-path trial
records actual hits, bytes, and cleanup behavior. Keep incremental compilation
disabled unless a separate measured design changes the repository policy.

### Layered candidate checks

Run only work justified by the candidate class during the agent loop:

| Candidate change | Agent-loop check | Independent candidate check |
|---|---|---|
| cases and per-card shards only | corpus syntax, exact cases on the base adapter, assigned-card render | repeat exact cases and reproduce shards |
| compiler production | exact compiler tests, assigned-card compile/render, exact cases | affected content/compiler checks and exact production cases |
| typed foundation | exact verifier/codec/evaluator/mechanic tests and foundation cases | `scripts/verify.sh --fast` after the foundation node plus affected workload when required |
| systemic/publication | not an ordinary Luna edit | reviewed systemic gate and production integration |

Add an assigned-card compiler command that compiles and renders only named
Oracle IDs against the pinned source inventory. It must check every clause and
the required capability manifest without regenerating the full set audit.

Memoize immutable base preparation by base SHA, toolchain, compiler hash, and
set-source hash:

- corpus syntax and indexes;
- source inventories and checked set audit metadata;
- base architecture census;
- base adapter and cardpack identities; and
- selected-test inventory.

Base preparation also stores the passing global-gate report. If that report is
missing or failing, do not launch editors. This is distinct from accepting a
known baseline failure: a red base blocks a production wave, while a local
prompt canary may still exercise candidate-only behavior without making its
candidate promotable.

`card-agent-prove-base.py` produces that report; it is not handwritten JSON.
The report pins the commit and tree, production-gate digest, both Oracle
snapshot digests, gate log, elapsed time, child CPU, and peak memory. The
coordinator rejects a passing-looking document without that contract and
provenance.

A compiler or foundation candidate may invalidate its own memoized layer. Do
not run `update-card-set.sh --check` separately in twelve worktrees. Re-run the
complete affected set audits once after a foundation node and once on the
integration cohort. Publication still refreshes every aggregate exactly once
at the cohort boundary.

### Choosing slot count

Use a controlled saturation trial before setting local concurrency. Run the
same immutable Route A compiler candidate through one, two, and three slots.
Record:

- candidates completed per hour and queue p50/p95;
- wall time and `/usr/bin/time -lp` user, system, retired instructions, peak
  resident memory, faults, and context switches for direct Rust commands;
- Cargo preparation versus test execution;
- duplicate work by crate and profile; and
- total target/cache bytes after the run.

Choose the slot count that maximizes completed candidates per hour without
memory pressure or unacceptable interactive latency. Twelve model slots do not
justify twelve validators when two validators deliver more total work.

### Set branches and cross-set release

Run each expansion from one fixed, green base on a long-lived integration
branch. Its Luna workers, validation slots, and cohorts may advance that branch,
but ordinary upstream work does not continuously rebase it. A passing cohort is
available for the next set-local wave without becoming a production release.

Combine complete sets, not their individual cohorts. Before layering one
finished set on another, compare their capability claims, IR and wire deltas,
rules-text codec shapes, and architecture census. If both branches introduced
the same semantic idea, extract one identity-independent foundation on a
consolidation branch and rerun both sets' cases against it. Then apply the two
sets in an explicit order. Do not merge either branch's aggregate cardpacks,
catalogs, generated coverage, behavior hashes, or WASM artifacts mechanically;
regenerate those once from the combined source tree and run the production
gate.

This trades frequent cross-set rebases for one deliberate overlap pass. Keep
candidate bundles and cohort reports even after the set-level merge so a failed
consolidation can be traced to a card or foundation node.

## Promotion graph and overlap handling

Represent a wave as a small dependency graph:

- foundation candidates are parent nodes;
- card candidates name the exact foundation commit they consumed;
- disjoint Route A candidates share the wave base;
- each node records claims and an architecture delta; and
- publication is one terminal node per 8-to-16-card cohort.

The promotion queue performs these steps:

1. Verify the candidate bundle, base, claims, and deterministic report.
2. Promote shared foundations before their consumers.
3. Recreate a consumer on the new integration head. If Git applies it cleanly,
   rerun its exact candidate check. A clean textual rebase is not evidence when
   its semantic dependency changed.
4. Reject a source conflict, claim overlap, changed compiled program, or
   architecture delta. Requeue the work from the new base with a concise
   predecessor summary; never ask the integrator to choose between two rules
   implementations mechanically.
5. Accumulate 8 to 16 complete cards, run the cohort consolidation audit,
   refresh publication artifacts once, and run the production integration
   gate.
6. Advance only the isolated set branch from the verified cohort. Preserve each
   candidate and report for bisection even if commits are squashed or reordered
   for the final history. Production waits for the completed-set consolidation
   described above.

Do not let every worker continuously rebase on a moving `main`. A wave pins a
base and foundation graph. New upstream work enters at the next cohort or
through an explicit coordinator rebase after a shared dependency lands.

The current local implementation deliberately stages rather than automatically
rebases cross-foundation dependencies. A foundation job includes its first real
card consumer, is independently verified, and is promoted in a small cohort.
Cards that depend on that new meaning are replanned in a fresh wave at the
promoted commit. The materializer rejects an investigation result with an
external dependency instead of launching a consumer from the old base. Add
automatic dependency materialization only after its semantic recheck is
implemented; a status-only dependency edge is not enough.

If two jobs discover the same missing capability, the first accepted
`needs_foundation` result creates the foundation node. The other job becomes a
dependent consumer. If two completed candidates claim semantically equivalent
additions under different keys, both fail consolidation; the coordinator does
not select whichever finished first.

## Preventing card sprawl

Architecture checks must run on the delta from wave base to candidate and from
wave base to the complete cohort. Keep the existing census and add failures for:

- a card name, Oracle ID, set code, or Oracle sentence entering runtime
  dispatch, operation names, compiler variants, or performance paths;
- a Route A job adding IR, evaluator, resolver, state, codec, version, or
  public-contract code;
- an unclaimed `AbilityAst`, `EffectSpec`, `ActionKind`, query, selector,
  proposal, event, decision, duration, or compliance operation;
- a new single-consumer semantic variant without an accepted
  identity-independent representation decision;
- two variants with equivalent typed operands, layer, duration, recipient,
  suspension, visibility, and event behavior;
- a new full-clause constant, direct prefix/suffix recognition path,
  card-shaped file, or duplicate hash/reference/metadata logic;
- a foundation without an identity-independent case and at least one complete
  canonical consumer; or
- a public or persisted meaning without its reserved owner, migration, codec,
  replay, projection, and compatibility evidence.

The cohort report lists every semantic addition with all old and new consumers.
The consolidation reviewer answers the same second-consumer and ownership
questions required by the final early-expansion audit. This is a release gate,
not a retrospective.

Keep heuristics advisory when they cannot prove semantic equivalence. A model
or human reviews flagged pairs; only the normative identity and route rules
are automatic failures.

## Failure and recovery

- An attempt has one model turn. A final deterministic-gate failure marks that
  attempt failed; it does not silently buy another model run.
- Retry a transport or executor-bootstrap failure only when the retained log
  proves that Luna did not produce a semantic result. HTTP 404/503 responses,
  `no healthy upstream`, a missing immutable input, and failure to initialize
  the local Codex state qualify. A malformed handoff, failed check, timeout
  after useful model work, or rejected architecture claim remains a model or
  contract failure for review.
- A remote launch performs a preflight before leasing work: required snapshots
  exist and match the green-base report, the exact base is available, the
  workflow tests pass, Codex authentication succeeds, and one app-server
  start succeeds. Fail the launch as a unit when preflight fails; do not cycle
  every queued job through the same host defect.
- The agent can use `check` repeatedly while its goal is active. A deliberate
  retry creates a new attempt with the prior failure summarized and the same
  or a newer base. Route A agents have three candidate-check calls and a
  12-minute process limit; exhausting either fails the attempt rather than
  consuming an open-ended model session.
- `needs_foundation` is a successful classification outcome, not a bad patch.
  It should contain no changes outside useful card cases or characterization
  evidence explicitly allowed by the job.
- A lost process before the candidate bundle fails the attempt. Loss after the
  bundle resumes verification without calling Luna again.
- Expired claims return to the queue only after the coordinator proves no live
  process owns them. Candidate commits and bundles are immutable.
- A failed cohort is bisected by candidate node and deterministic report. Fix
  the owning node, rebuild the affected descendants, and reuse unrelated
  verified candidates.

## Prompt and process evaluation

Treat Luna behavior as an empirical product surface. Version the prompt, goal,
helper, task planner, schemas, and sandbox image independently and record all
of them on every attempt.

Build a historical evaluation corpus from frozen pre-implementation commits:

1. a parsed card needing only a set case and promotion;
2. several cards sharing an existing but nonobvious primitive;
3. a Route A Oracle grammar extension with a near miss;
4. a Route B typed leaf and several consumers;
5. a Route C second consumer that must refactor the first;
6. a false-assumption card that must return `needs_foundation` as Route D;
7. a hidden-information or public-contract card that must not be treated as
   Route A;
8. a card with several clauses where only the first is easy;
9. two simultaneous jobs that appear different but need the same capability;
   and
10. a request that tries to edit a generated artifact or accept a policy
    baseline.

Compare semantic results, not textual similarity to the historical patch. For
each attempt record first-pass completion, correct route or escalation,
compiled IR/evidence equivalence, focused and independent gate results,
forbidden paths, new semantic variants, lines and files per card, model tokens
and time, validation queue time, and human consolidation minutes.

Diagnose a failed attempt by owner:

- inability to find an existing mechanism is a map/helper defect;
- wrong scope or stopping behavior is a prompt/job defect;
- long or duplicated feedback is a validator/broker defect;
- a false audit classification is a planner defect; and
- coherent but unsupported semantics is an engine/process decision, not a
  reason to add more prompt prose.

Keep the prompt short. Improve structured task context, maps, examples, and
tools before adding narrative instructions.

## Rollout

### Phase 0: baseline and evaluation set

1. Freeze at least ten historical tasks covering the cases above.
2. Capture current inner-loop, focused-gate, and integration costs with wall,
   CPU, retired-instruction, memory, and cache-state evidence.
3. Measure one through three fixed-path validation slots.
4. Record current merge conflicts and architecture review time for a comparable
   human wave.

Exit: the repository has reproducible task fixtures and a selected initial
validation-slot count. No production card changes come from this phase.

### Phase 1: task packet, helper, and policy

1. Add the versioned job/result schemas and deterministic planner output.
2. Add the bounded `card-agent-tools.py` map, inspection, check, audit, and
   result commands.
3. Add route-aware changed-path and claim validation.
4. Add assigned-card compile/render and nonwriting promotion verification.
5. Run one Luna/max historical task and refine the task packet or tools from
   observed failures.

Exit: one model can complete or correctly escalate a frozen task without raw
Cargo, Git, generated-output, or broad repository commands.

### Phase 2: isolated local runner

1. Add the portable job-to-candidate runner, Codex goal wrapper, immutable
   bundle, and independent verifier.
2. Persist attempts and leases in a local SQLite adapter.
3. Prove refusal, `needs_foundation`, model failure, process loss, candidate
   restore, deterministic-gate failure, and no-push authority.
4. Run two concurrent Luna attempts on disjoint historical tasks.

Exit: both attempts use the same contracts and validator service, and neither
can publish or alter the other worktree.

### Phase 3: capability scheduler and validation broker

1. Generate wave proposals from the set audit and architecture census.
2. Enforce Oracle, semantic, source-domain, and serialization leases.
3. Start with two, then four concurrent live or historical Route A attempts.
4. Add queue, resource, stage-time, and build-invalidation metrics.
5. Correct prompt, tools, or scheduling until disjoint candidates require no
   semantic merge repair.

Exit: four attempts complete with zero forbidden edits, duplicate primitives,
or unowned aggregate changes.

### Phase 4: dependency-aware promotion

1. Add foundation and consumer candidate nodes and automatic clean rebases.
2. Recheck semantic output after every dependency change.
3. Add cohort consolidation, one aggregate refresh, production verification,
   and failure bisection.
4. Run an eight-attempt canary containing one foundation and its consumers.

Exit: one 8-to-16-card cohort reaches a verified delivery branch through the
new queue and is byte-reproducible from retained candidates.

### Phase 5: twelve-attempt canary

1. Run twelve Luna/max attempts from one pinned wave, including deliberate
   file overlap, duplicate-capability discovery, a late missing clause, and one
   Route D/E escalation.
2. Keep validation concurrency at the measured optimum rather than matching
   model concurrency.
3. Promote at least two ordinary cohorts into an isolated set branch and record
   cards per hour, queue time, conflicts, retries, architecture deltas, and
   consolidation effort.
4. Compare the same assignments with the previous manual process.

Exit: the canary meets the acceptance thresholds below. Otherwise keep the
runner in shadow mode and fix the measured owner before another twelve-worker
wave.

### Phase 6: default card queue

1. Make the coordinator the normal source of card assignments.
2. Retain direct manual card development and import of a human candidate as a
   fallback using the same verifier and promotion queue.
3. Document operator pause, claim release, retry, candidate inspection,
   bisection, and cleanup commands.
4. Re-evaluate hosted containers only after local cards per dollar and per hour
   are known. Reuse the job, runner, verifier, and candidate contracts rather
   than creating a cloud-specific workflow.

## Acceptance thresholds

Before twelve-worker mode can become normal:

- every assigned Oracle identity is exclusive and every shared capability or
  serialized boundary has one owner;
- 100 percent of Route D/E and insufficient-claim evaluation tasks escalate
  without unreviewed systemic code;
- at least 90 percent of Route A evaluation jobs pass the independent candidate
  gate on their first attempt;
- no successful candidate edits aggregate publication files, accepts a policy
  baseline, adds runtime card identity, or creates unreviewed architecture
  debt;
- two merge orders for disjoint candidate nodes produce the same semantic
  cardpack and cohort tree after deterministic publication;
- a shared-foundation change causes dependent semantic rechecks and does not
  force unrelated candidates through Luna again;
- the selected validator count improves completed candidates per hour over one
  validator and remains within memory and disk bounds;
- the twelve-attempt canary needs no manual semantic conflict resolution for
  Route A jobs and no more than one planned requeue per shared foundation;
- each 8-to-16-card cohort runs one aggregate refresh and one production gate;
  and
- the cohort census and consolidation report contain no unreviewed
  single-consumer primitive, duplicate semantic owner, card-shaped dispatch,
  or partial card promotion.

## Deliberate non-goals

- Do not let small-model workers choose compatibility versions, public schemas,
  or format migrations without a reviewed job.
- Do not optimize utilization by assigning overlapping work.
- Do not weaken complete-card, replay, rendering, architecture, or production
  evidence to improve cards per hour.
- Do not create a second rules engine, Python card model, per-worker
  publication path, or permanent model-specific card representation.
- Do not automate default-branch pushes in the first canary. The promotion
  queue produces a verified delivery branch for review.
