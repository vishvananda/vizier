# Thirty-second wave of host B (W32)

27 December 2026 (UTC). Base: the preview branch with Landings 24 to 33 (`cdc3e63f953`), kit `B39`, tasks `R033` to `R042`.

| | |
|---|---|
| Cards | 114 accepted, 3 parked, of 117 |
| Where they come from | parked cards whose failing case passes on the preview: 100 of host B, 17 of host A |
| Cases | 1051 new ones, all pass on both boundaries |
| Reader | 1,050 of 1,055 first answers agree with the facts. Of the five others, four are about the order of two replacement effects, for which the rules have no number (Archelos, The Wandering Minstrel), and one was a slip of the reader (Crucible of the Spirit Dragon) |
| Read by the orchestrator | 20 random cards (seed 32): 20 right, 0 wrong, 0 empty. Also every case of the cards that it decided |
| Logged changes of facts after a run | 26, each with its rule |
| Cards decided by the orchestrator | 12, each with a written reason |

**The wave needs the repairs up to Landing 33.** The cards were parked for faults, and each one was tried on the preview as a whole, not on a single landing.

**Seventeen cards are on the parked list of host A**, not on the one of host B: Tony Stark // The Invincible Iron Man, Torment of Scarabs, Brawn, Disrupting Shoal, Wizened Snitches, Abomination, Special Move, Terrific Team-Up, Sickening Shoal, Nourishing Shoal, Drivnod, Vigean Hydropon, Gwen Stacy // Ghost-Spider, Twist Reality, Scourge of Nel Toth and Pattern of Rebirth are accepted here. Field of Dreams is parked again. That list is not changed here.

**No case uses a parked card as a helper.**

**Parked.**

| Card | What goes wrong | Kind |
|---|---|---|
| Dragon Broodmother | the first fault is repaired: a token can devour other creatures. New: when it devours the Broodmother herself, which the ruling allows, the engine stops with `event_apply` | engine, both |
| Simian Sling | the first fault is repaired. New: the ability that unattaches is legal while the Sling is not attached. By 702.151a it can be activated only while the permanent is attached to a creature. This concerns every card with Reconfigure | engine, both |
| Field of Dreams | the refused export is repaired, but no fact shows a revealed card, so no case can fail without the text | harness, both |

**Wizened Snitches** is accepted for Flying. Its second ability, the revealed top card, has no fact either.

**What the blind readers found.** They objected to these cards, which had passed on both boundaries and the check of the tool. All have new cases now, and were read again:

- *Garruk, Savage Herald*: the creature that deals the damage must be a creature. *Demilich*: a creature spell before it, and a fourth card in the graveyard of the opponent. *Furious Forebear*: the trigger is paid for now, so it is seen that a Forebear that dies too gives nothing.
- *Intervention Pact*: the first damage comes from a source that was not chosen. *Jennifer Walters*: a spell of her controller in the own turn, and one of the opponent in the turn of the opponent.
- *Solphim*: damage from a source of the opponent. *Soul Partition*: two refused cases had the only red source open for the wrong payment.
- *The Fantastic Four*: a spell with no 4 on it. *Tayam*: a counter on an artifact that is no creature. *Syrix*: a second Syrix, and two Phoenixes that die at the same time.
- *Gwen Stacy*: the exiled card in a later turn. *The Wandering Minstrel*: the combat of the opponent. *Drivnod*: an artifact that is destroyed, and a creature that returns to the hand.
- *Quandrix Command*: a player who is targeted with no card still shuffles. *Magmakin Artillerist*: a discard that is no cycling.
- *Tony Stark // The Invincible Iron Man*: an artifact card in the graveyard. *Special Move* and *Terrific Team-Up*: an own artifact as the creature. *Pattern of Rebirth*: a creature that returns to the hand.

The orchestrator closed more gaps after its own checks:

- *Kotis, Sibsig Champion*: two refused casts name the exiled cards now, so the refusal has one reason.
- *Kambal, Profiteering Mayor*: no fact names which of two copies is which.
- Four legal cases that were written twice are gone.

67 cards are on the parked list of host B now, in 47 files.
