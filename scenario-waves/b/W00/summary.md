# Trial wave of host B (W00)

22 December 2026. Base `45313e2fe8` (batch 31), kit `B03`, task `B001`: Equipment, Vehicles and one Aura.

| | |
|---|---|
| Cards | 12 accepted, 0 parked, 0 skips |
| Cases | 35, all pass on both boundaries with the project's runner |
| Reader | agrees with all 36 case versions at the first answer |
| Audit by the orchestrator | all 12 cards read, no wrong expected fact |
| Changed facts | none. Two facts were added to one case after its first run |

**Returned once.** After the first round 7 of the 12 cards had a printed part without a proof. The expected facts were right, but the case would also have
passed if the part did not work. A second writer added 11 cases and extended one:

- the created token really gets the Equipment before it moves (Dragoon's Lance, Warrior's Sword, White Mage's Staff, Sage's Nouliths)
- "During your turn" ends (Dragoon's Lance)
- "Activate only once each turn" (Dark Knight's Greatsword)
- the target must be an attacking creature (Goliath Truck, Sage's Nouliths)
- a spell of the opponent does not count (Black Mage's Rod)

The briefs now ask for the first three. The engine was right in each case.

**Time and tokens.** First round: writer 3 min 14 s, reader 1 min 19 s. Second round: writer 2 min 13 s, reader 1 min 24 s. About 344,000 tokens for the
four agents. The build took 16 minutes with two processes.

**For host A.** The engine answers `cannot_pay` when "Activate only once each turn" refuses an activation. The refusal is right, the reason is not.
