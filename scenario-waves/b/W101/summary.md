# Hundred and first wave of host B (W101)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Seven surveys without new cases.

Two surveys follow finds of W100: who follows an instruction that names no player (every landed card with such a sentence), and the state of the game right after an event. One moved merged and melded permanents by every landed card. One listed the modes, abilities, costs and kinds of targets that no landed case shows, and played them. Three played official rulings of single cards that no earlier list had: 720 more, so 1,440 of 6,819.

Each reported fault was checked again with other scripts. "Own" marks these games; the other widths come from the surveys.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| File | What must happen | Rules | Engine | Right |
|---|---|---|---|---|
| 01 | Lignify enters on Setessan Champion, which has no abilities then, and nothing triggers | 603.10, 603.6a, 611.3c | it triggers: A draws a card | Lignify on another creature |
| 02 | Rancor enters on Setessan Champion, which has power 3 then, and Delney, Streetwise Lookout does not double its ability | 603.10, 603.2d | it triggers twice: the power before the Aura is read | without Delney |
| 03 | Strike It Rich creates a Treasure token and no Angel, although March of the Machines makes it a creature | 614.1, 111.2 | an Angel comes | without March of the Machines |
| 04 | Planar Incision exiles a mutated creature, and Grizzly Bears and Gemrazer return with a +1/+1 counter each | 730.3c | the engine stops (`program_evaluation`) | Cloudshift |
| 05 | Food Coma exiles a mutated creature of A, both of its cards, and B creates a Food | 730.3, 730.3c | the engine stops (`event_apply`) | Grizzly Bears alone |
| 06 | Abdel Adrian, Gorion's Ward exiles one mutated creature, and A creates one Soldier | 730.3, 607.2 | two Soldiers: the cards are counted, not the permanent | Grizzly Bears alone |
| 07 | Ward of Piety redirects 1 of the 2 damage of Shock from Hill Giant to Invasion of Kaldheim | 614.9, 115.4 | the engine stops (`proposal`) | redirected to a player |
| 08 | The copy of the ability of Inferno Titan has two targets, and one new target alone is refused | 115.7d, 707.10, 601.2d | the engine stops (`program_evaluation`) | two targets |
| 09 | Kindred is chosen for Serra's Emissary, and Tarfire, a kindred instant, cannot target A | 702.16b, 205.2a | Tarfire deals 2 damage to A | Artifact is chosen |
| 10 | Shower of Coals at B alone deals 2 damage, because A has no card in the graveyard, although B has seven | 109.5, 608.2c | 4 damage: the graveyard of the first target is counted | Hill Giant as the first target |

**Order.** **10 first, with 16 of W100:** a spell with one group of several targets takes the first target for "you" when it is a player. *Electrolyze* and *Shower of Coals* are the only landed cards that a sweep found, but each new card of this form would have it. **Then 01 and 02 with 10 of W100**, which look like one cause: an Aura is compared with the triggers before it takes effect. Then the four that stop the engine: 04 and 05 (with 13 of W100, W70 09 and W73 10), 08 (with W92 04) and 07 (with W97 14). Then 03, 06 and 09. The order of W100 stays for the rest.

## The width of the faults

