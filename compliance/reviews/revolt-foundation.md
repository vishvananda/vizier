# Revolt foundation

Revolt is an ability word (CR 207.2c). The canonical condition is the typed
`PlayerPermanentLeftBattlefieldThisTurn` query in `vizier-rules`, evaluated by
`vizier-magic::game::revolt` from scoped `RulesHistory` facts. Oracle recognition,
entry replacement decoding and rules-text rendering reuse the existing typed
trigger and counter owners. The existing shared zone-change procedure still
owns movement; this packet adds Magic's history observation, not another
movement procedure or effect verb.

`PermanentLeft` retains the controller at departure, without any destination,
card identity or hidden-zone reference. Death, return, exile and sacrifice,
including token departure, qualify; opposing control, nonbattlefield moves,
phasing and previous-turn departures do not. Entry counters are a replacement;
entry effects use the existing intervening-if trigger placement and resolution.

The revolt registry entry cites all new `foundation.revolt.*` cases and keeps
`template: none`: revolt alone supplies neither a keyword nor a whole-text
shape. The four AER canonical cases instantiate their catalog cards; Silkweaver
Elite and Airdrop Aeronauts also block a flying attacker.

Recipient impact: the new public history family is exhaustively mapped through
native, visible and recipient history codecs, with additive Protobuf fields.
State/event codecs, state/projection hash profiles, wire/public schemas and
recipient graph semantics move together with migration records. Focused tests
cover wire and fold checkpoint round trips, both recipients' independent roots,
turn reset and replay reconstruction. Exact unified-lane PlayerView admission
and issued-action/payment certification remain unverified; these backend tests
do not claim deployment certification.
