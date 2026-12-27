# Thirty-fourth wave of host B (W34)

27 December 2026 (UTC). Base: the preview branch with Landings 24 to 33 (`cdc3e63f953`), kit `B40`, tasks `B1139` to `B1160`.

This wave is no list of new cards. It is an attack on the 218 cards of W30 and W31: rulings, copies, a permanent that changes its controller, two replacement effects at once, objects that left, three players, a concession in the middle of a question.

| | |
|---|---|
| Faults found | 27, each with its smallest case in `faults/` |
| Cases that pass and show something new | 343, on 194 cards (`more-cases.txt`) |
| Reader | 348 of about 352 first answers agree |
| Read by the orchestrator | every case |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | A permanent taken with an Aura gives its bonus to the creatures of its new controller | 613.1b, 109.5 | wrong result | Act of Treason, Donate, Vedalken Shackles; triggered abilities; replacement effects |
| 02 | The Adventure of a card that may be played from exile is cast | 715.3, 715.3a | stops: `did not offer the declared mode choice` | the creature from exile; the Adventure from the hand; a split card from exile |
| 03 | A half with a target of a split card is cast while an ability resolves | 709.3, 601.2c | stops: `target_context_changed` | a half without a target (Alive // Well); Murder; the same half from the hand |
| 04 | A card with an Adventure is chosen among the exiled cards and cast as its Adventure | 715.3 | player view only, stops: `InconsistentFact` | the native boundary; the same with The Infamous Cruelclaw on both boundaries |
| 05 | A face-down instant card that is exiled does not return to the battlefield | 304.4, 400.4a | wrong result | a face-down creature card or land card, which returns face up |
| 06 | A permission to target a creature with hexproof reaches hexproof from each color | 702.11e, 702.11g | stops: `illegal_target_decision` | hexproof from black (Garruk's Harbinger); hexproof from red that Skrelv gives |
| 07 | The card that Wizard's Spellbook exiled is copied on a 20 although the Spellbook has left | 608.2h, 607.2a | stops: `no pending object choice` | a 20 with the Spellbook on the battlefield; a low roll without it |
| 08 | A milled card that goes to exile is not returned from the graveyard | 614.6, 701.17c | wrong result | the same without Rest in Peace |
| 09 | A new controller has not yet done what a permanent lets do once each turn | 603.2h | stops: `no pending object choice` | the same when A declined the first time |
| 10 | A new attacker attacks the player who is left when the other one concedes at the question | 508.4, 800.4a | wrong result | a concession before the trigger resolves; no concession and the answer C |
| 11 | An effect attaches an Equipment creature with reconfigure | 301.5c, 702.151b | wrong result | a plain Equipment; the Battery with its own reconfigure ability; the Battery that is attached already |
| 12 | Under Humility a creature that would enter tapped enters untapped | 614.12, 613.1f | wrong result | triggered abilities; the abilities of the creature after it has entered. The same fault: counters (District Mascot, Arcbound Worker), a copy (Clone) |
| 13 | An ability whose only target opponent has left the game does not resolve | 608.2b, 800.4a | wrong result | "target player" (Stone of Erech, Morsel Theft, Needlebite Trap). The same fault: Palantir of Orthanc, Keeper of the Light, the spell Great Intelligence's Plan |
| 14 | A player who is asked by an ability of another player may concede | 104.3a | stops: `decision_pending` | two players; a concession of the third player |
| 15 | The controller of an ability concedes while another player is asked, and the others go on | 104.3a, 800.4a | player view only, stops: `IncompleteKnowledge` | the native boundary |
| 16 | A player who is no target concedes while the controller is asked whether to exchange | 104.3a | stops: `decision_pending` | a concession before the question; a concession while a payment or a card is asked |
| 17 | A third player concedes while the chosen opponent chooses a card, and the ability goes on | 104.3a, 800.4g | stops: `invalid_in_flight_choices` | the same without the concession; a concession after the choice |
| 18 | A creature that a player chose is destroyed although that player concedes while the next one chooses | 800.4a, 104.3a | stops: `invalid_in_flight_choices` | the same when the player who concedes owns no creature |
| 19 | A player refuses to pay a price of zero and the spell is countered | 118.12, 608.2d | stops: `invalid_resolution_effect` | paying the zero; Spectral Denial with X = 0, declined |
| 20 | A copy of a spell that was kicked by sacrificing two lands is kicked too | 707.10, 702.33d | player view only, stops: `IncompleteKnowledge` | the native boundary; the copy of an unkicked Magma Burst, of Fling, and of a Rite of Replication kicked with mana |
| 21 | With adamant and the first target gone the other card still returns to the hand | 608.2b | wrong result | the second target gone; the same without adamant |
| 22 | One target that lost its color does not stop the return of the other one | 608.2b, 115.1 | wrong result | a target that leaves the graveyard. The same fault: Rogues' Gallery |
| 23 | The caster goes on with the third player when a player concedes whose permanents are the question | 800.4a, 104.3a | stops: `invalid_in_flight_choices` | a concession before the cast; a concession of a player who is asked about their own permanents. The same fault: Mythos of Snapdax with {B}{R}, Grenzo's Rebuttal |
| 24 | A player who has left the game is not asked to choose | 800.4a, 800.4g | wrong result | a concession before the spell resolves; a concession of the player who is asked; Stick Together. The same fault: Diminishing Returns |
| 25 | A player who targets themself with a spell of life gain under Rain of Gore loses that much life | 614.1a | wrong result | "you gain", "its controller gains" (Swords to Plowshares), a Soul Warden trigger, an exchange of life totals |
| 26 | A copy of a spell that was cast by discarding a card keeps its choices | 707.10 | player view only, stops: `IncompleteKnowledge` | the native boundary; no discard (X = 0); a random discard; a sacrificed creature. The same fault: Raven's Crime with retrace |
| 27 | The player who would gain life applies Rain of Gore before Rhox Faithmender | 616.1 | stops: `no pending object choice` | the question for two effects that change damage (Equal Treatment and Furnace of Rath) |

**Probably one cause:** 14 and 16 (who may concede while a question is open); 17, 18 and 23 (choices in flight that are not cleaned when a player leaves). 20 and 26 (a copy still names the card or the lands that paid its cost).

The cards are in the corpus already, so nothing is promoted by this wave.
