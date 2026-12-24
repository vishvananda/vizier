# Fourteenth wave of host A (W14)

24 December 2026. Base `81a9cb31ff`, kit `K15`, tasks `A624` to `A683` and 15 older tasks with cards that the new engine released.

| | |
|---|---|
| Cards | 720 new cards: 680 accepted, 40 parked (32 engine, 5 grammar, 2 lowering, 1 harness). 15 older parked cards are released and accepted |
| Cases | 3,140, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 3,092 first answers, 16 of them differ. They are listed below |
| Audit by the lead | 21 accepted cards, 19 of them chosen at random, and 5 cards (20 cases) of the waves `W17` to `W20` of host B. The results of host B were predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 55 cards, most of them because a fact was removed or changed after a run. Each one was derived again by hand |

**Parked cards.** The scripts are in `scenario-waves/a/parked/`.

- Player view, `IncompleteKnowledge` at the export while a choice is open; the native side passes (9 cards, the largest group): *Svella, Ice Shaper*, *Goblin Morningstar*, *Giant's Amulet*, *Valkyrie's Sword*, *Elven Bow*, *Saheeli, the Gifted*,
  *The Ruinous Wrecking Crew*, *Read the Runes*, *Ancient Excavation*. Most of them choose among objects that the same ability made or drew a moment before.
- Player view, an alternative cost with X (`InvalidAction`, 118.9): *Sickening Shoal*, *Nourishing Shoal*. The native side passes.
- `program_evaluation` when a permanent with an Aura or an Equipment dies: *Pattern of Rebirth*, *Necrosynthesis*, *Deathrender*. The same error at the beginning of a step: *Curse of Oblivion*, *Overencumbered*.
- `event_apply`: *Chaos Wand* (cards go to the bottom), *Machine God's Effigy* (a copy of a creature with an ability).
- A modal double-faced card with an ability that transforms it does not turn over: *Tony Stark*, *Gwen Stacy*.
- A random mode with a target: *Summon: Magus Sisters*, *Umaro, Raging Yeti*.
- "The second part does nothing": *Nullmage Advocate*, *Spurnmage Advocate*, *Pulsemage Advocate* (608.2c).
- A legal action is refused: *Trenzalore Clocktower* (`cannot_pay`, 602.2b), *Lost in Memories* (flashback from a granted trigger, 702.34a), *Hydroelectric Specimen* (new target, 115.7a), *Abzan Charm* (a mode with a division, 601.2d).
- Wrong result: *Selfless Exorcist* (lifelink of an exiled card, 702.15d), *Sword of the Meek* (a 1/1 token gives no trigger, 603.6a), *The Royal Scions* (the reflexive ability triggers without the draw, 603.12), *Kessig Naturalist* (mana stays
  after the turn, 106.4), *Special Move* ("any other target" accepts the source, 115.1), *Temporal Extortion* (after one player has paid, the others get no option, 101.4).
- Grammar: *Keeper of the Mind* and *Keeper of the Light* ("as you activate this ability" is checked again on resolution, 601.2c), *Eclipsed Realms* (mana for a kindred spell, 106.6), *The Eleventh Hour* (a copy keeps its creature types, 205.1a),
  *Innocent Traveler* (with two opponents only one of them sacrifices, 101.4).
- *Green Sun's Zenith* of an older wave stays parked (one of two shuffles is missing, 701.24a).

Faults that do not stop a case: automatic payment fails in the player view for a cast from the graveyard (*Festival of Embers*) and for *Emet-Selch*; both pay by hand. *Hullbreacher* together with the last ability of *The Royal Scions* gives
`event_apply`. The engine asks for a choice although only one object fits (*Hook Swords*, *Field-Tested Frying Pan*, *Tunnel Vision*).

**First answers that differ.** None of them was a wrong expectation. Four cards: the result of a die or a random card, or the meaning of a number in the script, which the text does not give (*Underdark Rift*, *Cursed Scroll*, *Phyrexian Processor*,
*Smelting Vat*). Six cards: an error of the reader, who then agreed: an activation without `hold` resolves before the next spell (*Endurance Bobblehead*), cards that go on top and are then shuffled are one shuffle (*Vortex Elemental*), the damage of
an attacker without a counter (*Curse of Predation*), the graveyard of the other player (*Walk-In Closet*), the draw of the next turn (*Majestic Genesis*), and a card in exile that is named by its name (*Coax from the Blind Eternities*).

**Extended after a reading.** 49 cards came back from a reader because a printed part had no proof. In addition the lead added a refused case to 25 cards that say "target opponent": the caster names itself (102.2). The writer brief now asks for
it.

**Known gaps in accepted cards**

- *Shield of Kaldra*: Helm of Kaldra is not in the pack. *Zirilan of the Claw*: the word "permanent" has no case. *Krav, the Unredeemed*: the partner card is not in the pack.
- *Entish Restoration*, *Traverse the Outlands*: a greater number than the text allows is an error of the script, so the upper limit has no refused case.
- *Keeper of the Dead*: no case names the caster itself; the condition of the ability excludes it already.
- The end of many effects "until end of turn", the sorcery timing of some abilities, a reveal and a declined choice are not shown for each card. The verdict of each card names them.

**Changes of the kit.** Both briefs have new recipes: the active player decides first in a clash, three answer forms ("any player may pay", "draw up to", "discards or sacrifices"), a wish without a fitting card, and a card that is chosen from exile.

**Time and tokens.** About 235 minutes from the first writer to the last verdict, with at most three agents.
