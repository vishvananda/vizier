# Sixty-fourth wave of host B (W64)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

This wave made a legendary creature the commander in landed cases, moved commanders in every way that the packs know, and cast each legendary creature from the command zone in every way that works from the hand. It also finished the search for cards that find nothing. The finds were made as small as possible, and each was followed through the packs.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Angler Drake "may return" a commander, and its owner puts it into the command zone | 903.9b, 608.2d | **the game stops** on both boundaries: `invalid_in_flight_cursor` | Unsummon |
| 02 | Sudden Setback would put a commander into the library, and its owner puts it into the command zone | 903.9b, 608.2d | **the game never goes on**: "top or bottom" and the command zone are asked in turn, without end. The view stops: `Graph(IncompleteKnowledge)` | Unsummon |
| 03 | Chain of Vapor returns a commander, its owner puts it into the command zone and sacrifices no land | 903.9b, 608.2c | the answer is lost: the commander is in the hand | the same when the owner has no land |
| 04 | Divide by Zero returns a commander, and its owner puts it into the command zone | 903.9b | nobody is asked | Unsummon |
| 05 | Wirewood Symbiote returns a commander as a cost | 903.9b, 118.11 | nobody is asked | Unsummon |
| 06 | A commander returns for the ninjutsu of Moonblade Shinobi | 903.9b, 118.11, 702.49a | nobody is asked | a creature that is no commander |
| 07 | A draws a commander | 903.9b, 121.1 | nobody is asked | Disentomb on a commander |
| 08 | A finds a commander with Demonic Tutor | 903.9b, 701.23a | nobody is asked | Unsummon |
| 09 | Elixir of Immortality shuffles a graveyard with a commander into the library | 903.9b | nobody is asked | Unsummon |
| 10 | Brainstorm puts a commander from the hand on top of the library | 903.9b | nobody is asked | Unsummon |
| 11 | A casts Akroma, Angel of Fury face down from the command zone | 903.8, 702.37a, 708.4 | both boundaries refuse: `unknown_ability` | the same from the hand |
| 12 | A casts Ratchet converted from the command zone | 903.8, 702.162a | both boundaries refuse: `not_in_hand` | the same from the hand |
| 13 | A casts Beorn as the Adventure Till and Tend from the command zone | 903.8, 715.3 | both boundaries refuse: the Adventure is not offered | the same from the hand |
| 14 | B casts Shock with a Mountain while the commander of A lies face down on the battlefield | 601.2h, 708.5 | player view only, stops: `PlayerView autotap`, `InvalidObservation` | a face-down creature that is no commander |
| 15 | Consume Spirit with X = 0 is paid with one black and one red mana | 107.3a, 601.2f, 601.2h | both boundaries refuse: `cannot_pay` | X = 1 with two black and one red mana |
| 16 | Consume Spirit with X = 0 is cast with two black mana and one red mana in the pool | 107.3a, 601.2h | player view only, stops: `InconsistentFact("decision.payment.options")` | two black mana only |

**Please take 1 and 2 first:** an ordinary Commander game ends or hangs. 1 was sent as a note before.

## How wide each fault is

**1 to 10 are one rule (903.9b): "if a commander would be put into its owner's hand or library from anywhere, its owner may put it into the command zone instead".** The question is right when the return is the only or the last thing that an effect does, and nothing was asked before. About 260 cards ask it correctly, for a commander of either player. It fails around that:

