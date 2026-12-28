# Seventieth wave of host B (W70)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B55`. An attack without new cases.

Four things were done. In the landed games a creature was merged with a mutating creature, or the source of an effect phased out. All instants and sorceries were cast for free by a resolving spell, with and without mana left. And the next 120 cards were attacked ruling by ruling. Each reported fault was checked again with other scripts and other cards.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Combat damage puts -1/-1 counters on Lichenthrope instead, and Doubling Season doubles them | 614.1a, 614.6, 609.1 | two counters instead of four | damage of Shock |
| 02 | An activated ability draws two cards from an empty library, and Doubling Season doubles the counters on Ormos | 614.1a, 614.6, 121.2 | `engine fault: event_apply` | a spell draws the cards |
| 03 | A merged Phantasmal Mount dies, and the creature that it carried is sacrificed | 603.7b, 603.7c, 730.3 | `engine fault: event_apply` | the Mount is not merged |
| 04 | A merged creature returns to the hand as the cost of Fear of Isolation | 601.2h, 730.3, 400.7 | player view only, stops: `PlayerView autotap has no payment` | another creature is returned |
| 05 | A merged Kessig Prowler transforms, and its controller pays for Shock | 701.27a, 730.2, 601.2g | player view only, stops: `InvalidObservation` at the payment | the Prowler is not merged |
| 06 | Sram's Expertise lets a player with no mana left cast Cyclonic Rift | 608.2g, 118.9, 118.5 | both boundaries refuse the card | its normal cost could still be paid |
| 07 | Sculpting Steel enters as a copy of Cursed Mirror and then as a copy of Hill Giant | 707.6, 614.12 | `engine fault: invalid_in_flight_choices` | Cursed Mirror itself |
| 08 | Purphoros is a creature only by his own mana symbol, and Thalia does not make him enter tapped | 614.12, 700.5 | he enters tapped | without enough devotion |
| 09 | Oblation shuffles both cards of a merged creature into the library | 730.3, 730.3a, 701.24a | `engine fault: event_apply` | the creature is not merged |
| 10 | Mirrorweave makes a merged creature a copy of Hill Giant, and its controller pays for Shock | 707.2, 730.2a, 601.2g | player view only, stops: `IncompleteKnowledge` at the payment | the Giant becomes a copy |
| 11 | Sram's Expertise lets a player cast the sorcery Clutch of Currents | 608.2g, 118.9, 702.113a | both boundaries refuse the card, with any mana | Cyclonic Rift, with mana left |
| 12 | Totally Lost puts both cards of a merged creature on top of the library, and the owner chooses the order | 730.3a, 401.4 | nobody is asked | the creature is not merged |
| 13 | Majestic Myriarch gains hexproof from each color from Breaker of Creation | 702.11d, 702.11g | it does not, and Murder can target it | hexproof from Taoist Hermit |
| 14 | Ragemonger takes both hybrid symbols from the cost of Carnage Interpreter, one as black and one as red | 107.4e, 601.2b, 601.2f | it takes only one | one black mana more is there |
| 15 | Two Soldier tokens become copies of a Servo token that was made after them, and A pays for Shock | 707.2, 111.10, 601.2g | player view only, stops: `IncompleteKnowledge` at the payment | the Servos become copies of a Soldier |
| 16 | Unbounded Potential is cast for free with its first mode, and its target is chosen | 608.2g, 702.42a, 700.2 | player view only, stops: `Graph(IncompleteKnowledge)` at the target | Evolution Charm |
| 17 | Hill Giant attacks a planeswalker, and B lets it phase out with Clever Concealment | 506.4, 506.4c, 702.26b | `engine fault: event_apply` | the Giant attacks the player |

**Please take 17 first.** The game stops, and *Teferi's Protection* and *Clever Concealment* are played in many decks. Then 6, 11 and 16: each "without paying its mana cost" from the hand, the library or the graveyard meets them. Then the other stops of the engine, 2, 3, 7 and 9.

## How wide each fault is

**17: every planeswalker or battle that is attacked and phases out**, before or after blockers are declared, blocked or not. Right are the attacked planeswalker that returns to the hand, an attacker that phases out, and a planeswalker that phases out while the player is attacked.

