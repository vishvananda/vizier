# Serialized boundary admission

Status: active

A foundation packet for a family whose rule changes a serialized format claims
the boundary (`claims.serialized_boundaries`, copied by the planner from the
registry entry's `boundaries`). Since 2026-09-26 the diff rule
(`card_agent_contract.require_declared_boundaries`) refuses a change to a
boundary's paths under a job that does not claim it, and the canary fence
refused every job that does claim one ("canary prerequisites must already be
in the base"), so `hybrid-mana` and `phyrexian-mana` could be planned and never
built. The only packets with a boundary claim in staging history,
drk-cap-be755307-v2 and fem-cap-6f7f0708-codec, entered as ordinary
empty-claim canaries on 2026-09-19/20 and gained `snapshot-codec` through a
review supersession (`supersede --resume-draft`, whose successor "may only add
serialization authority", recorded as `packet-superseded` in staging and
`canary-superseded` in the queue). That path still exists, needs a stopped
review draft first, and carries a reason but no compatibility decision; it is
not an admission path for a planned foundation.

## Three tiers of guardrail

Every rule in this area names the tier it belongs to, so later rules take the
same shape.

1. Deterministic checks apply to every packet, whatever model edits it: the
   diff rule above and the obligations below run in the editor's `check`, in
   `audit` and `candidate-audit`, in the review seed and the reviewer's same
   commands, in the handoff proof, and on the merged tree before publication.
   A model turn never decides what a version change must carry.
2. Capability is gated by model tier. A `typed-foundation` job whose
   `execution_profile` is a large-model editor role
   (`card_agent_profiles.large_model_editor`: `sol-foundation-edit` and the
   `astra-*` roles) may claim serialized boundaries and the fence admits it by
   policy. The planner already gives every foundation that role. A Luna-profile
   packet (no `execution_profile`) never claims a boundary; its harvest changes
   to boundary paths are refused by the diff rule as today, and a boundary claim
   on such a packet is refused at the fence.

   Such a job also holds open boundary authority
   (`card_agent_serialized_admission.open_authority`): the boundaries its diff
   touches join its claims (`effective`), so the diff rule admits them and the
   obligations below apply to exactly that set. The planner grants every such
   foundation the format files, whether or not its families register a
   boundary. A boundary that is neither claimed nor registered must be added
   to the needing family's `boundaries` in `policy/proven-features.json`
   (`require_registered`, in `check`, `audit` and `candidate-audit`), so the
   family's later packets claim it from the planner. The handoff records a
   candidate's boundaries claimed this way under `boundaries_opened` in the
   lineage, and the merged tree is held to them with the packets' claims.
   Connive, infect and start-your-engines (2026-09-28 to 09-30) each parked
   `needs_foundation` for a boundary nobody had registered and waited on an
   operator landing; a claim fixed before the turn cannot be widened mid-turn
   (the job is immutable once admitted), so the authority is the job's from
   the start and the diff decides the claim.
3. Operator approval only where the decision is the owner's:
   `card-agent-optimistic.py admit-serialized` records one approval that lets
   one packet outside tier 2 through the fence (a boundary claim on a packet
   whose profile is not a large model, or an override the operator wants on
   record). It does not change the obligations, which are policy, not a
   per-packet decision.

## The obligations table

`policy/serialized-boundaries.json` is the one table: for each boundary, the
paths it owns (what `BOUNDARY_PATHS` was), the compatibility-ledger ids
(`policy/compatibility-versions.json`) whose constants must move when the
boundary's paths change (`versions`), further ids it may move (`may_move`),
whether a migration record is required and whether older payloads must stay
readable. The editor's `task` prints the claimed boundaries' rows, and the same
rows drive `check`. Assumptions recorded here for the owner: `state-schema`
moves `mtg-wire-schema` and `public-mtg-schema` together (the ledger says they
stay equal); `snapshot-codec` moves `mtg-state-codec` and may move the state
hash, event codec and recipient checkpoint families; both may also move the recipient
graph schema (`recipient-reference-graph-semantics`: ninjutsu's foundation needed
140 to 141 on 2026-10-03 and no boundary implied it, blocking batch 950dc35b); `event-codec` moves
`mtg-event-codec`; `semantic-hash` moves `mtg-state-hash` and may move the
projection hash; `artifact-codec` moves `cardpack-envelope` and may move its
section versions; `version-migration` owns the ledgers and no constant, and a
registry entry that lists a boundary with `versions` lists it too, so the
planner grants the ledgers under a claim. Every move is one step, readers
reject the previous version (no boundary here is backward-readable; there is
no upcaster for a typed engine state), and a migration record is required for
each moved constant.

## What `check`, `audit` and the seed enforce

`card_agent_serialized_admission.require_obligations(changed, job, read)`, on
the diff against the base:

- A version constant in the compatibility ledger moves only when a claimed
  boundary implies it (`versions` or `may_move`); any other move is refused,
  whoever made it. This is the rule that would have caught the integrator's
  own move to wire 42 on 2026-09-26.
- A claimed boundary whose owned paths changed (not `_tests.rs`, not the
  ledgers) must move every id in its `versions`, each by exactly one.
- `policy/version-migrations.json` keeps the base's records as a prefix and
  gains exactly one record per moved id, `from` the base value `to` the new
  one, all fields nonempty, whose `compatibility_test` names tests that exist
  in the tree. `policy/compatibility-versions.json` keeps its entries.
- A changed `.proto` under a claimed boundary is additive: every enum value
  and field of the base keeps its name and number, and a new one takes an
  unused number in its block. The proto declares what the wire encodes; the
  Rust-side proof stays with the migration record's tests.
- Everything outside the claimed boundaries is still refused by the diff rule,
  and a completed result's `changed_serialization` equals the claims. The
  integrator's merged tree is the exception below.

## Fence, handoff and publication

`card_agent_optimistic_cutover.reservation` keeps refusing dependencies and
accepts a boundary claim only under tier 2 or a matching, unspent tier-3
approval (`serialized-admission-approved` history rows in staging, matched by
the job's families and boundaries or its job id; `apply` spends one with a
`serialized-admission-used` row). `card_agent_optimistic_capability.select`
applies the same predicate, so the campaign admits a tier-2 foundation on its
own and holds a tier-3 packet until an operator approves it. The handoff
proof repeats the obligations on each frozen candidate against its base and on
the merged proposal against the batch target, and returns the moved versions
and migration records in the lineage; publication records one
`serialized-boundary-published` history row per batch that moved a version,
naming the packets, boundaries, versions and migration records, so the
operator can read every format move from staging history.

Since 2026-10-21 the merged proposal may change a boundary no packet in the
batch claims (owner: the integrator fixes any issue under the correctness
gates). `integrator_opened` opens the boundaries the merged diff needs beyond
the packets' claims: a changed path one boundary owns opens it, and a path
several own (`topology.rs`) is covered by one already open, else opens the
owners whose required version the diff moved, else all of them. The merged
tree is held to the claims and those boundaries by `require_obligations`, so
every rule above still applies to the integrator's own change: each move is
one step with an appended record, `.proto` changes are additive, the ledger
keeps its entries, and a version no open boundary implies does not move.
A refusal returns the batch to its integrator, whose narrow check predicts it
(`boundary_findings`). The accepted handoff names the opened boundaries under
`integrator_opened` in its merged entry, which the publication binding embeds
and the `serialized-boundary-published` row records. Frozen candidates keep
the packet rule: a candidate whose diff breaks its own claims is still
refused, and the integrator drops that packet rather than ship it.

## Lowering reset

Owner decision, 2026-12-11: the
[Oracle lowering reset](oracle-lowering-reset.md#reset-rules) starts a new
IR baseline with no compatibility path from earlier versions. While it is
open, the obligations for the boundaries it touches change as follows.

- A version constant moves once per integration batch that changes its
  boundary, on the integrator's merged tree. A packet does not move it.
- No migration record or predecessor compatibility test is required per
  move. Reset close appends one record per boundary.
- IR tags are reassigned for the target vocabulary. Tags of removed
  pre-reset entries are not reserved.
- Readers still reject every other version, the diff rule still refuses a
  boundary change under a job that does not claim it, and a moved version
  still needs a claimed or integrator-opened boundary.

The `reset` entry of `policy/serialized-boundaries.json` opens these rules,
and reset close removes it. `scripts/lowering_reset.py` reads the entry
from the base tree, so a diff cannot open the reset for itself.
`require_obligations` refuses a version move in a packet and holds the
merged batch (`merged=True`) to one move per changed boundary with no
record. The characterization gate and the integrator's refresh re-record a
moved command trace.

## Out of scope

Automatic tier-3 approval. Backward-readable upcasters and a boundary that
changes its ledger baseline; a new ledger entry is the owner's. Retiring the
review-supersession route that added `snapshot-codec` in September.
