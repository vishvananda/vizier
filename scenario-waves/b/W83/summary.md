# Eighty-third wave of host B (W83)

29 December 2026 (UTC). Base: main `bd73518ccd5`, kit `B63`. Ten more surveys without new cases, and the landed cases with a save after each action.

Ten questions were played as tables with many cards: forbidding cards that are stolen, copied, changed or leave; the costs of keywords and special mana; objects whose owner, controller and caster are different players; cards with two parts in every zone; layers and dependencies; rules that changed since 2023; a player who leaves; effects that wait for a later moment; replacement effects; changes in the middle of combat. Each reported fault was checked again with other scripts.

**The files in `faults/` are no part of the corpus.** They fail now, on purpose: each `.check` says what the rules say. When the fault is repaired, the case passes and can go to the foundation cases. For each file the game in the last column was run on both boundaries and is right.

| No | What must happen | Rules | The engine now | Right already |
|---|---|---|---|---|
| 01 | Opalescence made Fervor a creature, Humility takes its ability, and a new creature cannot attack | 613.8a, 613.8b | the attack is accepted | Fervor entered first |
| 02 | The same for Solemnity: Craw Wurm gets a +1/+1 counter | 613.1f, 613.6 | no counter | Fervor in its place |
| 03 | Merchant Scroll finds Spring // Mind, whose second half is a blue instant | 709.4 to 709.4c | **the card is not found** | Commit // Memory |
| 04 | A takes control of the planeswalker that its creature attacks, and it loses no loyalty | 506.4, 506.4c | **the damage is dealt** | another permanent is taken |
| 05 | Ray of Command ends after A has left, and the creature that A reanimated is exiled | 800.4c | the creature is controlled by A, who has left | A leaves without the Ray |
| 06 | A exerted the creature of B that A controlled for the turn, and A comes to the next untap step | 701.43a, 502.3 | **the game stops**: `event_apply` | not exerted |
| 07 | A controls Platinum Emperion and pays for Gut Shot with a Mountain | 107.4f, 119.8 | player view only, **stops**: `no payment` | without the Emperion |
| 08 | *withdrawn*, see below | | | |
| 09 | Conspiracy (Elf) entered before Life and Limb, and the Forest is a Saproling and no Elf | 613.8b | the Forest is an Elf | an Island |
| 10 | A creature that was cast for its dash cost has phased out and does not go to the hand | 702.26b, 702.109a | it goes to the hand | the sacrifice of Sneak Attack |
| 11 | B takes Albino Troll, A takes it back in the same turn, and its echo triggers in the next upkeep | 702.30a | it does not trigger | only B takes it |
| 12 | B sacrifices a creature beside Rest in Peace and Kalitas and chooses which effect applies | 616.1, 701.21a | B is not asked | Murder |

**Please take 06 first, then 04 and 03.** 06 stops an ordinary game: *Act of Treason* on a creature with exert. 04 and 03 give wrong results with common cards.

## How wide each fault is

**01:** *Fervor* and *Mass Hysteria* give haste, *Asceticism* and *Privileged Position* still stop *Murder*. A survey found the same for *Akroma's Memorial* and *Darksteel Forge* beside *March of the Machines*. The grant stays when the granting permanent entered after *Humility*, in both orders with *Opalescence*. *Turn to Frog* on the animated card is right, and so is a printed creature (*Shalai, Voice of Plenty*) after *Humility* (survey). *Glorious Anthem* is right.

**02:** in both orders. A counter for a player and *Turn to Frog* on *Solemnity* are right (survey). The other cards that forbid something lose their effect as they must: *Rest in Peace, Rule of Law, Root Maze, Blind Obedience, Worship, Torpor Orb, Grafdigger's Cage* and others (survey).

**03 widens W72 16.** Outside the stack a split card has the colors and card types of its first half only, the mana value is right. *Personal Tutor* does not find *Commit // Memory* or *Heaven // Earth*, *Merchant Scroll* does not find *Fire // Ice*, *Anarchist* cannot return *Commit // Memory*, and *Scrivener* cannot return *Spring // Mind*. *Tarmogoyf* counts one card type for *Commit // Memory*. When the first half fits, everything is right.

**04:** *Word of Seizing* and *Zealous Conscripts* on *Ajani Goldmane*, and the Siege *Invasion of Regatha* that its protector takes. A survey found the same when the control ends because a player leaves (*Donate*). A stolen attacker or blocker is removed from combat as it must be. W70 17 is the case in which the planeswalker phases out.

**05:** also *Control Magic* that is destroyed after A has left.

**06:** *Glory-Bound Initiate, Hooded Brawler* and *Gust Walker* with *Act of Treason*. A survey found the same with *Threaten* and *Donate*, and with *Fervent Paincaster*. The stop comes in the next untap step of the player who exerted. W74 03 (phasing) and W79 06 (an extra turn) stop at the same place.

**07:** also *Dismember*. A survey found the same for *Mutagenic Growth, Vault Skirge* and the ability of *Immolating Souleater*. With the mana in the pool it is right.

