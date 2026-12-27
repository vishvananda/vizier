# Fifty-fifth wave of host B (W55)

27 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B53`. A wave of comparisons without writers and readers.

This wave puts two things together that each work alone: two replacement effects on the same event, two permanents that enter at the same moment and each ask something, a permanent that changes how others enter and an object that enters with it.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Cursed Courtier with its Role dies, and A casts another Shock in the same turn | 704.5m, 111.7 | player view only, stops: `IncompleteKnowledge` at the payment | the first Shock kills Grizzly Bears instead |
| 02 | Twilight's Call returns Gluttonous Slime and Plague Engineer; A names a type, and the Slime devours Grizzly Bears | 614.12a, 614.13, 702.82a | every answer is refused (`illegal_object_decision`); player view stops: `IncompleteKnowledge` | the Slime with Hill Giant |
| 03 | Living Death returns Kilnmouth Dragon, and A reveals a Dragon card | 702.38a, 614.12a, 608.2c | the same as 02 | Twilight's Call returns the Dragon |
| 04 | Twilight's Call returns two Kilnmouth Dragons, and one Dragon card is revealed for both | 702.38a, 614.12a | player view only, stops: `InconsistentFact` | one Dragon and Hill Giant |
| 05 | Twilight's Call returns Dauntless Bodyguard, which chooses a creature, and Primal Clay, which becomes a 3/3 | 614.12a | player view only, stops: `IncompleteKnowledge` | the Bodyguard alone |
| 06 | With two Sulfuric Vortexes A would gain 1 life, applies one of them, and gains no life | 616.1, 614.1a | stops: `invalid_in_flight_choices` | one Sulfuric Vortex |
| 07 | Sutured Ghoul cannot exile Grizzly Bears that Twilight's Call returns at the same time | 614.13a | stops: `zone_change`; the Bears are offered | the Ghoul exiles nothing |

**01 comes up in an ordinary game** and was sent as a note on the same day.

## How wide each fault is

**1. A creature with a Role leaves.** For the rest of the turn no player can pay for a spell in the view of a player, also not with mana that is already in the pool. The next turn is right again. An ability without a mana cost works, and so does a Role that destroys itself or is replaced by a newer one. It fails with *Cursed Courtier*, *Unassuming Sage*, *Faunsbane Troll*, *Gylwain, Casting Director*, *Royal Treatment*, *Eriette's Whisper*, *Cut In*, *Twisted Fealty* and *Shatter the Oath*, and with destruction, bounce and exile (*Royal Treatment* only when the creature dies). It is right with *Asinine Antics*, *Gadwick's First Duel*, *Syr Armont*, *Merry Bards*, *Ellivere of the Wild Court*, *Charmed Clothier*, *Spiteful Hexmage*, *Lord Skitter's Blessing* and *Redtooth Genealogist*.

**2 and 3. A choice of objects that is not the first step.** This is the family of W38 05, which is still open, and it is much wider than that file. It takes a creature that asks for objects as it enters: devour, amplify, "sacrifice any number of", "exile any number of cards from your graveyard". Thirty-six creatures of the pool ask in this way. All of them work with *Twilight's Call* if nothing else asks, and two of them together work, too. Then:

| Way | Cards of 36 that no answer fits |
|---|---|
| *Living Death* (the graveyards are exiled first) | 36 |
| *Twilight's Call* with *Plague Engineer* | 36 |
| *Displace* (exile, then return) | 27; the other nine are not asked there, most of them because they are 0/0 creatures that die before the spell |

*Rescuer Sphinx* asks with a number and is not one of the 36. It stops the view of a player beside another question in the same way. *Arsenal Thresher* and *Dragon's Disciple* ask yes or no first; I did not follow them to the end.

**4 and 5. Two questions at once in the view of a player.** The native boundary is right. 4 also stops with *Kilnmouth Dragon* beside *Bloodspore Thrinax*, which has devour; two creatures with devour are right. 5 stops with *Dauntless Bodyguard* and each other creature that asks after it: a second Bodyguard, *Serra's Emissary*, *Phenomenon Investigators*, *Lavabrink Venturer*, *Nameless Race*, *Shapeshifter*, *Fanatic of Xenagos*. If the other question comes first, the view is right; the order follows the names of the variables in the script.

**6. "Gains no life" or "loses that much life instead" twice.** The engine asks for the order, and the answer stops it. Of the 16 pairs that ask, 13 stop in both orders: *Sulfuric Vortex*, *Rain of Gore*, *Plague Drone* and *Tainted Remedy* with each other. *Lich* applied first is right, and the other card before *Lich* stops. One of them beside *Alhammarret's Archive* is right.

**7.** *Mimeoplasm, Revered One* and *Living Lore* refuse a card that enters at the same time, as they must. Two Slimes cannot devour the same creature: the second choice is refused, as it must be.

A *Clone*, *Phantasmal Image* or *Callidus Assassin* that enters together with a creature that devours the copied creature stops with `event_apply`. That belongs to W54 10 (*Vesuva*): the copied object is gone.

## What shows nothing new

- Two replacement effects on one event: about 22,000 games with a draw, a life gain, a life loss, a token, a counter, a discard, a mill, a spell, a death and a land. Where the engine asks for the order, both orders were played; each gives the effect of the card that is named first (122 pairs with a death, 84 with a counter, and the draws). Open from older waves: a token never asks (W37 13), *Rain of Gore* beside *Rhox Faithmender* takes no answer (W34 27), and *Cleric Class* never asks (W41 04). W34 25 and W42 09 pass now.
- 26 artifacts and enchantments and 25 lands that ask something as they enter, all pairs with *Open the Vaults* and *Splendid Reclamation*: right.
- Permanents that change how others enter, alone, already there, and together with the other object. A replacement effect ("enter tapped", "with a counter", *Containment Priest*, *Grafdigger's Cage*) leaves an object alone that enters at the same time; triggers, *Hushbringer*, *Doorkeeper Thrull* and *Elesh Norn, Mother of Machines* see it. All right.
- 742 permanents whose text speaks of a condition or a number as something enters ("tapped unless you control an Island", "a counter for each creature"), returned alone and with other cards by *Eerie Ultimatum*. None of them sees the permanents that enter with it, as the rulings for *Mystic Sanctuary* and *Avatar of the Resolute* say. Cards in the graveyard are still there when they are counted.
- *Overwhelming Splendor*, *Humility* and *Dress Down* in the second and third pack, as far as they are finished: all differences come from the text of the card or from the layers. The random battles that I announced for this wave are part of `combat.py` and ended in W50.

## New tool

`together.py` plays all pairs of creatures, artifacts or lands that ask something and enter at the same moment. It shows the whole family of 2 to 5 and is useful after a repair.

The cards are in the corpus already, so nothing is promoted by this wave.
