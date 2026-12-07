# Fixture format and actions

## Input and expectation files

Each test has one `.mtg` input and one same-basename `.check` expectation. Input
files declare a stable `id`, a human case name, pinned rules and Oracle releases,
initial state, and actions. Check files contain typed partial predicates:

```text
legal;
A.life = 17;
$bolt.zone = B.graveyard;
stack.objects = [];
```

An illegal check contains `illegal;`. The fact path determines the value type,
and omission leaves a fact unconstrained. `$` aliases must come from the paired
input. `.check` is the only expectation format; the corpus checker rejects
legacy `.out` fixtures.

### Adapter observations

The adapter's successful stdout is a complete versioned fact stream beginning
with `observation = 1;` and `legal;`. Adapters serialize facts directly from
their state model. The runner parses the same path and literal vocabulary used
by `.check`, validates required total facts and action outcomes, then compares
only the predicates authored in the paired check. Third-party adapters need no
Protobuf runtime or generated compliance binding.
The versioned registry is documented in
[`observation-facts.md`](observation-facts.md).

### Defaults and expansion

Input omission selects a rule from the pinned default profile. Output omission
places no constraint on that fact. Run an adapter-backed expansion to inspect
all inferred input:

```text
python3 run.py expand cases/foundation/01-life/bolt-damages-player.mtg --adapter ./engine-adapter
```

## Card references

Use printed cards for portable fixtures. Language 3 can identify a printed
card by its exact canonical Oracle name. Language 5 requires explicit Oracle
IDs in card declarations and direct casts. An object alias such as `$bolt`
still identifies a game object rather than a card definition.

Language 3 also recognizes [local card definitions](local-definitions.md)
where a legacy fixture or a template needs them. Use
[templates](templates.md) to apply one foundation proof to multiple printed
cards. The [adapter protocol](adapter-protocol.md) defines the grammar versions
and identity capabilities an engine can advertise.

## Player actions and decisions

### Opening hands, concession, and multiplayer

Use `A mulligan;`, `A keep opening_hand;`, and `A concede;` for player game-
control actions. Each submits one production command. Concede has no target:
the named player concedes the game they are playing, including a subgame.
It does not require priority. The engine rejects a mulligan after setup.
An older adapter that lacks these actions must reject them rather than skip
them; existing version-3 inputs and default-profile meanings do not change.

For multiplayer fixtures, declare additional players, such as
`player C { life = 20; }`. The isolated profile retains A and B and adds
declared players, object owners/controllers, and action actors in label order.
Multiplayer turn order follows that order even if another player acts first.
These are free-for-all fixtures; shared-team fixture authoring remains separate
work. Existing two-player fixtures keep their prior completion and identities.

Opening-hand bottom choices use the ordered object-list form below, with
occurrence 0. For this player-owned decision, `$source` is a fixture anchor;
it does not constrain the cards offered. The adapter tracks the next player's
choice after each answer and preserves it through a checkpoint.

### Object and trigger-order choices

Use the existing `choose` action to answer a pending group selection or ordering:

```text
A choose for $source choice 0 = [$first, $second];
A choose for $source choice 0 = [1, 3];
A choose for $source choice 0 = ordered [2, 1];
```

Object-group lists accept fixture aliases or one-based ordinals from the current
candidate list. Ordinals let a case select newly created objects without adding
fixture names for them. `[]` selects no objects when the decision permits it.
Use `ordered` only for a decision that requires an order.

A controller's simultaneous-trigger decision requires an ordered integer list
containing each offered option once. The list specifies bottom-to-top stack
placement, so its last trigger resolves first. `$source` anchors the fixture;
this controller-wide decision does not filter its options to that source.
The adapter submits the answer to the engine, which checks the deciding player,
revision, and complete permutation.

### Printed and granted abilities

The action `A activate $source ability printed N` selects the one-based ability
order on the card's face. Append `targeting <target>` for an ability with one
target. Append `producing <mana-kind>` to choose the output of a mana ability;
only white, blue, black, red, green, and colorless are producible. Mana
abilities resolve immediately and cannot use `targeting` or `hold`. Append
`hold` to leave a nonmana ability on the stack.

During spell or ability payment, paid mana abilities participate as ordered
sources: earlier mana abilities may pay their activation cost, and only then is
their output available for the enclosing payment. Tap and sacrifice costs are
committed in the same transaction; mana that remains after a source is
sacrificed retains last-known source provenance.
Activation costs use the same typed `colored`, `colorless`, `generic`, and
`snow` requirements as other mana costs, and may contain exactly one
`variable 1` requirement for X. No test adapter parses a rendered cost or
Oracle sentence at execution time.

In compliance language 5, `A activate $source ability granted $grant slot 1`
selects an ability granted to `$source` by the permanent object `$grant`.
The positive, one-based slot is the occurrence within that object's published
granting clause; it is not a printed ability position on `$source`. The same
`targeting`, `choosing`, and `hold` suffixes apply. The adapter must resolve
and validate the granting object and ability at the activation boundary.

### Attack bands

An attack declaration may append one or more explicit bands:
`A attack [$bander, $companion] at B band [$bander, $companion] hold;`.
Repeat the `band [...]` suffix to declare several bands. The adapter sends each
member list through the production attack command. The engine validates
Banding membership, propagates blocks across a band, and requests combat damage
from the player named by rules 702.22j and 702.22k.

## Mana in the initial state

An initial-state declaration such as `mana A = { white: 2, red: 1 };` is the
concise form for tests whose proof does not concern mana production. During
fixture elaboration, every declared unit is non-expiring and receives a
deterministic internal command-zone source object. Colored units use the
matching basic land representation. Colorless and snow units use a neutral
placeholder because the source tracks provenance. The
source participates in typed validation, payment provenance, state hashing,
checkpoint restore, and replay, but it is not an untapped battlefield land and
does not add a playable mana ability.

Concise mana may prove total-cost
arithmetic and rejection for an insufficient total. Use explicit battlefield
sources when a case proves tapping, source choice, production, expiration,
spend restrictions, or ordered source activation during payment. Generic,
variable, and unspecified pool units remain invalid.
