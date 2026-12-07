# What happened earlier in a game is kept in the state

Status: active

Some rules read what happened rather than what is: "if this creature dealt
damage to an opponent this turn", "for each creature that died this turn",
"the last card you drew this turn", "if it attacked during its controller's
last turn". The engine answered them by scanning its event history,
`MagicEngine::batches`. That made a position's rules depend on the history it
carried, and a search carries none: every search transition clears the
batches, and so does a search's root (`HypotheticalPosition::new`) and a
materialized world. Inside a search these rules saw nothing happen; before a
root dropped its history too, the root was a different position from the
same state reached inside the search, and the game-wide memo read one's facts
for the other, which panicked a roster game at twenty turns.

## The rule

What the rules read of a game's past is state: each game carries a
`RulesHistory` (`state/rules_history.rs`), a concise record of facts written
as they happen and read by the rules like anything else. The rules key covers
it, a checkpoint carries it, a recipient's graph carries what the recipient
knows of it, and a search reads it as the game does.

The authoritative `RulesHistory` in `MagicState` is not redacted. The
`encode_snapshot_bytes` / `decode_snapshot_bytes` state codec round-trips it
without event batches, including exact opponent-hand references; the focused
wire test verifies this separately from checkpoint replay. The recipient graph
and public view are distinct, redacted derivatives and must not be used as
authoritative state imports. A separate compact whole-engine checkpoint now
keeps the original match state, a replay baseline, only the open command's
needed batch tail, in-flight work, deduplication outcomes and explicit
recipient-memory and priority metadata. A quiescent checkpoint carries no
event batches. The existing full checkpoint still carries all batches for
replay audit; a compact checkpoint cannot prove the pre-baseline transcript.
The compact path has tests for quiescent restore, a post-boundary legend choice
and yielded work, but still needs the broader pending-state matrix. Its
idempotency records retain committed outcomes, including event payloads, so
storage is not yet bounded independently of match length. Set an explicit
deduplication retention policy before treating this as a bounded replacement
for the full checkpoint.

- **Recorded as it happens.** A fact is recorded when the event that makes it
  is staged, after everything else the event staged (`game/turn_history.rs`),
  by one event, `RulesHistoryChanged { game, before, after }`, which also
  expires facts. The event log shows every change.
- **Concise.** A fact of the turn (`HistorySpan::Turn`) ends with its turn,
  expired as the next turn begins. A fact of the game (`HistorySpan::Game`)
  is recorded once. A player's turn ending replaces the one before.
- **Nothing of when.** A fact names its flow and turn and nothing of the
  order it was recorded in: no rule reads that order, and a position reached
  by two routes is one position. The key hashes the facts as a multiset.
- **An object that leaves.** Each reference in a fact says what becomes of
  it when its object leaves: it follows the object to its snapshot where the
  rules read it there (a damaged creature that died, for Krovikan Vampire; the
  source of an ability paid for by tapping, for Vodalian War Machine's death
  trigger), and is forgotten otherwise (a damage source, a drawn card, a
  tapped permanent). A fact left naming nothing it is about is dropped. So no
  reference outlives its object and keys a position by its route.
- **As a viewer knows it.** `HistoryFact::map_known` maps a fact to what a
  viewer can see: a reference the viewer cannot see is forgotten where the
  fact can do without it -- which card an opponent drew -- and the fact is
  unknown where it cannot. A recipient's graph (schema 66) carries its facts
  this way, and a reconstructed root installs them.

Adding a fact is adding a `HistoryFactKind`, the event that records it, its
reference policies, and a reader; the container, the event, hashing,
validation, checkpoints and the recipient graph carry it unchanged.

PlayerView consumers also need a history-based reconstruction path when an
external protocol omits these summaries. The
[history parity gate](player-view-unification.md#history-parity-gate) requires
an incremental recipient-visible event fold, fact-family coverage and bot
rollout comparisons against engine exports. The current `MagicView::history`
summary is not that event stream. Complete evidence must reconstruct the
same facts; incomplete evidence must retain unknowns. Rules continue to
read compact state facts rather than scan the journal during search.
The [shared primitive reducer and family ledger](player-view-history-reconstruction.md)
now cover the six existing history families without copying exported summaries.
The recipient history surface and its completeness contract remain separate work.

## The facts

| Fact | Kind | Cards | Status |
| --- | --- | --- | --- |
| Damage dealt this turn, with the source's permanent types as it dealt it | `Damage` | Simulacrum, Reverse Polarity, Whirling Dervish, Sengir Vampire and the creature-damage triggers | done |
| Whom a permanent has damaged this game | `DamagedThisGame` | The Fallen | done |
| Creatures that died this turn | `Died` | Osai Vultures, Scavenging Ghoul, Khabál Ghoul, Krovikan Vampire | done |
| Cards drawn this turn, and the last | `Drew` | Sylvan Library, Jandor's Ring | done |
| Permanents tapped this turn for a source's abilities | `TappedForAbility` | Vodalian War Machine | done |
| A player's last completed turn | `TurnEnded` | Halls of Mist, Goblin Rock Sled, Tangle Kelp | done |

Creature damage was a scheduled effect per damaged creature before the
history existed; it is a `Damage` fact now, and the effect shape is read as
nothing where an old checkpoint carries it.

Whirling Dervish's condition read every damage its source had dealt in the
game, not this turn, so it grew at every end step after it first hit an
opponent, the opponent's included. It reads this turn's damage now.

Reverse Polarity counts damage by artifacts: the source's permanent types
are captured as it deals the damage, which is what the rules ask and what a
source that has since left can still answer.

The Fallen matches its source by identity, not lineage: one that left and
returned is a new object (400.7) and starts with no one damaged.

A draw carries its ordinal in the turn, so "the last card you drew this
turn" is the highest; the card is forgotten once it leaves its owner's
hand. A turn's end is recorded as the turn changes, for the player whose
turn it was. A permanent tapped for an activated ability's cost is read from
the ability as it goes on the stack: the objects chosen for its cost that are
still on the battlefield and tapped (602.2h); a sacrificed or discarded one
is no permanent then.

A recipient's graph names a history reference only where the graph has a
row for it: an object in a public place, a card in the recipient's own bound
hand, or a snapshot. An opponent's hand and both libraries are sampled, so
the opponent's drawn card is forgotten while the draw itself remains known.

## The public view

`MagicView::history` shows each player what they know of the history: the
facts of this turn and of the game in the active flow, objects named by the
viewer's handles where the viewer was shown them and by their card once they
have left, and which card an opponent drew withheld. `MagicClientState`
carries it additively (field 14), so an older client ignores it. A search's
projections leave it out; a search reads the history from the state.

## Not yet
- A world the recipient search materializes from a V8 observation starts
  with none, as it starts without an event history; the semantic root, which
  reconstructs from the reference graph, has it.
- No rule reads the event history: a rules query has no access to it, and
  the trigger and boundary code no longer passes it along. The journal
  remains the record of what happened for replay, checkpoints and clients.
