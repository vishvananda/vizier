# Retained Dark Candidate Review

Reviewed: 2026-09-05

Status: active

Comparison and copied-queue retirement are complete. Live cutover remains
pending.

Parent: [Ralph launch audit, L3](card-independent-lanes.md)

## Finding

The current Dark queue contains eleven `verified-candidate` jobs for cards
that the earlier cohort already delivered. I compared the retained candidate
bundles with that cohort and checked the archived job-to-Oracle mapping.
The eleven identities match, but the candidate generations do not.

Each candidate changes three delivered paths: its `.mtg` case, `.check`
expectations, and support shard. The support-shard difference is the removal
of `foundation_cases`. Together they remove 25 references to 24 distinct
foundation tests. The eleven delivered cases and shards, 33 paths in total,
remain byte-identical at workflow commit `d938bc462`.

Keep the delivered support references. Preserve the later bundles as history;
do not replay them over the delivered cards or report their commits as
promoted. Recheck the same paths after the final ARN/ATQ integration.

## Case differences

| Card | Later candidate compared with delivery | Disposition for cutover |
|---|---|---|
| Sunken City | Replaces the generic blue 2/2 with Merfolk of the Pearl Trident and changes the expected buffed size to 2/2. Renames aliases and edits metadata. Drops five foundation references. | Keep delivered fixture and references. Both exercise the paid upkeep and blue buff. |
| Inferno | Uses one generic creature definition for both players and drops both battlefield-zone assertions. Edits coverage metadata. Drops one foundation reference. | Keep delivered assertions and references. |
| Morale | Reorders assertions and adds whitespace. Drops one foundation reference. | Keep delivery. |
| Goblin Digging Team | Renames aliases and changes the case description. Drops four foundation references. | Keep delivery, including tap/sickness and invalid-subtype tests. |
| Brothers of Fire | Adds an untapped assertion; reorders setup. Drops two foundation references. | Keep delivery. Consider the untapped assertion as a separate tested improvement. |
| Land Leeches | Replaces Grizzly Bears with an equivalent generic blocker and asserts toughness 2. Drops one foundation reference. | Keep delivery; the generic fixture is a possible cleanup, not a missing implementation. |
| Bog Imp | Adds a ground creature and checks that it stays on the battlefield, but never attempts a ground block. Drops two foundation references. | Keep delivery. The added fixture does not prove the rejection claimed by its case description; retain the existing negative foundation test. |
| Marsh Goblins | Changes description and whitespace. Drops two foundation references. | Keep delivery. |
| Niall Silvain | Changes description and assertion order. Drops five foundation references. | Keep delivery, including destruction, one-shot shields, and non-destruction exclusions. |
| Scarwood Goblins | Changes description and assertion order. Drops one foundation reference. | Keep delivery. |
| Squire | Adds whitespace. Drops one foundation reference. | Keep delivery. |

## Evidence

Use the off-host archive at
`/Users/vishvananda/vizier-card-queue-backup-20260905-xUSnGS`.
The raw copies preserve the rollback state; the restored SQLite copy resolves
candidate bundles to local artifact paths. This review made no queue writes.

The matching historical report names base
`cde6402fce6f62f82c2fc0cbeb4923a0bc9893f1`, delivery
`376eddc08bea7455f7e868b87e192b82658ce511`, and tree
`5db8292b5f29650303e2a3a7ac5233046b9aa82b`.

Under `dark-production-v2`:

| Artifact | SHA-256 |
|---|---|
| `cohort-01-reviewed.json` | `432d200606b59765d10f49c0cc6c58d770b2773c52414caa4232458d2247eadc` |
| `cohort-01-final-report.json` | `616c5e505365a460edec7db170554ed875b0ea3453d47b690551f5dc1b81e9df` |
| `cohort-01-final-verify.log` | `1a8a04977fa1c618bff47fba923bab0a11ca10cdd81f159e25438728b46b7716` |

That report contains twelve jobs. Skull of Orm, the twelfth, is already part
of the later base and has no corresponding job in this queue. The eleven
retained candidates use base `6466d6ed65515bce1d09858b736ded509c6812e2`.
Do not feed the old report to `finish-promotion`: its base and job set differ
from the current wave. Keep that validation strict.

## Retirement procedure

`card-agent-state.py prepare-retirement` checks the historical report/log
digests, archived Oracle-to-case mapping, Git ancestry and tree, and delivered
case/support blobs. It drafts a review with exact job/candidate snapshots and
bundle digests. Use `--help` for the command contract.

Set `queue_db` to the copied database, `archive` to the backup root, and
`checked_commit` to an exact 40-character Git commit. Choose a new
`retirement_review` path. Repeat `--job-id` for the explicit duplicate subset;
the archived report may contain jobs absent from the current queue.

```sh
python3 scripts/card-agent-state.py prepare-retirement "$queue_db" \
  --job-id drk-parsed-01-part-02 \
  --cohort-report "$archive/dark-production-v2/cohort-01-final-report.json" \
  --cohort-manifest "$archive/dark-production-v2/cohort-01-reviewed.json" \
  --cohort-log "$archive/dark-production-v2/cohort-01-final-verify.log" \
  --delivery-commit "$checked_commit" --output "$retirement_review"
```

Inspect the diff review and draft, then fill `reviewed_by` and `reason`.
`apply-retirement` requires paused, quiescent state and no foreign authority.
It rejects retained claims, shared-file changes, pending refresh work, frozen
epoch membership, changed source records, or a different prior review.

```sh
python3 scripts/card-agent-state.py apply-retirement "$queue_db" "$retirement_review"
```

The transaction marks the duplicate jobs/candidates `absorbed`, retaining
their metadata and bundles. It appends the historical delivery and prior
candidate state to the event log, with zero fresh cards. Reapplying the same
review returns `already-applied`, including after backup/restore. No new
SQLite table or schema version is required.

Run the affected cases on the final integrated base before live cutover.
Historical retirement does not establish a new engine gate. The supersession
command remains the separate path for unresolved replacement jobs and claims.

## Copied-state rehearsal

The rehearsal used a fresh restore under
`retirement-rehearsal-22zD61` in the off-host archive. It checked delivery
`a1126cb8b914399d653f0034d79f8a6b0f80ffc9` and applied `review-v2.json` with
SHA-256 `419de01b7ae45780ab966e2332b9e5211badc6453b16b1201422db43d8ae702f`.

The copy now has eleven absorbed jobs/candidates and no waiting verified
candidates. All 17 claims, 214 attempts, 45 candidate-path records, and 14
candidate-dependency records match the prior restored copy. The three promoted
jobs and other job fields remain unchanged, apart from restored bundle paths
and the eleven reviewed status/timestamp updates.

Backup retained 1,147 artifacts. Its manifest SHA-256 is
`91f6ef1178cab9a904df9f8e89d93d6c02dd62f2ed26108d89c9cbb87f95ad61`.
Restore to `restored.sqlite`/`restored-state` passed digest checks, and applying
the same review returned `already-applied`. Ralph's source queue and both raw
rollback copies remain unchanged. Fresh foundation grants and transfer of the
17 retained claims still require the audited ARN/ATQ boundary.
