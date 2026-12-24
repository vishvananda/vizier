# Ninth wave of host A (W09)

23 December 2026. Base `9021ca1320`, kit `K09`, tasks `A371` to `A430`. All finished checks were carried over to the kit `K10`.

| | |
|---|---|
| Cards | 720: 710 accepted, 10 parked, all for the engine |
| Cases | 1,396, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 1,397 of 1,404 first answers agree. Five differences are errors of the reader (Mogg Cannon, Shapesharer, RMS Titanic, Sigarda, Burning Palm Efreet), one is a random discard (Meteor Storm), one is a land that need not be tapped (Sizzling Changeling) |
| Audit by the lead | 30 accepted cards, chosen at random, and 5 cards of W08 of host B, its newest wave. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 38 cards, most of them because a fact was removed or changed after a run. Each one was derived again by hand |

**Parked for the engine, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- **An extra question** (608.2c): *Vivien's Grizzly*, *N'Yami-Class Mother Ship*. "Look at the top card. If it's a creature card, you may ...": the engine offers the choice also for a card of
  another kind. This is the group of W08 (*Risen Reef*, *Traveling Botanist*, *Archghoul of Thraben*).
- *Nyxborn Hydra* (702.103b, 107.3), player view only: a cast with bestow and X stops the program with "stale payable variable range memo: remembered 0 to 4, derived 0 to 3" (`memo.rs:631`).
  The remembered range is the one of the creature cost {X}{G}, the derived range is the one of the bestow cost {X}{G}{G}.
- *Fanged Flames* (614.1a, 700.4, 704.5i): "if that creature or planeswalker would die this turn, exile it instead" does not exile a planeswalker whose loyalty goes to 0. A creature is exiled. *Obliterating
  Bolt* and *Flame-Blessed Bolt* have the same text and are accepted: in their cases the planeswalker survives.
- *Sowing Mycospawn* (603.4): "When you cast this spell, if it was kicked, exile target land" goes on the stack also without kicker and asks for a target. Only the resolution looks at the condition.
- *Jushi Apprentice // Tomoya the Revealer* (710.2): after the flip during the resolution of its own ability the permanent has the name of Tomoya, but it still has the ability of Jushi.
- *Ayesha Tanaka* (118.12a): "Counter target activated ability from an artifact source unless its controller pays {W}" stops with `ENGINE FAULT`, paid or not.
- *Tidings of War* (608.2c, 701.47a): "Amass Goblins 1. If this spell was cast from a graveyard, amass Goblins 3 instead" stops with `ENGINE FAULT` at the first cast.
- *Dismantling Wave* (601.2c): "for each opponent, destroy up to one target ... that player controls" cannot be cast. Known from W05 of host B.
- *Composer of Spring* (608.2c), player view only: the choice of the land from the hand in the "otherwise" part stops with `Graph(IncompleteKnowledge)`; with six enchantments it works.

**Found beside the cards.** With four or more any-color lands a spell that can be paid cannot be cast: *Craw Wurm* with four *Mana Confluence* and two *Wastes* is refused with `cannot_pay`, and the
player view does not offer the cast. With two *Mana Confluence* and four *Wastes* only the automatic payment of the player view fails (`nodes=4096, truncated=true`). *The Seedcore* and *Glistening Sphere*
showed it; their cases use fewer sources or pay by hand.

**Extended after the first reading.** These cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader predicted it: Lesser Werewolf, Mirage Mirror,
Scepter of Empires, Power Plant Worker, Skarrg Guildmage, Spotcycle Scouter, Game Plan, Tovolar's Huntmaster, Ill-Tempered Loner, Avabruck Caretaker, Graveyard Trespasser, Pipsqueak, Skybind, Sizzling
Changeling, Warg Rider, Archfiend of Ifnir, Aggravated Assault, Dromoka Captain, Eidolon of Astral Winds, Malamet Veteran. *Spellweaver Duo* and *Bloodborn Scoundrels* were parked first, because the writer did
not know the script form of assist.

**Known gaps in accepted cards**

- A helper card does not compile or is not in the kit: *Agency Coroner* (a suspected creature), *Volcanic Spite* (a battle).
- No removal control is possible: *Defibrillating Current* (a hybrid cost with generic mana), *Ghostfire* ("Ghostfire is colorless").
- One limit is not shown: *Harvesttide Sentry* (a creature with power 3 may block), *Moonsnare Prototype* (only the top of the library), *New Prahv Guildmage* (detain only for blocks), *Oteclan Landmark*
  (scry 2), *Weatherlight* (legendary card, Saga), *Swarm Surge* (first strike for the opponent), *Edge of Autumn* (a nonbasic land), *Chandra's Outrage* (its controller is always the opponent).
- A declined choice is not shown: *Willow Priestess*, *Beastrider Vanguard*, *Electrodominance*.
- A target without a refused case: *Frontier Guide*, *Ballista Squad*, *Silent Assassin*, *Wellgabber Apothecary*, *Bearer of Memory*, *Escape Routes*, *Aegis Automaton*, *Captivating Crew*, *Focus Fire*,
  *Elspeth's Smite*, *Joust Through*.

**Changes of the tool and the briefs**

- The tools of both hosts are one again (`467c6b4c03`), used from kit `K10`. No helper card names a card that the pack lacks.
- The brief for the writer has new script forms: assist, delve, casualty, craft, ward, bargain, cipher, a surveil of three cards, two typecyclings in one paragraph, the Equip of a card with quoted abilities.
- Both briefs say it clearly now: the numbers in a choice follow the alphabet of the alias names in the script.

**Time and tokens.** 256 minutes from the first writer to the last verdict, with a pause of 140 minutes for the usage limit: 46 minutes of work with six writers and three readers, then 70 minutes with three agents.
About 10.3 million tokens for the agents: 7.3 million for the writers with the reworked cards, 3.0 million for the readers.
