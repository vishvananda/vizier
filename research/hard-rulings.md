# Adversarial Magic conformance catalog

These are regression specifications, not informal examples. Oracle text and
227 source rulings for the named cards are pinned in `hard-card-evidence.json`.
Rule references target the Comprehensive Rules effective 2026-08-07.

Each executable fixture should contain:

```text
id, rules_release, cardpack_hash, players/turn/priority, zones and object IDs,
continuous effects with timestamps, pending stack/continuation, scripted
choices, RNG transcript, command, expected committed event trace, expected
public state, expected per-viewer private projection, and cited rule/ruling IDs
```

Fixtures must assert events and identities, not only the final life totals. `P0`
cases gate the first generally playable Magic engine; `P1` gates broad eternal
and Commander support; `P2` covers intentionally rare but rules-defined modes.

## Continuous effects and derived characteristics

**HR-001: Humility after Opalescence (`P0`).** Put Opalescence on the
battlefield, then Humility. Opalescence makes Humility a creature in layer 4;
Humility removes creature abilities in layer 6; both set power/toughness in 7b.
Humility's later timestamp wins, so Humility and other affected creatures are
1/1 with no abilities. Opalescence itself is not animated by its own effect.
Reverse the entry order and Humility is 4/4. Assert that the multi-layer part of
Opalescence continues after its ability is removed. CR 613.1, 613.6–613.8; WotC
Humility/Opalescence rulings.

**HR-002: Humility between two Opalescences (`P1`).** Timestamp order
Opalescence A, Humility, Opalescence B. B is 1/1; Humility and A are 4/4; all are
creatures with no abilities. This catches effect-source loss, “other,” and
per-effect timestamp ordering. CR 613; WotC rulings.

**HR-003: Blood Moon and Urborg (`P0`).** With both on the battlefield, apply
Blood Moon first by dependency regardless of timestamp. Urborg becomes a
legendary Mountain, loses its ability, and therefore makes no lands Swamps.
Basic lands retain their basic types; nonbasic lands become Mountains. CR
305.7, 613.8; Urborg ruling.

**HR-004: Blood Moon and Dark Depths entry (`P0`).** A Dark Depths entering
while Blood Moon applies has already lost its enters-with-counters replacement,
so it enters with zero ice counters and no state trigger. When Blood Moon leaves,
Dark Depths regains the state trigger; it triggers, and sacrificing it on
resolution creates Marit Lage. CR 305.7, 603.8, 613–614; Blood Moon and Dark
Depths rulings.

**HR-005: Blood Moon and Dryad Arbor (`P0`).** Dryad Arbor becomes `Land
Creature - Mountain Dryad`, remains green due to its color indicator, remains
1/1, loses its Forest-derived mana ability, and gains `{T}: Add {R}`. It is still
subject to summoning sickness. CR 204.2, 205.3c, 305.7, 613; Dryad Arbor ruling.

**HR-006: Tarmogoyf and a resolving burn spell (`P0`).** With only a creature
card in graveyards, a 1/2 Tarmogoyf takes 2 damage from an instant. The instant
enters its owner's graveyard before state-based actions; Tarmogoyf becomes 2/3
and survives. Assert that current characteristics are rederived before the SBA
lethal check. CR 608.2n, 704.3/704.5g; Tarmogoyf ruling.

**HR-007: Dress Down removes characteristic ability (`P1`).** While Dress
Down applies, Tarmogoyf loses its characteristic-defining ability in layer 6 and
does not recalculate from graveyards in layer 7a. When Dress Down leaves, the
ability and derived values return immediately. Assert no persistent mutation of
the card definition. CR 604.3, 613.1f–g; Dress Down/Tarmogoyf text.

## Replacement, prevention, and event rewriting

**HR-008: Rest in Peace versus Blightsteel Colossus (`P0`).** When Blightsteel
would enter a graveyard, both exile and reveal/shuffle replacements apply. Its
controller, or owner when appropriate, chooses one; after applying it, the other
no longer applies because the destination event changed. Test both choices and
that neither effect is applied twice. CR 400.6, 614.5–614.6, 616.1.

**HR-009: Two Chains of Mephistopheles (`P1`).** For each non-first-turn draw,
apply one Chains, discard, then its produced draw is eligible for the second
Chains. If the player cannot discard for a replacement, they mill and no draw
event remains for further Chains. A “draw three” is three sequential draws.
CR 121.2, 614.11, 616; WotC Chains rulings.

**HR-010: Gather Specimens plus Clone (`P1`).** An opponent's Clone would
enter. The control-changing entry replacement is applied before Clone's copy
entry replacement; the new would-be controller chooses the copied creature and
any copied “as enters” choices. Casting choices remain remembered. CR 616.1b–c;
Gather Specimens ruling.

**HR-011: Doubling Season nested token entry (`P0`).** An effect creates a
token whose characteristics include an “as this enters” choice. Apply token
doubling before either contained entry event; make an independent entry choice
for each token. CR 616.1g and its Voice of All example; Doubling Season ruling.

