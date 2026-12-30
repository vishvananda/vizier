# Hundred and fourth wave of host B (W104)

30 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Six surveys without new cases. This is the last wave before a pause.

Three surveys finished the 540 landed cards with the longest texts, played one by one. One played the questions that are asked as a permanent enters by the ways to enter that W103 left out. One followed what a spell carries with it when it becomes a permanent. One put every card that changes a price beside every form of a cast.

Each reported fault was checked again with other scripts. "Own" marks these games; the other widths come from the surveys.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| File | What must happen | Rules | Engine | Right |
|---|---|---|---|---|
| 01 | Court of Vantress creates a copy of Coldsteel Heart for the monarch, who chooses red for it | 614.12a, 707.5 | the question comes, and every answer is refused; the player view stops (`IncompleteKnowledge`) | a copy of Sol Ring |
| 02 | Hot Pursuit is returned to the hand before its ability resolves, so Craw Wurm is not goaded and may stay at home | 611.2b, 701.15b | Craw Wurm must attack | Hot Pursuit is returned after its ability resolved |
| 03 | Clone copies Quicksilver Gargantuan and through it Adaptive Automaton, and A chooses Zombie | 614.12a, 707.5 | only the player view: it stops at the second question (`IncompleteKnowledge`) | Runeclaw Bear through the Gargantuan |
| 04 | Spider-Verse gives the copy of Hill Giant haste, Clone copies the token without the haste and cannot attack | 707.2, 702.10b | the Clone has haste and attacks | the token itself attacks |
| 05 | Rootborn Defenses populates a token of Adaptive Automaton, and A chooses Goblin for the new one | 701.36a, 707.5, 614.12a | the game stops: `unsupported_spell_program` | a token of Runeclaw Bear |
| 06 | Flickerform exiles Rakdos Cackler, returns it at the end step, and A lets it enter with a counter | 603.7, 702.98a, 614.12a | nobody is asked, and both cards stay in exile | Runeclaw Bear returns |
| 07 | Call of the Wild puts Gluttonous Slime onto the battlefield, and it devours Memnite | 702.82a, 614.12a | nobody is asked, and the Slime has no counter | the Slime is cast |
| 08 | A plays a land with Wear and Tear in hand while Fallaji Wayfarer gives multicolored spells convoke | 702.51a, 702.102a, 305.1 | the process of the engine ends (`stale payable mana abilities memo`, `memo.rs:889`) | Fire and Ice in hand |
| 09 | Heartless Act costs only one black mana because its target is Spellwild Ouphe | 601.2b, 601.2c, 601.2f | refused: the mode is not offered | Ultimate Price, which has no modes |
| 10 | Wretched Gryff is cast for its emerge cost, and Defiler of Dreams lets A pay 2 life for the blue mana | 702.119a, 118.9d, 601.2f | refused: `cannot_pay` | the same cast with blue mana and without the Defiler |
| 11 | Petty Revenge has a black mana symbol, so Drought asks for a Swamp, and A has none | 601.2f, 720.3b | the spell is cast without a Swamp | Pain, with a Swamp that is sacrificed |

**Order.** 10 of W101, 16 of W100, 04 and 07 of W102 stay first. **Then one group: 01, 03, 05, 06 and 07 with 01, 02, 03 and 08 of W103**, and the older W58 04 to 10, W59 04, W59 05, W74 01, W88 15, W95 05 and W96 22. In all of them a permanent asks something as it enters, and another card put or copied it. Each path of the engine has its own gap; one common path for these questions would repair most of them. **04 with 09 of W103:** both have one cause, see below. **08:** the check of remembered values finds a stale one and stops the process. A build without that check goes on with the stale value, so the offers of mana may be wrong. 09, 10 with 06 of W103, 11. Then 02.

## The width of the faults

