# Twenty-seventh wave of host B (W27)

26 December 2026 (UTC). Base: Landing 22 (`6638c5bc83a`), kit `B35F`, tasks `R029`, `R030` and `B1120` to `B1122`.

| | |
|---|---|
| Cards | 42 accepted, 6 parked, of 48. Five of the six have the same fault: ripple |
| New cards of Landing 22 (`B1120` to `B1122`) | 31: 26 accepted, 5 parked |
| Cards of the parked list that Landing 22 repairs (`R029`) | 16: 15 accepted, 1 parked with another fault |
| *Sludge Titan* of W25 (`R030`) | accepted with a new form, see below |
| Cases | 403 new ones, all pass on both boundaries |
| Reader | all 436 first answers agree. They include the cases of four ripple cards that were parked afterwards, and two cases that were replaced |
| Read by the orchestrator | 20 random cards with 186 cases (seed 27): 20 right, 0 wrong, 0 empty (three of them are ripple cards that were parked afterwards). Also every changed case of the cards that it decided |
| Logged changes of facts after a run | 27, each with its rule |
| Cards decided by the orchestrator | 14, each with a written reason |

**The two repairs.**

- *Complicate*: the opponent is asked for the payment first (118.12a). The case with declined cycling is right now, and the paid and the countered case are new.
- *Yotia Declares War*: chapter II takes the list of artifacts at once. The case without artifacts shows 0 damage (603.12).

***Sludge Titan* of W25 needs this wave.** Since Oracle Grammar 0.32.0, "a creature card and/or a land card" is one list for both kinds, and no longer one offer for each. Its nine cases in W25 (`sludge-titan*`) stop on Landing 22 with a script error. W27 has the same nine situations as `sludge-titan-list*`. The case "a creature card as the land card" cannot be asked any more; two land cards are refused in its place. (Landing 25 already corrected the nine cases of W25 word for word like this, so Landing 27 takes this wave without them: 41 cards, 394 cases.) All other cards of W25 and all cards of W26 ran again on Landing 22 and pass.

**Cards that leave the parked list:** *Blatant Thievery*, *Complicate*, *Face Yourself*, *Fervent Mastery*, *Fyndhorn Druid*, *Illicit Masquerade*, *Kotose, the Silent Spider*, *Lurking Jackals*, *Mossbridge Troll*, *Ratchet, Field Medic*, *Reap Intellect*, *Rules of Acquisition*, *TARDIS*, *The Creation of Avacyn*, *Yotia Declares War*.

**Parked.**

| Card | What goes wrong | Kind |
|---|---|---|
| Surging Aether, Surging Dementia, Surging Flame, Surging Might, Surging Sentinels | ripple with two more copies among the four cards: the native boundary plays both free casts, the player view stops at the second choice (`Graph(InvalidObservation)`). With one more copy all five pass | engine, player view |
| Defiant Vanguard | the old grammar fault is repaired. A search puts *Bound in Silence* onto the battlefield while two creatures can be enchanted: the native boundary goes on, the player view stops at the question for the creature (`Graph(IncompleteKnowledge)`). With one possible creature it passes | engine, player view |

The part of accepted cards is 87.5 %, below the 90 % of the plan. The cause is the one fault of ripple, not the scripts: Landing 22 brings five cards with this ability at once, and their other 40 cases pass. When it is repaired, all five can come back as they are.

**What the blind reader found.** It objected to seven cards that had passed on both boundaries and the check of the tool:

- *Kotose, the Silent Spider*: no case refused a card with another name, the own Shock or an exiled Shock in the search, or a target in the hand; none showed that the exiled card must be paid for, and that the mana of any color is for this card only.
- *Wire Surgeons*: two refused cases had no mana for the ability, so they proved nothing about the words "artifact" and "your graveyard". They were replaced.
- *Rules of Acquisition*: "that opponent" when the permanent changes its controller in response. The engine is right: the player who controls it as the spell resolves draws the cards (608.2h).
- *Yotia Declares War*, *Mossbridge Troll*: no object of the wrong kind was refused. *The Creation of Avacyn*: face down and face up. *Cavalier of Gales*: the shuffle.

**Also shown.** The players sacrifice at the same time for *Death Cloud* and *Balancing Act* (101.4, 603.10a): *Venom, Eddie Brock* sees a Villain of another player die in the same moment.

**Not shown by any case.**

- The name of a face-down permanent. It has none (708.2a), but the test adapter reports a placeholder ("A Mysterious Creature"). The game itself is right: *Bile Blight* and *Echoing Truth* on one of two face-down creatures leave the other alone. *Cloudform*, *Lightform* and *Rageform* leave the name out.
- What an Aura is attached to. The three cards show it by the abilities of the creature, and *Cloudform* also by the Aura that goes to the graveyard with it.

**They pass, but are not in this wave.** *Patchplate Resolute* and *Teferi's Contingency* have no support record. *Imperial Mask*, *Lens of Clarity* and *Pious Kitsune* pass their old cases, but the test language or a helper cannot show the main part of the card. All five stay on the parked list.

All other cards of the parked list ran again on Landing 22 and still fail. 171 cards are on the list now.

**Tool.** The answer forms have 18 new entries and two corrections (ward from disguise, *Sludge Titan*).