**6: a card that can be cast in several ways must be payable, although nothing is paid.** With no mana left the free cast is refused for spells with
- overload (*Cyclonic Rift, Blustersquall, Mizzium Skin, Stirring Address, Eldritch Immunity*),
- kicker (*Jilt, Orim's Thunder, Orim's Chant, Shell Shield, Vampire's Bite, Bold Defense, Highly Illogical, Unstable Footing, Galadriel's Dismissal*),
- cleave (*Winged Portent, Alchemist's Retrieval*), awaken (*Scatter to the Winds, Encircling Fissure*), tiered (*Fire Magic, Thunder Magic*), "you may behold" (*Dispelling Exhale, Piercing Exhale*),
- "flash if you pay {2} more" (*Rout, Breaking Wave, Ghitu Fire, Saproling Symbiosis, Asinine Antics, Oakshade Stalker*).

**11: such a card that is a sorcery is never allowed**, whatever mana is left. It seems that the engine asks whether the card could be cast now in the normal way. Seen with *Sram's Expertise*, *Rishkar's Expertise*, *Electrodominance*, *Muse Vortex* (library) and *Memory Plunder* (graveyard), for *Mizzium Mortars, Damn, Scale Up, Fangs of Kalonia, Ruinous Path, Roil Spout, Rush of Ice, Coastal Discovery, Boiling Earth, Earthen Arms, Ondu Rising, Probe, Primal Growth, Savage Offensive, Vastwood Surge, Reclaim the Wastes, Sadistic Sacrament, Dig Up, Dread Fugue, Inspired Idea* and *Path of Peril*. Sorceries with only one way, also "choose one" sorceries, are right, and so is cascade with *Cyclonic Rift*, *Clutch of Currents* and *Mizzium Mortars*.

**16: a free spell whose modes or ways can have an additional cost, when its target is chosen.** Also *Twisted Reflection, Gravedig, Borrowed Malevolence, Jilt, Vigorous Charge, Orim's Chant, Galadriel's Dismissal, Shell Shield, Vines of Vastwood, Vampire's Bite, Evangelize, Inscription of Insight* and *Inscription of Ruin*. Fifteen plain "choose one" spells are right, and so are *Blink of an Eye*, *Roil Eruption* and *Searing Touch*, which do not ask for a mode.

**1: combat damage and the draw of the draw step** when "instead" puts counters: also *Force Bubble* in combat, and *Ormos, Archive Keeper* and *Pursuit of Knowledge* in the draw step. Right are *Szadek, Lord of Secrets*, *Vigor*, *Phyrexian Hydra*, *Words of Wilding* and *Sekki, Seasons' Guide*.

**2: an activated ability that draws two or more cards**, beside any effect that changes the number of counters: *Ormos* and *Pursuit of Knowledge* with *Tymora's Invoker*, *Font of Fortunes* and *Mystic Archaeologist*. Spells and triggered abilities are right.

**3, and W69 04 in a new place:** a delayed "when that creature dies this turn" triggers once for each card of a merged creature. *Otherworldly Outburst*, *Reincarnation*, *Adarkar Valkyrie* and *End-Blaze Epiphany* do it twice, and persist (*Aerie Ouphes*, *Glen Elendra Archmage*) asks for an order of two triggers.

**4:** also ninjutsu, when a merged attacker returns. **5:** also *Eirdu, Carrier of Dawn*, *Vincent Valentine*, *Smoldering Werewolf* and *Voldaren Pariah*. A payment by hand is right. **10:** also *The Ever-Changing 'Dane*, *Gogo, Mysterious Mime* and *Lavabrink Venturer*.

**7:** also *Clever Impersonator* and *Phyrexian Metamorph*. The cause may be that of W53 10 and W54 06 and 08.

**8:** also *Authority of the Consuls* and *Blind Obedience*, *Karametra, God of Harvests* and *Xenagos, God of Revels* with *False Floor*, and the counters of *Master Biomancer*. The rulings of the Gods say that their own symbols do not count for this.

**9:** also *Bant Charm* and *Etrata, the Silencer*. Right are the top of the library, exile, the hand, *Cloudshift*, *Oblivion Ring* and *Rest in Peace*.

**12:** also *Griptide*. No case in the corpus has this question for a merged creature yet, so the form of the answer in the script is a proposal, taken from *Plow Under*. Only the question itself is what the rule asks for.

**13:** also *Odric, Lunarch Marshal*, *Bleeding Effect* and *Rayami, First of the Fallen*. Each card has a ruling that says so.

**14: each effect that takes colored mana from a cost with two or more equal hybrid symbols.** *Morophon, the Boundless* takes one {W/U} of *Barrenton Cragtreads*, and its ruling names exactly such a cost. Symbols like {2/U}, and Phyrexian mana, are right.

**15: a token that becomes a copy of a token made after it.** Also *Brudiclad, Telchor Engineer* when the new Myr is chosen, which is the usual choice, and a *Raise the Alarm* token that becomes a copy of a later *Cackling Counterpart* token. A payment by hand is right.

## What shows nothing new

- **Merged creatures in the landed games of one pack:** 11,200 games, half of them with the second card on top. All stops were read. They are files 03, 04, 05, 09 and 10.
- **The source of an effect phases out in a landed game, and a round goes on:** so far 1,400 games. The only stop is file 17.
- **Every instant and sorcery cast for free from the hand:** 15,200 in three packs, on the engine; two packs also in the player view.
- **Landed games beside a global card:** two and a half more packs, about 50,000 games. All stops were read, and nothing is new.
- **Every card with counters or tokens beside Doubling Season:** the other three packs.
- **Reducers and special mana:** {2/U} beside *Goblin Electromancer* and *Jace's Sanctum*, and {B/P} beside *Ragemonger*.

## Known faults in a new form

- **W69 09** (a player who lost life has left the game): *Ludevic, Necro-Alchemist* does not let the player draw, and *Rakdos, Lord of Riots* does not reduce a cost. Both cards have a ruling for it.
- **W57 06** (a manifested or cloaked creature is turned face up): it fails with any number of untapped lands, not only with the exact number, and also with *Vannifar, Evolved Enigma*. Mana in the pool works.
- **W59 03:** *Cursed Mirror* copies *Gorger Wurm*. **W62 04:** two *Ghosts of the Innocent* in combat, when a creature with trample is blocked.

## Not decided

- *Immortal Coil* beside *Platinum Angel* with an empty graveyard: it may be an endless loop and a draw (104.4b). There is no case.
- *As Foretold* lets a player declare X = 2 for *Mind Spring* and then draws nothing. X must be 0 (107.3b), so the declaration should be refused. The result is right.