**HR-012: Solemnity and Nine Lives (`P1`).** Preventable damage is prevented,
but Solemnity prohibits the incarnation counter. Unpreventable damage is dealt;
Nine Lives' prevention effect is still applied and its additional counter
instruction still fails. In neither path does the nine-counter state trigger
appear. CR 101.2, 615.12; Solemnity/Nine Lives rulings.

**HR-013: Helm of Obedience plus Leyline of the Void (`P1`).** With X=1,
each attempted mill is replaced by exile, so neither stopping count advances.
The process continues until the target library is empty, exiling every card,
then terminates without inventing an infinite-loop draw. CR 101.3, 614; Helm
ruling.

**HR-014: Wheel of Sun and Moon simultaneous cards (`P1`).** Multiple cards
headed to the enchanted player's graveyard are revealed and moved to the library
bottom simultaneously; that player secretly chooses their relative order.
Opponents learn the card set but not the chosen order. Assert both state and view
projection. CR 400.2/401; Wheel ruling.

## Casting, costs, stack, and resolution

**HR-015: Trinisphere's final cost adjustment (`P0`).** Start with the chosen
mana/alternative cost, add increases and additional costs, subtract reductions,
then raise the mana component to three if Trinisphere is untapped. If tapping or
sacrificing Trinisphere is part of paying the locked cost, its later status does
not change that cost. Mana value is unchanged. CR 601.2f–h; Trinisphere ruling.

**HR-016: Panglacial Wurm inside a search (`P1`).** During a real search of
its controller's library, before a card has been found, casting Wurm suspends the
search resolution. Mana abilities may be activated during casting; Wurm moves
to the stack and cannot be found by that search. Finish and shuffle as directed,
then enqueue cast triggers and give priority with Wurm on the stack. CR 401.4,
601.2, 608.2g; Wurm rulings.

**HR-017: Selvala is not a mana ability (`P0`).** Selvala's current Oracle
ability moves cards to/from libraries and is not a mana ability. It uses the
stack, can be responded to, and cannot be activated during 601.2g while paying
another cost. This guards against old rulings/implementations. CR 605.1a;
current WotC ruling.

**HR-018: Cryptic Command all targets illegal (`P0`).** Choose bounce plus
draw and one target. If that target is illegal on resolution, all targets are
illegal, the spell does not resolve, and no card is drawn. With two targeted
modes and one remaining legal target, it resolves as much as possible. CR
608.2b; Cryptic ruling.

**HR-019: Teferi's optional target (`P0`).** Teferi, Time Raveler's -3 can be
activated with zero targets and will draw. If a target was selected and becomes
illegal, the ability does not resolve and does not draw. “Up to one” choice is
part of putting the ability on the stack. CR 602.2, 608.2b; Teferi ruling.

**HR-020: Knowledge Pool/Teferi lock (`P1`).** An opponent legally casts a
spell from hand at sorcery timing. Knowledge Pool's trigger exiles it, then
offers another card during trigger resolution. Teferi's restriction prevents
that cast because this is not a time a sorcery could be cast; permission does
not beat restriction. CR 101.2, 608.2g; card rulings.

**HR-021: Time Stop semantics (`P0`).** Time Stop exiles every stack
object including itself and an uncounterable spell, checks SBAs without
priority, removes combatants, skips to cleanup, and suppresses ordinary end-step
triggers. A trigger created during this process goes on the stack in cleanup and
causes an additional cleanup step. CR 724.1; Time Stop rulings.

## Object identity, copies, zones, and linked state

**HR-022: Clone and simultaneous entry (`P0`).** Clone cannot copy a creature
entering simultaneously with it. If no existing creature is chosen, it enters
as its own 0/0 form and goes to the graveyard at the next SBA check. The copy
choice does not target. CR 603/614 entry handling, 704.5f, 707.5; Clone rulings.

**HR-023: Clone of a face-down creature (`P1`).** A face-up Clone copying a
face-down morph creature has the face-down copiable values: colorless 2/2, no
name/types/abilities/mana cost. It remains face up and cannot pay the original
morph cost. CR 707.2, 708.2; CR example.

**HR-024: Clone of a transformed back face (`P1`).** A single-faced Clone
copying a transformed permanent has that back face's copiable values and mana
value 0 but cannot transform. A token copying the actual double-faced permanent
is instead double-faced under current CR 707.8a. CR 202.3b, 707.8, 712.9.

**HR-025: Animate Dead reattachment (`P1`).** The target creature card moves
from graveyard to battlefield and is a new object. Animate Dead changes its own
enchant ability and attaches to that new object. If attachment is illegal (for
example protection from black), the Aura dies as an SBA and the returned
creature is sacrificed when the delayed trigger resolves. CR 400.7, 303.4,
704.5m; Animate Dead rulings.

**HR-026: Skullbriar departure ability location (`P1`).** Moving Skullbriar
from graveyard while Yixlid Jailer applies loses its counters because it lacks
the retention ability in the source zone. Moving it from a Humility-affected
battlefield also loses counters; moving from graveyard to a Humility battlefield
retains them. Retained counters are not newly placed and do not double. CR
400.7m's separate sticker rule must not be generalized; card rulings.