| What | How it fails | Seen with |
|---|---|---|
| "you may" before the return | the engine stops (1) | *Angler Drake*, *Brinelin*, *Deputy of Acquittals*, *Guardians of Koilos*, *Hoverguard Sweepers*, *Jeskai Barricade*, *Riddlemaster Sphinx*, *Separatist Voidmage*, *Sun Ce*, *Voidwielder* |
| the same from the graveyard | the engine stops (1) | *Cadaver Imp*, *Dukhara Scavenger*, *Eternal Witness*, *Gravedigger*, *Graveshifter*, *Greenwarden of Murasa*, *Nantuko Tracer*, *Pharika's Mender*, and the God-Eternals (*Bontu*, *Oketra*, *Rhonas*) as commanders that die |
| "you may … if you do" | the engine asks without end, the view stops (2) | *Niambi, Esteemed Speaker* |
| the owner chooses top or bottom | the engine asks without end, the view stops (2) | *Sudden Setback*, *Aether Gust*, *Swat Away* |
| the effect goes on with something that asks or searches | the answer is lost (3) | *Baral's Expertise*, *Calamitous Tide*, *Chain of Vapor*, *Dinrova Horror*, *Press the Enemy*, *Proctor's Gaze*, *Reality Scramble*, *Recoil*, *Turtles in Time*, *Zoyowa's Justice*; from the graveyard *Fates' Reversal*, *Macabre Waltz*, *Skullwinder*, *Unnatural Restoration*, *Emergency Powers*, *Diminishing Returns*, *Psychic Spiral* |
| the same | nobody is asked (4) | *Absorb Identity*, *Anchor to the Aether*, *Divide by Zero*, *Grasping Current*, *Horses of the Bruinen*, *Jace's Ruse*, *Metamorphose*, *Ral's Dispersal*, *Rhythmic Water Vortex*, *Sea God's Revenge*, *String of Disappearances*, *This Is How It Ends*, *Unexplained Disappearance*, *Voyage's End*, *Worlds Within Worlds* |
| a cost | nobody is asked (5, 6) | ninjutsu, *Wirewood Symbiote*, *Fear of Isolation*, *Disappearing Act*, *Penance* |
| from the library to the hand: a draw, a search, "look at the top cards" | nobody is asked (7, 8) | 206 cards |
| a whole graveyard or hand into the library, or all cards of a kind | nobody is asked (9) | *Archangel's Light*, *Elixir of Immortality*, *Inverter of Truth*, *Paradigm Shift*, *Reap the Past*, *Song of Inspiration*, *Soulquake*, *Whirlpool Drake*, *Whirlpool Rider*, *Whirlpool Warrior*, *Winds of Change* |
| a card from the hand on top of the library | nobody is asked (10) | *Brainstorm* |

W43 05 (*Echoing Truth*, *Consuming Tide*, *Terminus*, *Hallowed Burial*) was the first of this family.

**11 to 13. Ways to cast that the command zone does not know.** Every legendary creature of the packs was cast from the hand and from the command zone in 24 ways. Three groups differ: morph and disguise (*Akroma*, *Aveline de Grandpré*, *Arno Dorian*, *Bayek of Siwa*), More Than Meets the Eye (all 8 cards), and the Adventure of a commander (all 16 cards). The ruling for *Akroma* says it in so many words: "you may cast it face down from the command zone by paying {3} plus {2} for each time it has been cast from your command zone". Kicker, X and the back faces of modal double-faced cards are right, and Warp and Suspend are refused rightly ("from your hand").

**14.** The automatic payment of the player who may not look at the card. It is the same for a commander that was manifested (*Soul Summons*). Payment by hand is right, and so are both players while the commander is in the hand or in the library. W61 01 (a companion) and W63 01 (a conjured card) look alike.

**15 and 16.** With X = 0 the engine wants black mana for the {1} of the cost too, also from lands. With X = 1 or more all is right. *Consume Spirit* is the only card of the packs with "spend only black mana on X" and another generic cost; *Crypt Rats* with X = 0 is right.

## What shows nothing new

- **Landed cases in which a legendary creature becomes the commander:** 12,300 games. In 820 the owner was asked and declined, and the game went on as before. What was left over led to the faults above.
- **Which objects can be a target:** 2,860 texts with one target against a table of about 45 objects, 120,000 games. The engine accepts exactly what the text allows.
- **Which creatures can block:** 3,570 creatures (flying, fear, intimidate, skulk, shadow, horsemanship, landwalk, protection, "can't be blocked by"), 48,000 games.
- **Abilities at a forbidden moment** (summoning sickness, only as a sorcery, only during your turn, once each turn): 1,960 tests, all refused for the right reason.
- **Ninjutsu and sneak:** 51 creatures, for an attacker of a player and of a planeswalker, a borrowed attacker, after first strike damage and at the end of combat.
- **Cards that find nothing:** every spell, trigger and ability of the five packs beside empty zones, 193,000 games.
- **Cards that speak of a time**, played in the second main phase, in the own end step and in the upkeep of the other player: 19,000 games.
- **Exact mana for X spells and for activated abilities.**

A script that sacrifices the commander for a spell must write `A payment auto;` itself after the cast; without it the script runner stops with "sacrifice choice does not match the pending payment". The game itself is right.

The cards are in the corpus already, so nothing is promoted by this wave.
