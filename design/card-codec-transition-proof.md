# Card foundation codec-transition proof

Status: active

Progress: deployed; native diagnostic passed, live foundation validation pending.

## Scope

The B4 supervisor approved a shared snow-mana correction with state codec
44 to 45 and the `retain-pinned-engine` strategy. The foundation editor can
complete its assignment, but characterization v1 rejects the protected codec
source change before it runs its paired probes. Its native comparison also
requires the old codec header to remain equal.

Keep v1 and the catalog-admission proof unchanged. Add a separate
`card-characterization-codec-transition-proof-v1` proof for an approved state-codec
header advance. This proof does not implement a decoder or migrate a match.
The host must retain the old engine for old version tuples.

## Authority and evidence

The trusted validator resolves authority from the queue database. It checks
the retained Astra/xhigh supervisor receipt, admitted repair manifest, exact
replacement job and candidate. A candidate's compatibility JSON cannot grant
authority. The validator also checks its current validation lease and worker.

Resolve the proof source after the trusted publisher commits derived
artifacts. Epoch validation binds its selected candidates and the current
publication base. Reconciliation requires a fresh proof for the new source;
it does not transfer approval to arbitrary edits.

The paired native probes must reproduce all 24 accepted characterization
cases, including their original hashes. Compare the complete production
snapshot bytes and native state hashes after changing only the cardpack hash
and the approved state-codec header in disposable comparison records. Keep
commands, events, ruleset, engine-build, format, event codec and hash profile
exact. Reject a difference in any other field.

The source fence permits the declared codec constant delta and verified
test-only module additions. It continues to protect the production hasher,
encoder, decoder, IR, existing cases and remaining state declarations. A test
filename does not establish test-only reachability.

Retain both raw probe outputs, the exact header values, approval evidence and
the proof's source/tool digests. Refresh only the 24 proven state-hash fields.
The final Astra reviewer receives the comparison scope and compatibility
decision alongside the candidate changes. Declared hash, checkpoint, replay
and compatibility tests, followed by the production gate, remain required.

## Validation and rollout

Test missing or forged authority, reassigned validators, expired leases,
substituted jobs and candidates, stale sources, changed event/header fields,
production edits disguised as tests and unchanged v1 receipt reuse. Cover
independent validation, initial epochs, reconciliation and subset diagnostics.

Upgrade executors at a drained checkpoint through the existing same-parent
workflow-upgrade receipt. Preserve issued attempts, historical helper digests,
candidate evidence and retry budgets. A completed candidate from the old
executor may validate on a trusted descendant. Do not hot-edit an executor
while its workers run.

Until the live foundation passes this proof and publication, record the
extension as unproven. A broader schema, event or semantic migration needs its
own reviewed proof contract; it cannot reuse this header-only comparison.

## Implementation checks

The authority and review-evidence commits are `227a3bc02` and `f1a1d604b`.
Commit `65b809339` adds the separate proof and native probes;
`05d4f1f9d` connects independent validation and epoch commands to host authority.
The legacy characterization helper, native template and provenance module
retain their original bytes.

The focused runs passed nine authority cases, twelve proof/source/cache/CLI
cases and twenty-six evidence/provenance cases. Caller checks passed seventeen
authority-wiring/lease cases, thirteen epoch cases, twenty publication cases,
and the reconciliation/verifier regressions. The twenty-two legacy
characterization cases also passed. An independent reviewer found no caller
binding gap after the validator reused the shared lease checker.

The read-only live admission check verified B4's retained supervisor authority.
The editor retained an unverified draft after finding a token-mana caller outside
its grant, then restored its clean base. Its normal one-replan path must approve
that owner before another editor proceeds. A disposable real replan confirmed
that proof authority follows the replacement's new approval while preserving
the original selected candidate and base.

The native diagnostic passed all 24 paired cases on September 9. It compared
base `4b0f2ae50` (codec 44) with the codec-only fixture `0a7008e51` (codec 45).
Commands, events and complete normalized production snapshots matched; all old
raw golden hashes reproduced. The two native builds took 36.56 and 35.56
seconds, followed by 2.95 and 2.85 seconds for the probes.

Ralph retains the diagnostic under
`coordinator/state/codec-transition-diagnostic-MA6i1bEp/`; the result digest is
`404f18d33fe5d428dad44769dbbdaf8a058c6191abedc21657fa9639690199e4`.
The diagnostic used an idle locked validator cache, not the live epoch cache.
Its disposable source worktrees were removed. This fixture proves the comparison
machinery, not the snow repair, and grants no card or publication credit.

At 21:27 UTC, the same-parent workflow upgrade installed `8eddd4611` on both
execution hosts. Event 12466 retains its exact authority. The three local Astra
listeners and Ralph controller r8 resumed without changing source baselines,
approvals or spent allowances. A6 started two fresh Luna packets while B4's
existing replan started on local Astra. The real snow candidate must still pass
independent validation, paired proof, semantic review and the production gate.