**HR-027: Worldgorger leaves before entry trigger (`P1`).** Remove Worldgorger
with its entry trigger pending. Its leave trigger resolves first and returns
nothing; then the older entry trigger exiles all other permanents indefinitely.
Linked abilities must reference only the cards exiled by their partner. CR 607,
603.6c/603.7; Worldgorger ruling.

**HR-028: Commander dies under Rest in Peace (`P0`).** Rest in Peace replaces
graveyard movement with exile. At the next SBA check, the commander's owner may
move that new exile object to the command zone. This is not the older immediate
replacement for graveyard/exile; triggers see the exile event. CR 614, 704.6d,
903.9a.

**HR-029: Merged commander changes zones (`P1`).** When a merged permanent
containing one commander changes to hand/library and its owner uses the command
zone replacement, the commander component enters command and every other
component goes to the appropriate destination. Graveyard/exile handling occurs
after the components separate, with the commander SBA choice. CR 730.3, 903.9.

## Multiplayer, authorization, and hidden information

**HR-030: Mindslaver changes decision authority (`P0`).** The controller of the
player sees that player's hand and permitted in-game hidden information and
makes game-rule/card decisions using only that player's resources. Object
control and account identity do not change. The controlled player alone may
concede and the controller cannot inspect a sideboard. CR 101.1, 104.3a,
723.3–723.5; Mindslaver rulings.

**HR-031: Player leaves a multiplayer game (`P0`).** A owns permanent A; B
controls A; B also owns permanent B controlled by C; B leaves during B's turn.
Apply CR 800.4 in order: B's owned objects leave (including B), B's control
effects end (A returns as appropriate), remaining objects controlled by B are
exiled, priority advances, and the turn continues without an active player.
Assert triggers/effects controlled by the departed player are not queued.

**HR-032: Three-player APNAP triggers (`P0`).** Simultaneous triggers are put
on the stack active player first, then each nonactive player in turn order, with
each player choosing their internal order. Thus the last nonactive player's
triggers resolve first. Repeat after one player leaves to prove ring repair. CR
101.4, 603.3b, 800.4.

**HR-033: Phased-out stolen permanent (`P1`).** A player casts Teferi's
Protection while controlling another player's permanent under an effect that
expires before it phases in. It phases in during the prescribed untap step under
its default controller; no leave/enter triggers fire and attachments/counters
follow phasing rules. If the phasing player leaves first, use the next untap
step after their turn would begin. CR 702.26; Teferi's Protection rulings.

## End conditions, nesting, loops, and current variants

**HR-034: Platinum Angel delayed loss (`P0`).** A player at 0 life controlling
Platinum Angel does not lose during repeated SBA checks. When Angel leaves, the
same SBA fixpoint makes the player lose before anyone receives priority.
Concession still works. Mirror with Abyssal Persecutor for an opponent at 0.
CR 101.1, 104.3a, 704.3; card rulings.

**HR-035: Thassa's Oracle plus empty library (`P0`).** Resolve Oracle with
devotion X=0 and no library cards. No look/move occurs, then X is at least the
library count and the player wins. With a win-prohibition effect, resolution
completes without winning; removal of that effect does not retroactively rerun
the Oracle ability. CR 101.3, 104.2b, 608; Oracle ruling.

**HR-036: Karn restart (`P1`).** Restart with only linked, exiled non-Aura
permanent cards set aside. Reset life, hands, commander tax/damage, counters,
emblems, and prior effects; omit players who already left. The ability controller
starts. Complete pregame actions, then put set-aside permanents onto the
battlefield before first-turn triggers are stacked. CR 727; Karn rulings.

**HR-037: Shahrazad subgame isolation (`P2`).** Create new zones, move only the
specified main-game cards to the nested game, suspend the main continuation,
and keep effects/definitions isolated. On completion, restore the exact main
state and apply the parent effect. CR 729. This case can be `Unsupported` in an
initial cardpack, but the core must represent nested continuations rather than
corrupting the parent match.

**HR-038: Mandatory versus optional loops (`P0`).** A state cycle containing no
legal optional action causes a draw; a repeatable optional action requests a
finite iteration count and a legal exit choice. Identical network commands or
state hashes alone do not establish the semantic loop. CR 104.4b, 732.

**HR-039: Current combat division (`P0`).** One attacker is blocked by two
creatures. Its controller may divide damage among them without retaining the
pre-2024 damage-assignment-order model, but the aggregate assignment must be
legal. All assigned damage is dealt simultaneously. With deathtouch and trample,
one damage is lethal for assignment even if a blocker is indestructible; the
indestructible blocker survives destruction. CR 510.1–510.2, 702.2, 702.19.

**HR-040: New layout smoke matrix (`P0 for parser, later for play`).** Compile
and round-trip at least one Oracle object of every layout in
`catalog-summary.json`, including Omen (`720`), Station (`721`), and Preparation
(`722`). Assert zone-dependent faces, copy behavior, and the exact alternative
spell destination. New layouts must fail ingestion visibly until classified;
they must never fall through to `normal`.
