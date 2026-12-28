# Sixty-ninth wave of host B (W69)

28 December 2026 (UTC). Base: the preview branch with Landings 39 to 50 (`3335f433c7e`), kit `B54`. An attack without new cases.

Two things were done. The landed games were played again with something added: a global card, a cast that is taken back once, or one more automatic payment. And 120 cards with four or more rulings of their own were attacked ruling by ruling. Each reported fault was checked again with other scripts and other cards. One report was wrong (see the end).

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Renegade Silent beside Doubling Season gets two counters and phases out | 614.1a, 616.1, 701.15a | `engine fault: event_apply` | beside Hardened Scales |
| 02 | Thirty-three Forests pay for an X of 33 (Helix Pinnacle) | 601.2g, 601.2h, 602.2b | player view only, stops: `PlayerView autotap has no payment` | 32 Forests and X = 32 |
| 03 | Brad Boimler became tapped, and the player chooses that Doubling Season applies first | 616.1, 614.1a | player view only, stops: `Graph(InvalidAction)` | Hardened Scales and Doubling Season |
| 04 | A merged creature dies, and Haruspex gets one counter | 730.3, 603.2c, 700.4 | the ability triggers twice | the creature is not merged |
| 05 | False Demise enchants a merged creature that dies, and both of its cards return | 730.3c, 730.3, 400.7 | the ability triggers twice | the creature is not merged |
| 06 | Teysa Karlov does not double "whenever you sacrifice an artifact" | 603.2d, 603.2c, 701.21a | it is doubled | without Teysa Karlov |
| 07 | Merieke Ri Berit phases out, and the creature that she took goes back | 702.26f, 611.2b, 702.26b | the creature stays with A | another creature phases out |
| 08 | A takes Divination with Commandeer and leaves the game, and B draws the two cards | 800.4a, 108.4 | the spell is gone, nobody draws | A stays in the game |
| 09 | C lost two life and left the game, and Neheb, the Eternal still adds two red mana | 800.4i, 505.1a | no mana | C stays in the game |
| 10 | Arixmethes, Slumbering Isle enters beside Thunderous Velocipede with a +1/+1 counter | 614.12, 616.1 | no counter | Grizzly Bears |
| 11 | Misdirection moves Giant Growth, and Vesuvan Duplimancy copies the first target | 115.7a, 608.2h | the token copies the new target | the target stays |
| 12 | Madame Masque connives beside Library of Leng, and a nonland card is discarded | 701.50a, 614.1a, 701.9c | `engine fault: invalid_in_flight_cursor` | a land card is discarded |
| 13 | Chandra Ablaze has a card discarded beside Library of Leng | 701.9c, 614.1a | player view only, stops: `Graph(IncompleteKnowledge)` | Merfolk Looter |
| 14 | An Aura chosen for Genesis Wave has nothing to enchant and goes to the graveyard | 303.4g | it stays in the library | a creature is there |
| 15 | Hushbringer does not stop "whenever you sacrifice an artifact" | 603.2, 701.21a | the ability does not trigger | without Hushbringer |
| 16 | Mizzium Meddler can not take the place of one creature in Rivals' Duel when it shares a type with the other, and the duel goes on | 115.7b, 115.7, 608.2b | the target is changed, and the spell does nothing | Meddler takes the place of the other creature |
| 17 | Whispers of the Muse has rebound from Cast Through Time and is cast again | 702.88a, 702.27a, 601.2b | both boundaries stop: `illegal_payment_decision` | Shock |

**Please take 1, 12 and 17 first, because the game stops.** Then 6 and 15, which have one cause and touch many cards, and 4 and 5, which also have one cause.

## How wide each fault is

**1:** only this card. The counter, the goad and the phasing are in one ability. With a Doubling Season of the other player, with *Hardened Scales*, *Branching Evolution* and *Dr. Joseph M'Benga* it is right, and so are *Slip Out the Back* and *Ripples of Potential* with Doubling Season.

**2: every payment that needs 33 or more sources.** Seen with 33 to 100 Forests and with 40 lands of five kinds. Right are 40 lands when only 10 mana are needed, one mana in the pool and 32 Forests, two *Sol Rings* and 29 Forests, and a payment by hand.

**3:** an effect that lasts for the turn, against one of a permanent. The engine asks and is right with each answer. The same question for damage is right (*Goblin Goliath*, *Isengard Unleashed*, *Equal Treatment* with *Furnace of Rath*). *Prairie Dog* gives +1 for the player and is not asked.

