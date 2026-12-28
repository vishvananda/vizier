# Analysis query dependency audit

Status: active

This is the M0 dependency inventory for the
[bot simulation engine plan](bot-simulation-engine-plan.md), inspected on
backend main `87e2b9497` plus the observation work. It describes current
production owners. Import/query support is established by tests, not by this
inventory alone.

## First blocking query

The actual declaration path in
[`game/combat.rs`](../crates/vizier-magic/src/game/combat.rs) combines blocker
eligibility, attacker pairing, assignment capacity, defending-player identity
and declaration-wide requirements. A query about one pair is not a complete
legal block declaration and must be labeled accordingly.

The reusable evaluation owner is
[`game/combat_resolution.rs`](../crates/vizier-magic/src/game/combat_resolution.rs):

| Production operation | Inputs/dependencies that analysis must supply or explicitly exclude |
|---|---|
| `can_block` | Object existence and permanent role, tapped/phased state, effective controller, current creature type and `CANT_BLOCK` effects |
| `can_block_attacker` | Unblockable effects, flying/reach, fear, wall restrictions, landwalk, protection, static/dynamic type restrictions, attacker-power restrictions and combat partition effects |
| `block_capacity` | Ordinary capacity, printed additional capacity and forced-blocking effects that grant unlimited capacity |
| Declaration validation | Actual combat/defender membership, complete assignment counts and requirements, current decision authority and command epoch |

Flying/reach depends on effective keywords. Fear depends on the blocker's
effective colors and artifact type. Landwalk depends on the defending player's
effective land types, not the colors of their basic-land artwork. Power-based
blocking depends on the attacker's effective power. Protection and type
restrictions require typed characteristics and source semantics. These facts
must share the production evaluator; a second set of heuristic conditionals
would create a separate rules implementation.

The current implementation also contains known string-facing characteristic
helpers. The analysis adapter must not add another runtime parser or infer
mechanics from card names/rules text. Any extracted shared seam should use typed
facts at its new boundary while preserving existing production behavior.

## Storage and query owners

[`RulesQuery`](../crates/vizier-magic/src/game/query_context.rs) owns a read-only
view of `MagicState`, one flow context, optional committed history, immutable
cardpack and characteristic rules. Its private scope prevents another crate
from reaching directly into match storage. The analysis import belongs within
the engine owner, with a deliberately exported narrow API.

[`CharacteristicQuery`](../crates/vizier-magic-state/src/state/characteristics/query.rs)
borrows the full state/catalog/rules and owns query-scoped scratch/cache data.
An analysis seam must preserve cache lifetime and input identity; no cache may
be reused across imported roots or hypotheses without a complete key.

The V1 observation omits relationships, modifier semantics, stack/flow and
history. Displayed P/T does not reconstruct the state required above. Admission
cannot be based on a private scan that reveals whether an omitted effect is
present. A publicly declared restricted profile must exclude unsupported
mechanics for the whole admitted domain, and the importer must validate the
permitted representation independently.

## Portable boundary

The existing Game kernel's restore/dispatch result contains private checkpoint
and state-hash material. It is not the bot analysis adapter. New analysis
operations need their own typed envelopes, output buffers/handles and ownership,
even if exported by the same immutable Game WASM artifact.

The canonical client-WASM source manifest is deliberately separate from Game
engine source. New analysis schemas should be registered with `vizier-protocol`
without changing normal Browser-Game messages, MTG checkpoint schema or the
client-protocol inputs. Run the existing manifest check to verify that claim;
a new Game module still needs its own build and native/WASM parity checks.

## Regression expectations

- A tapped, phased-out, noncreature or wrong-controller blocker is ineligible.
- A permitted blocker/attacker pairing and its capacity match production rules
  inside the declared profile.
- Relevant unrepresented semantics produce indeterminate/admission rejection,
  with identical outputs across states having the same permitted information.
- Two identical visible creatures cannot be confused by a stale observation
  handle or by matching card definitions alone.
- Building/querying the independent context leaves the live state hash and
  journal unchanged. A failed replacement drops the old imported root and
  invalidates its epoch so callers cannot accidentally query stale facts.
- Existing declaration tests remain the authority for complete assignments.
  Analysis pair eligibility does not override those checks.
