# Legend rule foundation (704.5j)

Status: normative

Legends is the first published set whose cards need rule 704.5j. This document
records the reusable foundation that supports every legendary permanent, not
just the two cards that exposed the gap.

## Capability

`mtg.state-based.legend-rule` and its continuation
`mtg.state-based.legend-choice-continuation`.

## Owner

`crates/vizier-magic/src/game/legend_rule.rs` is the single production owner.
`crates/vizier-magic/src/game/state_based.rs` is the only caller that asks for a
pending group, through `state_based::pending_legend_choice`. No other module
groups permanents by name.

## Typed grouping

A group is keyed by `(controller, CardNameId)` read from
`CurrentCharacteristics`:

- `type_line.supertypes` must contain the ruleset's `Legendary` supertype;
- `name` is the typed `CardNameId`, so copy effects, name-changing effects and
  face changes participate without a second characteristic path;
- `controller` is the current controller, so control changes move a permanent
  between groups;
- only permanents on the active game's battlefield participate, and phased-out
  permanents are skipped.

Groups are ordered by `(controller, name)` and their members by object
identity, so repeated checks, replay and checkpoint restore always select the
same group and the same anchor. Nothing about a group is stored: it is derived
from current state every time it is needed.

## Decision flow

1. The state-based fixpoint runs to quiescence as usual. Rule 704.5j is
   consulted only once `state_based::mutations` is empty, because it is the one
   state-based action in this owner that cannot be expressed as an immediate
   event.
2. The boundary commits the events it already staged, keeps its observed
   triggers queued, and commits the priority grant it had chosen. Nobody can
   use that priority: the pending decision blocks every command.
3. The boundary installs an in-flight `ObjectChoice` under the existing
   `InFlightSubject::TurnBoundary`, the subject the engine already uses for
   rules-owned decisions that belong to no stack object. The pending decision's
   `source` is the group anchor, a permanent of the group, so hosts and the
   compliance grammar can name the choice.
4. Answering routes through the shared object-choice machinery
   (`object_choice.rs`, context `LegendRule`). The owner recomputes the group
   from current state, so a departed, renamed or recontrolled candidate
   invalidates a stale answer.
5. The losers leave together through one canonical zone-change batch to their
   owners' graveyards. This is a move, not a destruction: regeneration,
   indestructible and death replacements do not apply. The continuation reuses
   the priority holder the paused boundary installed.

If the deciding player leaves the game while the choice is pending, the cursor
is discarded like any other committed-state decision and the next boundary
raises the group again.

## Compatibility

Astra decision: `retain-pinned-engine` over the `semantic-hash`,
`snapshot-codec`, `state-schema` and `version-migration` boundaries.

- `MTG_STATE_CODEC_VERSION` moves from 44 to 45. Version 45 admits a suspended
  boundary-owned object choice; version 44 engines reject it. The new engine
  rejects codec-44 checkpoints and no upcaster is supplied.
- `MTG_EVENT_CODEC_VERSION` stays 32 and `MTG_STATE_HASH_PROFILE` stays 30: the
  committed event encoding and the canonical state hash are unchanged.
- Typed card IR, artifact encoding and Oracle rendering are unchanged. The
  `Legendary` supertype already round-trips through the compiler, the artifact
  and the rules-text renderer; the tests below pin that.
- Existing matches, checkpoints and audit replays keep their exact
  engine/cardpack/version tuple. Retention is a compatibility requirement, not
  authorization to change hosting or deploy.

The allocation is recorded in `policy/version-migrations.json` under the
`mtg-state-codec` boundary. `policy/compatibility-versions.json` already
registers that boundary, its constant and its owner.

## Evidence

Rules foundation, in `compliance/cases/foundation/05-effects`:

- `foundation.effects.legend_rule_duplicate_names`
- `foundation.effects.legend_rule_copy_choice`
- `foundation.effects.legend_rule_different_controllers` (negative control)

Canonical set cases:

- `set.LEG.barktooth-warbeard`
- `set.LEG.kasimir-the-lone-wolf`

Rust evidence:

- `vizier-magic::game::legend_rule_tests::*` for grouping, scope, simultaneous
  non-destructive departure, stale validation and the resume hash;
- `vizier-magic-wire::legend_checkpoint_restores_every_choice`,
  `legend_live_checked_restore_and_replay_agree` and
  `legend_versions_reject_old_and_malformed_checkpoints` for the serialized
  boundary;
- `vizier-content-magic-compiler::catalog_tests::legendary_supertype_compiles_and_renders_canonical_oracle`
  and `..::legendary_supertype_artifact_oracle_roundtrip` for the compiler,
  artifact and rendering contract.

## Known follow-ups

- The viewer projection in `crates/vizier-magic/src/game/projection.rs` has no
  legend-rule prompt yet, so the choice falls back to a generic prompt. That
  file is outside this change's path grant.