- **01:** *Pithing Needle* and *Adaptive Automaton*, and *The Master, Gallifrey's End* with *Adaptive Automaton* (own). In a survey also *Sculpting Steel, Copy Enchantment, Phyrexian Revoker* and *Phyrexian Metamorph*. Right: *Ornithopter* with *The Master, Gallifrey's End* (own); *Myrkul, Lord of Bones, Dollhouse of Horrors* and *Kiki-Jiki, Mirror Breaker*.
- **02:** *The War Games* (own). No other landed card has this text. The ruling of *Hot Pursuit* says that the creature "won't become goaded at all".
- **03:** *Voice of All* through *Quicksilver Gargantuan* and through *Visage Bandit* (own). The native boundary is right. Right: *Clone* copies *Voice of All* itself (own).
- **04:** *Cackling Counterpart* of the token, and *Mizzix, Replica Rider*: the second token also has the ability "sacrifice this permanent" (own). In a survey also *Nalfeshnee*. The rulings of *Hate Mirage, Flameshadow Conjuring* and *Mordor on the March* say of the same wording that a copy does not have the haste. Right: *Clone* of the original card, and of a creature with the haste of *Generator Servant* (own).
- **The cause of 04 and of 09 of W103:** the haste and the ability seem to be kept in the copiable values. So a copy of the token has them, and a copy that becomes something else loses them. 09 of W103 is wider for the same reason: *Sculpting Steel* and *Clone* with *Mizzix, Replica Rider* are not sacrificed, and a copy of a face-down *Willbender* has no haste (own).
- **05:** *Voice of All* and *Zhur-Taa Goblin*, and *Trostani, Selesnya's Voice* and *Sundering Growth* (own). In a survey also *Eyes in the Skies, Coursers' Accord* and *Druid's Deliverance*, with *Meddling Mage, Primal Clay, True-Name Nemesis, Boot Nipper* and others. A populated *Gluttonous Slime* is not asked what it devours (own). The ruling of *Rootborn Defenses* says that such abilities "will also work". Right: *Second Harvest* and *Parallel Lives*.
- **06:** *Adaptive Automaton* and *Voice of All* (own). In a survey also *Zhur-Taa Goblin, Bloodline Pretender, Voidstone Gargoyle* and *Clone*. Right: *Golgari Grave-Troll*.
- **07:** *Living Lore* with *Call of the Wild*, which then dies as 0/0, and *Zoologist* with *Gluttonous Slime* (own). In a survey also *Bloodspore Thrinax* and *Preyseizer Dragon*. Right: *Call of the Wild* with *Adaptive Automaton* asks (own).
- **08:** *Turn // Burn, Toil // Trouble* and *Armed // Dangerous* with the published card pack, on both boundaries (own). It depends on the pack: in a small one the same case passes. In a survey also *Far // Away*, and when A only passes. Right: *Fire // Ice* and *Breaking // Entering* (own), and a split card in the graveyard; *Inspiring Statuary* instead of *Fallaji Wayfarer*.
- **09:** *Abrade* (own). In a survey also *Collective Brutality, Prismari Command, Kolaghan's Command* and *Cryptic Command*, and the own *Elderwood Scion* as the reducer. With the full mana the spell is accepted, and only the reduced cost is paid. So only the offer of the modes reads the full cost.
- **10:** in a survey also *It of the Horrid Swarm* with *Defiler of Vigor*. Right: evoke with the Defiler (*Mulldrifter*, own), dash, blitz, impending, warp, bestow and mutate.
- **11:** in a survey also *Allure of Power, Gentleman's Rise, Death* and *Ribbons*, whose first face is not black. The other way round *Suffering* and *Trouble* ask for a Swamp although only their first half is black. Right: *Pain* without a Swamp is refused (own), and the back face of a modal card.

## Known faults that are wider

- **W88 11** (a spell with tiered or spree and a target, cast while an ability resolves, is refused): also *Isochron Scepter, Shiko, Paragon of the Way, Deluxe Dragster* and *Vault 112: Sadistic Simulation*, with *Thunder Magic, Ice Magic, Restoration Magic* and *Explosive Derailment*. From a survey.
- **W76 04 and W70 07** (a copy of a copier): also *Dominion Saboteur, The Fourteenth Doctor, Spark Double* and *Undercover Operative*, copied by *Clone, Stunt Double* or *Phyrexian Metamorph*. From a survey.
- **W83 03** (a split card has only the first half's color): also *Jared Carthalion, Reborn Hope, Vivid Revival, Shatter Assumptions* and *Invasion of Ravnica*. From surveys.
- **W53 05 and W59 03** (devour stops the view of the opponent): also ninjutsu given by *Satoru Umezawa* with *Preyseizer Dragon*. **08 of W103:** also *Reenact the Crime* and *Reflections of Littjara*. **03 of W103:** also *Kinscaer Sentry, Lord of the Void* and *Braids, Conjurer Adept*. From a survey.
- **W97 13:** also *Ascent of the Worthy*. **W67 01:** also *Daxos of Meletis, Light Up the Stage* and *Durnan of the Yawning Portal*. From a survey.
- **W72 17** (a card that is cheaper for itself pays its full cost from the command zone): also *Ghalta, Primal Hunger, Urza, Chief Artificer, Cyan, Vengeful Samurai, Diamond Weapon* and *The Lord of the Eagles*. **W71 20:** also tiered spells with *Omniscience* or *As Foretold*, on the player view. **W75 06:** also *Teval, Arbiter of Virtue* and *Eirdu, Carrier of Dawn*. From a survey.

## What was right

- **The longest texts:** the last 258 of 540 cards; 01, 02 and 03.
- **Questions as a permanent enters, the other ways:** 1,775 pairs, 1,489 right on both boundaries, 163 without a result. All 316 pairs with face-down permanents are right.
- **What a spell carries with it:** about 580 pairs; only 04 and 09 of W103, and W67 14 to 16.
- **What changes a price:** about 15,000 cells of a tax, a reduction or an extra price and a form of the cast. In almost every cell the exact mana had to work and one mana less had to be refused, on both boundaries. 74 taxes and reductions with 100 forms, two changes at once, and the commander tax are right; only 08 to 11 and known faults.

## Not decided

- **Season of the Burrow:** two modes exile the same permanent, and its controller draws two cards. The second instruction finds the controller by last known information (608.2h), so this seems right.
