# Observation facts version 1

A legal adapter result starts with `observation = 1;` and `legal;`. Every
following statement is a typed fact. Paths not listed here are invalid.

## Registry

| Path | Value | Presence and order |
|---|---|---|
| `topology.players`, `topology.turn_order` | player list | Required, ordered |
| `topology.teams` | string list | Required, ordered |
| `PLAYER.life` | integer | Required per player |
| `PLAYER.participation` | participation enum | Required per player |
| `PLAYER.decision_authority` | player | Required per player |
| `PLAYER.outside_game` | object list | Required per player, unordered |
| `PLAYER.lands_played`, `cards_drawn`, `spells_cast`, `attacks_declared` | integer | Required per player, including zero |
| `PLAYER.counter[NAME]` | integer | Optional per counter kind |
| `team[NAME].members` | player list | Required per team, unordered |
| `team[NAME].participation` | participation enum | Required per team |
| `team[NAME].shared_life` | integer | Optional |
| `ZONE.order`, `ZONE.visibility`, `ZONE.identity_epoch` | enum, enum, integer | Required for every default-profile zone |
| `ZONE.objects` | object list | Required; zone order controls comparison |
| `$OBJECT.definition` | string | Optional identity display |
| `$OBJECT.owner`, `zone`, `role` | player, zone, role enum | Required |
| `$OBJECT.controller` | player | Optional when inapplicable |
| `$OBJECT.face`, `face_down`, `orientation` | string, boolean, string | Optional as one face group |
| `$OBJECT.tapped`, `phased_out`, `controlled_since`, `damage` | boolean, boolean, integer, integer | Required, including defaults |
| `$OBJECT.counter[NAME]` | integer | Optional per counter kind |
| `$OBJECT.components` | object list | Required, unordered |
| `$OBJECT.colors`, `supertypes`, `card_types`, `subtypes` | typed lists | Required when characteristics are present, unordered |
| `$OBJECT.name`, `power`, `toughness`, `loyalty`, `defense` | string or integer | Optional |
| `PLAYER.mana[N].kind`, `amount`, `snow`, `restrictions`, `riders`, `expires` | typed scalar or list | Required per mana-unit occurrence |
| `PLAYER.mana[N].source` | object | Optional |
| `turn.number`, `phase`, `step`, `cleanup_iteration`, `upcoming_players` | typed scalar or player list | Required; upcoming players are ordered |
| `turn.active_player` | player | Present when there is an active player; absent during a departed player's continuing turn |
| `priority.holder`, `priority.started_with` | player | Optional |
| `priority.passed`, `priority.available` | player list, boolean | Required; passed is ordered |
| `stack.objects`, `stack.pending_triggers` | object list | Required, ordered |
| `stack.resolving` | object | Optional |
| `combat.present`, `attacking_players`, `defending_players` | boolean, player lists | Required; player lists are unordered |
| `combat.stage` | combat-stage enum | Optional when combat is absent |
| `result.ended` | boolean | Required |
| `result.reason`, `result.PLAYER` | end reason, player-result enum | Required when the match ended |
| `action[N].result` | action-result enum | Required per emitted action outcome |
| `action[N].reason` | string | Optional |

`ZONE` is `PLAYER.library`, `PLAYER.hand`, `PLAYER.graveyard`, `battlefield`,
`stack`, `exile`, `command`, or `ante`. `stack.objects` is the single canonical
stack object list; the stack zone still emits order, visibility, and identity
epoch.

Enums use the lowercase names shown by the conformance vectors. Strings use
JSON string escaping. Object aliases use `$name`; player labels are identifiers
beginning with an uppercase letter. Unordered lists are emitted in stable
semantic order and compare as multisets. Ordered lists preserve position.

Objects created during execution have deterministic generated aliases when no
fixture alias names them. Tokens use `$created_token_N` and cards brought into
the game use `$materialized_component_N`, both in object-arena order.
Conjured cards use `$created_conjured_N` in object-arena order.
Stack and inherent abilities use `$created_ability_N` in object-arena order.
Emblems use `$created_emblem_N` in observed command-zone order. Each family
uses positive decimal ordinals without leading zeroes and skips aliases
already in use. Checks may refer to these generated aliases. The paired input
declares ordinary aliases. A generated alias does
not guarantee that an object exists: its asserted facts must be present in the
actual observation.

An expectation can assert absence with `turn.active_player = absent;` or the
same form for another registered fact. Observations omit absent facts; they do
not emit an `absent` value. This uses the runner's existing presence predicate.

Version 1 rejects nonempty effects, relations, decisions, viewer knowledge,
zone containers, object choices or payments, skipped turn parts, and detailed
attacker or blocker records. An adapter must return an engine fault instead of
silently omitting such state. Adding those families requires a new observation
language version and shared valid and invalid vectors.
