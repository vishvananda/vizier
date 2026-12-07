# PlayerView client interaction contract

Status: normative

Hosts consume the shared client decoder and the published payment and action
ports from a matching Vizier build. The
[PlayerView release contracts](player-view-cutover.md) define the paired
engine and host checks. The [network protocol](network-protocol.md)
describes transport and recovery.

## Payment preparation

An unavailable preview preserves the legal manual Pay path and its issued
offers. A missing quote gives no affordability result. Stage ordered mana
selections only when the matching quotes are available.

Compare non-null prepared-payment comparison keys within the same match,
recipient and projection session. The key describes the admitted payment
recipe. Check the current submission token and scope separately. A null key
leaves the comparison unknown and requires confirmation. Compare the
winning candidate's requirements, ordered resource selection, restrictions,
riders, expiry, additional-cost selections and final resources through
permitted lineages.

## Issued-delivery fence

Build the action scope from the accepted transport delivery. A newer
delivery expires prior proposals even when the public revision and decision
repeat. Expire fresh input after a gap, disconnect, reload or invalidating
receipt. Preserve the original scope and receipt on an idempotent retry.
The host checks request idempotency before fresh-action admission.

## History-bearing roots

Load a history-bearing recipient root using the actual received transport
delivery. Stage history, features and any pool or printing assignments
before accepting the root. Rejecting a candidate expires active preparation
while preserving committed history for a corrected retry. Use a new owner
after reconnect, identity-epoch rotation or a cardpack replacement. Retain
the current owner across an ordinary clear. See the
[recipient checkpoint contract](recipient-checkpoint-envelopes.md).