- **01, 02 and 10 of W100 have one cause: the enters event of an Aura is compared with the triggers before the Aura takes effect.** 01: also *Song of the Dryads* (own). In a survey also *Darksteel Mutation, Frogify, Imprisoned in the Moon, Witness Protection, Reprobation, Deep Freeze, Minimus Containment, Ichthyomorphosis, Stasis Field, Kenrith's Transformation* and *Overwhelming Splendor* on oneself, with *Eidolon of Blossoms, Underworld Coinsmith, Grim Guardian, Archon of Sun's Grace, Ajani's Chosen* and *Light-Paws, Emperor's Voice*. Right: *Humility* (own), *Dress Down*, "becomes attached", and everything that enters later.
- **02:** *Dead Weight* on *Ajani's Chosen* gives one Cat in place of two (own). In a survey also *Ethereal Armor, All That Glitters, Unflinching Courage, Angelic Destiny, Eldrazi Conscription* and *Weakness*.
- **03:** *Queen Allenal of Ruadach* adds a Soldier (own). In a survey also *Ojer Taq, Deepest Foundation*, and Clue and Food tokens, *Echo Storm* with *Sol Ring*, and *Opalescence* in place of *March of the Machines*. The same with artifact tokens beside *Mycosynth Lattice*: *Raise the Alarm* gives two Dragons with *Draconic Visitor*, a Thopter more with *Stridehangar Automaton* and a Map more with *Worldwalker Helm* (own; right without the Lattice). The rulings of *Divine Visitation* (2018-10-05) and *Draconic Visitor* (2026-08-21) describe it.
- **04:** in a survey also *Spaceshift, Daydream* and *Lilysplash Mentor*, and *Hanweir, the Writhing Township*. Right: *Cloudshift* (own), *Ephemerate, Essence Flux, Eldrazi Displacer, Otherworldly Journey*. W82 02 has the same cards with permanents that choose as they enter.
- **05:** in a survey also *Hanweir, the Writhing Township*. Right: *Liminal Hold, Prayer of Binding, Static Prison* and other cards that exile until they leave.
- **06:** in a survey also *Hanweir, the Writhing Township*. 712.21e says that a melded permanent counts as one object. Right: *Fumigate, Decree of Pain, Declaration in Stone, Curse of the Swine*, and *Paradoxical Outcome*, which counts cards.
- **07:** in a survey also *Invasion of Zendikar*, damage of *Prodigal Sorcerer*, and the Aura on a creature of its own controller. Right: redirected to a player (own), a creature or a planeswalker.
- **08:** W92 04 has the same for copies of spells. In a survey also *Kirol, Attentive First-Year* and *Vantress Visions* with *Inferno Titan*, and *Strionic Resonator* with *Verdurous Gearhulk*. Right: the same number of new targets (own), and a list with too many targets is refused.
- **09:** in a survey also *Crib Swap* and *Nameless Inversion*, and *Arachne, Psionic Weaver*, whose tax does not apply to a kindred spell. Its ruling (2025-09-19) names kindred. Right: *Instant* (own), and *Blood Oath* and *Fertile Imagination* count kindred cards.
- **10 and 16 of W100:** all six games with seven cards in one graveyard and the targets B, B and a creature, a creature and B (own): wrong each time that B is the first target. With seven cards in the graveyard of A it deals 2 damage in place of 4. The four landed cases all name a creature first. In a survey 4,842 sentences of landed cards were played with a target on the other side, and 574 with the targets in the other order: no other card has it. With invented spells of the same form, life, tokens, mill, discard, "creatures you control" and "each opponent" go to the wrong player too, and amass stops the engine.

## Known faults that are wider

- **W93 08:** *Kenrith's Transformation* on a crewed *Enchanted Carriage*. **06 of W99:** also *Stormfront Riders* and *Dust Elemental*. **"For as long as"** and a source that phases out (W69 07): also *Oubliette, Reality Ripple, Slip Out the Back* and *Teferi, Master of Time*. **W62 07:** also *Spectral Adversary*. All from a survey.
- **13 of W100** (the bottom of a library): also *Lost Days, Uncharted Voyage, Tel-Jilad Stylus, Bant Charm, Condemn, The Spot's Portal* and *Forced Landing*. **W70 09 and W73 10** (shuffled into a library): also *Zoyowa's Justice, This Is How It Ends, Rishadan Pawnshop* and *Living Library*. **W96 07:** also *Undying Evil* on a melded permanent; only one card returns. All from a survey. All of these stop with `event_apply`, except the last one.
- **W97 14** (damage redirected to a battle is lost): also *Zhalfirin Crusader*. From a survey.
- **W77 05 and W84 06** (+X/+X with a negative X): also *Resilient Khenra* with power -1 (own).

## What was right

- **Who follows an instruction:** 5,936 sentences of landed cards that have a target or name another player and give an instruction to a player. 4,842 had a complete result with A as the caster and 4,802 with B; 337 were also played with a target that A owns and B controls. Apart from 10 the right player acted each time. A condition that is read for the wrong player does not show in this comparison.
- **The state right after an event**, about 1,100 games: anthems, type changers, several permanents that enter together, "attacking creatures get", abilities that look back in time, second draws and second spells. Everything is right apart from 01 and 02.
- **Merged and melded permanents:** about 1,265 comparisons with a plain creature. The parts go to the right zones, return, are copied, change control and phase out together, apart from 04 to 06 and the known families.
- **Parts that no landed case shows:** 2,485 were listed, about 1,727 were played and read. Only 07 differs.
- **Rulings of single cards:** 697 of 720.

## Not decided

- **Two copies of *Scalelord Reckoner*** that target each other again and again are a loop that nobody can end, so the game is a draw (104.4b and the ruling). In a survey the engine asked for the only target each time and did not end the game. There is no file, because a script cannot show a loop without an end.
- ***As Foretold*:** a free cast accepts X = 1 and then uses 0. 107.3b allows only 0, so the answer should be refused.
