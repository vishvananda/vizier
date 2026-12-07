# Exact-position challenge objectives

Status: active

Native observation and browser attempt hosting are implemented. The Editor
challenge form and Puzzles import/progress integration remain open.

The personal puzzle API constructs a first-main-phase board and observes Player
1 winning on turn one. Keep that API and its pinned attempts unchanged. Editor
scenarios contain exact checkpoints, including arbitrary turn, stack, pending
decisions, history and RNG. They must not be converted to the old board format
by dropping those facts.

## Engine boundary

Optional challenge ABI 1 has two read-only operations on a restored kernel:

- `bind_challenge_bytes(ChallengeObjectiveRequest)` admits a nonterminal root
  and returns canonical `ChallengeBinding` bytes.
- `challenge_status_bytes(ChallengeBinding)` observes that objective against
  the current position and returns `ChallengeStatus`.

The request selects a root-game player and a win deadline. A turn limit of one
means the current turn; larger limits count subsequent root-flow turns, including
extra turns. Zero means no deadline. Limits above 1,000 refuse. The binding pins
match ID, cardpack hash, root state hash/revision, root turn, exact root game/flow
identity and an exclusive expiry turn. Overflow refuses. Binding follows the
active flow's enclosing games to the root; a subgame's local turn or win cannot
replace that root clock or the match result.

Expiry takes precedence over terminal wins. A production match win for the
selected player before expiry succeeds. Loss, draw and either player's
concession fail. Neither operation changes the checkpoint, rules history,
stack, decision continuation, journal or RNG. Requests are at most 1 KiB and
must use canonical generated protobuf encoding; unknown fields, duplicate
singular fields, explicit default fields and unsupported schemas refuse.

These new messages have their own schema 1. Existing puzzle messages, private
checkpoint/event schemas, rules hashes and game-core ABI 10 retain their
layouts. The additive exports are `vizier_game_challenge_abi_version`,
`vizier_game_bind_challenge` and `vizier_game_challenge_status`. Both operations
use cardpack/checkpoint/request input segments and the ordinary output buffer.
`GameCoreHost.supportsChallenges()` gates use of all three exports, so an older
runtime is still usable but cannot promise this capability.

## Observation is not a completion receipt

The binding is not signed and does not prove journal ancestry. The observer
rejects foreign match/pack identities, earlier revisions/turns, a changed hash
at the root revision, invalid players and missing/stale flow identities. A
later revision alone cannot prove that a candidate descended from that root.
The host must persist the canonical binding with immutable challenge revision,
scenario/runtime/content pins and the attempt's exact starting checkpoint. It
must check writer generation, branch, durable head and uninterrupted journal
lineage before issuing a receipt. A UI callback or arbitrary checkpoint plus
these bytes is insufficient.

## Browser attempt contract

The browser attempt contract, Editor API types and their validation belong to
the hosted service.