**08 is withdrawn: the engine is right in that game.** The only land was a *Mountain*. *Conversion* applies to it with and without *Prismatic Omen*, so neither effect depends on the other (613.8a), the timestamps decide, and the *Mountain* has all five types. With a *Forest* beside it, *Omen* changes what *Conversion* applies to, and the engine is wrong: see 02 and 03 of W94.

**09:** the engine gives the same result in both orders, but a dependency loop goes by timestamps. When *Life and Limb* entered first, the Saproling must be a Forest too. *Arcane Adaptation* in one order is right (survey).

**10:** also the unearth of *Viscera Dragger* and *Whip of Erebos*. A survey found the same for *Vithian Stinger, Goryo's Vengeance*, warp (*Bygone Colossus*), and for tokens and creatures that are exiled or returned at the end of combat (*Geist of Saint Traft, Kari Zev, Skyship Raider, Wall of Junk*). A delayed sacrifice or destruction is right.

**12:** *Diabolic Edict*, and the cost of *Claws of Gix* with *Ugin's Nexus* beside *Rest in Peace*, where A cannot choose the extra turn. The order of the permanents in the state decides. A survey found the same for *Ashnod's Altar, Viscera Seer, Village Rites, Sakura-Tribe Elder* and *Ball Lightning*. Destruction, damage, toughness 0 and the legend rule ask (survey).

## Games that cannot be saved (W81 11, W82 04 and W82 17), first list

All landed cases are being run with a save after each action. After 14,600 cases of the first pack 27 fail, all in the two known ways:

| Message | Cases |
|---|---|
| `invalid_in_flight: checkpoint.play_instruction` (a card asks for its target while something resolves) | **miracle**: *Blessings of Nature, Bonfire of the Damned, Entreat the Angels, Revenge of the Hunted, Thunderous Wrath, Vanishment, Banishing Stroke, Entreat the Dead*; cascade: *Demonic Dread, Yidris, Maelstrom Wielder, Wild-Magic Sorcerer*; rebound: *Consuming Vapors*; suspend: *Phthisis* |
| `in_flight_outcome_mismatch: checkpoint.idempotency` (a trigger asks for its mode or target after a land drop or a cast) | *Retreat to Valakut, Retreat to Hagra, Hullbreaker Horror, Criminal Past, Redemptor Dreadnought* |

## A free cast beside a tax (W81 04, 08 and 12), the whole list

The run of all landed cases with *Sphere of Resistance* is complete. Native refuses suspend, rebound, cipher and paradigm. These stop only the player view: each defeated Siege, ripple, *Aetherworks Marvel, Collected Conjuring, Cosmic Cube, Dazzling Sphinx, Djinn of Wishes, Leaf-Crowned Elder, Mindclaw Shaman, Perception Bobblehead, Powerbalance, Rashmi, Eternities Crafter, Sunbird's Invocation, Talent of the Telepath, Thrumming Stone, Transcendent Dragon, Velomachus Lorehold* and *Yennett, Cryptic Sovereign*. Discover, cascade and *Isochron Scepter* are right.

## Known faults that were met again

- W70 14 (one mana for several hybrid symbols): also *Morophon, the Boundless* with *Boggart Ram-Gang* and *Kitchen Finks*.
- W70 17: also *Teferi's Protection* on the attacked planeswalker, and an attacked battle that phases out (*Clever Concealment, Ripples of Potential* on *Invasion of Dominaria*).
- The order of two effects is not asked (W77 13, W77 14, W82 06): also *Vorinclex, Monstrous Raider* with *Winding Constrictor* for poison, *Divine Visitation* with *Chatterfang, Squirrel General*, and *Chatterfang* with *Academy Manufactor*.
- W72 21 with *Turn to Frog* on an animated *Glorious Anthem*. W75 11 with *Painter's Servant*. W66 17 and 18.

## Checked and right

- **Rules that changed:** combat damage without an order of blockers, modal double-faced cards that transform (allowed since September 2025, older rulings are outdated), commanders in the graveyard and in exile, Roles, daybound, the Ring, finality, stun, shield and rad counters. About 400 games, no fault.
- **A player who leaves:** control effects, Auras, spells, copies, "until your next turn", the monarch, turns, combat, choices that pass to another player. Only 05 is new.
- **Payments of keywords:** echo, recover, join forces, cycling, equip, outlast, level up, transmute, forecast, ninjutsu, emerge, offering, assist, improvise, snow and {C}.
- **Forbidding cards** that are stolen, copied, phased out, face down, or that leave with the event.
- **Combat:** attackers and blockers that phase out, leave, change control, lose or gain first strike, double strike, trample, protection or flying between the steps, "becomes blocked" effects, ninjutsu, bands, "at end of combat". Only 04 is new.
- **Later moments:** effects on the next untap step, delayed sacrifices and returns, Pacts, skipped steps and turns, *Flickerwisp*.