**4 and 5: one permanent leaves the battlefield (730.3), but its cards count one by one.** Twice trigger *Blood Artist*, *Haruspex*, *Vindictive Vampire*, *Fecundity*, *Falkenrath Noble*, *Cruel Celebrant*, *Unruly Mob*, *Syr Konrad, the Grim*, the Aura *False Demise*, and the abilities that *Undying Evil*, *Undying Malice*, *Feign Death* and *Supernatural Stamina* give. *Grim Haruspex* and *Harvester of Souls*, which say "nontoken", trigger once. *Athreos, Shroud-Veiled* finds only one of the two cards when the creature dies. *Cloudshift* returns both.

**6 and 15: "whenever you sacrifice" is treated as "whenever a creature dies".** The rulings of *Teysa Karlov*, *Drivnod, Carnage Dominus* and *Hushbringer* say that it is not. *Teysa* and *Drivnod* double it, and so does *Gandalf the White* for an artifact. *Hushbringer* stops it, without any message: *Moonstone Eulogist*, *Blood Aspirant*, *Gixian Infiltrator*, *Havoc Jester*, *Juri, Master of the Revue*, *Korvold, Fae-Cursed King*, *Evendo Brushrazer*, *Fleshtaker* and *Kels, Fight Fixer* do nothing. "Whenever you play a land" is right beside *Yarok*, *Panharmonicon* and *Elesh Norn, Mother of Machines*.

**7: every "for as long as" that looks at its source.** The creature or artifact stays with *Merieke Ri Berit*, *Dragonlord Silumgar*, *Sower of Temptation*, *Mind Flayer*, *Aladdin* and *Infernal Denizen*, also after the source has phased in again.

**8:** also *Aethersnatch*.

**9:** also *Florian, Voldaren Scion*. Both cards have a ruling for it.

**10:** also *Master Biomancer*. The ruling of Arixmethes says that such effects see a creature.

**11 and 16:** only these cards. *Role Reversal* on two lands fails with *Mizzium Meddler* in the same way.

**12:** also *Mechanical Mobster*. **13: every ability that asks what was discarded**, whichever answer the player gives: *Lord Windgrace*, *Silvan Reveler*, *Blast of Genius*. The engine is right: a card that was put on the library unseen is neither red nor a land and has no mana value.

**14:** also *Genesis Ultimatum*, where the card must go to the hand.

**17:** each card with kicker or buyback that gets rebound, also when no mana is there: *Searing Touch*, *Burst Lightning*. Not to cast it is right.

## What the player waits for

An automatic payment is slow for the player view when many lands must pay. CPU time of the test build, engine and view: ten lands and X = 10, 0.02 and 0.44 seconds; 20 lands and X = 20, 0.04 and 0.72; 30 lands and X = 5, 0.19 and 1.1; 60 lands and X = 5, 0.9 and 3.8. With ten lands a payment for one mana costs 0.08 seconds.

## What shows nothing new

- **Landed games beside a global card** (*Torpor Orb*, *Humility*, *Dress Down*, *March of the Machines*, *Ashaya*, *Mycosynth Lattice*, *Leyline of the Guildpact* and others): about 31,000 games of two packs. All stops of the engine and the view were read, and only file 01 and 03 are faults.
- **Every cast and activation of a landed game taken back once and then done:** 6,200 games of one pack. The game goes on in the same way each time.
- **Every card with counters or tokens beside Doubling Season:** 7,900 games of two packs.
- **Changed targets:** the packs that W68 left out, 5,900 spells of five packs together. **The source gone** and **copied abilities:** two and a half packs each. No new fault.
- **The 120 cards:** the games that pass were not kept.
- **Single rules:** cards that an effect turns face up (701.40g), blockers that enter for an attacker that left, *Flash Foliage* with abilities of blocked creatures (509.3c, 509.3d), skipped untap steps (614.10a, 702.26m), empty zones that change places (701.12f), Equipment that phases (702.26i, 702.26j), and type changes of all permanents (613.8, 305.7).

## Known faults in a new form

- **W37 07:** a spell with buyback that also has rebound is exiled, and its owner is not asked (616.1; the ruling of *Cast Through Time* says that the player chooses).
- **W53 05 and W59 03:** *Mercurial Pretender* copies *Gorger Wurm*. **W57 06:** a manifested *Trained Armodon* is turned face up with lands. **W63 02:** *Banishing Stroke* with *Strionic Resonator*.

## Not decided

- *Patient Instructor* (recruit, 701.70a) beside *Library of Leng*: a Hill Giant goes on the library unseen, and the Soldier is created. By 701.9c its characteristics are undefined, so it may not count as "a nonland card". The rules do not name this, so there is no case.

A report about *Sorrow's Path* was withdrawn. A blocker whose attacker has left is still a blocking creature (509.1g), and the engine is right.
