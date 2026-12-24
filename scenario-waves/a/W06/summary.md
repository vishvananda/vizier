# Sixth wave of host A (W06)

23 December 2026. Base `9021ca1320`, kit `K06`, tasks `A191` to `A250`. All finished checks were carried over to the kit `K07`.

| | |
|---|---|
| Cards | 720: 710 accepted, 10 parked, all for the engine |
| Cases | 1,465, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 1,473 of 1,476 first answers agree. One difference is a random choice (Reap the Past), one is an error of the reader (Bond of Discipline), one was right: Skyfisher Spider, see below |
| Audit by the lead | 20 accepted cards, chosen at random, and 5 cards of W05 of host B with 11 cases. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 28 cards, most of them because a fact was removed after a run. Each one was derived again by hand |

**Parked, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- *Yawgmoth's Vile Offering*, *Karn's Temporal Sundering* (205.4e): a legendary sorcery can be cast without a legendary creature or planeswalker.
- *Cavalier of Night*, *Skyfisher Spider* (603.12): "you may sacrifice another creature. When you do, ..." with exactly one other creature. After the answer yes the runner finds no
  choice to answer, and the engine refuses each pass with `decision_pending`. With two other creatures it works. The parked scripts have no line for the target, because each form of it
  is refused: add it after the repair.
- *Altar of the Lost* (106.6): its mana cannot pay for a spell with flashback from a graveyard.
- *Heartflame Duelist* (702.15b): granted lifelink on instant and sorcery spells gives no life.
- *Green Sun's Zenith* (701.24a): two shuffles count as one. *Cosi's Trickster* would show it.
- *Ib Halfheart, Goblin Tactician* (608.2h): the sacrificed Goblin deals no damage to the creatures that blocked it.
- *Mercurial Spelldancer* (603.7a): `program_evaluation` when two oil counters are removed as the trigger resolves.
- *Sumala Sentry* (603.2): "a face-down permanent is turned face up" does not trigger.

**A wrong answer that the reader found.** *Skyfisher Spider*: the case answered yes to "you may sacrifice another creature" without another creature. The engine takes it, the rules do not
(608.2d). The stricter case then showed the fault of *Cavalier of Night*. The brief forbids such answers now. *Rulik Mons* is accepted, but the engine asks there too: it offers "you may
put it onto the battlefield" for a card that is no land.

**For the test runner.** *Moment of Silence* is accepted, but an `attack` line in a turn whose combat phase is skipped ends with `ENGINE FAULT: turn advance reached unavailable
non-attack priority` on both boundaries. After *False Peace* the same line is refused normally.

**Extended after the first reading.** 16 cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a reader predicted the new cases:

- both halves of a list: Grand Architect, Jaya, Cormela, Tower Worker, Component Collector, Sunrise Cavalier, Brimstone Vandal
- a condition that is false: Karador, Mishra, Macabre Reconstruction, Selfless Samurai, Altar of the Goyf, Asari Captain
- the place of an effect or an object: The Mirari Conjecture, Blossom Prancer, Tolsimir Wolfblood

**Known gaps in accepted cards**

- No card for the proof compiles: "or Tyvar card" of Harald, the Saga half of Fíli and Kíli, the vehicle half of Azure Beastbinder.
- "Other" or "another" is skipped with a reason: Kudo, Saradoc, Gonti's Aether Heart, Midnight Entourage.
- A look at the top card changes no fact that a script can state: Assemble the Players, Magus of the Future, Traveling Chocobo.
- Search cards with a condition find a card that fits; no case tries a card that does not fit: Mana Severance, Selective Memory, Nissa's Renewal, Seek the Horizon, Plea for Guidance,
  Ranger's Path, Skyshroud Claim, Hour of Promise, Ignite the Beacon.
- "Activate only as a sorcery" and the end of a duration are named in the sentence of the reader and not proved.
- Cards with two faces and hybrid costs have no removal control: Rough // Tumble, Safewright Quest, Make Your Mark. The reader is the only check.
- Lotus Field shows one color only.

**A difference of the two boundaries** that is no rules fault: automatic payment from lands is refused on the player view and accepted on `native` (Blood Hypnotist, Kardur's Vicious
Return). The scripts declare the mana.

**Changes of the tool and the briefs**

- A new limit `alone` asks for a case with two attackers.
- The template shows a mana line for each player.
- Each card that a text names is in the kit, also Sagas and Classes.
- The briefs have new lines about copies, looks, granted numbers, legendary tokens, impossible choices, counters and lands of two colors.

**Time and tokens.** 62 minutes from the first writer to the last verdict without the pause of the usage limit (13:08 to 14:20 UTC), with six writers and two or three readers. About
10.2 million tokens for the agents: 7.2 million for the writers with the reworked cards, 3.0 million for the readers.
