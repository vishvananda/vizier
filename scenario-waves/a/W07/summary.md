# Seventh wave of host A (W07)

23 December 2026. Base `9021ca1320`, kit `K07`, tasks `A251` to `A310`. All finished checks were carried over to the kit `K08`.

| | |
|---|---|
| Cards | 720: 712 accepted, 8 parked (3 for the engine, 5 for the script runner) |
| Cases | 1,224, all pass on both boundaries with the project's runner |
| Landing step | not run here: the integrator does it at the landing with `promote.txt` |
| Reader | 1,242 of 1,247 first answers agree. Two differences are errors of the reader (Monkey Cage, Altac Bloodseeker), one is a random choice (Ghoulraiser), one is the label of two equal tokens (Mitotic Slime), one is a case that is parked now (Cornered Crook) |
| Audit by the lead | 29 accepted cards, chosen at random, and 5 cards of W06 of host B. The result was predicted before the `.check` was opened. No wrong expected fact |
| Lead decisions | 28 cards, most of them because a fact was removed after a run. Each one was derived again by hand |

**Correction of the summary of W06.** It calls the group "you may sacrifice another creature. When you do, ..." (603.12) a fault of the engine. That is wrong: the engine asks the question, and
the **script runner** does not take it over. After a committed answer the runner looks only for some kinds of the next open question. The game then waits (`decision_pending`), and each
answer in the script is refused with "general choice action has no pending object choice". Three places in `crates/vizier-compliance/src`:

- `execute_card_name_choice.rs`, end of a yes or no answer: no look at the target question of a trigger. *Cavalier of Night*, *Skyfisher Spider* (W06), *Boilerbilges Ripper*, *Glorifier of
  Suffering*, *Cornered Crook*.
- `execute_tap_state.rs`, after "tap" or "untap": no look for the next question. *Solitary Sanctuary* with *Twiddle*; with *Flood* it works.
- `execute_payment_settlement.rs`, after a payment: no look at a question for modes. *Assaultron Dominator*.

One shared function that takes over each kind of open question would repair all of them. The seven cards have one label now, `harness/both/general-choice-action-has-no-pending-object-choice`,
and the scripts of *Cavalier of Night* and *Skyfisher Spider* have the line for the target: the group file of W06 is gone. Accepted cards with the same text pass, because their case has two
objects that fit: Selfcraft Mechan, Gastal Blockbuster, Fireblade Artist, Shire Shirriff.

**Parked for the engine, confirmed by hand.** The scripts are in `scenario-waves/a/parked/`.

- *Brotherhood Outcast* (303.4f): an Aura that a trigger returns to the battlefield gets no choice of a creature and stays in the graveyard.
- *Bouncer's Beatdown* (614.6, 700.4): "if that creature or planeswalker would die this turn, exile it instead" does not work for a planeswalker with loyalty 0. The creature half works.
- *Eumidian Hatchery* (608.2c, 605.3b): "Add {B}. Put a hatchling counter on this land" gives the mana, but no counter.

**Extended after the first reading.** 27 cards had right facts, but a printed part without a proof. They got a further or a stricter case, and a new reader predicted it:

- both halves of a list, or "a spell or ability": Bloodfire Enforcers, Mardu Monument, Ulrich's Kindred, Altanak, Fey Steed, Treacherous Blessing
- the event or the object of a trigger: Mardu Blazebringer, Corpse Augur, Merfolk Seer, Gray Merchant of Asphodel, Emperor Crocodile, Aether Charge, Ghoulish Procession, Morbid Opportunist, Haliya
- a search or a place in the library: Giant Harbinger, Boggart Harbinger, Trophy Mage, Woodland Bellower, Hag Hedge-Mage, Muxus
- a limit or a declined payment: Hemlock Vial, Bullseye, Tin Street Gossip, Bounty Agent, Cool but Rude, Icewrought Sentry

**Known gaps in accepted cards**

- *Tin Street Gossip*: the half "turn creatures face up" has no case. The kit has blue morph costs only.
- *Seraph Sanctuary*: the AST merges two printed abilities into one trigger. It would show only if the land entered as an Angel, and no card of the kit does that.
- *Leech Bonder*: a script cannot name a +1/+1 or -1/-1 counter as a choice. The case moves a charge counter.
- *Child of Alara*: the AST printer does not show "can't be regenerated". The case proves it.
- *Cinderheart Giant*, *Ghoulraiser*: random choices. *Savage Firecat*: no nonland permanent is tapped. *Maga*: the number of counters is always X.
- "Activate only as a sorcery", the end of a duration, some limits of targets, looks and reveals are named in the sentence of the reader and not proved: for example Frontier Seeker, Merfolk
  Observer, Iname, Young Necromancer.

**Changes of the tool and the briefs**

- From kit `K09`: a removal control for the event of a trigger ("another", "with", "deals combat damage to a player", "you" or "an opponent"), and for both halves of "target attacking Wolf or
  Werewolf" and "becomes the target of a spell or ability".
- The briefs say how a payment on resolution is answered, which step a line of passes reaches, where the script runner stops, and how a reminder line shifts the number of an ability.

**Time and tokens.** 60 minutes from the first writer to the last verdict, with six writers and two or three readers. About 10.4 million tokens for the agents: 7.2 million for the writers with
the reworked cards, 3.2 million for the readers.
