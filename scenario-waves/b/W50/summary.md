# Fiftieth wave of host B (W50)

27 December 2026 (UTC). Base: the preview branch with Landings 35 to 46 (`2565023590d`), kit `B52`.

This wave is no list of cards. Landed cases ran again in a changed form that must not matter (`scripts/scenario-kit/changed.py`): 31,744 of them, and longer random games beside them.

| | |
|---|---|
| Faults found | 11 files in `faults/`, each the smallest case |
| Changed cases | 7,698 with a token copy, 9,783 with a copy of a token copy, 2,667 in which the token copy enters, 11,596 with a replaced draw |
| Random games | 4,600 to the end, nothing new |

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 03 | Demonic Tutor finds a card while an opponent controls Notion Thief | 608.2c | **stops**: `invalid_resolution_effect` | without Notion Thief; Worldly Tutor, Impulse, Rampant Growth beside it. The same fault: Eladamri's Call |
| 04 | Sensei's Divining Top looks at three cards while an opponent controls Notion Thief | 608.2c | **stops**: `unsupported_trigger_effect` | without it. The same fault: Spire Owl, Inkfathom Divers, Gilt-Leaf Seer, Information Dealer |
| 05 | Graf Reaver exploits a creature while its controller has Underrealm Lich | 702.110a | exploit is not asked, as if the player had said no | without it. The same fault: Fell Stinger, Stitched Assistant, Loathsome Curator, Silumgar Scavenger, Colonel Autumn |
| 06 | Solitude exiles a creature of an opponent, who gains life, while they control Notion Thief | 608.2c, 119.3 | wrong result: no life | without it; Swords to Plowshares beside it |
| 07 | Nicol Bolas, the Ravager makes an opponent discard while they control Notion Thief | 701.9b | player view only, stops: `IncompleteKnowledge` | without it. The question also changes its form there: one object, not a list |
| 08 | Reroute changes a target while somebody controls Words of Worship | 115.7a | **stops**: `invalid_resolution_effect` | without it |
| 09 | Words of Worship replaces the draw of Kor, Cause of Vengeance, and Kor still gets +2/+2 | 614.6 | **stops**: `event_apply` | an unused Words of Worship; Notion Thief takes the draw |
| 10 | An opponent draws the cards of The Gitrog, Ravenous Ride with Notion Thief, and then a land may enter | 614.6, 608.2c | player view only, stops: `IncompleteKnowledge` | an unused Words of Worship |
| 11 | An opponent draws the card of Multiple Choice with Notion Thief, and its controller may still choose a player | 614.6, 608.2c | player view only, stops: `IncompleteKnowledge` | an unused Words of Worship. The same fault with an active Words of Worship: Davros, Dalek Creator |
| 01 | A token copy of Convulsing Licid becomes an Aura and stays on the battlefield | 707.2, 704.5m | the token is gone as soon as it is an Aura; nothing dies | the card itself; a Clone. The same fault with all eleven Licids, Lightform and Rageform; tokens of Mythos of Illuna, Rite of Replication and Kiki-Jiki |
| 02 | A token copy of Heightened Awareness enters, and its controller discards their hand | 614.12 | stops: `program_evaluation` | the card; Copy Enchantment, Mirrormade and Estrid's Invocation as a copy of it. Perhaps the same place as number 12 of W46 |

**03 to 08 are one fault, and it comes up in ordinary games.** Nobody draws a card in them. It is enough that a permanent is on the battlefield which could replace a draw: *Notion Thief*, *Hullbreacher*, *Underrealm Lich*, or a *Words of ...* card that nobody uses. It does not matter who controls it. The engine then seems to resolve other spells and abilities on a second path, which does not know every effect: some stop the game, some are left out without a word. *Thought Reflection*, *Alhammarret's Archive*, *Teferi's Ageless Insight*, *Narset, Parter of Veils*, *Laboratory Maniac*, *Obstinate Familiar*, *Pursuit of Knowledge* and dredge (*Golgari Grave-Troll*, *Life from the Loam*) do no harm. A repair of the place is better than one for each card. All landed cases are running now with an unused *Words of Worship* beside them (`--form idle`), so that the list of the effects will be complete; it comes with W51.

**09 to 11 need a draw that is replaced in the middle of a resolution**, and something that the same resolution does or asks after it.

**The token forms are done over all five parts of the landed cards.** Beside 01 and 02 they show only the known faults 3, 5, 10, 11 and 12 of W46. The other differences come from the form: a token that leaves the battlefield is gone, and the script loses its name; the sorcery that makes the token counts for delirium; *Mass Hysteria*, which gives the token haste, is an enchantment.

**Random games (`combat.py`).** Two turns with battles, refused attacks and blocks, and creatures that change their controller: 2,500 games of two players without a difference, and 1,500 games of three players with 11, all of them number 1 or 5 of W47. Three turns with three players: 600 games, 2 differences, number 1 of W47 and number 4 of W46. Games of four turns are running.

**A correction for W47.** *Melek, Reforged Researcher* is right. In my scripts its controller had no instant or sorcery card in the graveyard, so *Melek* was 0/0 and had died. With one such card the discount works in the turn of the opponent too. The table of W47 says so now.
