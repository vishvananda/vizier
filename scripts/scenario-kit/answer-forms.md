# Answer forms for card scenarios

One entry for each wording. `scn show CARD` prints the entries nearest to the text of a card, `scn form WORD...` finds entries by their words.
A new form goes at the end of this file as one list entry that starts with `- `. Quote the words of the card, name the card in *italics*, and give the script line.

- "You may put one of those cards ... if it has the same name as a permanent", "a black card from among them" (cards that were looked at, no search): a refused case names the wrong card, and the legal
  choice is its partner. If the named answer is an error of the script, give the wrong card the first name in the alphabet (`$a0`) and answer `choice 0 = 1;`.
- Several searched cards "on top" ("then shuffle and put those cards on top in any order"): two lines, first `= [$a, $b, $c];` for the search, then
  `= ordered [$a, $b, $c];` for the order; the first one named is the top card. Several cards that go to the **graveyard** by one choice ("search for any number ... and put them into
  your graveyard") take one line with `ordered [$x, $y]`; a plain list is refused ("object-group ordering does not match the request").
- "Look at the top four cards, then put them **back** in any order" (Sage of Epityr): card by card, one line for each except the last; the first one named is the top card.
  `= ordered [...]` is refused there.
- "Reveal the top seven cards, then put **those cards** on the bottom in any order" (no card goes elsewhere): one line `= ordered [$a, $b, ...];` with **all** cards; the first one named
  ends up highest.
- The rest on the bottom in any order is one line `= ordered [$a, $b, $c];` if two or more cards leave, or if "you may" or "up to" leaves the number open (Stock Up,
  Commune with Dinosaurs, Collected Company). The error `requires an object-list value` asks for this form. Beastrider Vanguard ("you may reveal **a** permanent card") wants it card by card: if one form is refused, try the other one once. If exactly one card goes to the hand (Anticipate,
  Impulse), it is answered card by card, without a line for the last card, and the **first**
  card that you name is the **lowest** card of the library. In the general form (more cards, or a number that is computed) the first card is the **highest** of them. The
  general form wins when both fit: "look at the top **X** cards", one of them to the hand (Nessian Game Warden). Take the expected order from this rule. If the result differs from both, park the case.
- `A.library.identity_epoch` goes up by one for each shuffle **and** for each time that cards are put into the library in a chosen or random order ("the rest on the bottom in a random order" is one more): after "shuffle and put that card on top" it is 2. A scry counts once too, also when every card stays on top. **Cascade** does not raise it: state only the zones of the exiled cards. A hand that is put on **top** (Head Games) and the random bottom of Muse Vortex do not raise it either. If only the count of a placement differs, leave that part out; the count of the printed shuffles must stay.
  This counter is the only thing that shows a printed shuffle: state it. Also state where the card is, and draw it if the text lets you.
- **"Target opponent"** of a spell or an activated ability always needs a refused case in which A names itself (`targeting A;` or `target_group 1 = [A];`), with the same state as a legal case and that case as its partner. Rule 102.2: A is not its own opponent.
- **Limits of a target**: `scn check` asks for some of them only. Always write one refused case for the player words ("card from **your** graveyard": a fitting card in the graveyard of B; "creature **you control**": a creature of B) and one for the kind of card
  or permanent ("**creature** card": an artifact card in the same graveyard). They share the state of one legal case, which is their partner; put the wrong objects into that state from the start.
- "**Any player may** ... If a player does, ...": write the case in which **both** players do it, too (101.4 and the rulings).
- An optional group of targets that stays empty is written out: `choosing { target_group 1 = [B]; target_group 2 = []; }`; `targeting B` alone is refused.
- "Search for a card ... you may search for an additional card": each search asks in a line of its own, both `choice 0`; no list.
- "Unless that player sacrifices a permanent or discards a card": first `B choose for $card choice 0 = true;` (or `false`), then the object: `[$x]` for a permanent, `$h` for a card in hand.
- `hold` stands before `choosing`: `A cast $card hold choosing { ... };`.
- New targets for a copy with two targets: `choice 0` and `choice 1` for the same object; two lines with `choice 0` give "target group has already been answered".
- "You may put it X **instead**" is a choice with two numbers in printed order (Whirlpool Whelm): `1` is the normal way (hand), `2` is the way after "you may" (library).
- A commander must be a legendary creature (or have "can be your commander"), else the state does not load.
- Kicker is written in two ways: most cards need `mode_group 1 = [mode 1]` (not kicked) or `[mode 2]` (kicked) if the two forms have different targets; if the targets are the same, it is `choice 0 = true;` or `false`.
- A copy made by replicate or by a "copy it" spell has the name `$created_copy_1` in `choose for`, if the copy itself asks (a search, a choice on resolution); `$created_ability_1` is a trigger.
- "Until end of turn, you don't lose this mana": show that the mana is there in the next step **and** that it is gone in the upkeep of the next turn (`A.mana[0].amount = absent;`). On K15 the second fact fails (engine): park it.
- A permanent that offers free casts from hand (Omniscience, Zaffai and the Tempests): **every** cast then names the way: `mode_group 1 = [mode 701600]` is free, `[mode 701591]` pays the mana cost.
- "Two different counters from among menace, deathtouch and lifelink" (Grimdancer) is one number for the pair: 0 deathtouch and lifelink, 1 menace and lifelink, 2 menace and deathtouch.
- The numbers of a choice among permanents (copy effects) can follow the battlefield and not the names of the variables: your permanents first, then those of the opponent (Dack's Duplicate). Name the variable if the choice takes one.
- "Exile any number of cards from your graveyard" as a cost (Painbringer): `variable x = N` and one `exile = $c;` line for each card.
- A card that can be cast from the graveyard by its own text only (Scourge of Nel Toth, Wickerfolk Indomitable) takes no `mode_group` line; write the legal case first, or the illegal ones are refused for that line.
- An ability that a card has from other permanents ("has all activated abilities of ...", Marvin, Robaran Mercenaries) gets a `printed` number after its own ones, with a gap for each source (with one source 1, with two 1 and 3): use `scn trace` with a legal case first, and take the same number in the refused case.
- Splice onto a spell that is not Arcane cannot be shown: no payment is open then, and `payment splice` is an error of the script.
- "Look at the top two cards. Put one of them into your graveyard" (Wu Spy): the one card that goes back on top still needs its order: `A choose for $card choice 0 = ordered [$a];`.
- "Choice actor is not the decision authority" for a player who should be asked: first check the owner of the cards in the state (`owner = B` for the hand of B). A player without a card to discard is not asked.
- A search for a card "with mana value X or less" (or "power 2 or less") needs a find **below** the limit, and a search for "an Aura card" needs a refused card that lacks only this word.
- "committed command opened an object group with no following choice action" means that the question is open already: a `cast` without `hold` also lets a trigger without a target resolve. Write the `choose` line directly after the cast, with no passes between them. If `scn trace` shows "waits for a choice, the next action answers", the next line must be the answer. This is no reason to park.
- A card that is chosen from **exile** by the same choice as a card from outside the game (Coax from the Blind Eternities) is named with `component "NAME"`, not with its variable.
- A wish ("You **may** ... from outside the game") with only unfit cards still asks: `A choose for $card choice 0 = false;` ends that case (`cancel decision` is refused there).
- "Any player may pay ..." (Temporal Extortion): `B choose for $card choice 0 = true;` or `false;`, in turn order. There is no `payment` line.
- "Draw **up to** four cards" (Trade Secrets): the answer is the **place** in the list 0, 1, 2, 3, 4: `= 5;` draws four cards, `= 1;` draws none.
- "Unless that player discards a card **or** sacrifices a permanent" (Remorseless Punishment): `= 1;` discards, `= 2;` sacrifices, `= 3;` does neither. `true` and `false` are refused.
- "Until end of turn" has ended: `A attack [] at B;` leads to the postcombat main phase, and two pairs of `pass priority` (A, B, A, B) then reach the upkeep of B. A third
  pair is not needed and is refused with `no_priority`. B needs a card in the library if the case goes on to the draw step.
- The land that is played before a refused or a legal action can pay for that action. Write `$land.tapped = false;` in the legal case from the start (`C6-spare`). Or play a land that enters tapped
  (Boreal Shelf): then nothing is needed.
- "All creatures able to block target creature do so": put Lure on a second attacker and let two untapped creatures both block the target. Without the text they would have to
  block the other attacker, so one legal case proves it. An illegal case is not needed.
- "All creatures able to block **this creature** do so": two creatures of B that can block. Legal: both block it. Refused: only one of the two blocks it. With a single blocker the weaker text
  "must be blocked if able" would pass too.
- A token that has died, was returned to a hand or was exiled has no `$created_token_N` name any more, and a later token can have the same name. Choose for its trigger with `$created_ability_1`.
- Every case has its own `id`, also when a script of yours writes the files. Two cases with one `id` look like expected facts that were changed after a run.
- An "it has ended" case must first show the effect: let the creature attack or survive something while the effect lasts, else the case passes without the text (`C1-blank`).
- Permanents that make mana (Sol Ring) are tapped by the automatic payment of their controller and hide the cost (`C6-spare`), for the opponent too. Use an artifact without a mana ability, or start it tapped.
- "Unless its controller pays {4}", ward, echo and other amounts that a player pays during the script: give exactly that mana and add the fact that nothing is left
- **Cumulative upkeep, echo** and "sacrifice it unless you pay": one case pays, one case declines (`payment cancel;`) and shows the permanent in the graveyard.
- "Creatures you control **that are enchanted** get ..." is more than the host of the Aura: give A a second creature with another Aura (*Holy Strength*) and a third one without; the same for a trigger of such a creature.
- "Enchant **artifact or creature**": one host is a noncreature artifact, another one a nonartifact creature. An artifact creature proves neither half.
- "Loses **all** abilities": take away something that is no activated ability: the bonus that a lord gives to another creature, or flying.
- **Buyback, kicker, casualty, conspire, bargain, awaken** and other optional costs: one cast pays, one cast does not (buyback: the card goes to the graveyard). With **awaken** the spell also does its normal effect: show that in the awaken cast itself, not after a normal cast that has already done it.
- "put a counter on each of **those** creatures": a creature of the other player that survives and gets none.
- **Two landcycling abilities in one line** ("Swampcycling {2}, mountaincycling {2}"): the numbers most often do **not** follow the printed order (Igneous Pouncer, Sanctum Plowbeast: `ability printed 2` is the first one, `printed 1` the second one; Valley Rannet: `printed 1` is the first one). "chosen object is not eligible" means: swap the two numbers. Use both, each with a card that only its own search can find.
- **Battalion** and other conditions on one attack: two turns in one case: an attack with too few creatures and one with enough.
- "**You may** counter target spell unless its controller pays": the "may" comes first; with "no" nobody pays.
- **Champion a KIND**: three things: the exiled card stays in exile while the champion lives; it returns when the champion leaves; without another KIND **of your own** (the opponent has one) the champion is sacrificed.
- "if two or more ... **entered the battlefield under your control** this turn": let the opponent get permanents in the turn in which you have too few (Raise the Alarm by B).
- An opponent's enchantment in your turn: **Military Discipline** is an Aura with flash (constellation of cards you control must stay silent).
- "your **second** spell each turn", "your third card each turn": two cases: one with exactly two (three) and one with a third (fourth) one too: still one trigger.
- "Creature **tokens** you control have ...": a nontoken creature of yours without it; "**Zombie tokens**": also a token of another kind.
- **Replicate**: `choice 0 = 1;` in the cast is the number of payments; after the new target of the copy is chosen, the **active** player passes first. One more case casts it without replicate: no copy.
- An Equipment whose text gives **two quoted abilities** (Diviner's Wand, Thornbite Staff): the Equip number is one higher than `./scn show` says (`printed 4`, not 3).
- After a `choose` for an attack trigger the script is still in the declare attackers step: pass the trigger, then two more passes, `B block []`, then the passes of the following steps. `./scn trace CASE` counts them.
- Flashback of a spell whose first cost has {X}: write `variable x = 0;` in `choosing` also for the flashback cast (Molten Note).
- An additional combat phase: one case that only passes priority after the spell and states `turn.phase = combat;` proves it best (Overpowering Attack).
- "At the beginning of the **next end step**" (return, sacrifice): one more case that stops before it, in the postcombat main phase, with the old zone.
- **Learn** without a Lesson card outside the game takes three answers: `choice 0 = false;` (no Lesson), `choice 0 = true;` (discard), then the card `choice 0 = $junk;`.
- A card outside the game: `player A { outside_game = [oracle "ID"]; }` in the state block, and the answer names it `component "Sol Ring"` (Learn, wishes). In a fact it is `$materialized_component_1`.
- A cost that **another permanent offers** ("you may pay {0} rather than pay the mana cost for a spell you cast …", *Rooftop Storm*, *Fist of Suns*): `A cast $x choosing { mode_group 1 = [mode 701600]; };` takes the first offered cost, `[mode 701601]` the next one, `[mode 701591]` pays the mana cost. If no offer applies (used up this turn, wrong zone), the cast has no `mode_group` line.
- "Pay any amount of {E}", "pay any amount of life", "remove up to N counters": the answer is a place in the list of amounts, which starts with zero: `choice 0 = 1;` is none, `choice 0 = 3;` is two.
- Optional **collect evidence** is answered with `variable x = 0;` (no) or `variable x = 1;` (yes) in the cast line. A payment that the player cannot make is not offered at all, so give the mana if declining is the point.
- "Choose a card name": `choice 0 = "Shock";`. "Sacrifices all lands except three": the answer lists the lands to **keep**. An optional "you may pay ... and sacrifice a permanent" at resolution takes only the permanent (`choice 0 = $x;`), and `A payment cancel;` declines.
- "An opponent chooses …", "a pile of an opponent's choice" while a spell resolves: the caster first names the opponent, `A choose for $card choice 0 = B;`, also if there is only one, then `B choose …`. Without that line the run says "choice actor is not the decision authority". A pile of cards from a graveyard is answered with `1` or `2`.
- **Myriad** needs three players; the answer comes when the trigger resolves and names the player that the token attacks (`A choose for $x choice 0 = C;`), not `true`.
- **Fear**, intimidate, "can't be blocked except by ...": besides the refused block one legal block by a creature that may (an artifact creature, a black one).
- A partner that must show an equip or a cast: pay with lands and state them `tapped = true`, else `C3-action` says that the equip can be removed.
- A Vehicle that is not crewed has no power and toughness (208.3): crew it before you state them.
- "**Nontoken** artifacts you control ...": also a token artifact of yours that stays as it is (*Prosperous Innkeeper* makes a Treasure).
- "if **a source you control** would deal damage": also a source of the opponent in the same state (*Shock* by B), and its damage is not changed.
- "the number of **tapped** creatures you control", "an **Army** you control attacks": also an untapped creature, an attacker that is no Army.
- **Madness**: discard it by an effect or as a cost (*Oread of Mountain's Blaze*, *Tireless Tribe*: `activate ... hold choosing { discard = $card; };`, `hold` stands before `choosing`; the ability itself with exactly declared mana so that the land for the madness cost stays untapped).
  The first `choose` of the trigger names the card (`= $card;` casts it, `= [];` puts it into the graveyard: one case each), the second one its target.
- "At the beginning of **enchanted player's** draw step / end step": show the same step of the other player without the trigger: let the game go on to it, or start before it.
- "**Double** the number of counters", "double its power": never start with 1 counter or power 1 and never with a creature whose power equals the printed bonus: 1 to 2 is also "+1". Start with 2 or 3.
- **Domain**: the number of lands must differ from the number of basic land types: two Forests, one Tropical Island, and lands of the opponent with other types.
- **Cumulative upkeep**: pay it once with **two** age counters (`counters = {"age": 1};` in the state), with exactly that mana, and state `A.mana[0].amount = absent`, or count the tapped lands.
- **Affinity** and other cost reductions that count permanents: exactly the reduced mana, `A.mana[0].amount = absent`, and one such permanent of the opponent. A short case that ends after the cast is enough.
- "Creatures you control gain X", "whenever **a KIND you control** attacks": another creature than the source must show it, and for the trigger also one of **another KIND** that attacks without it.
- "**Red** instant or sorcery": a spell of another color too. "**KIND** you control have ABILITY": an illegal case with a creature of another kind.
- "That player sacrifices a permanent": the other player has one too, and it stays.
- **Behold a KIND**: once with a card in the hand, once with a permanent on the battlefield.
- "if a permanent left the battlefield **under your control** this turn", "if you control three or more ...": let the opponent fulfill it first; nothing happens.
- "becomes the target of **a spell**": an ability that targets it first (*Prodigal Sorcerer*) does nothing, then a spell does.
- "If you control it, but **another player owns it**" and "return it under **its owner's** control": give A a creature with `owner = B; controller = A;`.
- "whenever an enchantment you control enters **and whenever you fully unlock a Room**" are two triggers: cast half of a Room in one turn (`mode_group 1 = [mode 1]`), unlock the other door in the next one (`A activate $room ability printed 4;`). Both abilities of the Room may want an order: `choice 0 = ordered [1, 2];`.
- A mode that a **triggered** ability chooses is answered by a `choose` line with its number: `choice 0 = 1;`, `= 2;`.
- A trigger in the upkeep or at an attack that asks for a payment or a sacrifice first needs a pair of passes, then the `payment` or `choose` line.
  (`B.mana[0].amount = absent;`), else a smaller amount would pass too.
- Strive ("for each target beyond the first"): choose **three** targets, else a flat extra cost would pass too. Pay with exactly enough untapped lands and state that all of
  them are tapped.
- "Its owner puts it on their choice of the top or bottom of their library": the owner answers `choice 0 = true;` for the top, `= false;` for the bottom.
- An "it has ended" case also needs a fact for the spell itself (`$first.zone = A.graveyard;`), else `C3-action` says that its cast can be removed.
- "All Slivers have ...", "creatures you control have ...": prove who does **not** have a granted activated ability with an illegal case: first a legal activation by a creature
  that has it, then the same by one that has not, with mana for both. That its power stays the same proves nothing.
- A granted ability **mostly** counts after the printed ones: a card with one printed ability that also gives itself the ability uses `ability printed 2`, a card without text `printed 1`.
  The mana ability of a basic land counts too: a Mountain with a granted ability uses `printed 2`. A line with only keywords counts among the printed abilities, but on a card or a token with **only**
  keywords (Squirrelanoids with deathtouch, a token with flying or changeling) the granted ability, or the token's own activated one, is `printed 1`. `./scn trace` does not show the number. Some have it as `printed 1` all the same (Emrakul's Messenger with Path of Annihilation,
  Turtleshell Changeling with Spectral Sliver): if a number is refused as `unknown_ability`, take the other one.
  A paragraph that only gives the ability ("As long as ..., this creature has "{T}: ..."") may take the number itself: Mul Daya Channelers uses `printed 3`. Run a **legal**
  case with the number first, because an illegal case with a wrong number is refused too. Ghired, Mirror of the Wilds and Trazyn the Infinite use `printed 1` too.
- Unleash: the answer is a number, `choice 0 = 1;` with the counter and `choice 0 = 0;` without it.
- "During your turn ..." and other effects that go on and off: show both in **one** case (attack with the bonus, then the turn of B). A case that shows only "off" passes
  without the text (`C1-blank`).
- A case whose point is that a player cannot pay (a cost reduction that does not apply; the card itself as the payment for "sacrifice **another** creature"): write `cannot pay` in its proof line, else `C5-payment` rejects it.
- "Any opponent may have it deal 4 damage to them": **yes** is the empty answer `B choose for $card choice 0 = [];`. **No** is `A cast $card hold;`, two pairs of passes, then
  `B cancel decision;`. Show both.
- "Dinosaur spells you cast cost {1} less": also cast a spell that is not reduced. Pay it by **automatic** payment with exactly enough untapped lands and state that all of them
  are tapped. Lands tapped by hand prove nothing: too much mana is accepted.
- `A cast $x;` and then a `choose` for the **target** of its enters trigger: the trigger is still on the stack, so two passes resolve it.
- A Saga that is cast needs two pairs of passes: one for the Saga, one for its chapter I trigger. Before that, `A cast` of a creature is refused with `sorcery_timing`.
- "Whenever you cast ..., you may pay": the cast runs on to the question. After the answer the **spell** is still on the stack and needs two passes.
- "That much", "that many": let the number be another than 1 and another than the numbers in the text, else the case does not show it.
- "Time travel": every answer names the resolving source, also for other objects. Each object takes two answers: whether to change it, then add or remove.
- "Creatures that player controls **attack you if able**" (*Taunt*): refused cases alone leave `C2-point effect`, because the text has a target. Add a legal case with three players: you goad the creature first
  (*Red Death, Shipwrecker*), then it attacks you. That is legal only because of the card (508.1d, 701.15b).
- "Cast the copies" (*Mnemonic Deluge*): `A choose for $card choice 0 = $created_copy_N;`, then the line for the target of that copy, once for each copy.
- "Target creature can't attack": the refused attack alone is not enough. Add a legal case in which a creature that must attack each combat (*Red Herring*) stays at home.
- "Target creature can't block this turn": the refused block alone is not enough (`p2:effect`). Add a legal case with Lure on another attacker: that creature need not block it,
  and another creature does.
- An artifact or a creature that makes mana and also becomes or is an attacker: automatic payment can tap that same permanent. Activate the other mana sources by hand
  (`A activate $w1 ability printed 1;`) before you use its ability.
- Never expect which of several possible lands automatic payment taps: that is a choice of the engine and no rule. Give exactly the lands that are needed and expect
  all of them tapped. To show that a land entered untapped, let its controller need it for a payment.
- "Spells of a kind cost {1} less": no `payment` lines, because they accept too much mana. Give lands of one type, exactly enough for the cheaper spell and for a second spell
  that is not reduced, and expect all of them tapped.
- "Creatures you control with X have ..." and "as long as ...": one case in which the creature or the player does not have X, and the effect is missing.
- `C2-point pN:effect` for a trigger with a target, although your case proves it: cast with `hold` and write the passes. Without `hold` the copy without the effect settles
  earlier, and the passes after it run into combat, so the control has no answer.
- **A number that the text counts must differ from the simpler number that an engine could use instead.** "The number of opponents being attacked": attack one of two opponents, because with every opponent attacked "the number of opponents"
  passes too. "Creatures you control": give the opponent another number of creatures. "Differently named lands": control two lands with one name.
- A coin flip that a player calls ("flip a coin", "if you win the flip") asks for the call first: `A choose for $card choice 0 = true;`. Without this line the run ends with `decision_pending`. This is no reason to park.
- A die roll, a coin flip or a choice at random: write `seed = 1;` in the header, above `covers`, and fix the facts of each row of the table by the rules. Then
  `./scn seeds CASE` tries 3,000 seeds in a few seconds and names up to three that give your facts, also in the copies of `scn check`. Write one of them into the
  header. If there is none, read the script again; then leave the row out and name it in your report. Never look for a seed by hand. The result depends on the `id` of the case as well: the same
  seed gives other flips under another name, so look for a seed for each case. Prove a row by facts that no other row can give.
- `./scn run NAME` runs every case whose name starts with NAME, so start each case name with the name of the card. The full case name runs one case. `./scn run "Full Card Name"` always finds the card,
  also with an accent ("Glóin").
- "Take the initiative": cast with `hold`, three pairs of passes, then the dungeon choice, two passes, and the search of the first room.
- "You may tap or untap target ..." is one choice: `choice 0 = tap;`, `untap` or `decline`. There is no yes or no line before it, and `decline` does nothing.
  It is chosen on resolution (Twiddle), so it is a line of its own: inside `choosing` it is ignored without an error.
  "You may choose not to untap this" in the untap step: `choice 0 = untap;` untaps it, `tap` keeps it tapped (`true`, `false` and `decline` are refused).
- A planeswalker on the battlefield starts with `counters = {"loyalty": 5};`. One loyalty ability for each turn (606.3), so most abilities need their own case. Attack a planeswalker: `B attack [$x -> $jace, $y] at A hold;` (`$y` attacks the player).
- A **battle** (Siege) on the battlefield starts with `counters = {"defense": 4};`. Its controller attacks it with `A attack [$x -> $siege] at B;` (`at $siege` is refused with `illegal_defender`; that is the form, no fault). In a two-player game the protector needs no line. When the last counter is gone, `A choose for $card choice 0 = $card;` casts the back face, and a permanent face needs one more pair of passes. State what is left as `$card.counter["defense"] = 1;`, and as `.counter["loyalty"]` for a planeswalker: `.defense` and `.loyalty` show the printed number in this engine (parked with *Invasion of Dominaria*).
- `$created_ability_N` counts the abilities that are on the stack at the end, not the triggers of the game: when the first one has resolved, the next one is `_1` again.
- After a player has lost, state only the result of the game (`result.A = win;`), no facts about the cards of the loser.
- `result.B = loss;` exists only when the whole game has ended. With three players the game goes on: `B.participation = lost;`, a permanent of the player who lost is gone (`$bs.zone = absent;`, 800.4a), one of the third player is still there, and `result.ended = false;` (*Vraska, Golgari Queen*).
- The end of "until end of turn" is not required. A case that does show the end also needs a fact from the time when the effect was active, for example damage.
- `p3:amount:count` for "up to two cards" that are chosen when the ability resolves: give a list with one object more, by its variables, and expect `illegal;`. If that is a script error, skip it with this reason.
- "As an additional cost ... pay {4} or sacrifice an artifact or creature" has no mode: `sacrifice = $x;` (or `discard`) chooses that way, a plain cast without it pays the mana or
  the life. One case with one copy of the card for each way proves all of them. A land that returns to the hand as a cost is a list: `return = [$x];`. "Return this creature to its owner's hand:" always names the source itself, also beside a target: `choosing { target_group 1 = [$t]; return = [$card]; }`, else `cannot_pay`. "{T}, Sacrifice a Treasure:" also names it, `sacrifice = $created_token_1;`, when there is only one (Glóin).
- An illegal case for a granted ability ("All Slivers have ...", a creature that is no Sliver activates): the permanent that grants it must still be on the battlefield at that
  moment. If it was sacrificed or returned before, the activation is refused for the wrong reason, and the tool does not see it.
- `A payment activate $x;` takes only the name of the source, no `ability printed N` and no color.
- A trigger with two targets of different kinds: one line for `choice 0` and one line for `choice 1`. "Up to two target creatures" is **one** answer: `choice 0 = [$a, $b];`.
- `target_group N` counts only the targets of the **chosen** modes: with mode 3 alone its target is `target_group 1`, not 3. A player is a target like an object: `target_group 1 = [B];`, inside `choosing`, not `targeting B`.
- The mode of a modal **trigger**: `A choose for $card choice 0 = 1;` takes the first mode. The target is the next line.
- Three triggers at the same time, each with a target: after the `ordered` line every target line names `$created_ability_1`, not `_2` or `_3`.
  With two triggers of different cards the second line can name `$created_ability_2`: `./scn trace CASE` shows which one asks.
- "Entered this turn", "came under your control this turn": every permanent of the state block counts as entered **this** turn in the opening turn, also with
  `controlled_since = before_current_turn`. This is the start of the script and no fault of the card. By the rules it did not enter this turn, so no expected fact may rest on it: the reader will not agree.
  Let the players pass to the next turn first (`upcoming = [A, B]` gives A the next turn too), also in a short case that only shows flying. Then show an old permanent and one that really enters in the script.
  A **count of the turn** ("if you had two or more creatures enter the battlefield under your control this turn") does not see the state block at all: cast those creatures in the script.
- Power-up ("Reduce the cost by its mana cost if it entered this turn"): cast the card and use the ability in the same turn for the reduced cost, **and** use it with a card from the state
  block in the **next** turn of A (`upcoming = [A, B]`, `A attack [] at B;`, four pairs of passes) for the full cost: with exactly the lands for the full cost, all `tapped`, and refused with one land less (Ultron Drone).
- A state block cannot start in a combat step (`requires a stable noncombat priority boundary`). Start in the main phase and attack in the script.
- Overload: `choosing { mode_group 1 = [mode 1]; }` is the normal cast (with the target), `[mode 2]` the overload (without a target). The mode is asked also for the normal cast.
  Populate asks for the token also when only one fits: `choice 0 = $created_token_1;`, no brackets.
- When a card has another way to cast it, the tool can ask for the mode also if only one way is possible: `mode_group 1 = [mode 2]`. If the run says "spell did not offer the declared mode
  choice", most often the mana is missing: declared mana goes away at the end of each step. Or only the normal way is open (a Trap whose condition is not true): write a plain cast without `mode_group`.
  From the hand the creature of an Adventure needs `mode_group 1 = [mode 1]`, the Adventure `[mode 2]`. The creature of an Adventure that you cast from exile is the exception: plain `A cast $x;`.
  The front face of a card with a land or a spell on its back takes no `mode_group`.
- An illegal case and its partner differ in at most three statements (`L7-partner`), and the lines of the state count too. The main case is almost always further away, or has two copies of the card. So write the
  legal partner from the start as its own short case: the same state, the same script, one word different, and in both exactly the mana of the one spell. If the script casts twice, state in the partner what
  both casts did (`C3-action`).
- A part that no card of the kit can show ("if it has toxic", "target creature with horsemanship"): write everything else, bring the card to `CHECK PASSED`, and name the
  missing helper in your report. Do not try to park a case that passes. The lead adds the helper to the next kit.
- "Create an X/X token" with a condition: a token made in error with X = 0 dies unseen, so the false condition proves nothing. Put a Glorious Anthem (or another bonus) on the
  battlefield in that case, so that a wrong token would stay.
- "Distribute N counters among any number of creatures you control", or damage divided, when the choice comes on resolution or for a trigger:
  `A choose for $card choice 0 = division [$a: 1, $b: 1];`. At a cast it is `target_group 1 = [$a, $b]; divisions 1 = [1, 1];`.
- "At the beginning of their next draw step, unless they pay {2} **before that step**" (Glass Asp): after the trigger has resolved, the player pays with priority: `B take special_action;`, without a `payment` line.
  The lands untap in the untap step (502.3), so a short case shows them tapped directly after the payment.
- "Look at the top card of your library. If it is a land card, you may put it onto the battlefield": one line, `choice 0 = $top;` for yes and `choice 0 = [];` for no.
- An empty last attack or a "nothing happens" end step draws `C3-action`: let the script go on to the next draw step and state the drawn card.
- "You may tap two untapped creatures. If you do", "unless that player sacrifices it": first `choice 0 = true` or `false`. If only one object fits, no second line follows.
- An upper limit of a choice ("a spell with mana value X or less from your hand", "a card with power 2 or less"): declining proves nothing. Write a refused case that names the object **outside** the limit, with the legal choice as its partner.
  Only if this is an error of the script, use the number. **The numbers of the offer follow the alphabet of the names**, on the battlefield and in a look at the top cards; the order in the state or in the library has no effect. In a search for a kind of card this is not certain. In a choice of several cards with a limit on their **total** mana value (*Smelting Vat*) the numbers start with the top card of the library. Give each object **outside** the limit a name that comes
  first (`$a_big`), the right one a later name (`$b_small`), and answer `choice 0 = 1;`. The fact that `$b_small` moved proves the limit. This does not work for the target of a trigger: write an illegal case that names the bad target, with a short legal partner.
- "+X/+0, where X is this creature's power": give the creature another power than printed (a +1/+1 counter), else a fixed number passes too.
- "You may tap any number of untapped creatures you control. If you do": `choice 0 = true;` and then `choice 0 = [$x, $y];`.
- "Unless its controller pays 3 life", "unless its controller has this creature deal 4 damage to them", on resolution: `B choose for $card choice 0 = true;` pays or takes the damage, `= false;`
  declines. A `payment` line is only for mana. Without the line the run ends with "activation settlement suspended for a card-name choice with no following choice action".
- A Vehicle that is not a creature has **no** power or toughness (208.3): `$ship.power = absent;`. Crew it before you read "+3/+0", and in the same turn. To crew a blocker in the turn of the other player, write `hold` and the passes: without it the run ends with `ENGINE FAULT: turn advance reached unavailable non-block priority`, which is no fault of the engine. Bolster asks for the creature even if only one fits.
- Bargain: `choosing { choice 0 = true; sacrifice = $y; }`; without the `true` the cast is refused ("chosen object cannot pay the additional cost"). A cast with an empty target list (`target_group 1 = []`) wants `hold` and two passes.
- Cipher: the carrier deals combat damage (after the block two more pairs of passes), then `A choose for $carrier choice 0 = 1;` casts the copy, and `A choose for $card` (the exiled card, not the carrier) names its target.
- Casualty: `A cast $x choosing { mode_group 1 = [mode 2]; sacrifice = $y; };` pays it, `mode_group 1 = [mode 1]` declines. The copy resolves first; the spell itself needs two more passes. A spell that is cast
  during the resolution of another one needs two passes of its own, too. Craft: `choosing { exile = $x; }`. Two cascade triggers need `ordered [1, 2]` right after the cast (else `decision_pending`).
- Ward with a discard as its price: `B choose for $x choice 0 = $h;` discards, `B cancel decision;` declines. Ward with a sacrifice (*Vein Ripper*, *Ulamog's Dreadsire*): `B choose for $x choice 0 = [$y];` sacrifices (a list with the name, no number), `B payment cancel;` declines. Ward with life: `B payment auto;` or `B payment cancel;`.
- "Shuffles ... into their library, then draws": `A.library.identity_epoch = 1;`, for each player who shuffles.
- Ascend: a state that already has ten permanents gives no city's blessing before the first action. Start with nine and let the tenth enter in the script (play a land).
- "Choose a creature type": `A choose for $card choice 0 = Bear;`, a bare word with a capital.
- A Saga line with a list ("**II, III, IV** — ..."): each number needs a case that reaches it. Start with `counters = {"lore": N}` one lower, or let several chapters trigger at once (`ordered [1, 2, 3]` is refused when one is missing).
- A card with two faces has no removal control and no amount control: state each printed number yourself ("create **three** tokens": all three, and `$created_token_4.zone = absent;`).
- Two chapter abilities at the same time: `ordered [2, 1]` lets the first one resolve first. Targets are asked in the order in which the triggers go on the stack.
- "You may return another permanent you control" (Aviary Mechanic) takes a list without `true`: `[$x]` or `[]`. With "**If you do**, you gain 3 life" after it (Geothermal Kami) it is `true`, then the object, or `false`.
- "Whenever you cast a red spell or a Mountain you control enters": cast the spells **first** and play the land after them. A land that is already there can pay, and `C6-spare` fails (the Staffs of the Magus cycle).
- *Invasion Reinforcements* with flash is a good Ally or Warrior of the opponent, but its own trigger makes an Ally token: "another Ally you control enters" then triggers **twice** under its controller, and one more pair of passes is needed.
- `$created_ability_1` has no name in a `.check` file: leave it out of `stack.objects`. To show that a trigger was put on the stack, use the facts after it resolved.
- "Whenever you cast a creature spell, you may pay {1}" with a spell that costs nothing (Memnite): `A cast $m1 hold;`, two passes, then the payment lines. Without `hold` the payment line is refused (`sorcery_timing`) (Customs Depot). With a target the `choose` line comes first and no `hold` is needed (Equilibrium).
- "You may put three +1/+1 counters on target land you control. If you do, ..." (Noyan Dar): the target first, two passes, then `choice 0 = true;` or `false`. It is not a payment: `A payment auto;` is refused.
- A trigger with "you may pay" that comes from a sacrifice through a **mana ability** (*Ashnod's Altar* and *Sorcerer's Broom*): without a payment line the engine pays by itself, also with the new {C}{C}, and the effect has already happened. A payment line right after `A activate $altar ...` belongs to the activation
  (`A payment cancel;` takes the activation back). To pay or to decline by hand: `A activate $altar ...; A payment auto;` and then, **without** passes, the payment lines of the trigger (`A payment activate $w1; ... A payment commit;` or `A payment cancel;`). *Welding Jar* or *Thallid Soothsayer* with `hold` is simpler.
- "Sacrifice a permanent unless you discard a card" with a card in hand: if `A cancel decision;` is refused, it cannot be declined in a script (known limit of the runner, Bebop & Rocksteady). Show the discard with a card in hand and the sacrifice `[$land]` with an empty hand, and park the third case at once.
- A legal case that only shows that an activation or a cast is **allowed** (the partner of an illegal case): write `hold` at its last action if the ability asks a question while it resolves ("You may choose new targets for the copy"). Without `hold` the script stops at that question, and the reader cannot see that.
- A spell that wins or ends the game: state `result.A = win;` and nothing about that spell afterwards. The game ends immediately (104.1), so the spell never reaches the graveyard.
- "Whenever **this creature or another** [kind] you control enters / dies": prove one event of the source and one of the other object. The word "another" itself changes nothing here, and `scn check` does not ask for it.
- Rule numbers for `covers`: read each one with `./scn rule` before you cite it. Often mixed up: 701.16a is Investigate, 701.17a Mill, **701.20a Reveal, 701.21a Sacrifice**, 701.26a Tap and Untap. An activated ability that takes its own card out of the graveyard, the hand or exile works there because of **113.6m**; 113.6k is about trigger conditions.
- "**Another** target ..." refused for the card itself: 115.1 and 601.2c. Rule 115.5 is only about a spell or ability on the stack that targets itself.
- "You may cast **[kind]** spells from the top of your library / as though they had flash": show that a spell of another kind is refused. A land proves nothing (it can never be cast), and an instant proves nothing about flash.
- "You may [pay, tap, sacrifice]. **When you do**, ...": like "If you do", it needs one case in which the thing is **not** done and nothing happens (`A payment cancel;`, `A cancel decision;` or `choice 0 = false;`, then two passes). "You may pay {1}. When you do, ... target": the engine asks for the payment at once: `A payment activate $l; A payment commit;`, then the `choose` line for the target, then two passes. No `choice 0 = true;` (Escape Protocol, Tolarian Kraken).
- "You may sacrifice a creature. **When you do**, ... target" (Shrapnel Slinger): `choice 0 = true;`, then the object (for some cards as a list `[$x]`), then the target of the reflexive trigger, then two passes. With exactly **one** candidate: see 603.12 in the
  list of the open questions below.
- "You may sacrifice ...", "you may exile eight cards ..." on resolution, declined: `A cancel decision;`. If the question comes from an enters trigger, cast with `hold` and give two pairs of passes first; without `hold` the run stops with "suspended for a rules choice". The line `choice 0 = [];` is refused there (`illegal_object_decision`), and a case
  that stops at it proves nothing (Promise of Aclazotz, Emeritus of Ideation).
- "You may attach an Equipment you control to it" (Vow to Erebor): `A choose for $card choice 0 = [$axe];`, a list, without `true` before it.
- `PASS refused: object-group answer is outside the pending choice` is a good refusal if the legal partner answers in the same form. If the run calls it a **setup error** (Black Sun's Twilight), it is no proof. Make a legal case in which the not
  eligible object is the only one, and state that it stays where it is.
- A choice of **one** object on resolution that is not eligible (`choice 0 = $six;` for "a spell with mana value 5 or less") is refused as `illegal;` on both boundaries, so
  an illegal case and its legal partner can show the limit.
  **Searches** are refused in the same way since Landing 21 ("outside the pending choice", "chosen object is not eligible"): a wrong card in the library, a fitting card in the graveyard and a fitting card in the library of the opponent each give an illegal
  case with a legal partner that ends right after its choice. The refused choice must be the last line. For some cards "you may put a green creature card from your hand onto the battlefield" (Norwood Priestess, Jhoira, Dragon Arch) still gives a **setup error**
  for a wrong card: then write a legal case in which only the wrong card is there, `true` and no object line, and the card stays in the hand.
  For a search a card of another name that stays in the library is enough, or let a
  search with only wrong cards find nothing (no `choose` line). A replaced case gets a new name.
- "Search for **up to X** cards, where X is the number of ...": a case that takes exactly X cards does not show that X is not higher, and one card too many is a script
  error. Add a small legal case with **X = 0**: only objects that must not count are there (untapped ones, those of the opponent). Cast the card with no `choose` line; the cards stay
  in the library and `A.library.identity_epoch = 1;`. If the engine counted one of them, it would ask and the case would stop.
  If the card itself counts, so that X is never 0: let its trigger wait on the stack (`hold`, two passes) and destroy the card in response, then X = 0. End with two passes, so that a wrong X stops the script.
- "X is the power of the creature tapped/sacrificed this way": this creature's power must differ from the power of the card itself and of every other creature in the case.
- A refused **number** during a resolution counts as a script error, and so did a refused **list** before kit K15 (a list of variables is now refused as `illegal`; try it). If an illegal case cannot show the limit of a search or a choice, show it in a
  legal case: the object outside the limit is there, and the search finds nothing, or the choice takes the right object only.
- Answers on resolution: one card to discard is `choice 0 = $x;`, a sacrifice is `[$x]`, and "each player discards" asks each player for a list
  (`[$x]`).
- Never answer `true` to "you may do X" when X is impossible (no creature to sacrifice, no land on top): the rules do not allow that answer (608.2d), but the engine takes it. Show the "may" with `false` while X is possible.
- "Look at the top card of your library. **If it's a land card**, you may ...": with a card of another kind on top the rules give no such question (608.2c). Write no answer for it, not even
  `false`. The engine asks nothing there since batch 32, so a card of another kind may be part of any case.
- "Whenever **this creature or another** Ally you control enters": the text without "another" means the same, so no case is needed and this kit does not ask for `limit:another` there. An older kit does: skip it with this reason.
- **An answer that opens the next question** (repaired in batch 32): (a) "you may sacrifice a/another X. **When you do**, ... target ..." with exactly **one** X that fits: the yes sacrifices it by itself, and the next line names the target:
  `A choose for $card choice 0 = true; A choose for $card choice 0 = $target;`, then two passes. With two or more X the sacrifice is a line between them. (b) After `choice 0 = tap` or `untap` (Twiddle) the target of a trigger follows in the same way:
  `A choose for $card choice 0 = $target;`. (c) After the payment of "you may pay. If you do, put **your choice of** A, B, or C counter": write the line for the answer. If (c) still ends with
  `no pending object choice`, park it with `--kind harness --rule 608.2d` and do not search for another form.
  Two more forms failed before batch 32 and were not tried again: "surveil 1, then you may return a land card" (*Deeproot Wayfinder*) and yes to "you may sacrifice it. If you do, proliferate"
  (*Cacophony Scamp*), both 608.2c. Write the line for the answer and run it once; if it still ends with that message, park it in the same way.
- "Look at the top card. You may put that card into your graveyard": a list, `choice 0 = [$x];` or `choice 0 = [];`, not `true` or `false`.
- `chosen value is not eligible` at a "you may put, exile or cast ..." on resolution: some cards ask for a yes first. Write `A choose for $card choice 0 = true;` and then `A choose for $card choice 0 = $x;` without brackets
  (Shadow Kin "you may exile", Airlift Chaplain "from among the cards milled this way"). For no: `choice 0 = false;`. Try both forms before you park.
- "Choose target creature **of an opponent's choice**", "an opponent chooses target creature": no `targeting` in the line. Write `A activate $card ability printed 1;` and then
  `B choose for $card choice 0 = $x;`.
- "{3}, {T} or {B}, {T}: ..." (602.2b, repaired in batch 32): write one case that pays with the color and one that pays {3}, each with exactly this mana.
- "You may discard a card. If you do, ..." on resolution: `choice 0 = false;` declines; `choice 0 = true;` and then `choice 0 = $x;` discards. Some cards ask in one step:
  `choice 0 = $x;` or `choice 0 = [];`. If one form is a setup error, use the other.
- Several casts of different colors from lands: the automatic payment of the player view can take other lands than the native one, and a later cast is refused there only
  (`PlayerView action binding: InvalidAction`, `intent=Some(CastSpell`). This is no fault, do not park it. Declare the exact mana, give each color one land of its own, or pay by hand:
  `A cast $card hold;`, then `A payment activate $plains_1;` for each land and `A payment commit;`.
- Printed flying: the shortest proof is Fault Line in a legal case (`$card.zone = battlefield; $card.damage = 0;`, and damage to a ground creature: a dead
  creature has no damage either). It needs no refused case and no partner.
  A creature that "can block only creatures with flying" (Cloud Sprite) does the same: its block of the attacker is legal only if the attacker flies.
- "Gains flying", also intimidate, fear and shadow: give the attacker that gains it Lure (or use another "must be blocked" creature). A block with no creature is then legal only if it has the ability. A refused block
  alone often does not satisfy `p2:effect`.
- Give each library at least one card more than the script draws. Only then a wrong extra draw shows, and `scn check` also runs the card with one more draw. A player who draws from an empty
  library loses at the next check, and the case ends early.
- A land that asks "you may reveal" takes a mode: `choice 0 = 2;` reveals and `choice 0 = 1;` declines, not a payment line. Without such
  a card in the hand some lands ask (then `1` is the only answer) and some do not: look with `./scn trace`.
- Two piles: after the opponent has separated the cards (`B choose for $card choice 0 = [$c1, $c2];`), the player who takes a pile answers `choice 0 = 1;` for the listed and `2` for the other pile (*Fortune's Favor*); if that is refused, `choice 0 = false;` for the listed
  pile ($c1 and $c2) or `true;` for the other one, and the pile that is not taken can need `choice 0 = ordered [$c3, $c4];`. Without the last line the ability stays on the stack and no error says so.
- Costs: two cards that are discarded are `discard = $x; discard = $y;`. A card that is revealed is `sacrifice = $card;`. "Two mana of different
  colors" is `mode_group 1 = [mode N]`, one mode for each pair of colors. "N mana in any combination of colors" too: the combinations count in the order WWWW, WWWU, ... GGGG (four mana: WUBR is 21, GGGG is 70; two mana: WW is 1, WU is 2).
- A land or creature that you sacrifice or return as a cost can give mana first. Let it start tapped, else `C6-spare` stops the check.
- Colors in a fact are lower case (`[red]`), creature types are capitalized (`[Bear]`). `$x.card_types`, `result.A = win;` and `A.lands_played` are facts too.
- To show "must block", give a second attacker "all creatures able to block it do so" (Elvish Bard): then the block is legal only with your card.
- An enters trigger **without a target** ("you may pay", "you may search", "sacrifice ... unless"): the cast without `hold` runs on to its question. Write the answer as the next line, no passes. A trigger **with a target** asks for the target first; after that line two passes are needed.
- A cast without `hold` also resolves the triggers that it causes and that need **no choice**, such as a death trigger. Do not write passes for them; write only the
  `choose` lines.
- A legal case in which nothing happens passes without the card's text, so the tool refuses it (`C1-blank`). Put "nothing happens" facts in
  the main case, with a second object or a second event.
- "You may pay ... If you do" and "unless you pay" (mana) are answered with a `payment` line, not with `choose`. **Recipe:** first the declined payment with `A payment cancel;`, later in the same script
  the paid one **without any payment line**: the engine pays by itself from the declared mana. Write `A payment auto;` only if the run without it stops at the question, because `C3-action` calls it
  unused in most cases. If lands pay, name them: `A payment activate $land; A payment commit;`. After either answer the spell or the trigger that asked still needs its passes. A player
  who has no mana and no untapped source is most often not asked ("payment action has no pending payment", for example Rhystic Syphon: take the line out), but some cards want the line `B payment cancel;` also then. Give this player the mana, so that `cancel` is a real choice. If there is no mana to pay ("you may remove a counter. If you do"), some
  cards want `choose ... true`, others (Sun Droplet, "remove three counters from it") the `payment` line: if one is refused, try the other one once.
- "You may pay {X}. If you do": first the number, `choice 0 = 2;`, then payment **by hand** (`A payment activate $i1;` ... `A payment commit;`) or `A payment cancel;`. `A payment auto;` stops the player view there (a fault of the engine).
- Restricted mana ("Spend this mana only to cast ..."): the refused case makes the mana by hand and has no other untapped source. In the legal case leave out the explicit activation when the engine would tap the source by itself (`C3-action`). The same holds for every other helper source of mana: activate it by hand only when automatic payment would take another one.
  Lands that only count for something (snow permanents, "a land you control could produce") start tapped (`C6-spare`).
- "Nothing happens on the other player's turn" needs a script that really gets past that step. If you leave out the empty attack, because `C3-action` calls it
  unused, the passes end too early and the case proves nothing. Keep the attack and add a fact from after the step, for example the card drawn on the next turn.
- `cannot_pay` at an activation or cast of A whose **effect** lets B pay ("counter it unless its controller pays {2}"), when B has no mana: this is no fault. The activation without
  `hold` ran on to B's payment. Write `hold`, the two passes and `B payment cancel;`.
- `A payment auto;` is only for **mana**, and for a cost of life that is asked together with mana.
  "Unless you discard a card at random", "you may discard your hand", "you may reveal it and put it into your hand"
  are answered with `A choose for $card choice 0 = true;` or `false`, one line for each question.
- "Add {C}{B}": `A.mana[0]` is the first printed mana, `A.mana[1]` the second one.
  Mixed mana has one entry for **each** printed symbol: "Add {C}{C}{R}" gives three entries with `amount = 1`. Only "Add {C}{C}" alone, or "three mana of any one color", is one entry with the whole number.
- The color of mana in the pool is `A.mana[0].kind = green;`, the number is `A.mana[0].amount = 2;`. "Any one color": make a second color once.
- `A.mana[0].amount = absent;` proves a payment only in the same step. After an `attack` or a pass into the next step the mana is gone anyway. Pay with lands and state
  that they are tapped, or end the script in that step.
- "You may cast a spell from your hand" (also "without paying its mana cost") during a resolution: `choice 0 = $spell;` names the card, without `true` before it. `choice 0 = [];` declines, also if no card fits; `false` is wrong.
  "with mana value less than or equal to that damage" (Glamdring): a legal choice of `$x` proves no limit. Write a refused case that names a card with a mana value that is one too high.
- "Search your library and/or graveyard for a card named X": after the `true` for "you may" comes a second question. `true` searches the library too (it is shuffled), `false` only the graveyard (no shuffle). Then the card.
- "You may cast target card ... without paying its mana cost" on resolution: `choice 0 = $spell;`, or `[]` to decline, not `true` or `false`.
- A generic cost can take the colored mana that a later spell needs. Declare mana for one spell only, or give one untapped land for each later spell.
- "Total power", "the greatest", "the number of": take values with which another reading fails. Two Phyrexians with power 6 and 3 and an artifact of mana value 6 do not show a **total**; one of mana value 8 does.
- "An opponent or a planeswalker they control", "you or a planeswalker you control": both halves are needed.
- "That player creates", "its controller draws": one case in which that player is **not** the player who cast the spell.
- Reconfigure: attaching is `ability printed N targeting $x`, unattaching is the next number, `ability printed N+1` (*Lion Sash*).
- "Greater than the damage", "if the result is higher": a die roll **equal** to the number needs its own case. Take the smallest number: with 1 damage an effect that does not happen can only be a roll of 1.
- "A card exiled **with this** creature/artifact" (607.2a): one more card of the right kind in exile from the start. A refused case chooses it, and its partner chooses the card that the permanent exiled itself.
- "**As you activate this ability**" and "as you cast this spell" count only at that moment: one case in which the opponent changes the number or the life total in response, and the effect stays as it was (601.2c, 602.2b and the rulings of the card).
- "For each +1/+1 counter", "for each Aura attached", "for each Zombie": put a thing of another kind there too (a charge counter, an attached Equipment, a Bear), which
  must not count. A list of types ("a Bird, Frog, Otter, or Rat") needs a case for each type.
- A counter as a cost ("{T}, Remove a counter from another permanent you control", *Xavier Sal*): no `choosing` line. The next lines name the kind and the object: `A payment remove "+1/+1" from $x; A payment commit;`, one `remove` line for each counter. If the cost also has mana and you pay from declared mana, `A payment spend colorless;` (one line for each mana) comes first, else the `commit` ends in `cannot_pay` (*Lieutenant Commander Data*: "{1}, Remove three counters from among creatures you control"). If only one object fits, no line is needed. `sacrifice = $x` works on some cards and is refused on others.
  If the cost names one kind of counter ("{G}{U}, Remove a +1/+1 counter from a creature you control", *Zameck Guildmage*) and these lines end in `cannot_pay`: `A activate $card ability printed 2 choosing { sacrifice = $bear; };` names the creature that loses the counter.
- "If this land would enter, sacrifice a Forest instead" (*Heart of Yavimaya*, *Kjeldoran Outpost*, *Lake of the Dead*) and "sacrifice two untapped lands instead" (*Lotus Vale*, *Scorched Ruins*): `A choose for $card choice 0 = 1;` or `= [1,2];`. The numbers count the permanents that may be sacrificed, in the order of the state. Object names are refused.
- Two replacement effects for one event (*Nemata, Primeval Warden* and *Kalitas, Traitor of Ghet*): `B choose for $kal choice 0 = true;` picks the effect of `$kal`. The player who is affected answers (616.1).
- "Put your commander into your hand from the command zone" (*Command Beacon*) asks which commander, also when there is only one: `A choose for $card choice 0 = $cmd;`.
- A mana ability with "choose a color" (*The Beacon of Kahless*): the colour stands in the activation: `A activate $card ability printed 2 producing green;`. A `choose` line is refused (`mana_source_unavailable`).
- "Each opponent chooses a permanent they control of each permanent type" (*Liliana, Dreadhorde General*): one `choose` line for each type that is there, in the order artifact, creature, enchantment, land, planeswalker. One list is refused.
- "Sacrifice it unless that player pays 3 life" and the like (*Nazgûl Battle-Mace*): `B choose for $bear choice 0 = true;` pays, `false` does not. `B payment` lines are refused ("no pending payment").
- The second of two triggers of one emblem is `$created_ability_2` in its `choose` line (*Teferi, Hero of Dominaria*).
- A choice that an emblem asks for outside a trigger ("you may untap up to two lands", *Dovin Baan*) names `$created_emblem_1`, one object in each `choose` line.
- "Put two cards from your hand on top of your library in any order" (*Jace, the Mind Sculptor*): one line, `A choose for $card choice 0 = ordered [$h, $c2];`. The first card that you name ends on top: `A.library.objects = [$c5, $c4, $c2, $h];` (bottom to top).
- "For each opponent, up to one target ..." on an **ability** (*Vronos, Masked Inquisitor*): there is no `begin_cast` for an activation. Write the other abilities and park this case (`--kind harness`).
- `adapter stopped: no answer in 60 seconds`: the engine never ends this case ("Remove X storage counters": *Dreadship Reef*). Try at most one other form, then park it (`--kind engine`).
- "Can't cast" for a time: a refused cast shows it, but `p2:effect` can ask for a legal case. Let the player cast a creature with cascade: the revealed spell is not offered (*Hope of Ghirapur*).
- For a payment that a cast trigger asks for (Underhanded Designs) the payment line stands directly after the `cast` without `hold`, with no passes between them. After passes it says "payment action has no pending payment".
- A choice of the **kind** of a counter ("move a counter", "for each kind") takes one bare word: `choice 0 = charge;`. A +1/+1 or -1/-1 counter has no such word: use a counter with a name of one word.
- **A keyword with a condition needs a case for each state**, or the reader returns the card. Evoke: a second copy that is cast for its mana cost and stays. Evolve: a creature that is not greater enters after one that
  is. Echo: after the payment a second upkeep in which nothing is asked (`upcoming = [A, A, B]`, `A attack [] at B;` and three pairs of passes, `turn.number = 4;`). "Create your choice of a Clue, a Food or a Treasure
  token": one short case for each choice with `$created_token_1.subtypes`.
- Landfall and "a land **you control**": B puts a land onto the battlefield in your turn with *Sakura-Tribe Scout*: `B activate $scout ability printed 1; B choose for $scout choice 0 = true; B choose for $scout choice 0 = $theirs;`.
- An ability that only **permits** something ("can attack this turn as though it didn't have defender") passes with a blank card. Use two copies: their triggers ask for an order, which a blank card never does (Skyclave Squid).
- Explore: a land goes to the hand without a question. For another card `A choose for $x choice 0 = [$top];` puts it into the graveyard and `= [];` keeps it on top.
- "You may pay {2}. If you do, sacrifice a token": first the payment lines, then `A choose for $card choice 0 = $created_token_1;`, without passes between them (Killer Service).
- Evoke: also the normal cast names its mode: `A cast $card choosing { mode_group 1 = [mode 1]; };`. `[mode 2]` pays the evoke cost (Mournwhelk, Aethersnipe). Offspring is the same: `[mode 2]` pays it (Iridescent Vinelasher).
- Extort: cast with `hold`, two passes, then `A payment activate $swamp; A payment commit;` or `A payment cancel;`. Without `hold` the engine can pay by itself, and your payment line belongs to something else (Life Insurance).
- Enlist: `A attack [$card] at B hold;`, then `A choose for $card choice 0 = [$helper];`, a list (Balduvian Berserker).
- Web-slinging: `A cast $card choosing { mode_group 1 = [mode 7021882]; sacrifice = $tapped; };` names the tapped creature that goes back. `mode 2` is refused; `mode 7021881` is the normal cost.
- Venture as a trigger: first the two passes that resolve the trigger, then `choice 0 = dungeon "Tomb of Annihilation";`. A room with only one way out still needs its `choose` line.
- Waterbend in a cast: the plain `cast` taps creatures and artifacts by itself. `A payment activate $creature;` is refused when declared mana pays too (*Water Whip*). With a declared pool: one
  `A payment spend colorless;` for each mana, the creatures, then `A payment commit;`.
- An activated ability that ventures: activate with `hold` and pass by hand. Without `hold` the run stops with "action omitted a required decision response".
- Warp: `A cast $card choosing { mode_group 1 = [mode 2]; };` pays the warp cost, `[mode 1]` is the normal cast; without a mode the cast is refused (*Pinnacle Emissary*).
- Tribute: `A choose for $card choice 0 = B;` names the opponent, then `B choose for $card choice 0 = 1;` pays the tribute and `= 0;` declines it (*Ornitharch*).
- Ninjutsu: attack with `hold`, both pass, `B block [];`, then `A activate $card ability printed 1 hold choosing { sacrifice = $attacker; };` (the returned attacker) and two passes.
  Without `hold` the run goes on past the combat damage.
- Morph: the state block has no field for a face-down creature. `A activate $x ability printed N;`, with the number of the Morph paragraph, casts the card face down for {3}. The same line turns it face up later for its morph cost. Disguise has the same two lines (Forum Familiar). Its ward {2} is a triggered ability (*Nervous Gardener*): `B cast $shock targeting $card hold;`, `B pass priority;`, `A pass priority;`, then `B payment cancel;` or `B payment auto;`.
- Foretell: `A activate $x ability printed N;`, with the number of the Foretell paragraph, exiles the card for {2}. This action does **not** tap lands by itself (`cannot_pay`): declare the mana, or write
  the `activate` lines of the mana sources before it. Look at `./scn like foretell` for the later cast.
- "Exile a card from your graveyard" as a cost: `choosing { exile = $x; }`. Without it: `cannot_pay`, so an illegal case passes for the wrong reason.
  The same holds for an "inspired" trigger after an ability without `hold` that untaps the creature (*Aphetto Alchemist*, *Jandor's Saddlebags*).
- `cast` without `hold` while a trigger is on the stack, or during combat, runs on too far: `combat needs an assignment choice absent from the case` means that a
  `hold` is missing. Write `cast ... hold;` and the passes.
- `./scn trace` counts as a run and freezes your facts. Write the real facts first, no placeholder.
- "Except it has 'This creature can't be blocked'" (a copy): the refused block comes **after** the copy. An `attack` without `hold` declares no blocks, so damage
  to the player does not prove "can't be blocked". "Except it has this ability": the copy uses the ability once more and becomes a copy of a second creature.
- `choice 0 = 1` takes the first object that is offered. "You may pay {E}{E}. When you do" and "you may pay 2 life. When you do" (Ambulatory Edifice) offer the source itself: `choice 0 = 1;` pays, the next line names the
  target, and `A payment cancel;` declines. The number form is for choices on resolution, not for the targets of a trigger.
- A **loyalty** ability "Add two mana in any combination of colors" is no mana ability: two lines `A choose for $x choice 0 = N;` as it resolves, one for each mana. "You may search your library": first `choice 0 = true;`, then the card.
- A card of a library line is `card oracle "..." as $x;`. An empty block `{ }` behind it runs, but `./scn check` then reports `C7-bottom` wrongly.
- Gift: `A cast $x choosing { choice 0 = B; };` promises the gift to B, `choosing { choice 0 = false; };` promises none. Show both.
- The next room of a dungeon, when two are possible: `A choose for $created_ability_1 choice 0 = 0;` takes the first printed room and `1` the second one. The target of the room is the
  next line.
- "Their second spell each turn", "for the first time each turn": one more case (or a fact) after the **first** event: nothing happened yet. One token at the end does not
  say which spell made it.
- "Instant and sorcery spells" (a count, a cost or a trigger): use one of each, and a creature spell that does not count.
- Shorter: when nothing of B's turn matters, write `upcoming = [A, B]` in the state with A active. A takes two turns in a row (500.7), and after `A attack [] at B;` two pairs
  of passes lead to A's next upkeep, three to the draw step. A then draws, so A needs a library.
  The turn after A's second turn is B's: B passes first there, and B draws.
- One more pair of passes in a round: the draw of the monarch in the end step, each trigger that waits on the stack, first strike damage in combat.
- "Create a token, then attach this Equipment to it": the engine often asks for the token although there is only one (*Dragoon's Lance* does not ask): `A choose for $card choice 0 = $created_token_1;` directly after the cast. Without the line the run stops with
  "committed command opened an object group with no following choice action".
- "You may attach it to the token" (*Ajani's Chosen*) takes two answers: `choice 0 = true;`, then `choice 0 = $created_token_1;`. "Copy it. You may cast the copy" (*Kaervek*, *Wildfire Devils*) also takes two: `A choose for $card choice 0 = $created_copy_1;` casts the copy, `A choose for $created_copy_1 choice 0 = $x;` names its target.
- "You may pay {1}{W} **any number of times**" (*Intrepid Adversary*, *Tainted Adversary*), "you may pay **any amount** of {R}" (*Leyline Tyrant*) and "you may pay {X}. When you do" (*Tester of the Tangential*): the engine asks no number. The lands that you name decide it: `A payment activate $m1; A payment activate $m2; A payment commit;` right after the trigger resolves, and only then the target. Do not leave the mana floating in the pool and do not write a bare pass there: without the payment lines both boundaries pay different amounts. That is no fault to park.
- A die roll or a coin flip depends on the id of the case too: the same seed can give another result in a second case. A case that needs exactly one result (a 4 of "4 or higher") proves it only if you test its own seed with a second script under the same id.
- "Pay any amount of life" (*Necrodominance*, *Phyrexian Processor*): the number is the answer itself, `A choose for $card choice 0 = 4;` pays 4 life.
- "Remove all +1/+1 counters" as a cost is `variable x = N` with the number of counters. After "you may remove a counter" the engine also asks for the kind: a bare word such as `charge`.
- A discard of two cards with a condition (*Alpharael, Dreaming Acolyte*: "unless you discard an artifact card") asks `false` first and then one card at a time, in two lines.
- A "may" that ends a list of instructions (*Elven Passage*: "you may behold an Elf") asks `true` first and then for the object in `choice 0`.
- "That player's graveyard", "an opponent's graveyard", "creature that player controls": add a refused case with an own card or permanent, and a legal partner. "Up to one target" and "up to N target": add a refused case with one target too many.
- Flying needs a refused block by a creature without flying and a legal partner. "Add two mana of any one color": a spell with two different colors is refused.
- A kicker with "and/or" is `choosing { choice 0 = true; choice 1 = false; }`. A new target for a copy is `A choose for $created_ability_1 choice 0 = $two;`. Turning a morph creature up with a "when turned face up" target needs a `choose` line after it.
- `./scn trace` freezes the facts of a case like a run does. Write the facts from the rules before the first trace, never a placeholder.
- "One or more" in a trigger ("whenever one or more creatures you control deal combat damage to a player") needs a case with two of them at once that gives one trigger only.
- "All creatures you control untap", "enters tapped and attacking": state the tapped fact of one more creature that did not take part, and of the creature that entered.
- "Whenever enchanted land is tapped for mana, its controller adds one mana of any color": the color is chosen for the **land**, `A choose for $land choice 0 = 2;` (1 = white, 2 = blue, 3 = black, 4 = red, 5 = green).
- Crew N, saddle N: one case in which a creature with power N - 1 is refused (`sacrifice = $weak;`), with a partner in which power N is enough.
- One object that fits: the engine still asks for "return a creature you control", "sacrifice a creature", "discards a card" (`B choose for $card choice 0 = $theirs;`) and "choose one of them" at a tie
  ("the least toughness"). It does **not** ask for "Sacrifice a creature or land" (Dredge) and "each player sacrifices / chooses a creature" (Exhume, Mire in Misery, Single Combat). It differs from card to
  card: a setup error or "No pending object choice" means: take the `choose` line out.
- "At random": two cards (or permanents) to pick from and a `seed = N;`. Exactly one goes, the other stays, and no line of the script chooses. With one card only,
  "at random" and "of their choice" look the same.
- "Sacrifice it unless you ..." when the permanent enters: discard at random: `choice 0 = true` or `false`. Discard a creature card: `choice 0 = true`, then
  `choice 0 = $x`, or `false`. Sacrifice a Forest: `choice 0 = $forest` without brackets; without a Forest there is no question.
  "Sacrifice three Forests" takes one list, `choice 0 = [$f1, $f2, $f3]`, and with only two Forests there is no question. A cast without `hold` stops at such
  a question: do not write the two passes after it.
- "Sacrifice it unless you **tap** an untapped creature you control" when the land enters: `A choose for $land choice 0 = true;`, then `A choose for $land choice 0 = [$bear];`.
- "Unless you **return** a land you control" (or an untapped Plains), "unless you **sacrifice** two Mountains", "unless you sacrifice a Pegasus" in the upkeep: only the object or the list, without a yes or no before it:
  `choice 0 = [$land];`, `[$m1, $m2]`, `$created_token_1`. `A cancel decision;` declines, after a cast with `hold` and the passes. If an answer with one object is refused, try the other form (`$x` or `[$x]`): the prompt
  of the engine decides, not the text of the card. A few cards ask yes or no first (`choice 0 = true;` or `false`), and then for the object: `./scn trace CASE` shows an open question. Without a permanent that fits there is no question.
- "It's still a land": state both `card_types`, `["Land", "Creature"]`. If `check` finds no answer, `skip` the point with this reason.
- "Sacrifice this creature unless you discard a card" in the upkeep: `A choose for $card choice 0 = $x;` discards, `A cancel decision;` declines. If the engine answers "card-name choice is mandatory" or "chosen value is not eligible" (*Argentum Masticore*), it is `choice 0 = true;` and then `choice 0 = $x;`, or `choice 0 = false;`.
  With a **kind** of card ("unless you discard a **land** card", "a **noncreature** card": Thundering Wurm, Drekavac) it is `choice 0 = true;`, then the card, or `choice 0 = false;`. The question
  comes also when no card in the hand fits: answer `false`.
- "If you control an artifact, ...", "costs {1} less if ...": when one copy is cast with the condition true and another with it false, the **sum** (life, cards, tapped lands) is the same if the
  engine turns the condition round. Make the two copies leave different traces (another amount, another object), or write a short second case with one copy.
- "Costs {1} less **for each** ... you control": declare exactly the reduced mana, state `A.mana[0].amount = absent`, have two such permanents of A and one of the opponent. Spare lands and payments by hand hide a wrong count.
- **Menace**: refused with one blocker; the legal partner blocks with **two** creatures. A partner without a block would also fit "can't be blocked".
- **Boast**: refused when the creature has not attacked this turn, refused a second time in the same turn, legal after the attack.
- A creature type is chosen with `choice 0 = Elf;`.
- Two costs or amounts of the same kind on one card ("unless its controller pays {2}" and "... pays {4}"): a case that uses both shows only the **sum**. Let the pool be exactly right for each of them alone, or give each its own case.
- **Earthbend, animated lands with haste**: play the land **this turn**, then attack with it. A land that was there before could attack without haste. "Dies or is exiled" are two events: one of them in each case.
- "Its controller loses 1 life", "its owner ...": one permanent whose owner is not its controller, and only **one** in the case. Two of them the other way round cancel each other in the totals.
- "Least power among creatures on the battlefield", "the greatest among all": the creature that decides it belongs to the **other** player, not to the target's controller.
- "Creatures can't attack", "players can't ...", "each creature": the effect also hits its controller. Show one object or player of each side.
- "Becomes an artifact creature **and gains flying**", "untap it. **It gains haste**": one case fails without the keyword, for example a refused block of **that** creature.
- When a trigger comes with combat damage or with the end step, count the passes with `./scn trace CASE` and not by hand.
- **An activation before or during combat: pay with untapped lands, not with declared mana**, and state each of them `.tapped = true`. Declared mana is gone after the `attack` line (`cannot_pay`), and `A.mana[0].amount = absent` proves nothing there.
  A legal block or attack that is allowed anyway needs these facts too: without them `C3-action` says that the activation can be removed.
- A second effect that ends ("until end of turn", "gain control of all ... with power 3 or less"): state who is **not** hit in the same turn. After the turn that
  fact is true for everybody.
- "Up to X cards" from a library: one case takes fewer than X.
- A search for several cards is **one** list answer: `A choose for $card choice 0 = [$a, $b, $d];`, not one `choose` for each card.
- Energy and life, "you may pay {E}{E}", "you may pay 2 life", "unless you pay N life", have two forms. Triggers (upkeep, end step, Sangrophage) most often take `A payment auto;` to pay and `A payment cancel;` or
  `A cancel decision;` to decline. Some spells (Rush of Inspiration) and a payment after another effect ("then you may pay eight {E}") take `A choose for $card choice 0 = true;` or `false`. If one form gives a script error, take the other.
- Counters of a player: `player A { counters = {"energy": 3}; }` in the state block, `A.counter["energy"]`, `A.counter["experience"]`, `B.counter["poison"]` in a fact.
- "You may pay {X}. If you do, ..." on resolution (Vigil for the Lost): `choice 0 = 3;` chooses X, then `A payment activate $p1;` ... `A payment commit;`. For no: `choice 0 = 2;` and then `A payment cancel;` (`A cancel decision;` is refused there).
- The legend rule (704.5j) asks with the **older** permanent as the source, and the answer is the one that stays: `A choose for $card choice 0 = $second;`.
- "Defending player sacrifices a creature of their choice" takes a list: `B choose for $card choice 0 = [$x];`.
- An effect "for as long as it remains tapped" needs both: it lasts over one untap step, and it ends when the card untaps (Willow Satyr, Ghosthelm Courier).
- The legend rule (704.5j) asks with the **older** permanent as the source, and the answer is the one that stays: `A choose for $card choice 0 = $second;`. If it says "choice source does not match", name the newer one (a card with an enters trigger, Josu Vess).
- A land with an ability that costs mana but no {T} (Crawling Barrens, Mobilized District) can tap itself to pay for it, which hides a wrong cost (`C6-spare`). Let it start tapped, or make the mana ability its own case.
- "{T}: Add {G}. {T}: Add {W}. Activate only if you control a Forest or a Plains": use two copies, activate both abilities by hand and read `A.mana[0].kind` and `A.mana[1].kind`. One case for each land type, one refused case in which only the opponent has both.
- "Has **base** power 4" on a creature with the printed power 0 gives the same as +4/+0. Activate the ability twice (still 4), or start with another power.
- A fact must not depend on which land the automatic payment taps ("if that mana is spent on ...", a Forum beside a Forest): give a mana pool and one land with which only one payment is possible.
- "Unless any player pays": the active player is asked first, so `A payment cancel;` stands before the payment lines of B (Nakaya Shade).
- "For each opponent, ... up to one target creature that player controls" in a trigger: one line for each opponent, `A choose for $card choice 0 = [$x]; A choose for $card choice 1 = [$y];`, with `[]` for none. One list with both is refused.
- "Whenever this creature deals combat damage to a player, you may pay ...": attack with `hold`, both pass, `B block [];`, both pass (damage), both pass (the trigger resolves), and only then `A payment cancel;` or the
  payment. Without the passes both answers are refused. That is too long for the legal partner of a block case: show flying another way there (Lure on the card and a ground creature of B with `B block [];`, or `Fault Line`).
- A token that the text does not name has the name of its subtypes and the word "Token" (111.4): `$created_token_1.name = "Insect Token";`.
- "Target opponent sacrifices ..., discards a card, and loses 3 life": A names the target first (`A choose for $card choice 0 = B;`), then after the passes B answers each part with its own line. The discard is a single object, `B choose for $card choice 0 = $h1;`, and not a list.
- Storm: new targets for all copies are answers to the one storm ability, one for each copy: `A choose $created_ability_1 = B; A choose $created_ability_1 choice 1 = B;`. Storm counts the spells of every player that were cast before it this turn.
- First strike: `$card.damage = 0;` is also true for a creature that has died. State `$card.zone = battlefield;` with it, or take a blocker whose damage the creature would survive.
- "Can't lose the game", "can't win the game": an opponent wins with *Doctor Doom, Unrivaled* (`./scn helper`): `B activate $doom ability printed 2;` with exactly one card in the library of B. Then `result.ended = false;`. If the kit has *Biovisionary*, four of them win at the beginning of any end step (`ordered [1, 2, 3, 4]`).
- "2 damage to each creature without flying": the creature that takes no damage needs its zone too (`$flyer.zone = battlefield;`), or toughness above the damage. A creature that died has `damage = 0` as well.
- After a spell has resolved, the **active** player has priority again. If the other player acts next, a pass of the active player is needed. Without it an illegal case is refused for the wrong
  reason and still passes.
- Discarding down to the maximum hand size in the cleanup step: `B choose for $card choice 0 = [$b1, $b2];` after the two passes of the end step.
- An optional cost with a card, on resolution: "you may exile a card" is one line, `A choose for $card choice 0 = [$land];`, without a yes before it, also with "If you do" and for a cost that moves an exiled card of an opponent. `A cancel decision;` declines when `[]` is refused. "You may reveal a card" is two lines: `= true;`, then the card.
- A ward payment: `B payment auto;` often gives `C3-action`, because the engine pays without the line too. Pay with named lands (`B payment activate $p2; ... B payment commit;`) and state which are tapped.
- A tax on attackers (Propaganda, Windborn Muse): the engine pays it by itself from untapped lands when the attack is declared. Write the attack without `hold` and without payment lines, and state which lands are tapped. With one land too few the attack is illegal. If the player view stops with `UNSUPPORTED: PlayerView autotap` (*Cowed by Wisdom*), pay by hand: `B attack [$x] at A hold;` or the `block` line, then `B payment activate $m1; B payment commit;`.
- "Remove **all** counters from this" as a cost (Torture Chamber): `choosing { variable x = N; }` with the number of the counters. A smaller number is refused, which proves "all".
- An ability that **gives** shroud or hexproof needs a legal case too: use it in response to a Shock (`hold`), and the damage is 0. The refused Shock alone leaves `C2-point`.
- "Play with the top card of your library revealed", "with their hands revealed": no fact shows a revealed card. When the card has nothing else, park it as `harness` at once.
- A card that only forbids something (shroud, hexproof, "can't cast"): a long legal case of "this still works" fails `C1-blank`. Put these facts into the legal partners of the illegal cases from the start.
- The legal partner of an illegal block can also be `B block [];`, so that no damage assignment with trample is needed.
- "Each player sacrifices an enchantment": give one player only permanents of another kind. Nothing happens to them, and that proves the printed kind without a further case.
- A **spell** with "for each opponent, ... up to one target ... that player controls" refuses the normal cast line in every form (`illegal_target_decision`). This form works: `A begin_cast $card;`, then one line for each
  opponent in turn order, `A choose for $card choice 0 = [$x];` and `A choose for $card choice 1 = [$y];`, with `[]` for none, then the passes (and `A payment auto;` before them if lands must pay). The refused cases
  (a permanent of the caster, of another kind, two of one player) use the same form and end at the bad line; their partner is a short legal case that ends at the last `choose` line (`stack.objects = [$card];`); a case that resolves the spell differs in too many statements (`L7-partner`). `begin_cast` does not ask for kicker.
- Phyrexian mana ({R/P}): automatic payment takes mana or life differently on the two boundaries. Pay by hand, or give exactly the lands so that only one way is left, and state `A.life`.
- An illegal block can be refused because of another keyword of the attacker (menace, flying). Take an attacker without evasion of its own.
- The refused action belongs to the player who could take it otherwise. "Until the end of **your** next turn, you may play that card": in the turn after that, **A** tries to cast the card, after B has passed. If B tries it,
  the case is refused because B may never cast it, and it proves nothing about the end.
- "A **blue or black** creature you control", "a red or green enchantment": two cases or two copies, one for each color, each with an object that has only this color.
- "Search for a creature **or basic land** card", "an artifact **or** creature card": a list of what a search may find counts as a printed list. Show one card of each kind that is found, in two short cases or with two copies.
- "During your turn" over two turns: start in the **other** player's turn. A creature that attacked in its controller's turn is still tapped in the next turn and cannot block. Mana that is
  declared is gone after an `attack`: later spells need untapped lands, and with several costs pay the first ones by hand.
- A `block` that is followed by a mana ability does not run on to the end of combat: write the passes.
- "Historic" (artifact, legendary, Saga) is a list of three: show each kind. As a Saga use History of Benalia
  (`card oracle "c15bb7eb-aaaa-4468-9641-8f706d6137e8"`, not legendary, `counters = {"lore": 1}`).
- "You may put it on the bottom of its owner's library instead": the answer is the number of the option (`1` = the bottom, `2` = the top), not `true` or `false`.
- "Loses 3 life unless they sacrifice a nonland permanent or discard a card": `B choose for $card choice 0 = false;` declines (not `payment cancel`). `= true;` and then `choice 0 = $x;` discards, `= true;` and then
  `choice 0 = [$perm];` sacrifices. A player who has neither is not asked.
- "Discard two cards unless you discard an artifact card" (or a creature card): the first answer is `choice 0 = true` or `false`, also when the hand has no such card (then answer `false`: by the rules there is no choice). A discarded card of the wrong kind is a script error, not `illegal;`: do not write that case. Then one `choose` line for
  each discarded card (here a list is refused).
- "Unless its controller has it deal 4 damage to them" (a cost without mana): `A choose for $card choice 0 = true;` or `false`. `A payment ...` is only for mana.
- A counterspell without `hold` also resolves the other spells below it on the stack. To keep one there (`stack.objects = [$spell];`), use `hold` and one pair of passes.
- Attack two players: `A attack [$x -> B, $y -> C] at B hold;`. Two defending players cannot both declare blocks (known fault): let only B block.
- Every untapped land of the caster can pay, also one that is only there to survive a board wipe or to be counted. Start it with `tapped = true;`, or give the caster
  only lands that pay the whole cost and state that they are tapped (`C6-spare`).
- A hybrid cost: any color of a symbol may pay. `scn check` makes a copy of the card with each plain cost and takes one that your mana pays.
- For the target of a trigger, let the legal partner of an illegal case stop right after its `choose` line, with facts about the zones at that moment.
- **Never use `rm`** or another way to delete files. To take a case out, move both files by their full literal names: `mkdir -p notes/removed`, then
  `mv cases/sets/SET/NAME.mtg cases/sets/SET/NAME.check notes/removed/`. Do not use `$(...)`, backticks or variables in a **shell** command that
  writes, moves or overwrites files. A Python script in `notes/` that writes your own case files is fine.
- "Attached to" cannot be written in the state block. Cast the Aura or activate Equip in the script.
- "Look at target opponent's hand" changes no fact. Prove the trigger and its target, and write `"skip": {"p1:effect": "looking at a hand changes no fact that a script can state"}`.
  Do not park it.
- "You may **sacrifice** a creature. If you do" on resolution has two forms. If one form is refused, try the other one:
  a list only, always seen with "**another** creature": yes is `A choose for $card choice 0 = [$x];`, no is `A cancel decision;` (`true`, `false`, `[]` and `payment cancel` are wrong);
  or yes or no first: `choice 0 = true;` and then the object as `[$x]` or `$x` ("a permanent" and the mode of Witherbloom Charm: `$x`), no is `choice 0 = false;` (`A cancel decision;` is refused there).
  "You may sacrifice **it**" (the source itself): the bare object, `A choose for $card choice 0 = $card;`, and `A cancel decision;` for no.
  "That player may sacrifice a creature. If they don't": first `choice 0 = true` or `false`, then after yes `choice 0 = $x;`. "Sacrifices an artifact of their
  choice" as a trigger: `choice 0 = $x;` without brackets, also with one artifact only. If one form is refused, try the other one once and go on.
- Counters at the start: `counters = {"+1/+1": 2};` in the card's block.
- An illegal case needs one legal action before the refused one (`C4-refusal`), and the player must be able to pay for the refused one
  (`C5-payment`): declared mana that went away makes a case pass for the wrong reason.
- A land with basic land types ("({T}: Add {G} or {W}.)" in brackets) has one mana ability for each type. They count after the printed abilities, in the order white, blue,
  black, red, green, and take no `producing`: Canopy Vista (one printed ability) has `printed 2` for {W} and `printed 3` for {G}.
- The color of a mana ability with a choice: `A activate $x ability printed 2 producing red;`. Another cost of that ability goes in the
  same statement: `... producing red choosing { exile = $y; };`, also with `sacrifice` or `discard`. "Add one mana of any
  color" without `producing` stops with `mana_source_unavailable`: that is a fault of the script, not of the engine (a `choose` line does not help).
  `A payment activate $x` refuses such a land ("ambiguous mana choice"): activate it before the cast. When a card proves its own mana, no other source in the script may make that color.
- The color of a created token is printed text: `$created_token_1.colors = [green];`, and `[]` for a colorless token.
- "In any combination of colors": choose one color at least twice.
  Five mana in any combination are one choice at the activation: `choosing { mode_group 1 = [mode 50]; }` is one of each color, `mode 124` is {R}{R}{G}{G}{G} (all 126 combinations, in the order W, U, B, R, G).
- A fact "no counter" or "not changed" shows something only for an object that is still there at the end. A creature that died has no counters in any case.
- An "or" in the text has two halves that need a proof each: "a Villain spell or an ability of a Villain source", "an artifact or creature" (an artifact
  creature proves only one of them).
- An exact number of tokens or permanents: `battlefield.objects = [$a, $b, ...];` in the `.check` file. The order does not matter, and every permanent counts, also the lands. If the list fails although it is complete, look for a missing `mana A = {};`: without it the engine adds `$default_mana_source_A_1`.
- A Room: cast a half with `mode_group 1 = [mode 1]` or `[mode 2]`. Later its **locked** door: `A activate $card ability printed 2;` unlocks the first half, `ability printed 4` the second one, as a sorcery (empty stack: a trigger that still waits gives `cannot_pay`).
- A type in a list ("Krakens, Leviathans, Octopuses, **and** Serpents", "Demons, Devils, Imps, and Tieflings you control") counts like a part of an "or" list: each kind needs a fact, from a creature with only this type. When the text forbids a block, the blocker must be able to block without this text (a flying attacker needs a flying blocker).
- An extra pair of passes after an activation can end the step, and declared mana is gone then ("cannot_pay"). An activation without `hold` needs no passes.
- A land with two colors in `A payment activate $dual;` is ambiguous: activate it before the cast with `producing blue`.
- When a triggered ability adds mana as well (Fertile Ground), `A.mana[0].amount` is only one part of the pool. State `A.mana[1]` too, or pay a cost that needs all of it.
- A player who draws from an empty library loses at the next check (704.5b), and then the case ends early. Put one card more into the library than anybody draws. The run then says `game_ended`: a script that goes into B's turn needs a card in B's library.
- `hold` is for `cast`, `activate` and `attack`. A `block` line never has it. An `attack` that is followed by a `block` always
  needs it: without it the combat is already over and you get "ENGINE FAULT: turn advance reached unavailable non-block priority". The same message with "non-attack priority" means: the script attacks when the combat of this turn is over. To show that there is (no) additional combat phase, cast an Ornithopter after the combat: legal in the second main phase, `illegal;` in the added combat.
- With two blockers `assign combat_damage` lists both, also one that gets 0 (`[$bear: 1, $card: 0]`).
- **A whole round**, checked with the engine. Start: A's precombat main phase, no combat. A trigger with its own passes adds one pair at its place.
  The comment names the step that the game is in **after** the line: B can cast a sorcery after **four** pairs, not after three.

  ```text
  A attack [] at B;                          # runs on to A's postcombat main phase
  A pass priority; B pass priority;          # A's end step
  A pass priority; B pass priority;          # B's upkeep
  B pass priority; A pass priority;          # B's draw step
  B pass priority; A pass priority;          # B's precombat main phase
  B attack [] at A;                          # B's postcombat main phase
  B pass priority; A pass priority;          # B's end step
  B pass priority; A pass priority;          # A's upkeep
  A pass priority; B pass priority;          # A's draw step
  A pass priority; B pass priority;          # A's precombat main phase
  ```

  The two pairs right after `attack [] at B` are still A first: B's turn begins only with B's upkeep, and the order changes there. The player whose turn it is
  passes first. Without an `attack` line the script stops in the declare attackers step. After `attack ... hold`, passes and `block`,
  three more pairs lead through blockers, damage and the end of combat to the postcombat main phase, and then two pairs to the upkeep of the other player.
- "Whenever this creature attacks, ... **target** ..." without `hold`: after the `choose` line for the target the script stands in the declare attackers step. Combat damage needs two pairs of passes and `B block [];` (Ironsoul Enforcer).
  The same holds for a "may", a surveil or a search of such a trigger (Bitterthorn): the script does not go on to the damage after the answer. Write `hold` at the attack and all passes.
- Two equal "you may" triggers: after `choice 0 = ordered [1, 2];` two passes come before **each** yes or no. Without them the run says "no pending object choice".
- `assign combat_damage` runs on to the postcombat main phase by itself. On the turn of the opponent, the opponent passes first.
- `X.cards_drawn` counts only the current turn.
- The halves of a split card and the ways to cast a card are `mode_group 1 = [mode 1]`, `[mode 2]`.
- To pass a turn without combat, write `A attack [] at B;` and then the passes. Use `./scn trace CASE` to see the step after each action.
- `A play $land;` plays a land. `A play $land face back;` plays the back face.
- A prototype cast is `A cast $card face back;` (*Rootwire Amalgam*).
- `$created_token_1` is a token that still exists at the end.
- Useful facts: `A.life`, `$x.zone = battlefield` (or `A.hand`, `A.graveyard`, `exile`), `$x.power`, `$x.toughness`, `$x.damage`, `$x.tapped`,
  `$x.counter["+1/+1"]`, `$x.controller`, `$x.name`, `$x.subtypes`, `A.cards_drawn`, `stack.objects = []`.
  For the turn: `turn.number = 4;`, `turn.active_player = B;`, `turn.phase = postcombat_main;` (there is no `turn.active` in a `.check`).
  An absent counter is `absent`, not 0. After a transform, check `.name`.
- A filter land ("{G/W}, {T}: Add {G}{G}, {G}{W}, or {W}{W}"): `A activate $x ability printed 2 choosing { mode_group 1 = [mode N]; };`. Two mana of one kind can be two entries of 1 in the pool.
- Join forces: cast with `hold`, both players pass, then each player pays: `A payment activate $l1; A payment commit;`, the same for B (or only `commit`), then one search line for each player.
- "Cast any number of spells from among them": one line for each spell, and `choice 0 = [];` at the end (*Kotis*).
- "Unless you pay {R}{R} or 2 life" and other costs with an "or": `choice 0 = 1`, `2`, and the number after the last one declines.
- One single card to the bottom of a library still needs `ordered [$x]`.
- "Put two cards from your hand on top of your library in any order" (*Hidetsugu and Kairi*): one line with the list, then one with `ordered [...]`.
- "Reveal X white cards", "sacrifice one or more artifacts" as a cost (*Martyr of Frost*, *Radiant Lotus*): `choosing { variable x = N; sacrifice = $a; sacrifice = $b; }`, one line for each object.
- "You may change the target": no yes or no. The answer is the new target, and `A cancel decision;` declines.
- A mana source that is a target, or that will be sacrificed, can also pay the cost and then hides it (`C6-spare`): start it with `tapped = true;`.
- "You may pay {X}. X can't be greater than ..." (*Mortarion*, *Shanna, Purifying Blade*): no number is asked. The payment lines come at once, and the mana that is paid is X. In the refused case one more land pays, the refused action is
  `A payment commit;`, and the proof line says that the player cannot pay this X. `A payment cancel;` declines.
- A Saga chapter with a target asks for it as soon as the lore counter is there: one pair of passes less than for a chapter without a target.
- Hideaway of a land: both players pass, then the `choose` line for the card. A case with fewer cards in the library than the number does not show the number.
- No fact shows who is the monarch. The card that the monarch draws in the end step does. *Entourage of Trest* makes a monarch; `A cast` resolves its trigger too.
- An attacker without trample takes no `assign combat_damage` line when it has one blocker.
- *Firdoch Core* is a card of every creature type that is no creature card. "No mana was spent": *Mogg Alarm* with `choosing { mode_group 1 = [mode 2]; sacrifice = $m1; sacrifice = $m2; }`.
- A conjured card is `$created_conjured_1`: state its `.name`. While a conjured card exists, pay by hand with named lands (automatic payment fails with the player view, known fault).

**Usual errors:** a sorcery outside a main phase, a missing `choosing` value, the wrong mana, a creature that came this turn, an
illegal target, a missing pass, a wrong form of `choose`.

**An illegal case** ends with the action that the rules refuse. All actions before it are legal. Its `.check` is only `illegal;`. It is never
the only case of a card. In `proof.jsonl`, `partner` names a legal case that differs in one fact (three statements
at most). If the main case is long, write a short legal case next to the illegal one from the start: the same state, and the same few actions with
the legal choice. Write one only when a `must` point needs it. The legal partner may pass without the card's text, if the illegal case
then becomes legal and the cases together prove each `must` point. A card that **permits** or **grants** something (Entourage of
Trest, Hellspur Posse Boss) is different: without its text the refused case stays illegal. There the partner must use the permission once itself, else
`C1-blank` refuses it.

**Forms of older cards and of rare keywords** (all of them stand in accepted cases)
- Clash: `choice 0 = [$top];` puts the revealed card on the bottom, `choice 0 = [];` leaves it on top. One line for each player. The active player decides first (701.30c): in the turn of B the line of B comes first.
- Exploit: `choice 0 = $x;`, or `[]` to sacrifice nothing. Show one time that the player declines and nothing happens. Fabricate and endure: `true` puts the counters, `false` makes the token. Station: `choosing { sacrifice = $crew; }`. Blight as a cost: `choosing { sacrifice = $creature; }`.
- Freerunning: `mode_group 1 = [mode 2]` pays the freerunning cost. The refused partner is an attack by a creature that is no Assassin.
- "You may choose not to untap": `choice 0 = tap;` keeps it tapped, `choice 0 = untap;` untaps it.
- "Put up to X counters", "create up to N tokens": `choice 0 = N;` is the number itself. **"Choose a number between 0 and N" as a spell or ability resolves** (*Expel the Interlopers*, *By Invitation Only*) is a list that starts with zero: `choice 0 = 1;`
  is the number 0, `choice 0 = 4;` the number 3, and N + 2 is refused. Show it with a case for zero and a case for N. "Choose odd or even" while something resolves: `1` is even, `2` is odd (as a permanent enters it is the other way round, see *Gollum* below). "Choose creature or land" (*Winding Way*): the word, `choice 0 = Creature;`. `cancel decision;` declines a "you may choose". (Only "remove up to N counters" may have a list that starts with zero.)
- "Sacrifices two lands or takes 5 damage" (*Worms of the Earth*): `[]` takes the damage, `cancel decision;` does neither.
- *Camouflage*: one `choose` line for each creature of a pile, `[]` closes the pile, one pile for each attacker.
- Several prevention effects at once: one `choose for $source choice 0 = 1;` for each source.
- Reconfigure: attach and unattach have two ability numbers. The pump of a prototype card can be `ability printed 2`.
- Two blockers and no trample: `assign combat_damage` names both blockers, also the one that gets 0. A trampler whose power is exactly the lethal damage has no `assign` line.
- "When you control no Islands, sacrifice this creature" (a state trigger): add a case in which the condition holds from the start, and give the passes one by one. Otherwise `C2-point` reports the sacrifice.
- An end-step exile (dash, unearth) after `block []` needs five pairs of passes. First strike, and the draw trigger of the monarch (725), need one more pair each.
- A creature with echo: cast it with lands, because spare declared mana pays the echo too (`C6-spare`).
- A deck with a card that is played for ante needs a card in the zone `ante` in every case.
- A state with a companion: all cards of the starting deck that are no lands must meet the companion's condition.

**Proofs that look right and prove nothing** (such scripts passed every check of the tool)
- "Nonwhite", "nonblack": the refused target must not have protection from a color of the spell, hexproof or shroud. White Knight is refused by a black spell for its protection from black, and Black Knight by a white one. Take a white or black creature without such a text.
- Shroud: refuse a spell of the creature's **own** controller too. If only the opponent is refused, hexproof would pass.
- Flying with a sweeper that spares flyers (Tremor): the damage must kill a creature without flying, or a fact must read it on both creatures.
- "Another", "other", "each other": the source itself must fit the rest of the text, or its own result shows nothing.
- "When you control no Islands": in the case of the sacrifice the player keeps a land of another type. Without one, "when you control no lands" would pass too.
- "If no creatures are on the battlefield": one case in which only the opponent has a creature.
- "The number of lands you control", "tapped creatures you control", "seven or more lands and/or Treefolk": the player also controls a permanent that misses exactly one part (an artifact, a tapped land, a Bear). With lands only, "permanents you control" would pass too.
- "Has all activated abilities of all lands on the battlefield" and other texts that borrow abilities or characteristics from other cards: only **one** such card stands in the case. Borrowed abilities of several cards
  have the order of the card pack, so `ability printed N` can mean another ability in the complete pack than in the pack of the kit. Use a number only for an ability that the card itself prints or that this one card lends, and let a fact name the effect of the borrowed ability.
- A search for a kind of card ("a basic land card", mountaincycling, "a Dragon card"): naming the right card proves nothing about the others, and neither does a number, because in such a search the numbers
  do not always follow the alphabet (for "a Swamp card" the basic Swamps came before a nonbasic one). The sure form is a library in which **no** card fits: the search finds nothing, there is no `choose` line
  for it, and the shuffle still counts (`library.identity_epoch`). Take wrong cards that miss only one part of the text: for "a basic land card" a nonbasic land and a creature card.
- "You may put a card ... onto the battlefield": answer `choice 0 = true;` first, then `choice 0 = $land;`.
  "Each opponent may put a card ... onto the battlefield" (Iwamori) and "each other player may return a creature card from their graveyard" (Enslaved Horror) take one list without a yes: `B choose for $card choice 0 = [$x];`, or `[]` for no.
- **Evoke**: a card with evoke asks for the way of casting also when it is cast for its mana cost: `choosing { mode_group 1 = [mode 1]; }`.
- "That player discards two cards" (or "that many") of a **trigger** takes a list, also for one card: `B choose for $card choice 0 = [$h1];`.
- After the answer to a madness trigger the **active** player passes first, also when the other player owns the card.
- A mana ability that is activated in combat (*Ashnod's Altar*) runs on like any other action: give it `hold`.
- A creature with flash that blocks or that is cast after an attack is paid with untapped lands: the mana of the state is gone by then.
- An attack trigger with "you may" of a **token** needs both passes before its `choose`.
- `./scn park` of a case that passes works only after `./scn check` of its card. `./scn trace` prints "auto payment does not keep named sources" at a partial payment line: that comes from the trace, not from your case.
- `A.library.objects = [...]` lists the cards from **bottom to top**, like the `zone` block of the state.
- **Riot**: `choice 0 = 1` is the counter, `choice 0 = 0` is haste. `true` and `2` are refused.
- **Prototype** and modal double-faced cards: `A cast $card face back;`, a land on the back `A play $card face back;`.
- **Morph**: the first `A activate $card ability printed N;` casts it face down, the second one turns it face up **and** resolves its trigger. Passes after that run on into combat.
- **Prepared** cards: `A cast prepared $card targeting $x;`. Choices while the copy resolves name `$created_copy_1`. If automatic payment stops the player view, pay by hand from lands.
- **Splice**: `A begin_cast $host; A payment splice $card; A choose for $host choice 0 = $target;`, then `A payment auto;`.
- **Sneak**, **prowl**, **spectacle**, **overload** and other alternative costs: `choosing { mode_group 1 = [mode 2]; }`, sneak and ninjutsu also `sacrifice = $attacker;`.
- **Rebound** and the free cast of **suspend**: `choice 0 = $card;`, then the targets, then two passes.
- **Storm** and other copies: new targets are answered on `$created_ability_1`. A copy that asks when it resolves needs its own pair of passes before each `choose`.
- **Populate** asks which token even if there is only one, **proliferate** asks even if nothing has a counter (`= [];`). A trigger that asks something when it resolves needs its two passes first.
- **Power-up** and other "if it entered this turn" costs: cast the card in the script.
- A cast trigger with "you may pay" of your own spell: `cast ... hold`, two passes, then the `payment` line.
- Two copies of a **legendary** permanent of one player in the state leave the legend rule open (704.5j): the run stops with `ENGINE FAULT ... decision_pending` at the first action.
- If automatic payment pays a spell and a later line names a land for ward or another payment, the automatic payment may have used this land. Pay the spell from declared mana. Which of several equal lands is tapped automatically is no fact (601.2h).
- The order of several cards that go to a graveyard at the same time is no fact (404.3): use `$x.zone = A.graveyard;` for each.
- A script that must end on an open question can only be parked as `--kind harness`. Say in the note that you think it is the engine.
- A legal partner that casts something first needs a fact about that spell, else `C3-action` finds an action that can go.
- "**Each** end step" and "each upkeep" need the turn of its controller and the turn of the opponent. "Each creature you control" needs two such creatures.
- "Instant and sorcery spells" in a cost or a restriction of mana needs an instant **and** a sorcery, like a trigger.
- An ability that taps its own permanent is only proved if the permanent was untapped before.
- **Firebending N**: prove the N. Read `A.mana[0].amount = N;` right after the trigger has resolved, or spend all N.
- **Provoke** and **soulshift** say "you may": after the target and the passes the resolution asks `choice 0 = true`. An illegal case that prints `refused: decision_pending` ends at such an open question: answer it first.
- **Exert**, "you may exert ... When you do": one case with `choice 0 = [];`, or a second copy that attacks without exert in the same case.
- **Max speed**: the state block cannot set a speed. Use `upcoming = [A, A, A, B];` and *Onyx Goblet* on B once in each turn: 2, 3, 4 on the third turn (the present turn is the first). If B must have a turn after that, `[A, A, B]`. The mana of the state is gone by then, so give lands.
- After `ordered [1, 2]` for two triggers of a cast, the spell does not resolve by itself any more: one pair of passes for each trigger and one for the spell.
- A magecraft or "instant or sorcery" text needs an instant **and** a sorcery (*Chaplain's Blessing*).
- **Tribute**: `A choose for $card choice 0 = B;` names the opponent, then `B choose for $card choice 0 = 0;` (not paid) or `= 1;` (paid).
- **Explore** with a nonland card: the answer is a list, `choice 0 = [$top];` puts the card into the graveyard, `= [];` leaves it on top.
- **Fuse**: both halves together are `mode_group 1 = [mode 3];`, and the target groups are numbered across both halves. The name of a case for the second half also starts with the first name of the card, else `scn run "Card"` leaves it out.
- "When this enters, you may discard a card" is asked directly after the cast: `choice 0 = true;`, then the card, no passes before it.
- If nothing can be chosen (no card, no target, no mana at all for "unless they pay"), nothing is asked, and a `choose` or `payment cancel` line is an error of the script.
- Several equal triggers of tokens that attack together: first `ordered [1, 2]`, then their targets.
- "You may have this enter as a copy of any creature" (*Machine God's Effigy*): `choice 0 = $x;` without a `true` before it; `A cancel decision;` declines.
- "You may choose new targets for the copy" takes only the target as the answer, no `true` before it. The line names the ability that **makes** the copy, not the copied one: `$card` (*Kirol*), or `$created_ability_2` when the copied ability is `$created_ability_1` (*Weaver of Harmony*).
- A land of the **opponent** that enters in your own turn ("a land you control enters"): kill their *Viridian Emissary* with *Spark Spray*; B answers `choice 0 = true;`, then the basic land.
- Day and night: *Firmament Sage* makes it day. A turn without a spell of its player makes it night in the next turn, and two spells of the active player in one turn at night make it day again (731.2). "Whenever day becomes night **or** night becomes day": show both. "If it's neither day nor night": a second copy enters at night, and it stays night.
- After `attack [...] at B hold;` and the passes a `B block [];` is needed also when B has no creature.
- A new case never gets the name of a case that you moved away.
- "You may put a card ... onto the battlefield": answer `choice 0 = true;` first, then `choice 0 = $land;`. If `true` is refused, the card alone is the answer (Explorer's Scope: `= $top;`).
- **Station** N+: one case that ends with N-1 charge counters, with `$card.card_types = ["Artifact"];`. The other cases show the card at N.
- **Ward N**: one case in which the opponent pays exactly N, also for a ward that the card gives to others. A player with no mana is still asked: `B payment cancel;`. After a ward payment the **active** player passes first.
- "Cards in **your** graveyard" as a condition or a count: one case below the limit in which the graveyard of the opponent is full.
- "While saddled", "if a creature died", "Max speed": one case with the condition false, joined with something that does happen (else `C1-blank`).
- **Void**: one case for each half (a nonland permanent left the battlefield; a spell was warped), and a land that leaves does not count.
- "One or more ...": two of them at the same time give **one** trigger. Kill two creatures with *Earthquake*; two sacrifices for one cost trigger twice (a known fault).
- Two or more cards that leave a graveyard together: *Tormod's Crypt*.
- **Modular**: "you may" is `choice 0 = $card;`, the source itself. "You may ... **When you do**" needs a case in which the thing is not done.
- A dungeon: `hold`, two passes, `= dungeon "Tomb of Annihilation"`, two passes. A room with one next room still asks `choice 0 = 0`. The Oubliette takes lists with one item, and its source is the room: `A choose for $created_ability_1 choice 0 = [$held];`, not the card that ventured. Kill a Goblin token before the end, so that the number of the last token is not open.
- **Unearth**: after an attack the exile at the end step needs two more pairs of passes, a trigger from it a third pair. **Myriad** and **mobilize** tokens are gone after the end of combat or at the end step.
- **First strike** needs one more pair of passes. **Sunburst** and X: pay by hand from named lands.
- An **Adventure** creature cast from the hand names its mode: `mode_group 1 = [mode 1]`.
- `A cancel decision;` declines an optional sacrifice only after `cast ... hold` and the passes.
- "A flying, lifelink or +1/+1 counter of your choice" is 1, 2, 3 in the printed order.
- Turning a card face up whose trigger has **no** target needs `hold`. An ability that a card gives itself is `printed 1` if the card prints only keywords, else the next number.
- Two delayed returns at one end step need `ordered [1, 2]`. A trigger that waits on the stack after `cast ... hold` needs its own passes before its `choose`.
- "Target opponent" is written too: `= B;`. "Each player discards a card" takes a list: `[$x]`.
- The rule for a second Role is 303.7a, not 704.5y.
- `scn trace` keeps the expected facts of the case with that name, so give it a real `.check`. A land of your own is untapped again after your untap step: its `tapped` fact proves no payment then.
- Two targets: not `targeting [$a, $b]`, but `choosing { target_group 1 = [$a]; target_group 2 = [$b]; }`, or `target_group 1 = [$a, $b]` when the
  card says "two target ...". "Two target creatures that share no creature types" are two groups. An "up to one" group without a target is written too: `target_group 2 = [];`.
- Three players: the state needs a `player A`, a `player B` and a `player C` block. One round of passes is all three in turn order from the active player (on the turn of B: B, C, A); after
  "C pass priority" the script `scn trace` shows who is next. Shortest: let the third player only be the one who is attacked or who loses life, and stay in one turn.
- "Can't be blocked": an illegal block shows only the refusal. To show the effect in the legal case, use a creature that must be blocked (Lure),
  so that another block is legal only if the ability works.
- Files of your own (a generator, notes) go into your task directory in `notes/`, nowhere else. Other writers use the same
  scratchpad: a `gen.py` there can be theirs. Write nothing into `/tmp`: it can be a RAM disk.
- Ward and other payments that stop a spell on the stack: cast with `hold`, pass priority twice, then `B payment cancel;` or a payment. A payment
  line directly after the cast pays for the spell itself.
- A cast without `hold` in a combat step can move the game out of that step. If you want to block or cast again in the same step, use `hold`.
- "Tap N untapped permanents", "Tap another untapped artifact you control" and crew as a cost: `choosing { sacrifice = $x; }` names the permanents, one entry for each. Without it the run only says `cannot_pay`. **Teamwork** takes the same entries; on a card with modes write no `choice 0 = true;` beside them, else the run says `illegal_payment_decision`.
- An additional cost with "any number of" ("you may sacrifice any number of Spirits"): `choosing { variable x = 2; sacrifice = $a; sacrifice = $b; }`, and `variable x = 0;` when nothing is paid. No `choice 0 = true;`.
- "Discard two cards", "discards four cards": one `choose` line for **each card** (`B choose for $card choice 0 = $h1;`, then `$h2`). Some texts ("target opponent discards two cards" of an activated ability (Cao Cao), "discards a card for each ...", the hand limit) want one line with a list,
  `choice 0 = [$x, $y];`. The prompt decides: the error "requires an object or one-based candidate ordinal" asks for the lines, `requires an object-list value` or "object-group" for the list. A search that finds nothing takes no `choose` line.
- "Up to one target" without a legal target still takes `A choose for $card choice 0 = [];`. Without it the next action is refused, and an illegal case passes for the wrong
  reason. Its legal partner shows this.
- If the **last** action needs one more answer (above all the order of two triggers), the run can stop there, and the facts show the state before the triggers. `./scn run` notes this. Count the triggers of your last action, answer them, and end with a fact that they have changed.
- An unanswered choice at the end shows `ENGINE FAULT: in_flight_outcome_mismatch`. It is often the commander that dies: `choose for $x choice 0 = [];`
  leaves it in the graveyard, `= [$x]` moves it to the command zone.
  A commander that would go to the **hand or library** is asked too (903.9b, since the base of W38): `A choose for $leader choice 0 = [];` lets it go there, `= [$leader];` moves it to the command zone.
- A creature without `controlled_since` can still attack. To show that a creature came this turn, cast it in the script.
- To pay by hand with a land that has two colors, give each payment its own land, or let the engine pay.
- The number of kicks and other repeated costs: `choosing { choice 0 = 3; }`.
- A trigger with a target: the `choose` line names the target. Then both players pass, and it resolves.
- The Undercity search and other room abilities: `A choose for $created_ability_1 choice 0 = ...;`.
- `$created_token_N` counts the tokens that exist at that time. After a token leaves, the same name can be another token. **The numbers are not the order of creation.** A new token takes the place of
  an object that has left (a creature that died, a spell that resolved), so a Zombie that was created before two Soldiers can be `$created_token_2`. The same script always gives the same numbers. With tokens of **different**
  kinds do not state which number has which kind: let only one kind exist at the end, show the kinds in two cases, make the other tokens in the state, or state `battlefield.objects` and one kind of token only.
  A difference here is no engine fault: do not park it, and do not change what a token of the card looks like.
- A case that goes into a new turn: `tapped = true` in the state ends in the untap step (502.3), and marked damage ends in the cleanup step (514.2). Tap a
  land for mana in the upkeep itself, state the damage in the same turn, or state zones, life or cards drawn instead.
- "Attacked this turn", "entered this turn", "you controlled ... this turn" and the like look at the history of the turn, not at the battlefield. Let the
  object leave (the attacker dies in combat) before the condition is read. One card of wave 4 fails this.
- A modal spell that takes a mode more than once: list the modes in the printed order (`[mode 1, mode 1, mode 2]`, not 1, 2, 1).
- Defender, for any card: the same state with `$card` and `$bear`. The refused case is `A attack [$card] at B;`, its legal partner `A attack [$bear] at B;` with `B.life = 18;`.
- "Your opponents ... this does not happen to you" (or on another turn): a case in which nothing happens passes with a blank card (`C1-blank`). Let the ability work once first, then
  show the event that does not count.
- "Gains your choice of vigilance, lifelink or haste": the answer is the number in the printed order (`choice 0 = 1` is the first), not the word.
- An `illegal;` case can be refused for another reason (mana that is gone, a pass too few, the wrong step), and nothing shows it. Run its legal partner at once: if that is refused too, repair both.
- An illegal target of a **trigger** is refused at its `choose` line, so this is the last line of the case. Passes after it make the finding `C4-refusal`.
- "Empower Jace N" asks which Jace token gets the counters, also when there is only one and also when this effect has just created it: `A choose for $card choice 0 = $created_token_1;`. Without this line the run stops with "opened an object group with no following choice action".
- "Beam me up" is cast from the graveyard with `choosing { return = [$x]; }` and without a `mode_group` line. An optional "behold" needs `mode_group 1 = [mode 1]` (not beheld) or `[mode 2]` (beheld).
- `turn.active` is no fact path. Use `turn.active_player` or `turn.number`.
- A **trigger with several modes** ("choose one or both", "choose one or more", "choose two") takes a list: `A choose for $card choice 0 = [1, 3];`, and one mode is `choice 0 = 2;` or `[2]`. The targets follow in the order of the modes: `choice 0 = B;` for the first mode with a target, `choice 1 = A;` for the next one. "Each mode must target a different player" needs three players, or you and the opponent, and a refused case that names one player twice.
- "When this creature is turned face up, choose one" (*Timebender*): the mode and its target stand on the line that turns it face up: `A activate $card ability printed 1 hold choosing { mode_group 1 = [mode 2]; target_group 1 = [$x]; };`. A `choose` line after it fails with "modal cast requires exactly one mode group".
- **Attractions**: the deck is `zone A.attraction_deck bottom_to_top { ... }`. A destroyed Attraction goes to the junkyard, a pile in the command zone (717.6): `$x.zone = command;`.
- "Discard two cards" is one list for some cards (`choice 0 = [$a, $b];`, *Junji*) and one line for each card for others (*Vindictive Lich*). If one form is refused, try the other before you think of a fault.
- **Visit an Attraction** (717.4, 701.52a): the object states the lit numbers of one printing, `card ... as $booth { owner = A; controller = A; zone = battlefield; lights = [2, 6]; controlled_since = before_current_turn; }`, with a set that
  a printing of this card has: `[2, 3, 6]` for Kiddie Coaster, Spinny Ride, Bumper Cars and Fortune Teller, `[2, 6]` for the others. The die is rolled as the precombat main phase begins, so the state starts in the upkeep: `turn { number = 2; active = A; phase = beginning; step = upkeep; upcoming = [B, A]; }` with
  `priority { holder = A; started_with = A; passed = []; }`, then two pairs of passes (upkeep, draw step) and one more pair for the visit ability. Give A a library, because the draw step draws. A target of the visit ability is named with
  `A choose for $booth choice 0 = $x;` after the second pair. Two cases with different `seed` lines are needed: one roll that shows a lit number and one that shows an unlit number, where nothing happens (`./scn seeds` tries seeds).
  The control that takes text away says nothing for an Attraction, so check by hand that each word of its text has a fact.
- `UNSUPPORTED: PlayerView autotap ... IncompleteKnowledge ... AutoPay` on the player view only: the automatic payment cannot plan this cost (*Nexus of Fate* discarded as a cost, *Chance for Glory* with lands). Pay by hand: `A activate $x ability printed 1 hold choosing { discard = $card; };`,
  `A payment commit;`, then the passes; with lands `A payment activate $land;` for each land before the commit. Do not replace the case with a weaker one.
- A choice of one land or permanent **of each type** (*Planar Overlay*, *Global Ruin*, *Cataclysm*) takes one `choose` line for each type in the printed order and for each player, also when only one object fits. The same dual land can be named twice. A partner case needs the lines of all players.
- **You** separate the cards and an opponent takes a pile (*Riddles in the Dark*, *Intrude on the Mind*): first the listed pile, `A choose for $card choice 0 = [$c1, $c4];`, then the opponent, `A choose for $card choice 0 = B;`, then `B choose for $card choice 0 = 1;` for the listed pile or `2` for the other one. An empty pile is `[]`. (If the **opponent** separates them, see "Two piles" above.)
- "An opponent chooses" after a search (*Realms Uncharted*, *Elemental Teachings*): first the list of found cards, then `A choose for $card choice 0 = B;`, then `B choose ...`. The line that names the opponent is also needed if nothing was found.
- An "enters" trigger that returns "up to" cards from the graveyard (*Invasion of Shandalar*) needs `A choose for $x choice 0 = [];` also if the graveyard is empty.
- **"Mana as though it were mana of any color"** (609.4b): colorless mana may pay for a colored symbol too, so a Wastes pays {R} (*Covetous Urge*, *Chromatic Orrery*). Only the other direction is refused: colored mana does not pay {C} (*Spatial Contortion*). "Mana of any type" allows both.
- `not_in_hand` is the right reason for a refusal if a card in exile or in the graveyard may not be played (any more), as long as a legal partner plays the same card with the permission.
- "Choose a nonland card from that player's hand or graveyard" (*Agonizing Remorse*): first `choice 0 = 1;` (hand) or `2;` (graveyard), then `choice 0 = $x;`. *Covetous Urge* takes the card at once.
- A target and `hold` in an activation: `B activate $x ability printed 1 hold targeting A;`.
- The state cannot hold a face-down card in exile. Foretell one with an action (*Doomskar*, `ability printed 2`).
- "The opponent sacrifices a creature that attacked": if only one creature fits, nobody is asked, so a refusal needs two that fit (*Gideon's Triumph*).
- **Discover X** (*Ashaya's Enduring Bond*): `A choose for $card choice 0 = $hit;` casts the card, `= [];` puts it into the hand. If it cannot be cast, nobody is asked. A spell that is cast this way needs its own pair of passes.
- "Choose a permanent type" (*Creeping Renaissance*): a bare word, `choice 0 = Creature;`; `Instant` is refused with `illegal;`.
- `./scn seeds` finds no seed also if an action of the script is refused. Run the case once before you look for a seed.
- "Search graveyard, hand, and library for **all** cards with that name" (*Cranial Extraction*, *Quash*, *Counterbore*): the list holds only hand and library cards (`[]` leaves the hidden ones); the graveyard cards go by themselves, and naming one is refused. With "any number of" or "up to four" (*Test of Talents*) the list holds the cards of all three zones, also the countered spell.
- A card name that does not fit ("nonland", "creature card name") is refused with `chosen value is not eligible`: a good `illegal;` case.
- *Turnabout*: first the type as a bare word, then `choice 0 = 1;` to tap or `2;` to untap.
- **Jump-start**: `A cast $card choosing { discard = $h; };`, no mode line. **Manifest dread**: `A choose for $card choice 0 = $x;` names the card that goes face down.
- A die roll whose legal results also fit another row (*Myrkul's Edict*): give the row a refused case that only this row refuses, with its own seed.
- "Unless its controller pays" with mana in the pool (*Mystical Dispute*): if the run stops at the question, write `B payment auto;` and the passes for the spell that goes on.
- "Move any number of counters" (*Bioshift*): the answer is the place in a list that begins with zero, so `choice 0 = 3;` moves two counters.
- Counters that a card spreads as it resolves (*Call of the Death-Dweller*): one line for each counter, `A choose for $card choice 0 = [$x];`, also if only one creature is there.
- A Trap or another alternative cost whose condition is false: a script with any `mode_group` line is refused for that reason alone. Write the case about a wrong target as a plain cast.
- *Dismantle*: `A choose for $card choice 0 = 1;` takes +1/+1 counters, `2` charge counters, and a second line names the artifact.
- "Target creature of an opponent's choice" on a **spell** (*Evangelize*): `A begin_cast $card;`, `B choose for $card choice 0 = $x;`, `A payment auto;` and the passes. `begin_cast` takes no more words, so an optional cost such as buyback cannot be declared for such a spell: park that case with kind `harness`.
- *Endless Detour* (a spell, a permanent or a card in a graveyard as the one target): a plain `targeting $x`, no `mode_group` line.
- A cost that puts an opponent's card from exile into their graveyard (*Processor Assault*): `choosing { exile = $y; }` in the cast line; a wrong card is refused with `illegal;`.
- "Put a counter on either of them" (*Wicked Slumber*): one `A choose for $card choice 0 = $creature;` line for each counter.
- Discover and cascade put the rest on the bottom at random: that is no shuffle, so `identity_epoch` stays 0. Write no fact with `= absent` for it.
- "That player may choose a creature they control … instead" (*Flaming Gambit*): `B choose for $card choice 0 = true;`, then `B choose for $card choice 0 = $x;`; to decline, only `choice 0 = false;`.
- **Miracle** with {X} (*Bonfire of the Damned*): `choose [$card]` reveals it, both players pass, `choose = $card` casts it, then one line for X, one for the target, and two more passes. A copy that is not the first card drawn gets no offer.
- **Kicker** on some cards (*Highly Illogical*, *Mirror Universe Intrusion*) is `mode_group 1 = [mode 1]` (not kicked) or `[mode 2]` (kicked), also if the card that `scn show` prints uses `choice 0`.
- A **commander** that leaves the battlefield: answer `A choose for $cmd choice 0 = [];` (it stays where it is) first; the "leaves the battlefield" trigger is then still on the stack and needs its own passes. If it dies in combat, one more round of passes comes between the `block` line and that answer.
- Attack two players and a planeswalker in one line: `A attack [$a, $b -> C, $c -> B, $d -> $jace] at C;`.
- **The turns after the list `upcoming`:** the test state enters the list as extra turns. When the list is used up, the normal order goes on from the active player of the state: with A active and `[A, B]` the turns are A, A, B, **B**, A. Write a list that reaches to the last turn of the case, or state no fact after it.
- An **untap limit** (*Static Orb*, *Winter Moon*) asks once for each permanent: `A choose for $card choice 0 = $x;`, one line each, no list. After the last allowed answer nothing is asked, so a third line proves nothing; show the third permanent as `tapped = true;`.
- **"If you would draw a card, … instead"** with a spell that draws two (*Divination*): each draw is replaced by itself, the first one completely before the second (121.2). Always write that case. *Abundance* and *Pavel Chekov* ask yes or no for both draws first, and *Sages of the Anima* asks for the first order twice: known faults, park them (kind `harness` if the script is refused, with "engine fault" in the note). *Eruth* and *Tomorrow* do it right.
- "You may instead choose land or nonland": `true` or `false`, then `1` for land or `2` for nonland, then the order of the rest: `ordered [$x]`, also for one single card.
- *Tomorrow, Azami's Familiar* (look at three, one to the hand, as a replacement): card by card, but the first one named ends up **higher**, as in the general form.
- *Lich's Mirror*: one line `ordered [...]` with all cards that go into the library, although it is shuffled then; the spell that caused the draw from the empty library is among them.
- "That many" after "return up to three target cards": one case in which a target leaves the graveyard in response (`B cast` *Test of Courage* with `mode_group 1 = [mode 1]`), so that fewer come back than were chosen.
- A limit or count of **permanents** needs a permanent that is no land among those that count.
- **"Permanents enter untapped" or "enter tapped"** (*Archelos*): write two cases with a land that enters tapped by its own text (*Rakdos Guildgate*). Its controller chooses which effect is applied first (616.1e), and the last one decides: `A choose for $gate choice 0 = 1;` in one case and `= 2;` in the other. The two cases must end differently, one tapped and one untapped. The rules give the choices no number, so say in the title only which order the case shows.
- "Enters as a copy of a card in a graveyard" (*Voq*): `choice 0 = $x;` at once, no `true` line; to decline, `choice 0 = [];`.
- One attacker, two blockers, damage for only one of them: name both, `[$b1: 1, $b2: 0]`.
- A lord with **two** extra votes or an "additional vote" (*Ballot Broker*): the second vote is asked for directly, `choice 0 = false;` declines it.
- "One into your hand and the rest into your **graveyard**" (*Underrealm Lich*): one line for the card that goes to the hand, nothing for the rest.
- "During your first, second, or third turn" (*Serra Avenger*): the number of the turn in the state is no history. Let the script play the turns; a case that starts with `number = 7` still counts as an early turn.
- "Remove a counter from a creature you control" as a cost (*Sage of Fables*): the cast or activation needs `choosing { sacrifice = $creature; }`, also if only one creature fits; without it the answer is `cannot_pay`.
- "Has no trample" as a refused case needs **two** blockers; with one blocker an `assign combat_damage` line is a setup error. `hold` on a mana ability is a setup error too.
- **"If this card is in your opening hand, you may begin the game with it on the battlefield"** (Leylines): state `turn { number = 1; active = A; phase = beginning; step = untap; upcoming = [B, A]; }`, `priority { available = false; }`, no mana; actions `A keep opening_hand; B keep opening_hand;`, then `A choose for $card choice 0 = ordered [1];` (in play) or `= [];` (stays in the hand). Model: `./scn like Leyline of Sanctity`.
- **Legend rule** with an old permanent in the state and a new one from the script: `choose for $new choice 0 = $new;` (the new one is the source).
- **Devour**: `A choose for $card choice 0 = [$a, $b];`, or `[]`. "An opponent gains control" needs `choice 0 = B;` also with one opponent.
- "**May** exile a card from a graveyard" while a trigger resolves (*Web of Inertia*, *God-Pharaoh's Gift*): `choice 0 = true;`, then `choice 0 = $x;` (no list); to decline, `choice 0 = false;`.
- A cast without `hold` while a trigger waits below it on the stack also resolves that trigger. Use `hold` and passes if the case is about the moment between them.
- To make a player discard or sacrifice in a script, use a **spell** (*Raven's Crime*, *Structural Collapse*), not a cost (*Tireless Tribe*, *Ashnod's Altar*): with such a cost the player view stops at `PlayerView autotap`, and `scn check` then calls the payment line removable.
- An ability that a kicked creature gets from its kicker (*Anavolver*, *Degavolver*): `ability printed 1`. A regenerated creature leaves combat (701.19a): the blocker lives if the damage comes after that.
- A **state trigger** ("When a player has no cards in hand, …", *Veiled Crocodile*): without its effect it repeats without end, and `scn check` reports "stack settlement exceeded". Add a case that casts with `hold`, passes exactly twice after the trigger went on the stack and states `stack.objects = [];`. "Becomes a 3/2 X creature" on an enchantment makes it **only** a creature (205.1a): state `card_types = ["Creature"];`.
- "Was blocked this turn" means an attacker that became blocked; "blocked this turn" is the blocker. Write one case for each.
- "Look at the top three cards, then put them back in any order" (*Pondering Mage*): one line, `choice 0 = ordered [$top, $second, $third];`, the first card named ends on top.
- "That player reveals X cards from their hand. You choose one of them" (*Taster of Wares*): `B choose for $card choice 0 = [$a, $b];`, then `A choose for $card choice 0 = $a;`. *Thassa's Oracle*: `choice 0 = $card` or `[]`; no line for the order at the bottom.
- "Your opponents can't …", "spells your opponents control": add the same action done by **you**, legal, and put something into that case that fails without the text of the card.
- "That creature's controller may have it deal damage … to any target of their choice" (*Pandemonium*, *Death Match*): that player answers both lines, even if the other player controls the enchantment: first `choice 0 = <target>;`, after the passes `choice 0 = true;`.
- "Exile target card …, exile the cards with the same name …, you may play one of the exiled cards" (*Kotose*): the targeted card is one of them too. Cast it in one case.
- "You may have it get +4/+0. If you do, …" (*Attack-in-the-Box*): `choice 0 = true;` or `false;`, not `cancel decision`.
- "You may sacrifice a Food **or** pay {2}{W}. When you do, …" (*Nimble Hobbit*): the first answer is a number: `choice 0 = 1;` the first way (with two Foods, then `choice 0 = $food;`), `choice 0 = 2;` the payment (then the `payment` lines), `choice 0 = 3;` neither; after that the target.
- The legal partner of a refused payment ("costs {1} less") must itself need the card: let the player use the reduction first, then cast the spell that must cost its full price.
- The player whose turn it is passes first in **every** step, also in the end step.
- "Any player may exile N cards from their graveyard. If a player does, …" (*Carrion Wurm*, *Carrion Rats*): `B choose for $card choice 0 = true;`, then `B choose for $card choice 0 = [$b1, $b2, $b3];`; to decline `false`. The active player is asked first; a player with too few cards is not asked.
- Look for an unknown answer form with a **probe card or a probe case name** of its own, not with the draft of the real case: `scn trace` and `scn run` freeze the facts of the case.
- "Reveal the top card. You may cast it … if its mana value is less" (*Rashmi, Eternities Crafter*): name the card, `choice 0 = $top;`, not `true`; `[]` declines, and the engine asks (answer `[]`) even if the card cannot be cast.
- "You may exile that card from your graveyard. If you do, you may play it" (*Containment Construct*): `choice 0 = true;` or `false;`. A second discover of the same trigger needs two passes before its `choose` line (*Curator of Sun's Creation*).
- "Create a token that's tapped and attacking" with **three** players (*Rite of Ascension*): one line for each token says whom it attacks, `A choose for $card choice 0 = B;`. With two players nothing is asked.
- With three players an empty `C block [];` of a player who is attacked alone stops in the player view. Let the attack go to B, or let C block with something.
- *Twiddle*: `choice 0 = tap;` or `untap;`. It is the simplest spell that targets a noncreature permanent and leaves it on the battlefield.
- **Trap:** "Mill four cards. You **may** put a land card from among them into your hand" (*Town Greeter*): `choice 0 = true;`, then `choice 0 = $land;`. If the `true` is missing, a case with a wrong card is refused only because the engine waits for yes or no, and it proves nothing. The refused case must have every line of its legal partner except the last.
- "Each player may scry 1" (*Eager Construct*): first all players answer `true` or `false` in turn order, then each one scries (`ordered [$x]`).
- "Each player may put counters on a creature they control" (*Agitator Ant*): for each player `true`, then `= $creature`, or `false`. "Goad up to one target creature": `[$x]` or `[]`.
- "You may cast a permanent spell from your hand", "from your hand or graveyard" (*In Search of Greatness*, *Anrakyr*): name the card, no `true`; `[]` declines. "You may tap two untapped creatures. If you do, discover" (*Caparocti*): `true`, then `[$x, $y]`.
- Attractions: a card still in the deck is in `A.attraction_deck`. Declining a myriad token: `[]`, not `false`; the exile at the end of combat needs its own passes.
- A probe case must begin with the name of the card (`town-greeter-probe`), or `scn run` does not find it.
- "Target player reveals N cards from their hand. You choose one of them" (*Klaw, Sonic Subjugator*): `B choose for $card choice 0 = [$h1, $h2, $h3];`, then `A choose for $card choice 0 = $h3;`. A script can't stop between the two.
- "Each opponent may scry 1" with several opponents: first all answer `true` or `false` in turn order, then each one who said yes scries.
- Enlist together with "whenever this creature enlists" (*Guardian of New Benalia*): `choice 0 = [$helper];`, then `choice 0 = ordered [1, 2];` for the two triggers. The scry answer comes after the first pair of passes.
- "You may discard a card. Then …" (*Azula, Ruthless Firebender*): `true` and then the card, or `false`. The card alone or `[]` is refused with "chosen value is not eligible".
- After a last `B block [];` the script is still in combat, also if `scn trace` shows `postcombat_main`. It takes 3 pairs of passes to the main phase, or 4 with a trigger on combat damage. A sorcery before that is refused with `sorcery_timing`.
- Ninjutsu on a **blocked** attacker is refused with `cannot_pay` (the return is a part of the cost): the proof line needs the words "cannot pay".
- A mana rock that you test must start tapped, or it pays for the spell of the case by itself (*Gatewatch Beacon*, *Ebony Fly*).
- **`scn helper` cuts the text of a helper card after 160 characters without a mark.** If the line ends in the middle of a sentence, the card can do more than you see (*Moonstone Eulogist*: it also triggers for each artifact that you sacrifice; *Charitable Levy*: noncreature spells cost {1} more). Take a card with a short text, best a creature without text or a basic land.
- Tokens as a cost ("sacrifice thirteen Blood tokens", "tap seven untapped Merfolk"): name each one in the order of the cost, `choosing { sacrifice = $created_token_1; sacrifice = $created_token_2; … }`. The names can have gaps in the order of creation; ask for the subtype of each name in a probe case. In the refused case name an object that exists and does not count (a Soldier token), never a name that does not exist.
- "Choose a color" when a permanent enters: the number (`choice 0 = 5;` is green). "Your choice of trample, hexproof, or haste": the number in printed order. "Four mana in any combination of colors": one `choose` line with the number of the color for each mana.
- "Any player may discard three cards" when you cast it (*Phantasmagorian*): the line names `$created_ability_1`, not `$card`: `true`, then `[$b1, $b2, $b3]`. "You may sacrifice a land. If you do" (*Tenured Tethermage*): `[$f1]` at once without `true`; `A cancel decision;` declines. For *Springbloom Druid* it is `true`, then `[$f1]`, and `false` declines: try both.
- A player without energy: `A.counter["energy"] = absent;`, not 0.
- "Add **X** mana in any combination of {U} and/or {R}" (*Vivi Ornitier*, *Selvala, Heart of the Wilds*): the line `activate … producing red;` makes all of it in one color, and `mode N` is refused with `mana_source_unavailable`. Show the mix by the automatic payment: cast a spell that needs both colors, and let the source be the only one that can pay.
- "Search your graveyard, hand, and/or library for a card named X" (*Gate to the Afterlife*): `true` (search the library, then it is shuffled) or `false`, then `= $card`. If no card fits, only the first line.
- "Sacrifices a creature of their choice" with only one creature that fits: nothing is asked, and a `choose` line is an error.
- "Reveal cards until you reveal a Shrine card. You may put that card onto the battlefield" (*Hei Bai*): `= $shrine` or `[]`. "Discard any number of land cards. When you do" (*Borborygmos and Fblthp*): `true`, then the list, then at once the target of the second ability.
- "Put a +1/+1 counter on a Snail you control" (*Wick*) asks even when there is only one: `= $snail`. Annihilator that a card gives: `B choose for $attacker choice 0 = [$permanent];`.
- "You may exile three cards from your graveyard. If you do, repeat this process" (*Insatiable Frugivore*): `true`, then `[$a, $b, $c]`, and the same again; `false` declines.
- Two abilities of different permanents that trigger together: `A choose for $card choice 0 = ordered [1, 2];`, then one pair of passes for each ability.
- "You may exile an instant or sorcery card with mana value X from your hand" (*Panoptic Mirror*): `true`, then `= $card`. "You may copy a card exiled with this. If you do, you may cast the copy": `choice 0 = 1` names the copy (the card itself is refused), its target is asked by `$created_copy_1`, and `A cancel decision;` declines.
- "Create a token that's a copy of a card exiled with this artifact" (*Mimic Vat*) asks for the card even when there is only one: `= $card`.
- "Add {R} or {G}" of a **triggered** ability (*Dal R'El*) asks for the number of the color: `4` red, `5` green.
- "Reveal the top X cards. You may put a card with … from among them" (*Lonis*): if no revealed card fits, nothing is asked, and `[]` is an error. A refused choice needs one card that fits among the revealed cards.
- A copy of a spell with choices (*Mentor's Guidance*): the choices of the copy are asked by `$created_copy_1`, those of the spell by the card.
- `C6-spare` with a land, a Sol Ring or a mana creature on the battlefield: the automatic payment uses it. Put it in tapped, or count it in the payment.
- `C3-action` in a case "the effect has ended": end in the turn of the opponent, where the tapped lands or the tapped card still show that the ability was used.
- An ability of a land that removes X storage counters for X mana (*Calciform Pools*, *Molten Slagheap*): name the colors in the activation, one for each mana: `A activate $land ability printed 3 producing blue black;` removes two counters. For one mana of one color for each counter (*Crucible of the Spirit Dragon*): `producing blue;`, then `A choose for $land choice 0 = 2;`. The form `choosing { variable x = 2; }` is refused.
- "For each opponent, up to one target ... that player controls" in an **activated** ability (*Vronos*): the target group has the number 65536 plus the number of the player (A = 1, B = 2, C = 3): `choosing { target_group 65538 = [$bears]; }`.
- Attractions: put only *Information Booth*, *Roller Coaster* and *Trash Bin* into a state, beside the card of the case. The other Attractions have no published record: the case passes in the kit and fails in the official run ("card is unavailable in this adapter"). The lit numbers must exist on a printing: `lights = [2, 6];`.
- "Becomes tapped" (*Lieutenant Hikaru Sulu*): one case taps the creature without an attack, for example with *Network Disruptor*, else "attacks" would pass too.
- "Activate only as a sorcery" needs no case. If you write one: `A attack [] at B hold;` and then the activation, refused with `sorcery_timing`; the partner activates it in the main phase from the same state.
- "Shuffle your hand and graveyard into your library" (*Midnight Clock*): the order of the cards is asked before the shuffle, `A choose for $card choice 0 = ordered [$h1, $h2, $g1, $g2];`. Without this line the script ends at the question.
- "{2}, {T}, Sacrifice this token: Search your library" (a Lander token): the token is gone when the search asks, so the line is `A choose for $created_ability_1 choice 0 = $found;`. `$created_token_1` is then unknown, or the name of another token.
- An `assign combat_damage` line that gives damage to the player from a creature without trample needs two blockers. With one blocker it stops with "combat has no defending player", which is an error of the script and no refusal.
- "If you would draw a card, you may instead search your library for a card" (*Archmage Ascension*): `A choose for $card choice 0 = true;`, then `A choose for $card choice 0 = $pick;`. Two draws of one spell are asked both before the first search (an engine fault): use a spell that draws one card.
- "Whenever this permanent is dealt damage" (*Phyrexian Totem*) after an `assign combat_damage` line: write the `choose` line at once, without passes. The trace shows priority and the trigger on the stack, but a pass gives `decision_pending`.
- Counters on a permanent in the state: `counters = {"charge": 3};` inside its braces. `counter["charge"] = 3;` is the form of a fact.
- **Conspire** (*Burn Trail*, *Rassilon, the War President*): the cast names the choice and the two creatures, `A cast $murder targeting $t1 choosing { choice 0 = 1; sacrifice = $c1; sacrifice = $c2; };` (the creatures are tapped, the word is only the form). The new target of the copy: `A choose for $created_ability_1 choice 0 = $t2;`. `choice 0 = true` gives `illegal_payment_decision`.
- "At the beginning of your upkeep, you may pay {R}{R}{R}. If you don't, ..." (*Rohgahh of Kher Keep*): `A payment auto;` pays, `A payment cancel;` declines. `choice 0 = false` fails with "no pending object choice". Without a line the engine pays by itself if it can.
- "Whenever one or more creatures attack, you may pay {1}{R}" (*Roar of Resistance*): an attack without `hold` also pays for the trigger. Without that mana it is refused as `cannot_pay`, which looks like a refused attack. Use `hold`, two passes, and `A payment auto;` or `A payment cancel;`.
- "Counter target spell unless its controller pays {1}", when that player has no mana: nothing is asked, and `B payment cancel;` fails with "payment action has no pending payment". Give one mana to show that the player declines.
- "Exile cards from the top of your library until you exile a ... card. You may cast that card" (*Jodah, the Unifier*): `A choose for $card choice 0 = $x;` casts it, `= [];` declines. `true` and `false` are refused.
- A player without experience counters: `B.counter["experience"] = absent;`. The number 0 differs.
- "Each opponent discards a card" as a trigger (*Hecteyes*) takes a list, `B choose for $hec choice 0 = [$x];`; the same words on a spell (*Raven's Crime*) take the card without brackets.
- "Whenever you cast a spell ..., you may copy it. If you do, you may choose new targets for the copy" (*Spider-Verse*): `A choose for $card choice 0 = true;` first, then `A choose for $card choice 0 = $x;` for the target. `false` makes no copy.
- "Whenever a permanent enters, you may pay {1}. If you do, create a token" (*Cadric, Soul Kindler*): `A payment auto;` pays, `A payment cancel;` declines; `choice 0 = true` fails with "no pending object choice". If lands pay for the spell too, `A payment auto;` stands twice: for the spell and for the trigger.
- *Lost Mine of Phandelver* with *Secret Door*, one activation for each room: `A choose for $created_ability_1 choice 0 = dungeon "Lost Mine of Phandelver";`, then for the next rooms `$created_ability_3`, `_5` and `_7` with the number of the room (`choice 0 = 0;`). A scry of the room is asked by the same name after two passes.
- "You may exile an artifact or creature card from your hand or graveyard" (*Mairsil, the Pretender*): first the place, `A choose for $card choice 0 = 1;` (hand), `2` (graveyard) or `3` (nothing), then the card, `A choose for $card choice 0 = $x;`. The first ability that Mairsil has from an exiled card is `printed 3`.
- "Each of your teammates" (*Imperial Mask*): the script language cannot declare teams. Park the card as `harness`, with rule 102.3.
- **Amplify** (*Ghastly Remains*): `A choose for $card choice 0 = [$z1, $z2];` names the cards to reveal, `[]` none.
- **Annihilator** printed on the card (*It That Betrays*): after the passes the defending player answers with one list, `B choose for $card choice 0 = [$x, $y];`. One card or three are refused.
- "Exiled cards with hit counters on them" (*Etrata, the Silencer*), cage counters and others: `card oracle "..." as $p1 { owner = B; zone = exile; counters = {"hit": 1}; }` in the state.
- **Convoke** (*Winter, Team Player*): declare only the mana that the creatures do not pay, and write a plain `A cast $card;`. The engine taps the creatures; show them with `$x.tapped = true;`. By hand, `A payment activate $x;` stops with "payment source has an ambiguous mana choice".
- "When this enters, ... then scry 1" (*Littjara Kinseekers*): cast with `hold`, two pairs of passes, then `A choose for $card choice 0 = $top;` (it goes to the bottom) or `= [];`. Without `hold` the next action stops with "opened an object group with no following choice action".
- **Ravenous** (*Broodlord*) with X = 5 or more: the draw and the other enters trigger come together, so `A choose for $card choice 0 = ordered [1, 2];` stands before the line of the other trigger.
- "You may cast this card from your graveyard by discarding two cards" (an additional cost with two parts): `A cast $card choosing { discard = $a; discard = $b; };`.
- **Exert**, the answer itself: `A choose for $card choice 0 = [$card];` exerts, `= [];` declines. To show that the creature stays tapped, go through the turn of the opponent (`upcoming = [B, A];`): with an extra turn (`upcoming = [A, B];`) the engine stops with `event_apply`. That is a known fault of the extra turn and no reason to park the card.
- **Evoke** with "when this leaves the battlefield, choose an opponent" (*Slithermuse*): `A cast $card choosing { mode_group 1 = [mode 2]; };`, then at once `A choose for $card choice 0 = B;`. A pass before it stops with `decision_pending`.
- "Look at the top X cards ... you may exile ... you may cast the exiled card" (*Keldon Flamesage*): `choice 0 = $x;` exiles, a second `choice 0 = $x;` casts, then `A choose for $x choice 0 = B;` for its target. `[]` declines each of them.
- "An opponent separates those cards into two piles" (*Sphinx of Clear Skies*): also with two players name the opponent first: `A choose for $card choice 0 = B;`, then `B choose for $card choice 0 = [$c1, $c3];` (the first pile), then `A choose for $card choice 0 = 1;` (the pile that you take). Without the first line: "choice actor is not the decision authority".
- Three players, C attacks A and B: one line `A block [];` ends the declaration of blocks for both; `B block [];` is refused in the player view.
- **Impending** (*Overlord of the Balemurk*): the normal cast is `A cast $card choosing { mode_group 1 = [mode 1]; };`, the impending cast `[mode 2]`. A plain cast stops with "modal cast requires exactly one mode group per decision".
- **Hideaway** or "you may play the exiled card without paying its mana cost" (*Cemetery Tampering*): `A choose for $card choice 0 = $x;` without a `true` before it, or `= [];` to decline. The played creature is then a spell on the stack: one pair of passes before it enters.
- "You may sacrifice it. If you do, destroy target creature" (*Blind Zealot*): yes is `A choose for $card choice 0 = $card;`, no is `A cancel decision;`. `true` and `false` stop with "object choice requires an object or one-based candidate ordinal".
- "When you cast this spell, any player may sacrifice a creature" (*Brain Gorgers*): `B choose for $created_ability_1 choice 0 = true;`, then `B choose for $created_ability_1 choice 0 = $b;`; `= false;` declines. Cast by madness, the trigger is `$created_ability_2`, with one pair of passes before the first answer.
- "Each opponent may ..." with three players (*Wernog, Rider's Chaplain*): one line for each opponent in the order of the turn: `B choose for $card choice 0 = true;`, `C choose for $card choice 0 = false;`.
- `A play $land;` does not resolve a landfall trigger: one pair of passes behind it. A `cast` without `hold` does resolve the trigger of the cast and of the entry.
- **Manifest a card from your hand** (*Scroll of Fate*), then turn it face up: `A activate $x ability printed 1 hold;`, also for a creature card with no morph (it pays its mana cost, 701.40b).
- "Damage divided as you choose among one or two targets" (*Twin Bolt*): `A cast $bolt choosing { target_group 1 = [$x, $y]; divisions 1 = [1, 1]; };`.
- **Mutate** (*Lore Drakkis*): `A cast $card choosing { mode_group 1 = [mode 2]; target_group 1 = [$host]; };`, then `A choose for $card choice 0 = 1;` (1 = over, 2 = under). The merged permanent keeps the name `$host`, so its trigger is answered with `A choose for $host choice 0 = ...;`, two triggers with `= ordered [1, 2];`. The normal cast is `mode_group 1 = [mode 1];`.
- A creature that is turned face up while a spell is on the stack (*Kheru Spellsnatcher*): `A activate $card ability printed 1;`, `A choose for $card choice 0 = $spell;`, then one pair of passes for the trigger.
- **Offering** ("Fox offering", "Goblin offering", *Patron of the Akki*): `A cast $card choosing { mode_group 1 = [mode 2]; sacrifice = $fox; };`. The normal cast of the same card is `mode_group 1 = [mode 1];`.
- "You may attach any number of Auras and Equipment you control to target permanent" (*Ardenn, Intrepid Archaeologist*): the target with its own line, then `A choose for $card choice 0 = [$a, $b];` without a `true`.
- **Squad** (*Endless Foot Assault*): `A cast $card choosing { choice 0 = 2; };` for two payments.
- "Put the rest on the bottom of your library in any order" is asked also when one card is left: `A choose for $card choice 0 = ordered [$x];`.
- **Myriad** with three players: after `B block [];` a `C block [];` is refused. All three players pass after the block; two damage triggers are then ordered, and the tokens are exiled at the end of combat.
- "That player discards a card" (*Oona's Blackguard*): the player answers with the card alone, `B choose for $card choice 0 = $h1;`; the list `[$h1]` is refused ("object choice requires an object or one-based candidate ordinal").
- "The Ring tempts you" (*Took Reaper*): `B choose for $reaper choice 0 = $x;` chooses the Ring-bearer.
- "You may remove a counter from a creature or planeswalker you control. If you do" (*Sanctuary Warden*): `choice 0 = true;`, then `= $x;` (the permanent), then the kind of counter, `= shield;`, `= loyalty;` or `= "+1/+1";`.
- "Separate them into a face-down pile and a face-up pile. An opponent chooses one" (*Curator of Destinies*): `A choose for $card choice 0 = [$c2, $c4];` (the first pile), then `A choose for $card choice 0 = B;`, then `B choose for $card choice 0 = 1;`.
- "As an additional cost to cast red permanent spells, you may pay 2 life. Those spells cost {R} less" (the five **Defilers**): `A cast $x;` with no declared mana, then `A payment activate $land;` for each land that the rest of the cost needs, then `A payment commit;`: the missing colored mana is paid with 2 life. With no line for a land the payment is refused (`cannot_pay`) as soon as the rest of the cost is not zero. `A payment activate $land;` … `A payment commit;` pays with mana only. With declared mana for the full cost the mana is used and nothing is asked.
- **Living Lore**: "as this creature enters, exile an instant or sorcery card from your graveyard" is `A choose for $card choice 0 = [$x];` (with no such card it still asks: `= [];`). "You may sacrifice it. If you do, you may cast the exiled card": `choice 0 = true;`, then `= $x;` or `= [];`.
- Two triggers of two permanents with one target each: `A choose for $card choice 0 = ordered [1, 2];`, then one target line for each source.
- Damage of an attacker with two blockers: `A assign combat_damage from $x = [$s1: 1, $s2: 0];` names both blockers, also the one with 0; else it is refused with `incomplete_combat_damage_assignment`.
- A trigger with "you may" that waits above the spell that caused it (*Dormant Gomazoa*): after the `choose` line the spell is still on the stack; it needs `B pass priority; A pass priority;` to resolve.
- A token that dies: in the facts `$created_token_1` can then mean the token that is left, so `$created_token_1.zone = absent` is wrong; use `battlefield.objects = [$card, $created_token_1];`.
- "Can't be turned face up" (*Karlov Watchdog*): the refused line is `B activate $m ability printed N;`, and the reason reads `cannot_pay`, as for "can't be activated".
- Two delayed triggers at the end step (*Protean Hydra*): `A choose for $card choice 0 = ordered [1, 2];` once more, after the same line for the counters that come off.
- A permanent with counters in the state: `counters = {"charge": 3};` inside its braces; `counter["charge"] = 3;` is only a fact of the `.check` file.
- "An opponent chooses a permanent you control" in a triggered ability (*Wormfang Crab*): `A choose for $card choice 0 = B;`, then `B choose for $card choice 0 = $x;`.
- "Sacrifice it unless you sacrifice five lands" (*Jokulmorder*): `A choose for $card choice 0 = [$l1, $l2, $l3, $l4, $l5];` pays, with no `true` before it. To refuse: cast with `hold`, two pairs of passes, then `A cancel decision;`.
- "You may put a land card from your hand onto the battlefield tapped. If you do, draw a card and repeat this process" (*Cultivator Colossus*): for each land `choice 0 = true;`, then `= $land;`, and one last `= false;`, also with no land in hand.
- "Each opponent faces a villainous choice" (*The Dalek Emperor*): `B choose for $card choice 0 = 2;` (1 is the first option, 2 the second), then, if the option names an object, `B choose for $card choice 0 = [$x];`.
- "As an additional cost to cast this spell, behold a Kithkin and exile it" (*Champion of the Clachan*): a card in the hand `A cast $card choosing { exile = $k; };`, a permanent `choosing { sacrifice = $k; }`.
- "Blitz {4}{B}": `A cast $card choosing { mode_group 1 = [mode 2]; };`; the normal cost is `[mode 1]`, and a cast without the group is refused.
- "When you cast this spell, destroy target permanent": `A cast $card;`, `A choose for $card choice 0 = $x;`, then two pairs of passes for the trigger and the spell.
- **Convoke** ("your creatures can help cast this spell", *Angel of Salvation*): a plain `A cast $card;` taps the untapped creatures by itself when the mana is missing.
- "While voting, you may vote an additional time" (*Tivit, Seller of Secrets*): `A choose for $card choice 0 = 1;`, then for the second vote `= 2;`, or `= false;` for none.
- "That player discards two cards" (*Ozai's Cruelty*): one line for each card, `A choose for $x choice 0 = $h1;`, then `= $h2;`; the list is refused.
- "Look at the top ten cards of your library, then exile any number of them and put the rest back on top of your library in any order" (*Ancestral Knowledge*): `choice 0 = [$c9, $c3];`, then `choice 0 = ordered [...];`, the first name ends on top.
- "Search your library for up to two Forest cards. Put one of them onto the battlefield tapped and the other into your hand" (*Flourishing Bloom-Kin*): `A choose for $card choice 0 = [$x, $y];`, then `A choose for $card choice 0 = $y;` names the one for the battlefield. With one found card the second line is still needed.
- "You may pay {1}{R/G}. When you do, this creature fights target creature you don't control" (*Slinza, the Spiked Stampede*): `A cast $x hold;`, two pairs of passes, the payment lines with `A payment commit;`, then `A choose for $card choice 0 = $target;`. After a cast without `hold` it stops with "committed command opened targets with no following choice action".
- **Modular** when the creature dies in combat (*Arcbound Fiend*): after the `B block` line one pair of passes, then `A choose for $card choice 0 = $golem;`.
- "When this creature dies, you may pay {1}. When you do, destroy all …" without a target (*Nevinyrral, Urborg Tyrant*): `A cast $murder targeting $card hold;`, two pairs of passes, then `A payment cancel;` or `A payment activate $l; A payment commit;`. After a cast without `hold` the engine pays by itself.
- **Impending**: `A cast $card choosing { mode_group 1 = [mode 2]; };`, and `[mode 1]` for the full cost.
- "Draw three cards … discard three cards" (*Sphinx* of B1043): one line `A choose for $card choice 0 = $x;` for each card, not a list.
- A targeted trigger on combat damage of an attacker that nobody blocks (*Aberrant*): `B block [];`, one pair of passes, then the `choose` line.
- Counters on a card in the state: `counters = {"charge": 6};` or `counters = {"+1/+1": 3};` inside the braces of the card. A line such as `counter["charge"] = 6;` is an error there; that form is only for facts.
- **Mutate**, trigger "whenever this creature mutates": after the merge the **host** answers, `A choose for $host choice 0 = [$x, $y];`. With the variable of the mutating spell it says "object card is not live". It also asks when no legal card exists: `= [];`.
- **Mentor** asks also with only one legal target: `A choose for $card choice 0 = $bear;`.
- A permanent that came back **face down** without being cast that way (*Ashcloud Phoenix*): `A activate $card ability printed N;` (its morph line) turns it face up.
- **Escape** that another card gives ("Each enchantment card in your graveyard has escape"): `A cast $c2 choosing { exile = $c1; exile = $c3; exile = $c4; };`, no mode line.
- **Mutate**, over or under: `A cast $card choosing { mode_group 1 = [mode 2]; target_group 1 = [$host]; };`, then `A choose for $card choice 0 = 1;` puts it on top, `= 2;` under it. The normal cast is `mode_group 1 = [mode 1]`. After a merged permanent has left the battlefield, `$card` and `$host` can be "not live": show its cards by a count (*Boneyard Wurm*), not by a zone.
- A combat damage trigger after `A assign combat_damage …;`: write the `choose` line at once; a pass before it gives `decision_pending`.
- "Scry 2" with both cards to the bottom: `A choose for $card choice 0 = ordered [$x, $y];`.
- "**Any opponent may sacrifice** a creature of their choice" (*Desecration Demon*): `B choose for $card choice 0 = true;`, then `B choose for $card choice 0 = [$b1];`.
- Combat damage among two blockers with a power of 1: name both, `A assign combat_damage from $card = [$bear: 1, $thopter: 0];`. The script then runs on to the postcombat main phase and also resolves an "at end of combat" trigger.
- A **planeswalker** that starts on the battlefield: `card oracle "…" as $jace { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; counters = {"loyalty": 3}; }`.
- "Remove up to three counters from another target creature or planeswalker" (*Mabel* and others): `A choose for $card choice 0 = 4;` is the amount (a place in the list 0, 1, 2, 3), then one line for each counter with its kind, `A choose for $card choice 0 = "+1/+1";` (`loyalty` without quotes for a planeswalker). For no counter `= 1;` alone.
- **Villainous choice** ("faces a villainous choice — …, or …"): the player who faces it answers with `B choose for $card choice 0 = 1;` or `= 2;`, in the order of the text.
- "Put a creature card **exiled with** it onto the battlefield" (*Sothera*): `A choose for $card choice 0 = $x;` is needed also when only one card fits.
- Token names again: when two effects create tokens in one turn, `$created_token_N` need not follow the order of creation. When a token is gone, the names of the others move up. Prove the kind of a token with its subtype.
- **Escape** ("Escape—{4}{G}, Exile three other cards from your graveyard"): `A cast $card choosing { exile = $e1; exile = $e2; exile = $e3; };`, without a mode.
- "**For each player**, destroy up to one nonbasic land that player controls" (*Krenko's Buzzcrusher*): one list for all players, `A choose for $card choice 0 = [$mine, $theirs];`. Separate lines `choice 0` / `choice 1` are refused with "choice source does not match the resolving artifact".
- An activated ability of a **token** that asks something (*Lander*: "Search your library for a basic land card"): `A activate $created_token_1 ability printed 1 hold;`, both pass, then `A choose for $created_ability_1 choice 0 = $a1;`.
- A **suspended** card in the state block: `zone = exile; counters = {"time": 1};` (`counter["time"] = 1` is only the spelling of a fact).
- "You may **discard a card or pay {2}**. When you do, …" (*Anthropede*): `A choose for $card choice 0 = 1;` (discard, then the card, then the target), `= 2;` (then `A payment auto;`, then the target) or `= 3;` (neither). The "when you do" trigger then needs one pass from each player.
- "You may put a +1/+1 counter on this creature. **If you don't**, …" (*Black Widow*): `A choose for $card choice 0 = true;` takes the counter, `= false;` declines.
- "**Each player chooses an artifact, a creature, an enchantment, and a planeswalker** …, then sacrifices the rest" (*Cataclysmic Gearhulk*): one line for each type and player, in the printed order: `A choose for $card choice 0 = $ring;`, `… = $bear;`, `… = $anthem;`, `… = $jace;`, then the same with `B choose`. A list is refused. A permanent of two types can be named on both lines.
- "That player **copies that spell for each other** Golem" (*Precursor Golem*, *Zada*): `A choose for $card choice 0 = [$created_token_1, $created_token_2, $theirs];` gives the order of the copies (`B choose …` when B cast the spell); then a pair of passes for the spell and for each copy.
- A permanent that **can't be destroyed** although its card has no such text: `counters = {"indestructible": 1};` in the state block (122.1b). It shows "for each … destroyed this way" (*Krenko's Buzzcrusher*).
- **Manifest** (*Temur War Shaman*): a manifested creature card with no morph text is turned face up with `A activate $top ability printed 1 hold;`. The mana cost is paid from the pool or by the lands.
- "Target opponent **may have you** draw a card. If they don't, …" (*Tell Me What You See*): the opponent answers, `B choose for $card choice 0 = true;` or `= false;`.
- "You may **sacrifice X** Foods. **When you do**, up to X target …" (*Campsite Cuisine*): `A choose for $card choice 0 = true;`, then the Foods `= [$r1, $r2];`, then the targets `= [$a1, $a2];`. The length of the first list is X.
- "Target opponent gains control of up to one target creature you control" (*Jon Irenicus*): `A choose for $card choice 0 = B;`, then `A choose for $card choice 1 = [$gift];`.
- "Mill that many cards. You may put a Saga card **and/or** a land card from among them onto the battlefield" (*Eivor*): after the `assign combat_damage` line write `A choose for $card choice 0 = true;` and `A choose for $card choice 0 = [$saga, $forest];` at once, with no pass before them.
- Two landfall triggers of one permanent from one land (*Koth of the Homestead*): `A choose for $card choice 0 = ordered [1, 2];`, then the target of the second one.
- "You may tap two untapped creatures you control. When you do, …" (*Kitt Kanto*): `A choose for $card choice 0 = true;`, then `= [$x, $y];`, then the target.
- A **conspiracy** ("Start the game with this conspiracy face up in the command zone", *Weight Advantage*) starts in the command zone: `card ... as $c { owner = A; zone = command; }`, with no controller line.
- **Hidden agenda** ("secretly choose a card name", "turn this conspiracy face up any time", *Brago's Favor*, *Double Stroke*): `{ owner = A; zone = command; agenda = ["Grizzly Bears"]; }` in the state is the face-down conspiracy with its name. `A activate $c ability printed 1;` turns it up. While it is face down it does nothing, and only its owner can turn it up.
- "Whenever you cast an instant or sorcery spell with the chosen name, you may copy it. You may choose new targets" (*Double Stroke*): `A choose for $c choice 0 = true;`, then `= [B];` for the target of the copy. "You may search your library for any number of cards with that name" (*Secret Summoning*): `= true;`, then `= [$found];`.
- "Choose a card name" as it enters (*Runed Halo*): `A choose for $card choice 0 = "Lightning Bolt";`. "Choose a card type" (*Serra's Emissary*): `A choose for $card choice 0 = Creature;`. "As it enters, choose a player" (*True-Name Nemesis*): `= [B];`.
- "Gains protection from the color of your choice" (*Jeweled Spirit*, *Razor Barrier*, *Apostle's Blessing*, *Giver of Runes*): the choice is made on resolution, so write the spell with `hold`, a pair of passes and then the number. The order is the printed one: with "from artifacts or from the color of your choice" 1 is artifacts and 2 to 6 are white, blue, black, red, green; with "from colorless or" 1 is colorless.
- "Change the text of target permanent by replacing all instances of one color word with another or one basic land type with another" (*Mind Bend*, *Whim of Volrath*): cast with `hold`, a pair of passes, then `A choose for $card choice 0 = basic_land_words forest island;` or `A choose for $card choice 0 = color_words black red;`: first the old word, then the new one.
- "Each creature spell you cast has **emerge**" (*Herigast, Erupting Nullkite*): `A cast $wurm choosing { mode_group 1 = [mode 2]; sacrifice = $crab; };`. Mode 1 is the cast for the full mana cost.
- "Roll two d4 and **choose one result**" (the Endeavor cards, *Wild Endeavor*): the answer is the number that was rolled **plus one**: `A choose for $card choice 0 = 5;` takes the 4 (on a d10 `= 11` takes the 10, and `= 1` is never accepted). Take the two numbers from `./scn seeds CASE`, or leave out what depends on them.
- "Change the target of target spell / activated ability with a single target" (*Reroute*, *Imp's Mischief*): the new target is named on resolution, `B choose for $reroute choice 0 = $pyro;`. An ability on the stack is the target `$created_ability_1`.
- "Gain control of target noncreature spell. You may choose new targets for it" (*Commandeer*): `B cast $cmd targeting $bolt hold;`, passes, `B choose for $cmd choice 0 = A;`.
- "That creature's controller may sacrifice a land of their choice. If the player does, they may copy this spell and may choose a new target for that copy" (*Chain of Silence*): the controller answers four lines for `$chain`: `= true;` (sacrifice), `= [$forest];`, `= true;` (copy), `= $mine;` (new target). The copy is `$created_copy_1`, and its own question is answered `for $created_copy_1`.
- "You may **reselect which player or permanent** target attacking creature is attacking" (*Portal Mage*, *Tuvok*, *Windshaper Planetar*, *Misleading Signpost*): for each creature one line `B choose for $card choice 0 = B;` or `= $jace;`. A creature that has only one possible defender gets no line.
- "Each player exiles cards from the top of their library until they exile a nonland card. You may cast any number of spells from among" them (*Etali, Primal Conqueror*, *Fevered Suspicion*): one line for each spell, `A choose for $card choice 0 = $hit_b;`, then `= $hit_a;`. A Bear that could still be cast and is not wanted: `= [];`.
- "You choose a nonland card from it. Search that player's graveyard, hand, and library for all cards with the same name as that card and exile them" (*Lobotomy*, *Shimian Specter*): first `A choose for $card choice 0 = $inhand;`, then the found cards `= [$inhand, $inlib];`. Cards in a hidden zone may be left there: `= [];`.
- "As this creature enters, **sacrifice any number of** untapped Forests / creatures" (*Wood Elemental*, *Dracoplasm*): `A cast $card;`, then `A choose for $card choice 0 = [$first, $second];`.
- "You may put a creature or Vehicle card from your hand onto the battlefield" (*Oviya, Automech Artisan*, *Ultra Magnus*): two lines, `= true;`, then `= [$card];`. A card of another kind, or one in the hand of B, is refused on both boundaries. "You may attach it" afterwards (*Vault 101: Birthday Party*) takes two more: `= true;`, then `= [$bear];`.
- "Each player may discard a card" (*Mog, Moogle Warrior*): for each player in turn order `X choose for $mog choice 0 = true;`, then `X choose for $mog choice 0 = [$card];`; a player who declines answers `= false;`.
- "Exile a card from your hand face down" (*Gustha's Scepter*): `A activate $scepter ability printed 1 hold;`, passes, `A choose for $scepter choice 0 = [$gone];`.
- "If damage is prevented this way, you may have Channel Harm deal that much damage to target creature" (*Channel Harm*): after the damage was prevented the question comes, `A choose for $harm choice 0 = true;`.
- "Whenever you draw a card, target opponent mills two cards. If two nonland cards that share a color were milled this way, repeat this process" (*Sphinx's Tutelage*): the draw trigger asks for its target, `A choose for $tutelage choice 0 = B;`; the repeats ask nothing.
- **Counters with a name of their own** (*Communal Brewing*, *Lady Octopus*): `counters = {"ingredient": 2};` in the state, `$brew.counter["ingredient"] = 3;` as a fact.
- "Roll the planar die" needs `zone A.planar_deck bottom_to_top { ... }` and the plane that is face up as `{ owner = A; zone = command; }`.
- "You may pay {1} and exile a card from your graveyard" on resolution (*Sylvia Tilly*): `A choose for $card choice 0 = [$g1];` pays, `A payment cancel;` declines.
- "Any number of target players" (*Tinybones Joins Up*): `= [A, B];` or `= [];`. "Exile any number of other target permanents" (*Silver Surfer*): `= [$bear, $forest];`.
- "For each player, exile up to one other target ... that player controls" (*Vault 13: Dweller's Journey*): one line for each player in turn order, `choice 0 = [$x];`, `choice 1 = [];`, `choice 2 = [$y];`. One list for all players is refused.
- **Read ahead** (*The Phasing of Zhalfir*): right after the cast `A choose for $card choice 0 = 1;` names the chapter, then the target of that chapter.
- A permanent that is phased out: `$bear.phased_out = true;`. The list `battlefield.objects` is no proof of it.
- "You may sacrifice another creature or planeswalker" (*Tevesh Szat, Doom of Fools*): `= true;`, then `= $mem;`.
- "Unless you sacrifice three creatures, pay 3 life, ..." with several of them (*Tresserhorn's Lord*): the target, the passes, `= true;`, the three creatures, then `= ordered [1, 2, 3];`.
- "Search your graveyard, hand, and library for a card named ..." (*Kassandra, Eagle Bearer*): `= [$spear];` without a yes or no before it.
- "Its controller may search their library for a basic land card" (*Assassin's Trophy*): `B choose for $trophy choice 0 = true;`, then the land.
- Surveil 2 and both cards stay: `= ordered [];`, then `= $l1;` for the order on top, one line for each card except the last (*Wurmwall Sweeper*).
- "Put a stun counter on one of them" (*Aerith Rescue Mission*): the question comes even if there is only one, `A choose for $card choice 0 = $only;`.
- Two triggers of one permanent as it dies (*Worldspine Wurm*): `= ordered [1, 2];`.
- A spell that is cast while something resolves (*Yue, the Moon Spirit*, *Brain in a Jar*) and a reflexive trigger (*Seven of Nine*) each need one more pair of passes.
- **Teamwork** without modes (*Crossover Collaboration*): `A cast $card choosing { choice 0 = true; sacrifice = $t1; sacrifice = $t2; };`. `sacrifice` alone gives "chosen object cannot pay the additional cost".
- A Siege or another permanent that enters by an effect and has no legal target (*Branching Timeline* with *Invasion of Shandalar*): `A choose for $siege choice 0 = [];`.
- A player who drew no card has `cards_drawn = 0`, not `absent`. The level of a Class has no fact: show it by the ability of that level.
- "You may pay {0} rather than pay the equip cost" (*Bruenor Battlehammer*): the numbers are the same as for a spell, and the target goes into the braces: `A activate $sword ability printed 2 choosing { mode_group 1 = [mode 701591]; target_group 1 = [$bear]; };` pays the printed cost, `[mode 701600]` pays {0}.
- The copy of a spell may keep its target (*Ether*): name the old target again, `A choose for $card choice 0 = B;`.
- **Demonstrate** (*Replication Technique*, *Healing Technique*): the trigger resolves above the spell, so cast with `hold` and pass once. `A choose for $card choice 0 = true;` makes the copy, `= $x;` gives it a new target. With three players `A choose for $card choice 0 = C;` comes after that target. Then the opponent answers `C choose for $card choice 0 = $y;`. `A cancel decision;` or `B cancel decision;` keeps the old target; to name the old target is refused if that player could not choose it. The tool gives two tokens of one player no fixed numbers, so no fact may name which of them is `$created_token_2`.
- **Awaken** (*Encircling Fissure*): the cast for the mana cost needs `choosing { mode_group 1 = [mode 1]; target_group 1 = [B]; }`. `targeting B` stops with "modal cast requires exactly one mode group per decision".
- "You may sacrifice a Food" on resolution (*Bristlebud Farmer*): `= [$food];`, or `A cancel decision;` to decline. "You may put a creature card from among them into your hand" afterwards: `= true;`, then `= $x;`.
- "You may discard a card. If you do, ..." on an enters trigger (*Resonance Technician*): `= [$pitch];`, or `= [];` to decline. For *Formidable Speaker* it is `= true;` and then `= $pitch;`, or `= false;`.
- "Tap X untapped artifacts you control" as a cost with X: `choosing { variable x = 1; sacrifice = $ring; target_group 1 = [$shock]; }`.
- "You win the game" (*Hedron Alignment*): the facts are `result.ended = true;` and `result.A = win;`.
- "You may reveal this card from your opening hand" (*Providence*): in the first upkeep `= ordered [1];` reveals, `= [];` declines.
- An effect that chooses "a source of your choice" (*Shadowbane*, *New Way Forward*) needs a second source that deals damage first: it goes through, and the shield still waits.
- "Countered by a spell **or ability**" and "destroyed by a spell **or ability**" (*Summoning Trap*, *Cobra Trap*): *Spellstutter Sprite* counters with an ability, *Wasteland* destroys with one.
- A land that says "enters tapped" is no proof of "lands you control enter untapped" (*Warp Speed*): its controller chooses which effect applies last (616.1). Let a spell put the land onto the battlefield tapped (*Vastwood Surge*).
- "You may pay {0} rather than pay the equip cost of the first equip ability you activate" (*Forge Anew*): `mode_group 1 = [mode 701600]` is free, `[mode 701591]` pays, as with *Bruenor Battlehammer*. As soon as the free use is spent, or if the other player activates, the line takes no `mode_group`.
- "When this creature enters, you may pay {X}. If you do, ..." (*Squealing Devil*): no question asks for the number. `A payment activate $land;` for each mana as the trigger resolves, then `A payment commit;`. X is what was paid. `A payment cancel;` declines.
- Scry 3 as one trigger (*Sphinx of Foresight*): `A choose for $card choice 0 = ordered [$third, $second];` puts both on the bottom, and the last card stays on top without a further question.
- Opening hands: the player who takes the first turn keeps first. If B starts: `B keep opening_hand;`, then `A keep opening_hand;`. The other order stops with `opening_hand_closed`.
- "Up to X target creatures, where X is the number of times it was kicked" and X is 0 (*Marshal's Anthem*, *Voyager Drake*): the trigger still asks, `A choose for $card choice 0 = [];`.
- "You may pay {0} rather than pay the **cycling cost** of the first card you cycle each turn" (*Gavi, Nest Warden*, *New Perspectives*): `A activate $card1 ability printed 1 choosing { mode_group 1 = [mode 701600]; };` is free, `[mode 701591]` pays the printed cost. As long as the offer stands, a line without `mode_group` is a setup error; without the offer the line takes none.
- "**Choose a counter** on target permanent or player. Give that permanent or player another counter of that kind" (*Animation Module*, *Dathon, His Heart Open*, *Ichormoon Gauntlet*): the kind is a word, `A choose for $card choice 0 = charge;` or `= "+1/+1";` or `= poison;`. It is asked also if there is only one kind. *Animation Module* names its target group with a mode: `mode_group 1 = [mode 1]` for a permanent, `[mode 2]` for a player.
- "For each kind of counter on target permanent or player" (*Skyship Plunderer*, *Powerful Broker*) asks no kind: the target is the whole answer.
- "Copy that spell twice. You may choose new targets for the copies" (*Complete the Circuit*): `choice 0 = $x;` for the first copy, `choice 1 = $y;` for the second one, `choice 1 = [];` to keep the old target. `A cancel decision;` is refused.
- A cost that is offered under a condition (*Mindbreak Trap*, *Summoning Trap*, *Cobra Trap*): while it is offered, `mode_group 1 = [mode 2]` takes it and `[mode 1]` pays the mana cost. While it is not offered, every `mode_group` line is refused with "spell did not offer the declared mode choice".
- "Goad up to X target creatures" on an attack trigger (*Galvanizing Tenor*): `= [$g, $h];`. Every blocker must be named as combat damage is divided, `[$g: 4, $bear: 0]`.
- **Enduring story** (*Kíli the Resourceful*): a state block with three such permanents gives no story. Let the third one enter in the script.
- Two tokens that enter together with two triggers each (*Rapid Augmenter*): `= ordered [1, 2, 3, 4];`.
- "You may put a land card milled this way into your hand" (*Sparring Dummy*): yes or no, also if no such card was milled. "You may put a creature card and/or a land card from among them into your hand" (*Sludge Titan*): since Landing 22 one list for both kinds, `A choose for $card choice 0 = [$bear, $forest];`, with one of them or `[]` for less. Two cards of one kind are refused.
- "You may reveal a creature card **and/or** a land card from among them" (*Gift of the Gargantuan*): two lines, first `A choose for $card choice 0 = [$bear];`, then `A choose for $card choice 0 = [$forest];`, `[]` for none. Then `A choose for $card choice 0 = ordered [...];` for the cards on the bottom. `choice 1` is refused.
- "You may cast it without paying its mana cost" in the middle of a resolution (*Solstice Revelations*): after `A choose for $card choice 0 = $x;` the spell is on the stack and needs a pass from each player.
- **Epic** (*Eternal Dominion*, *Endless Swarm*, *Enduring Ideal*): at each upkeep the trigger and then the copy need a pair of passes each. After the trigger, a copy with a target asks `A choose for $card choice 0 = B;` for the new target, `A cancel decision;` keeps the old one. The search of the copy asks `A choose for $card choice 0 = $art;`.
- The **cost** "Put a card from your hand on top of your library:" (*Leashling*, *Penance*, *Hidden Retreat*): `A activate $card ability printed 1 choosing { sacrifice = $back; };` with the card of the hand as `$back`. Without it the run only says `cannot_pay`; `choice 0 = $back` does not work.
- A `choice N` that the spell does not offer (`A cast $bear choosing { choice 0 = 1; };` on a spell without replicate) is ignored, not refused. A case with `illegal;` cannot be built from it: show instead that nothing is copied.
- A face-up token has `$created_token_1.face_down = absent;`, not `false`.
- "Copy it for each other instant and sorcery spell you've cast before it this turn. You may choose new targets" (*Thousand-Year Storm*) with two copies: `A choose for $card choice 0 = $crab;` for the first copy, `A choose for $card choice 1 = B;` for the second one. A second `choice 0` is refused ("target group has already been answered").
- `controlled_since` takes `before_current_turn` or the number of a turn (`controlled_since = 2;`), not `current_turn`.
- **Melee** with several attackers (*Depthshaker Titan*): one trigger for each of them, so `A choose for $card choice 0 = ordered [1, 2, 3];` comes right after the `attack ... hold`.
- A card that is cast from exile (*Fires of Mount Doom*) and stops in the player view with "PlayerView autotap": pay by hand, `A payment spend red; A payment commit;`. The spell then resolves by itself.
- "For each player, choose up to one other target ... that player controls" in one trigger (*Kitesail Larcenist*): one line for each player, `A choose for $card choice 0 = [$ring];`, then `A choose for $card choice 1 = [$captain];`. One list for all players is refused here.
- "You may cast target instant or sorcery card ... without paying its mana cost" on a trigger (*Halo Forager*): `A choose for $card choice 0 = $theirs;` casts it (`true` is refused), `= [];` declines. Then `A choose for $theirs choice 0 = B;` gives its target.
- "Reveal a Cleric card, a Rogue card, a Warrior card, and/or a Wizard card" (*Harper Recruiter*): one line for each type, each of them `choice 0 = [$x];`. A type without a candidate is not asked.
- "Put that card onto the battlefield or into your hand" (*Illuna, Apex of Wishes*): `A choose for $host choice 0 = 2;` for the battlefield, `= 1;` for the hand.
- "Reveal the top card of your library. You may cast it without paying its mana cost" on an attack trigger (*Yennett, Cryptic Sovereign*): `A choose for $card choice 0 = $top;` casts it, `= [];` declines. `true` and `false` are a script error.
- "You may reveal a card you own from outside the game" (*Legion Angel*): with nothing that fits, `choice 0 = true;` is accepted and no other question follows, so there is no refused case.
- "Any number of target opponents" as a trigger (*Communal Brewing*): `A choose for $card choice 0 = [B, C];`, then the passes that resolve it.
- "Whenever you cast a spell with cascade" (*The First Doctor*): the cascade and this trigger come together, `A choose for $card choice 0 = ordered [1, 2];`, then the target.
- "If two or more players have lost the game" (*Hot Pursuit*): four or five players in the state block, `player D { life = 2; }`, then a Shock at each of them.
- "More Than Meets the Eye {2}{W} (You may cast this card converted for {2}{W}.)" (*Ultra Magnus, Tactician*): `A cast $card face back;`. A `mode_group` line is refused.
- "Each opponent discards two cards" from *Ozai's Cruelty*: one line for each card, `B choose for $cruelty choice 0 = $x;`; a list is refused.
- "You may reveal a planeswalker card from among them and put it into your hand" (*Carth the Lion*): `A choose for $card choice 0 = $pick;` without brackets takes it, `= [];` declines; `= [$pick];` is refused.
- "You may destroy target artifact defending player controls. If you do, ..." (*Floral Spuzzem*): the target line, two passes, then `A choose for $card choice 0 = true;` or `= false;`. `payment auto` and `payment cancel` do not fit here.
- "The player casts it without paying its mana cost if able" (*Wild Evocation*): `A choose for $card choice 0 = $bear;`, then the target line of the spell, `A choose for $shock choice 0 = B;`. `= [];` only if the card cannot be cast.
- "You may reselect which player or permanent target attacking creature is attacking" (*Misleading Signpost*, *Portal Mage*): the target line, the passes, then `A choose for $card choice 0 = true;` and `= C;` or `= $walker;`. `A cancel decision;` declines. Afterwards the new defending player blocks: `C block [$wall -> $giant];`. With three players each defending player who has a creature gets a `block` line; if none of them has one, write one empty line for the player who was attacked first (`A block [];`), also when all attackers now attack another player. The player view refuses every other empty line.
- "{X}, {T}: Copy the exiled card. You may cast the copy" (*Elite Arcanist*): `A activate $card ability printed 2 choosing { variable x = 3; };`, then `choice 0 = 1;`, the target line for `$created_copy_1`, then the passes.
- "Each opponent discards a card" as an activated ability (*Tinybones, Bauble Burglar*): a list, `B choose for $card choice 0 = [$x];`.
- "When that permanent enters, return up to one target permanent card" in the text of a spell (*Jailbreak*): the target of this later trigger is a list, `A choose for $card choice 0 = [$giant];`, and it needs the passes of all players before it resolves.
- "Search your library for a basic land card. You may put that card onto the battlefield if …" (*Ruin in Their Wake*, *Caravan Vigil*): two lines, `choice 0 = $land;` for the search, then `choice 0 = [$land];` for the battlefield or `choice 0 = [];` to decline.
- "Target player reveals three cards from their hand. You choose two of them" (*Noggin Whack*): `B choose for $card choice 0 = [$h1, $h2, $h3];`, then `A choose for $card choice 0 = [$h1, $h3];`.
- "Choose one that hasn't been chosen this turn" at the damage trigger (*Parapet Thrasher*): the number of the mode, `A choose for $card choice 0 = 2;`, before the passes.
- "As an additional cost, you may exile a creature card from your graveyard" (*Redemptor Dreadnought*): `A cast $card choosing { variable x = 1; exile = $dead; };`; `variable x = 0;` declines.
- In a `.check` file the exile zone is `exile` without a player: `$bear.zone = exile;`.
- "Cumulative upkeep—Add {R}" (*Braid of Fire*): `A choose for $card choice 0 = true;` pays and `= false;` declines; there is no `payment` line. "Cumulative upkeep—Have an opponent create …" (*Varchild's War-Riders*): `= true;`, then one line `= B;` for each age counter, also with two players.
- "Pay any amount of mana" as an ability resolves (*Karn, Living Legacy*): `A payment spend colorless;` once for each mana, `A payment commit;`, then the choice of the card. `commit` alone pays nothing.
- "You may reveal the top card of your library" (*B'Elanna Torres, Scrapper*): `choice 0 = 1;` reveals it, `= 2;` does not; `true` and `false` are refused.
- "Discards a card unless they put a card from their hand on top of their library" (*Tainted Specter*): `= false;` discards; `= true;` and then `= $h2;` puts the card back. The card line is needed with one card in the hand too.
- "Each player who can't discards a card" (*Plaguecrafter*, *Momentum Breaker*): the player answers with `= [$c1];`, also with only one card in the hand.
- "You may attach it to target creature" (*Magitek Scythe*): `= $bear;` names the target, both players pass, then `= true;` or `= false;`.
- Harmonize with a tapped creature: `A cast $card choosing { variable x = 3; sacrifice = $helper; };` (*Nature's Rhythm*).
- One mode too many, or the same mode twice for "choose two", is refused in the cast ("chosen mode is not legal for this spell") and in the choice of a trigger (`choice 0 = [1, 2];`, "chosen modes are not eligible").
- An opponent gets a creature onto the battlefield in your turn with *Thran Temporal Gateway* and a legendary card: `B choose for $gateway choice 0 = true;`, then `= [$x];`. It serves "whenever another Vampire you control enters" and the like.
- `payment cancel;` is refused if the player has no way to pay: give that player an untapped land. `hold` stands before `choosing`.
- **Ripple 4** (*Surging Flame*, *Surging Might*): `A cast $card targeting $x hold;`, both players pass, then `A choose for $card choice 0 = true;` reveals (`= false;` does not). `A choose for $card choice 0 = $copy;` casts a card with the same name (`= [];` declines), followed by its target line, `A choose for $copy choice 0 = B;`. Then the rest goes to the bottom: `A choose for $card choice 0 = ordered [$o1, $o2, $o3];`. If none of the four has the name, only the last line is asked. The copy ripples too: both pass, and the same lines for `$copy`.
- "Creatures can't attack (or block) unless their controller pays {X} for each" (*War Tax*, *War Cadence*, *Forbidding Spirit*): no line for the payment. The `attack` or `block` line taps the lands. One land too few is `cannot_pay`. Tapped lands and marked damage are different in the next turn: the damage goes away in the cleanup step, the lands stay tapped until their controller untaps.
- "Each player chooses a number of permanents ... equal to the fewest, then sacrifices the rest. Each player discards cards the same way" (*Balancing Act*, *Restore Balance*): each list names what the player **keeps**. A player who keeps all permanents is not asked, but a player who keeps all cards of the hand is.
- "Each player loses X life, discards X cards, sacrifices X creatures, then sacrifices X lands" (*Death Cloud*): each list names what is **lost**. A forced sacrifice is not asked.
- Sacrifices of all players happen at the same time. *Venom, Eddie Brock* of A and a Villain of B show it: Venom sees the Villain die, and A draws. If the players had to choose, the triggered abilities still wait: all players pass once for each of them.
- An ability that a card in the graveyard gets (encore from *Wire Surgeons*, embalm from *Cursecloth Wrappings*): `A activate $dead ability printed 1;` for a card without an activated ability of its own. Give the mana of the cost in the refused cases too, or the case is refused only because nobody can pay.
- "For each opponent, gain control of target permanent that player controls" (*Blatant Thievery*): `A begin_cast $card;`, then one `choose` line for each opponent, `choice 0 = [$x];` and `choice 1 = [$y];`, also with exactly one target for each.
- An Aura that a search puts onto the battlefield (*Defiant Vanguard*): the permanent that searches asks for the creature, `A choose for $card choice 0 = $host;`. With one possible creature nothing is asked.
- "Put two cards from your hand on top of your library in any order" (*Cavalier of Gales*, *Hidetsugu and Kairi*): two lines, `= [$h, $c4];` and `= ordered [$h, $c4];`. The first name is the top card. A refused case ends with the first line.
- "You may discard a card. If you do" on a combat trigger (*Green Goblin*): `= $pitch;` without brackets, `= [];` declines.
- "Tap any number of untapped artifacts you control. When you do" (*Yotia Declares War*): since Landing 22 the list comes at once, `= [$ring, $m1];`, with no yes or no before it. With `= [];` the second ability triggers too and asks for its target.
- "You may counter target spell unless its controller pays {1}" (*Complicate*): the other player pays first (118.12a): `B payment cancel;`, then `A choose for $card choice 0 = false;` or `= true;`.
- "Tap any number of untapped creatures you control" as a cost (*Mossbridge Troll*): `choosing { sacrifice = $g1; sacrifice = $g2; };`. A tapped creature, or an artifact that is no creature, is refused.
- *Cloudform*, *Lightform*, *Rageform*: no fact shows what an Aura is attached to. Show it by the abilities of the creature, or let the creature die: the Aura goes to the graveyard with it. A manifested creature card is turned face up with `A activate $top ability printed 1;`.
- A face-down permanent has no name (708.2a), but the test adapter reports a placeholder. Write no fact about its name. A card exiled face down has `$x.face_down = true;`, and `false` when it is turned up.
- "Kicked twice" lands and creatures such as *Sowing Mycospawn*: `choosing { choice 0 = true; }`, then `choice 0 = ordered [1, 2];` for the order of the two triggers, then the target.
- Warp: a card that waits in exile is cast with a plain `A cast $card;` (*Starfield Shepherd*). A `mode_group` line is refused there.
- "Scry 2" (*Omen of the Hunt*): some cards ask for one card at a time, `= $second;`, then `= [];`. The form `ordered [$x]` is refused then.
- "For each opponent, up to one target creature that player controls" (*Mega Flare*, *The Theorist, Jace Beleren*): one group of targets for each opponent, with the number 65536 + the place of the player: `choosing { target_group 65538 = [$them]; }` for B, 65539 for C. `target_group 1` is refused with `illegal_target_decision`, also when it is empty.
- "Any player may sacrifice a land" (*Shivan Wumpus*): each player is asked in turn order, also after another player did it: `A choose for $card choice 0 = true;`, `= $mine;`, then `B choose for $card choice 0 = true;`, `= $theirs;`.
- The player who flips a coin for an ability calls it, also in the turn of the opponent (*Tavern Swindler*): `B choose for $swindler choice 0 = true;` right after the `activate` line, with no pass before it.
- "You may return that permanent to its owner's hand" of an ability that waits above a spell (*Cloud Cover*): cast the spell with `hold`, one pair of passes, `A choose for $card choice 0 = true;`, then one more pair of passes for the spell. The second pair starts with the player whose turn it is.
- Connive on resolution (*Mechanical Mobster*): the discard is answered in the end, `A choose for $card choice 0 = $top;`, also after another instruction of the same ability.
- Two copies of one spell with new targets (*Venser, Fervent Forger*): the first copy is `choice 0 = B;`, the second one `choice 1 = B;`.
- A choice with nothing to choose from can be asked too, answer it with `[]`. An offer of exactly one card is answered with the card, `= $card;`, and not with a list.
- Damage of a band (*Urza's Engine*): the creature that assigns the lethal damage to the blocker comes first, `A assign combat_damage from $bear = [$hawk: 1, B: 1];`, then the other trampler may give all its damage to the player, `A assign combat_damage from $card = [$hawk: 0, B: 1];`, and the line of the blocker names every member of the band, `A assign combat_damage from $hawk = [$card: 1, $bear: 0];`.
- "{T}: Reveal any number of artifact cards in your hand. Add {C}{C} for each card revealed this way" (*Metalworker*, *Sacellum Godspeaker*, *Rosheen, Roaring Prophet*): the number stands as X and each revealed card is named like a cost, `A activate $card ability printed 1 choosing { variable x = 2; sacrifice = $ring; sacrifice = $toy; };`. No card is `variable x = 0;`. A line without `variable x` stops with "chosen-X cast requires exactly one variable x choice", which is a fault of the script.
- "X mana of any one color" for removed counters (*Haruspex*, *Petalmane Baku*): `A activate $card ability printed 2 producing green green;`, then `A choose for $card choice 0 = 2;` with the number X.
- "As this creature enters, you may put two cards your opponents own from exile into their owners' graveyards" (*Ulamog's Despoiler*), "you may reveal any number of other artifact cards from your hand" (*Arsenal Thresher*): a list of option numbers, `= [2, 3];`. 1 is "no", 2 and the next numbers are the eligible cards in the order of the script. Names are refused, and `= 1;` declines.
- "You may choose a nonland card from it. If you do" (*Vendilion Clique*): `= true;` and then `= $murder;`. `= false;` declines, `[]` is refused.
- "Target creature blocks that Wolf this combat if able" (*Tolsimir, Midnight's Light*): refused blocks alone do not show it. Write a legal case with a second attacker, and block it with another creature.
- Ripple with two cards of the same name: `A choose for $shock choice 0 = $c1;`, its target, then `= $c2;`, its target, then `= ordered [$a1, $a2];`. The player view stops there with an engine fault.
- Amass with an Army on the battlefield asks for the Army, `= $created_token_1;`, also if there is only one.
- "Target player discards a card" (*Raven's Crime*) with one card in the hand still asks: `= $held;`, without brackets.
- "You may sacrifice another creature. When you do" (*Bolg of the North*): after `= true;` the only candidate is not asked, and the next line is the target.
- "If this would enter, you may discard a land card instead. If you do" (*Mox Diamond*): one number answers both questions, `= 1;` declines, `= 2;`, `= 3;` discard the land cards in the order of their names in the script. "As this land enters, you may behold a Jace" (*Theorist's Sanctum*) and "you may have this land enter tapped" (*Mariposa Military Base*): `= 2;` is yes, `= 1;` is no, `true` is refused.
- Rad counters of a player: `counters = {"rad": 2}` in the `player` block, and the fact `A.counter["rad"]`.
- "Activate only as an instant" (*Lion's Eye Diamond*, *Diamond Lion*): it cannot be activated while a spell is paid for: `A begin_cast $reach; A payment activate $card;` is refused, and `A payment activate $island; A payment commit;` is the legal partner. `begin_cast` pays by itself if no `payment` line follows.
- A granted modular (*Blaster, Combat DJ*): `A choose for $dying choice 0 = $target;`, one pair of passes, then `= $dying;` for yes or `= [];` for no.
- Cipher: `A choose for $card choice 0 = $att;` encodes, `= [];` does not. On combat damage `A choose for $att choice 0 = 1;` casts the copy and `= [];` declines it; `= false;` is refused. The copy then needs a pair of passes.
- "Add X mana in any combination of" two colors, all of one color (*Calciform Pools*): `producing blue;` and then `A choose for $card choice 0 = 1;` with the number X. A land that pays the {1} of its own ability by its colorless ability is a trap: let it start tapped.
- A refused mix for "X mana of any one color" (*Haruspex*): the script ends with the line `producing green white;`.
- "Gets +1/-1 or -1/+1 until end of turn" (*Endling*, *Brightling*): `A choose for $card choice 0 = 1;` for +1/-1 and `= 2;` for -1/+1.
- "The next time you would draw a card this turn, … instead" that was activated twice, and then two draws (*Words of War*): `A choose for $card choice 0 = ordered [1, 2];` right after the cast that draws. `= 1;` and `= true;` are refused.
- A check has no fact for what an Aura or Equipment is attached to: show it by power, toughness or an ability of the creature. If an effect has ended, pay for its activation with something that stays visible (a sacrificed permanent, a tapped land), because nothing else shows that it was activated.
- "As an additional cost to cast this spell, you may exile any number of … cards from your hand. This spell costs {2} less" (the *March* cards): the number of exiled cards is a second variable, also when it is zero: `A cast $card choosing { variable x = 4; variable y = 1; exile = $g1; target_group 1 = [$t]; };`. Without it the run says "cast must name every number that it announces".
- "Target opponent chooses a number" (*Choice of Damnations*): the answer is the number plus one, `B choose for $card choice 0 = 4;` means 3.
- Two or more cards that a player discards as a spell resolves are one list (*Bite of the Black Rose*, *Cabal Conditioning*): `B choose for $card choice 0 = [$h1, $h2];`. If a list is refused, write one line for each card (*Ozai's Cruelty*).
- Will of the council, council's dilemma: one line for each player in turn order from the caster, `A choose for $card choice 0 = 1;` for the first printed word and `= 2;` for the second.
- "Creatures can't attack you or planeswalkers you control unless their controller pays 2 life for each" (*Sivitri, Dragon Master*): no payment line; `B attack [$b1 -> A, $b2 -> $walker] at A;` takes the life by itself. With too little life the attack is refused (`illegal_attacker`).
- "Each other player may copy that spell and may choose new targets" (*Curse of Echoes*): for each player in turn order `B choose for $card choice 0 = true;` and then the target, `B choose for $card choice 0 = C;`; `= false;` declines.
- A `choose` line for the new target of a copy resolves only the copy; the first spell or ability needs its own passes.
- A loyalty ability with too few counters is refused with `activation_limit`.
- A bargained *Beseech the Mirror* that finds a card which cannot be cast (a land, a mana value above 4) still asks: `A choose for $card choice 0 = [];`. A creature spell that is cast from it needs one more pair of passes.
- Daybound, nightbound and disturb: `face = back` in the card line of the state starts a permanent on its other face; a disturb cast is `A cast $card face back targeting $host;`.
- "For each player, choose friend or foe" (*Regna's Sanction*, *Virtus's Maneuver*, *Pir's Whim*): the caster answers for each player in turn order, `A choose for $card choice 0 = true;` is friend and `= false;` is foe. Then each friend or foe answers the own choice.
- "Search your library for a basic land card and a Shrine card" (*Aang's Journey*): one line for each kind, with `[]` for none; one list with both is refused.
- "You may cast up to two … from among them" (*Collected Conjuring*): one line for each spell. The spells stay on the stack and need their own passes; after the second cast nothing is asked any more.
- "You may cast the exiled card" when it cannot be cast is asked too (*Discover the Impossible*): answer `[]`.
- "An opponent chooses one of those piles" (*Truth or Tale*): `A choose for $card choice 0 = [$c1, $c2];` makes the pile, `= B;` names the opponent, then `B choose for $card choice 0 = 1;` or `= 2;`.
- "Choose a number" without a range (*Void*): the answer is the number plus one, `A choose for $card choice 0 = 3;` means 2.
- "Any number of target creatures controlled by different players" (*Chaos Mutation*): one group of targets for each player, with the number 65536 + the place of the player: `target_group 65537 = [$mine]; target_group 65538 = [$crab];`.
- Freerunning (*Chain Assassination*): `mode_group 1 = [mode 2]` casts for the freerunning cost, a plain cast pays the mana cost; `mode 1` is refused.
- "Replicate—Tap an untapped … you control" (*Exterminate!*, *Psionic Ritual*): `choosing { choice 0 = 2; sacrifice = $dalek; sacrifice = $dalek2; };`: the number of copies and each permanent that is tapped.
- Spree with targets (*One Last Job*): the numbers of the groups count only the chosen modes, so modes 2 and 3 use the groups 1 and 2.
- "Can't attack unless you sacrifice a land" (*Exalted Dragon*): `A attack [$card] at B;` and then `A choose for $card choice 0 = [$forest];`, with the brackets. With one land nothing is asked. The run then stops in the declare attackers step, so the passes and the `B block [];` line must be written.
- "Puts it into their library second from the top or on the bottom" (*Trickster's Stratagem*): `B choose for $card choice 0 = 1;` is second from the top, `= 2;` is the bottom.
- "Can't block creatures you control unless their controller pays 1 life" (*Heat Wave*): the `block` line pays the life, there is no payment line.
- "You may put it on the bottom of your library. If you do, reveal cards until …" (*Neera, Wild Mage*): `A choose for $card choice 0 = true;` or `= false;`, then `= $hit;` casts the revealed card and `= [];` does not.
- "You choose how those creatures block" (*Brutal Hordechief*): the controller of the ability writes the block line, `A block [$cub -> $m1, $small -> $card];`; the same line by the defending player is refused (`not_defending_player`).
- "As this enchantment enters, choose Island or Swamp" (*Roots of Life*): `A choose for $card choice 0 = 2;` is Island and `= 3;` is Swamp, the places in the list Plains, Island, Swamp, Mountain, Forest.
- "You may tap three untapped creatures you control. If you do, copy that spell" (*Aziza, Mage Tower Captain*): `A choose for $card choice 0 = true;`, then `= [$m1, $m2, $m3];`, then the new target `= $bear;`.
- "Gains your choice of flying, vigilance, or lifelink" and "+2/-2 or -2/+2" (*Multiform Wonder*): `A activate` without `hold`, then `A choose for $card choice 0 = N;` with the printed place, and no pass between.
- "Search your library for a basic Forest card and a basic Plains card" (*Yasharn, Implacable Earth*): one line for each kind, `A choose for $card choice 0 = $f;` and then `= $p;`; a list with both is refused. A refused case about a wrong card must therefore answer with one card, or it is refused for its form.
- Squad with a discard as the cost: `choosing { choice 0 = 2; discard = $d1; discard = $d2; }`.
- Dredge as a replacement of a draw: `A choose for $gravecard choice 0 = true;` or `= false;`.
- The numbers of created tokens (`$created_token_1`) count only the tokens that still exist at the end: a token that died or was sacrificed has no number, and the others move up.
- "The exiled card's owner may cast that card without paying its mana cost" (*Spell Queller*): `B choose for $card choice 0 = $giant;` casts it, `= [];` declines; then both players pass for the spell.
- "Council's dilemma: each player votes for feather or quill" (*Messenger Jays*): one line for each player in turn order, `A choose for $card choice 0 = 1;` with the printed place.
- Cascade that another card gives (*Yidris, Maelstrom Wielder*): the spell that has cascade is named, `A choose for $spell choice 0 = $hit;`, then the target of the found card, `A choose for $hit choice 0 = B;`.
- "They return a land they control to its owner's hand" (*Confounding Conundrum*): `B play $l2;`, one pass of each player for the trigger, then `B choose for $card choice 0 = $old;`. The `play` line alone does not resolve the trigger.
- "As this enchantment enters, choose black or red" (*Mangara's Equity*): `A choose for $card choice 0 = 3;` is black and `= 4;` is red, the places in the list white, blue, black, red, green.
- "Can't be cast during your first, second, or third turns of the game" (*Spider-Man 2099*): as for *Serra Avenger*; the legal partner casts another creature with the same mana in the same turn.
- "If it's a Kraken, you may put it onto the battlefield. If you don't, you may put it on the bottom of your library" (*Kenessos, Priest of Thassa*): one answer `true` or `false` for each question; a card of another kind gets only the question about the bottom.
- "You may cast a spell with suspend from your hand" (*The Face of Boe*): `A choose for $card choice 0 = $spell;`, then both players pass, because the spell stays on the stack.
- "Create a token that's a copy of it" of an Aura (*Yenna, Redtooth Regent*): `A choose for $card choice 0 = $creature;` attaches it, then the scry `= ordered [$second];`.
- Mutate: the abilities of a merged creature are numbered from the top card down. With *Porcuparrot* under another card its ability has another number than in the printed text: ask `./scn trace`.
- A witness for a coin flip that triggers on a won flip (*Okaun, Eye of Chaos*) needs its own pair of passes; a lost flip needs none.
- "Gates you control enter untapped" (*Gond Gate*) together with a land that enters tapped: the engine asks for the order of the two replacement effects, `A choose for $land choice 0 = 1;`.
- "Then you may attach an Equipment you control to him" (*Winter Soldier, Icy Assassin*): `A choose for $card choice 0 = true;`, then `= [$sword];`, or `= false;`.
- A damage line for two blockers names both, also the one that gets nothing: `A assign combat_damage from $card = [$b1: 2, $b2: 0];`.
- "You may cast the copy without paying its mana cost" (*Wizard's Spellbook*): `A choose for $card choice 0 = 1;`, then the target `A choose for $created_copy_1 choice 0 = B;` and a pair of passes; `A cancel decision;` declines.
- "You may put an Aura card with mana value X or less from your hand onto the battlefield attached to it" (*Evershrike*): `choice 0 = true;`, then `= $aura;`, or `= false;`; it asks also with no Aura in the hand.
- "When enchanted player casts a spell with the chosen name, you may sacrifice this Aura" (*Curse of Silence*): `choice 0 = $card;` sacrifices, `A cancel decision;` declines.
- *Hand of Vecna* asks for the creature that gets the bonus also when there is only one: `A choose for $card choice 0 = $bear;` after the passes.
- "You may attach an Equipment you control to it" for a created token (*Nahiri, the Lithomancer*, *Nahiri, Heir of the Ancients*): `A choose for $card choice 0 = [$eq];`, then `A choose for $card choice 0 = $created_token_1;`; one line `= [];` declines.
- "You may put an Equipment card from your hand or graveyard onto the battlefield": `A choose for $card choice 0 = true;`, then `= [$equipment];`.
- Number of an equip ability: an Equipment that grants a quoted ability, or has a line with an ability word, counts more abilities than lines; `./scn trace` names them.
- A cost "X or Y" of an activated ability (*Bloodthorn Flail*, *Gavel of the Righteous*, *Tidal Control*): each half is an ability of its own. The first half has the printed number, the second half the next number: with "Equip—Pay {3} or discard a card" as printed 2, `ability printed 3 choosing { target_group 1 = [$bear]; discard = $card2; }` discards. No payment line is needed for a counter.
- "Put any number of cards from your hand onto the battlefield face down" (*Tezzeret, Cruel Machinist*): one list, `A choose for $card choice 0 = [$bear, $forest];` or `= [];`.
- "You may reveal that card and put it into your hand" (*Sorin the Mirthless*): `= true;` or `= false;`.
- Read ahead (*Founding the Third Path*): `A choose for $card choice 0 = 1;` names the chapter, then a pair of passes for the chapter ability, then its own questions.
- "You may exile a nonland card from your hand. It becomes plotted" (*Jace Reawakened*): `= true;`, then `= $card2;`; with only one card that fits nothing is asked after `true`.
- "Then tap any number of creatures you control" (*Augusta, Dean of Order*): the list alone, `= [$other];` or `= [];`.
- A refused case that names a card in the hand of the opponent stops on the player view (`IncompleteKnowledge`): name a card of the own hand or a public card.
- "Each player draws up to seven cards" (*Diminishing Returns*): the answer is the number plus one, `A choose for $card choice 0 = 8;` draws seven, `= 1;` draws none, `= 0;` is refused. No fact counts a hand: use a library of the right size, `A.library.objects = [];` and `A.cards_drawn`.
- "Whenever your commander enters or attacks, you may pay {1}{B}" after a cast that lands paid (*Endless Ranks of HYDRA*): `A payment auto;` twice, for the spell and for the trigger.
- "You may reveal a Dragon card from your hand" as a cost (*Foul-Tongue Invocation*, *Draconic Roar*): `choosing { variable x = 1; sacrifice = $dragon; target_group 1 = [B]; }`; `variable x = 0;` declines.
- "Add {B} or {G} for each permanent destroyed this way" (*Culling Ritual*): one line for all the mana, the number picks the mix: for two mana `= 1;` is GG, `= 2;` one of each, `= 3;` BB.
- "Each player chooses a party" (*Stick Together*): one list for each player, `= [$cleric, $rogue, $warrior, $wizard];` or `= [];`.
- A `payment` line for a trigger after a cast with lands (*Vivi's Persistence*): cast with `hold`, pass, and then `A payment auto;` for the trigger.
- "Choose a creature you control or reveal a creature card from your hand" (*Monstrous Emergence*, *Close Encounter*): `sacrifice = $x;` in the `choosing` block for each kind, nothing is sacrificed.
- "Creature cards with different powers … An opponent chooses two of those cards" (*Threats Undetected*): `A choose for $card choice 0 = [$a, $b];`, then `A choose for $card choice 0 = B;`, then `B choose for $card choice 0 = [$a, $b];`.
- "You may have creatures you control assign their combat damage as though they weren't blocked" (*Predatory Focus*): `= true;` or `= false;`.
- "Flashback—{R}{R}, Discard X cards" (*Conflagrate*): `A cast $card choosing { variable x = 2; discard = $a; discard = $b; target_group 1 = [$crab]; divisions 1 = [2]; };`, no mode for the flashback. Too few cards: `chosen X is not payable`.
- "Its controller may search their library …" (*Path to Exile*): `A choose for $spell choice 0 = false;` declines, `= [];` is refused.
- An alternative cost whose condition is not met (*Skyshroud Cutter* without a Forest) is refused with `spell did not offer the declared mode choice`: that is the right refusal, not a wrong form.
- "The attacking player chooses how each creature blocks each combat" (*Invasion Plans*): the attacking player writes the block line, `A attack [$a1, $a2] at B hold; A pass priority; B pass priority; A block [$b1 -> $a1, $b2 -> $a1];`; the same line of the defending player is refused (`not_defending_player`).
- The back half of a Room is cast with `mode_group 1 = [mode 2]`, not with `face back`.
- Counters of any name in the state: `counters = {"velocity": 1};` (*Tornado*), and "pay 3 life for each velocity counter" needs no form.
- Plot (*Freestrider Commando*): `A activate $card ability printed 2;` plots the card from the hand (the number of the plot line), and a plain `A cast $card;` in a later turn casts it without mana.
- "At the beginning of the first upkeep" (*Sentinel Dispatch*): start before the game begins: turn 1, `step = untap`, `priority { available = false; }`, then `A keep opening_hand; B keep opening_hand;`. A start in the upkeep of turn 1 triggers nothing.
- "You may reveal the top card of your library. If you do, …" (*Counterbalance*, *Powerbalance*): `A choose for $card choice 0 = true;` or `= false;`. The form with a number is refused here (`chosen value is not eligible`).
- "You may cast that card … if the two spells have the same mana value" (*Powerbalance*): the engine asks also when the value differs or the card is a land; `A choose for $card choice 0 = [];`.
- A free cast of a card with {X} in its cost: `A choose for $spell choice 0 = 0;`; any other X is refused (107.3b).
- "Counter that spell unless that player pays {X}" (*Invoke Prejudice*): the engine pays by itself when the mana is there; `B payment cancel;` declines; with too little mana nothing is asked. The paid case needs one more pair of passes.
- "You may choose new targets for the copy" (*Twincast*): the new target itself, `B choose for $twin choice 0 = A;`; `true` and `false` are refused.
- "An opponent chooses a nonland card exiled this way … cast up to two spells" (*Plargg and Nassari*): `A choose for $card choice 0 = B;`, `B choose for $card choice 0 = $x;`, then one line for each spell, `= [];` to stop.
- "Sacrifice this creature unless you put two cards from your graveyard on the bottom of your library" (*Gurzigost*): `A choose for $card choice 0 = true;`, then `= [$g1, $g3];`, then `= ordered [$g1, $g3];`; `= false;` declines.
- A spell cast through suspend that another card gave (*Gandalf*): the question comes from the exiled card, `A choose for $spell choice 0 = $spell;`, then its target.
- "Two target creatures that share no creature types" (*Rivals' Duel*): `target_group 1 = [$a]; target_group 2 = [$b];`.
- "You may cast a Vehicle or artifact creature spell from among them" (*Sanwell, Avenger Ace*): `A choose for $card choice 0 = $truck;`, or `= [];`; a list with one card is a script error.
- "Target player discards two cards" (*Kaito's Pursuit*): one line for each card, `B choose for $spell choice 0 = $h1;`, then `= $h2;`.
- "You may reveal the top card of your library and put it into your hand" (*Stronghold Arena*): `A choose for $card choice 0 = true;` or `= false;`.
- "Kicker {G} and/or {W}" (*Stronghold Arena*): `choosing { choice 0 = true; choice 1 = false; }`, one line for each kicker in the printed order.
- Suspend with an own trigger for the last time counter (*Riftmarked Knight*, *Veiling Oddity*): `A choose for $card choice 0 = ordered [1, 2];`, a pair of passes for each ability, then `= $card;` casts it and `= [];` declines.
- A mana ability that a land got from a card (*Rakish Revelers*, *Glamorous Outlaw*, *Masked Bandits*): `A activate $land ability printed 2 producing white;`; `printed 1` is the own ability of a basic land.
- "Whenever you cast a multicolored spell" together with prowess (*Lilah*): `A choose for $card choice 0 = ordered [1, 2];` directly after the `cast` line; the spell still needs its passes.
- "Look at the top three cards. Put one of them into your hand and the rest on the bottom in any order" (*Satoru Umezawa*): the card for the hand, then one line for one of the two others, `A choose for $card choice 0 = $t1;`; `ordered [..]` is refused.
- "You may cast that card by discarding a card rather than paying its mana cost" while the ability resolves (*The Infamous Cruelclaw*): `A choose for $card choice 0 = $bear;`, then for the card that is cast `A choose for $bear choice 0 = [$fodder];` (a list). `= [];` on the first line declines.
- "You may exile a nonland card … If you do, it becomes plotted" (*Kellan Joins Up*): `cast … hold`, two pairs of passes, `A choose for $card choice 0 = true;`, then `= $three;`; `= false;` declines.
- "Add {R} or {G} for each Raccoon you control" (*Muerra*): one line for all the mana, a number that is one more than the red ones: with one Raccoon `1` is {G} and `2` is {R}, with two Raccoons `2` is one of each.
- "You may cast any number of spells from among them" (*Glorious Purpose*): one card at a time with its target line; when no castable card is left, no closing `= [];` is needed, and it is refused.
- "Whenever a player mills a nonland card", several at once (*Glowing One*): `A choose for $card choice 0 = ordered [1, 2];`, then the passes.
- "Attach all Auras enchanting target permanent to another permanent" (*Glamer Spinners*): the target with the trigger, then `A choose for $card choice 0 = $new;`; a permanent that cannot take all the Auras is no choice.
- "Return two creatures you control to their owner's hand" (*Stormfront Riders*): `= [$bear, $mem];`; with one creature `= [$card];`.
- "Ward—Sacrifice three permanents" (*Emrakul, the Exigent Doom*): only `B payment cancel;` works; the engine offers no permanent (parked).
- **A Room with an ability of its own** (*Greenhouse // Rickety Gazebo*): the numbers of the unlock abilities come after the printed abilities of the halves. `A activate $card ability printed 3;` unlocks Greenhouse, `printed 5` unlocks Gazebo when Greenhouse is unlocked. If a number gives `unknown_ability`, try the next one.
- **"You may sacrifice another creature. If you do, draw X cards, then you may put a permanent card onto the battlefield"** (*Venom, Lethal Protector*): `A choose for $card choice 0 = true;`, `= $creature;`, `= true;`, `= $permanent;`. `= false;` declines the sacrifice or the second offer.
- **A kicked search that may be declined** (*Gigantiform*): `A choose for $card choice 0 = true;` and then `A choose for $card choice 0 = [$second];`.
- **A copy of an Aura on the battlefield** (*Estrid's Invocation*): `A choose for $card choice 0 = $aura;` and then `A choose for $card choice 0 = $host;`.
- **Summoning sick**: a permanent of the state without `controlled_since` is not summoning sick. Cast the creature in the script.
- **Do not name `$created_ability_1` in a `.check` file**: there is no such object, and the file cannot be read.
- **"When this creature enters (or dies), you may search your library for a card"** (*Iname as One*, *Infectious Bloodlust*): `A choose for $card choice 0 = true;` first, then `A choose for $card choice 0 = $found;`. `= false;` declines, and then the library is not shuffled.
- **"Whenever a player draws their second card each turn"** (*King T'Challa*): the trigger waits above the rest of the spell. The script needs one more pair of passes after the draw spell.
- **"Copy target triggered ability you control twice. You may choose new targets"** (*Mister Fantastic*): `A choose for $card choice 0 = $x;` and `A choose for $card choice 1 = [];`. Each copy and the original then need their own pair of passes.
- **A land from the hand**: `A play $land;`.
- **After the game has ended** the facts of objects cannot be read. State `result.B = win;` alone, or stop while the last trigger is still on the stack.
- **Phyrexian mana with a free choice between mana and life**: the two boundaries may pay differently, and both are legal. Leave only one way to pay.
- **"You may cast this card from your graveyard by discarding two cards"** (*Rona, Sheoldred's Faithful*): `A cast $card choosing { discard = $a; discard = $b; };`. Without the two names the cast is refused with `cannot_pay`, also with two cards in the hand, so a case without the names proves nothing.
- **"Can't be taken" answers of a free cast** (*Talent of the Telepath*): a second spell without spell mastery is not offered, and a line for it is an error of the script, not a refusal. Show the limit with a case that ends without a further question.
- **Mana that is declared for a player** is gone when the step ends. For a payment in the combat of the opponent put lands onto the battlefield.
- **"At the beginning of combat, you may put an artifact card from your hand onto the battlefield"** (*The Invincible Iron Man*): two pairs of passes first, then `A choose for $card choice 0 = true;` and `A choose for $card choice 0 = $sword;`. `= false;` declines.
- **"You may exile a green card with mana value X from your hand rather than pay this spell's mana cost"** (*Nourishing Shoal*, *Blazing Shoal*): `A cast $card choosing { mode_group 1 = [mode 2]; variable x = 2; target_group 1 = [$bear]; exile = $green; };`. `[mode 1]` pays with mana when both ways are open. When no card in the hand fits, write no mode line: with one the cast fails with "spell did not offer the declared mode choice".
- **"Spell did not offer the declared mode choice"** can also mean that the mana is gone, for example after an attack. Put lands onto the battlefield, or a refused case passes for the wrong reason.
- **A payment that must not touch a land**: `A cast $card targeting $x hold;`, `A payment spend white;`, `A payment activate $wastes;`, `A payment commit;`, and a pair of passes. Name the lands that pay when the next line needs another color.
- **Ripple** (*Surging Aether*): when the four revealed cards hold no card with the name, no `= [];` line follows after `true`. The script goes on with `ordered [...]` for the bottom of the library.
- **The face of a two-faced card that is cast while an ability resolves** (an Adventure, a split card or a card with two faces under *The Infamous Cruelclaw*, *Plargg, Dean of Chaos*): after the choice of the card, `A choose for $g choice 0 = 264001;` is the first face and `= 264002;` the second one, the Adventure. Then come the targets and the costs. `1` and `2` are refused with "chosen modes are not eligible". **Cascade has its own numbers**: `A choose for $hit choice 0 = 70285001;` is the first face and `= 70285002;` the second one. No face is asked when only one can be cast. For a cast from the hand it stays `mode_group 1 = [mode 2]`.
- **A half with a target of a split card** (*Cut // Ribbons*) cannot be cast at all while an ability resolves: every target is refused with `target_context_changed` (parked). A half without a target can (*Alive // Well*).
- **A second player at the question of an attacking token** (*Brimaz, King of Oreskos*, *Jocasta, Automaton Avenger*), with three players: `A choose for $card choice 0 = C;` says whom the new attacker attacks.
- **"You may choose new targets for the copy"** (*Strionic Resonator*, *Lithoform Engine*): the question belongs to the card that copies: `A choose for $st choice 0 = [$bear, $wall];`. The copied ability is `$created_ability_1`, and it must wait on the stack: `hold` for the spell, and one pair of passes when a spell is above it.
- **A copied ability with a player as its target** (the boast of *Duskwielder* under *Lithoform Engine*): `A activate $lith ability printed 1 hold targeting $created_ability_1;`, one pair of passes, `A choose for $lith choice 0 = B;`, then one pair for the copy and one for the original.
- **Donate**: `A cast $don choosing { target_group 1 = [B]; target_group 2 = [$card]; };`, the player first. It is the simplest change of control that lasts. The abilities of the permanent then ask B.
- **An object that returns through another card and asks as it enters**: the question belongs to the card that moves it. A Doctor that returns with *Cloudshift*: `A choose for $shift choice 0 = $d2;`. A *Clone* that *The Master, Transcendent* returns: `A choose for $card choice 0 = $turtle;`.
- **An opponent who chose something and leaves**: `B concede;` stands as its own line, also while an ability waits. The next passes name only the players who are left. A turn without its active player still has all its steps: count the passes, and show with `turn.number = 3;` that the later moment was reached.
- **A copy of a spell that brings a card from outside the game** (*Mastermind's Acquisition* with *Twincast*): `A choose for $created_copy_1 choice 0 = component "Sol Ring";` and then `A choose for $card choice 0 = component "Grizzly Bears";`. The numbers of `$materialized_component_1` and `_2` follow the cards and not the order of the resolutions: state the zone of both and no name.
- **A mana ability that a land got from another card** (*Rakish Revelers*, *Glamorous Outlaw*): its number depends on the abilities that the land has at this moment. Under *Blood Moon* it was `printed 1` or `printed 2`: try both, and state the kind of the mana.
- **A seed belongs to the ID of the case.** The same number gives another roll in a case with another name, and another roll again when an action before the roll changes. Find it last, under the final name.
- **New targets for a copy of a spell** (*Twincast*): the question belongs to the card that copies, and the targets must be named again, also to keep them; `[]` is refused. One group of two targets is `A choose for $tw choice 0 = [B, A];`, two groups are `choice 0 = $a;` and `choice 1 = [$b];`. What the copy asks while it resolves belongs to `$created_copy_1`.
- **A second Kaldra** (*Helm of Kaldra*, the legend rule for two tokens): `A choose for $created_token_1 choice 0 = $created_token_2;` keeps the new one. In the `.check` file the token that stays is `$created_token_1`.
- **Painter's Servant** must be cast in the script: one in the state has no color. `A choose for $ps choice 0 = 4;` (1 white, 2 blue, 3 black, 4 red, 5 green).
- **Blocks for two defending players by one player** (*Invasion Plans*): one line, `A block [$bb -> $a, $cb -> $a2];`. A line for each defending player is refused with `illegal_blocker`.
- **A triggered copy of a partner card** (*Spark Double* of *Blue, Loyal Raptor*): `A choose for $sd choice 0 = $card;` and then `A choose for $sd choice 0 = B;` for the target player of the copy.
- **Two replacement effects on the same damage** (*Equal Treatment* and *Furnace of Rath*): the damaged player answers, and the number says which one is applied first: `B choose for $card choice 0 = 1;` or `B choose for $fur choice 0 = 2;`. The source in the line must be the one that the number means. **The number is the place in the list of the engine and not always the effect of the card in the line**: with *Healing Salve* and *Dictate of the Twin Gods* or *Furnace of Rath*, `= 1` prevents first and `= 2` doubles first, and the line names the doubler both times. Run both numbers and write down which result is which.
- **An action without `hold` resolves the whole stack**, also a spell that waited below it. Passes after it end the phase, and the mana is gone. In a refused case this is a second reason for the refusal: count the passes, or give the partner the same moment.
- **A copy of an Aura by *Copy Enchantment***: first the Aura, then its new host: `A choose for $ce choice 0 = $aura;` and `A choose for $ce choice 0 = $host;`, or `= B;` for a Curse.
- **Two effects that change the same counters** (*Doubling Season* and *Hardened Scales*): `A choose for $season choice 0 = true;` applies the named effect first. The engine asks this for a plain spell or ability only. For a modal spell and for a permanent that enters it does not ask (faults 15 and 16 of W35).
- **"Target creature of an opponent's choice"** (*Evangelize*) with three players: `A begin_cast $card;`, `A choose for $card choice 0 = B;` for the opponent, `B choose for $card choice 0 = $bear;`, and `A payment auto;`. With two players the line of A is not asked.
- **"X mana in any combination of colors"** (*Crucible of the Spirit Dragon*) in one color: `A activate $card ability printed 3 producing red;` and `A choose for $card choice 0 = 2;` for the number of counters. Two colors in one line leave a decision open.
- **To show that a copied ability did the work** and not the original: let the opponent counter the original with *Stifle*. The abilities on the stack are numbered from the bottom, so the original is `$created_ability_1` also after the copy is made. A Stifle of the own player triggers prowess.
- **"You may pay ... return this card to the battlefield tapped and attacking"** (*Phoenix Chick*) with three players: `A payment auto;` and then `A choose for $card choice 0 = C;` for the player that it attacks.
- **Two effects for how a permanent enters** (an untapped and a tapped *Archelos, Lagoon Mystic*): the question belongs to the permanent that enters: `A choose for $land choice 0 = 1;` is untapped and `= 2;` is tapped.
- **The legend rule between a permanent and a token copy or a new spell**: `A choose for $card choice 0 = $created_token_1;` keeps the token. The question belongs to the permanent that was there first.
- **The order of two redirections of damage** (two *Palisade Giants*): `A choose for $g choice 0 = 1;` applies the effect of the first Giant first, `A choose for $h choice 0 = 2;` that of the second one. The damage ends on the Giant whose effect comes last. The number must belong to the source in the line.
- **A free spell that costs a sacrifice** (*Village Rites* that *The Caretaker* or *Captain Benjamin Sisko* casts while an ability resolves): after the choice of the card, `A choose for $hit choice 0 = [$mem];` and then `A payment commit;`. Without the list the script stops with `cannot_pay`, which looks like a fault and is none.
- **Even or odd** (*Twins of Discord*): `choice 0 = 1` is even, `= 2` is odd.
- **Pay any amount** (*Aether Refinery*): the number in the line is the amount plus one, `= 1` pays nothing.
- **Demonstrate with three players**: `A choose for $card choice 0 = true;` and then `= C;` for the opponent who copies too.
- **Amass** asks which Army gets the counters, also when there is only one.
- **Unleash of a permanent that another card returns**: the question belongs to the card that moves it (*Cloudshift*), for a cast creature to the creature: `A choose for $x choice 0 = 1;` is with the counter.
- **Copies of a spell by replicate**: the new targets are asked by `$created_ability_1`, the ability that copies.
- **A copy of a "friend or foe" spell** (*Regna's Sanction*): the questions belong to `$created_copy_1`, those of the original to `$card`.
- **A permanent that enters as a copy when another card returns it** (*Siren's Ruse* on *Clone*): `A choose for $ruse choice 0 = $bear;`.
- **Squad** paid once: `A cast $card choosing { choice 0 = 1; discard = $d1; };`. The numbers of the tokens do not follow the order in which they were made: count the tokens instead of naming one.
- **A blocker chosen by another player** (*Brutal Hordechief*): the line is the line of the player who chooses, `A block [$theirs -> $mine];`. With nothing to block it is `A block [];`.
- **A search for "a Forest card and a Plains card"** (*Krosan Verge*): one line for each kind, `B choose for $verge choice 0 = $forest;` and then `= $plains;`.
- **Two triggers of one permanent for two objects that enter at once** (*Confounding Conundrum*): the controller of the triggers orders them, `A choose for $card choice 0 = ordered [1, 2];`, also when the other player makes the choices as they resolve.
- **"The next time you would draw a card" inside a sequence** (*Urabrask, Heretic Praetor* with *Quick Study*): the engine draws first and replaces afterwards (parked, number 14 of W36). Use an effect that draws one card.
- **"committed command opened a ... choice with no following choice action"** names the action *before* passes that are too many. First count the passes and try the answer straight after the action. It is a fault only if no answer works there.
- **"You may pay {X}. If you do"** (*Halo Forager*): there is no line for X. The lands or the mana that the payment uses set it.
- **A land on the back of a card from the graveyard or from exile**: `A play $sf face back;`. A fused split card in a cast during a resolution is face `264003`.
- **X of a spell that is cast from the graveyard for its mana cost** (*Toshiro Umezawa*): `A choose for $x choice 0 = 2;`, then the target.
- **The order of two effects on the same damage or mill**: the number is the place in the engine's list and not always the card in the line. Seen: `$furnace choice 0 = 2;` applies *Furnace of Rath* first beside *Barbed Wire* and *Undead Alchemist*, `$furnace choice 0 = 1;` beside *Ojer Axonil* and *Ajani*. Work out both results before the run and look which one comes. With a shield of *Healing Salve* the question comes right after the cast of the source.
- **"Instead that player draws" for each of several draws** (*Notion Thief* with *Bard, King of Dale*): one line for each draw, `A choose for $card choice 0 = true;`.
- **Rooms**: the unlock of the second door is `ability printed 2` for the first half and `ability printed 4` for the second half when each half has one ability.
- **A Siege with three players**: first `A choose for $s choice 0 = C;` for the protector, then `choice 0` and `choice 1` for the targets of its trigger. With two players the protector is not asked.
- **A search spell with a kicker that changes the search** (*Reclaim the Wastes*) cast by cascade: `A choose for $l choice 0 = 1;` casts it without the kicker and `= 2` with it; the lands pay by themselves. *Dreadhorde Arcanist* and *Diluvian Primordial* do not offer such a card (parked, number 5 of W37).
- **Proliferate by an ability** (*Karn's Bastion*): `A choose for $k choice 0 = [$ring, $bear];`. An untapped Sol Ring may pay for it: write its tapped state as a fact.
- **A counter on a permanent that is no creature**: *Animation Module*, `A activate $m ability printed 2 choosing { mode_group 1 = [mode 1]; target_group 1 = [$ring]; };` and `A choose for $m choice 0 = "+1/+1";`. The counter that is there already stands in the state block.
- **First strike**: a combat with a first striker has two damage steps also when nothing else fights, so the way to the second main phase needs one more pair of passes.
- **An artifact token of each player in one case** (*Worldwalker Helm*): *Prismari Command* with `[mode 1, mode 3]` gives the Treasure to the player in `target_group 2`.
- **Odd or even, second numbering**: a card that chooses *as it enters* (*Gollum, Riddle Master*) takes `choice 0 = 1` for odd and `= 2` for even, in the printed order. A card that chooses while an ability or a spell resolves (*Extinction Event*, *Thanos, the Mad Titan*, *Twins of Discord*) takes `1` for even and `2` for odd.
- **"Return it unless its owner pays" for each object** (*Cut the Tethers*): one question for each object, also when the player has no mana. `B choose for $card choice 0 = [$spirit];`, then `B payment auto;` pays, `= [];` declines.
- **Remove a counter of a kind that the resolving effect chooses** (*Thornmantle Striker*): the kind is a number, `choice 0 = 1;` or `= 2;`; the names are refused.
- **Explore by a creature that an ability of another permanent names** (*Twists and Turns*): the question belongs to the permanent with the ability (`A choose for $card ...`), not to the creature that explores.
- **"For each card, put it into your graveyard unless you pay life"** (*Moonlight Bargain*): one list for each card, the top card first. `A choose for $card choice 0 = [$l1];` pays, `= [];` declines.
- **"Remove any number of counters from among permanents"** (*Eventide's Shadow*): one number for each object and kind of counter, the count that is removed plus one.
- **"Unless its controller has you draw a card"** (*Decoy Gambit*): `B choose for $card choice 0 = [$theirs];` lets the caster draw, `= [];` returns the creature. With several opponents the targets are `target_group 65538`, `65539` and so on.
- **A copy keeps its target** (*Twincast* on *Decoy Gambit*, *Draconic Roar*, *Silumgar's Scorn*): the answer is the list with the old target, `choice 0 = [$x];`, not `false`.
- **Names of tokens move down**: when a token dies, the later `$created_token_N` lose one. Make the token that must keep its name first.
- **A mana ability that sacrifices a creature** (*Ashnod's Altar*) can only be used before the cast: `A activate $altar ability printed 1 choosing { sacrifice = $bear; };`. During the payment it is not offered (`cannot_pay`).
- **Odd or even as a permanent enters**: *Lavabrink Venturer* has the numbers of *Gollum* (1 odd, 2 even).
- **"You may reveal a ... card from your hand" in a trigger** (*Armored Kincaller*): `A choose for $card choice 0 = true;`, then `A choose for $card choice 0 = $dino;`.
- **"Enters under the control of an opponent of your choice"** (*Abby*, *Xantcha*): asked also with one opponent. Cast: `A choose for $card choice 0 = B;`. Put onto the battlefield by another spell: the line names that spell (`A choose for $zombify ...`).
- **"Remove a counter from each of two creatures"** (*Dyadrine*): `A choose for $card choice 0 = true;`, then `= [$card, $bear];`.
- **Added upkeeps** (*Obeka, Splitter of Seconds*): `attack` without `hold` stops in the first added upkeep if something triggers there. Each upkeep with one trigger needs two pairs of passes.
- **"You may sacrifice one of them"** (*Descendants' Fury*): `A choose for $card choice 0 = true;`, then the creature alone, `= $bear;`. A list is refused.
- **"You may untap it instead" for a player who did not start** (*Forsaken Crossroads*): `choice 0 = true;` or `false`. The starting player of a script is the active player of its state block, also when `turn.number` is not 1. For the other player begin in the turn of the opponent and pass.
- **"Unless its controller pays" with no mana at all** (*Kazuul, Tyrant of the Cliffs*): nothing is asked. With mana: `B payment auto;` or `B payment cancel;`.
- **A copy keeps its targets when the old target is illegal for the new controller** (*Twincast* on *Wheel and Deal*, *Lithoform Engine*): `B cancel decision;`, or an empty list `= [];`. To name the old target is refused ("chosen target is not eligible"). With several targets: `B choose for $fork choice 0 = [A, C];`. This answers only the choice: the copy and the original need their own passes.
- **A secret number** (*Goblin Game*, *Wheel of Misfortune*): the answer is the number plus one. *Prisoner's Dilemma*: 1 silence, 2 snitch.
- **An exiled commander that would go to the library** (*Riftsweeper*): `B choose for $leader choice 0 = [$leader];`.
- **"Choose a player" as a permanent's ability resolves** (*The Black Gate*): `A choose for $g choice 0 = B;` also resolves the ability, no passes after it.
- **A card that *Cloudshift* returned** keeps its name in the script (`$card`).
- **A defeated Siege**: `A choose for $siege choice 0 = $siege;` casts the back, `= [];` leaves it in exile.
- **A copy that enters** (*Clone*, *Echoing Deeps*): one line, `A choose for $clone choice 0 = $x;`, no `true` before it.
- **Two permanents or players that a triggered ability targets by kind** (*Volatile Arsonist*): `choice 0`, `choice 1`, `choice 2` in the printed order, `[]` for none.
- **A clash in the turn of the opponent** (*Pollen Lullaby*): the active player answers top or bottom first.
- **Two triggers of two permanents with the same text** (*Sunfire Torch* twice): the order belongs to the creature that attacks, `A choose for $bear choice 0 = ordered [1, 2];`.
- **The cleanup step**: a state-based action alone gives no priority there (a fault, number 11 of W39). A trigger does.
- **A copied trigger with two targets** (*Strionic Resonator* on *Spawnbroker*): `A choose for $res choice 0 = [$a];` and then `A choose for $res choice 1 = [$b];`.
- **An attack trigger that is copied** (*War-Trained Slasher*): `A activate $res ability printed 1 hold targeting $created_ability_1;`, then one pair of passes for each ability on the stack.
- **A creature that chooses as it returns by *Cloudshift*** (*Tyrannical Pitlord*): the question belongs to the spell, `A choose for $cs choice 0 = $other;`.
- **A shield counter beside another effect that replaces destruction** (*Dr. McCoy*): `A choose for $mccoy choice 0 = 2;` uses the effect of McCoy, `A choose for $bear choice 0 = 1;` the shield counter.
- **Attach an Equipment to a creature as something resolves** (*Raubahn, Bull of Ala Mhigo*): `A choose for $r choice 0 = $eq;` and then `A choose for $r choice 1 = $bear;`.
- **Scry with nothing on the bottom** (*Boon of Safety*): `A choose for $boon choice 0 = [];`.
- **"You may forage"** (*Bushy Bodyguard*): `A choose for $c choice 0 = 3;` declines.
- **Two permanents that replace the same event in the same way** (two *Void Maw*): the answer is a boolean and names one of them, `B choose for $card choice 0 = true;`.
- **Tokens that enter attacking while the defender has a planeswalker** (*Undercellar Sweep*): one `A choose for $card choice 0 = B;` for each token.
- **A forage that nobody can pay** (*Treetop Sentries*): it is still asked, and `= 3;` declines.
- **Damage that the damaged creature takes as counters** (*Soul-Scar Mage* beside *Furnace of Rath*): `B choose for $furnace choice 0 = 2;` doubles first.
- **A copy of a card with an additional cost** (*Spellbinder*, *Isochron Scepter*): the copy is asked, `A choose for $created_copy_1 choice 0 = [$x];`, and then `A payment commit;`.
- **Doubling and "that many plus one" on the same counters** (*The Earth Crystal* or *Shang-Chi, Martial Mentor* with *Hardened Scales*, *Doubling Season* with *Ozolith, the Shattered Spire*): a boolean, `true` applies the effect of the card in the line first.
- **A token copy of a *Clone* card** (*Séance*): the questions of the Clone belong to the source that makes the token, `A choose for $card choice 0 = true;` and then `A choose for $card choice 0 = $giant;`.
- **Imprint a card that has just died** (*Mimic Vat*): a boolean and then the card, `A choose for $card choice 0 = true;` and `A choose for $card choice 0 = $bear;`.
- **Two *Force Bubble***: the damaged player names the one that takes the damage, `A choose for $f1 choice 0 = 1;`.
- **A free cast of a spell with X** (*Djinn of Wishes* with *Earthquake*): X is still asked, `A choose for $top choice 0 = 0;`, and each other number is refused.
- **Two effects that replace the death of a creature** (*Head of the Hunt* and *Rest in Peace*): the controller of the creature names the permanent whose effect applies, `B choose for $rip choice 0 = true;`.
- **A free cast with a tax** (*Thalia, Guardian of Thraben*), when the player view stops at the automatic payment: `A payment spend colorless;` and then `A payment commit;`.
- **A token that enters attacking with three players** (*Sandstorm Crasher*): `A choose for $card choice 0 = C;` names the player whom it attacks.
- **A spell cast while an ability resolves, with a sacrifice as a cost** (*Treasure Keeper* into *Altar's Reap*): `A choose for $card choice 0 = $reap;`, `A choose for $reap choice 0 = [$mem];` and then `A payment commit;`.
- **Winter's Chill, nothing paid for one creature**: two questions, `A payment cancel;` twice.
- **Two *Lich* and a gain of life**: a boolean on one of them, `A choose for $l1 choice 0 = true;`.
- **Madness while another card makes the player discard** (*Necrogoyf*): the discard belongs to the card that asks, `B choose for $goyf choice 0 = $second;`, and the cast to the discarded card, `B choose for $second choice 0 = $second;`.
- **Two *Chancellor of the Annex* in the opening hand**: `A choose for $c1 choice 0 = ordered [1, 2];` once at the reveal and once more when the first spell is cast.
- **"For each opponent, up to one target"** (*Kang Dynasty*): `choice 0 = [$t];` for the first opponent and `choice 1 = [];` for the next.
- **A player who has to use each mana ability of the lands** (*Drain Power* and *Gaea's Cradle*): `B choose for $cradle choice 1 = activate;`.
- **Piles of blockers** (*Camouflage*, one attacker): one `B choose for $camouflage choice 0 = $b1;` for each creature, then `B cancel decision;`.
- **A *Clone* that a Saga or another card returns** (*Ascent of the Worthy*): its question belongs to that card, `A choose for $card choice 0 = $wurm;`.
- **Fuse** (*Wear // Tear*): `mode_group 1 = [mode 3];`. **Casualty**: `mode_group 1 = [mode 2]; sacrifice = $x;`.
- **"Pay any amount of {E}"** (*Vault 112: Sadistic Simulation*): the number of the answer is the amount plus one.
- **A discovered or exiled card that must or may be cast and cannot be** (*Quintorius Kand*, *Omen Machine*): `A choose for $card choice 0 = [];`.
- **Damage of *Eye for an Eye* with *Furnace of Rath***: `A choose for $fur choice 0 = 1;` or `= 2;`, one for each damage.
- **"Draw up to two cards"** (*Truce*): the answer is the number of cards.
- **"Partner with"**: `A choose for $z choice 0 = A;` names the player, then one pair of passes, then `A choose for $z choice 0 = false;` finds nothing.
- **Myriad with three players**: `A choose for $card choice 0 = C;` names the player whom the token attacks.
- **"Two target players"**: `target_group 1 = [A, B];`.
- **A copy of a creature spell that asks as it enters**: the questions name `$created_copy_1`, the facts name `$created_token_1`.
- **A creature exiled as an additional cost, which is a commander** (*Redemptor Dreadnought*): `A cast $card choosing { variable x = 1; exile = $dead; };`, `A choose for $card choice 0 = [$dead];`, `A payment auto;`, `A choose for $dead choice 0 = [$dead];`.
- **A cast from the hand while an ability resolves, with a sacrifice** (*Hellcarver Demon* into *Village Rites*): `A choose for $card choice 0 = $rites;`, `A choose for $rites choice 0 = [$card];`, `A payment commit;`.
- **"You may have this creature become a copy"** (*Vesuvan Doppelganger*): the target comes first, and `A choose for $card choice 0 = $card;` says yes.
- **Proliferate**: `A choose for $card choice 0 = [$bears, B];`, permanents and players in one list.
- **A permanent that is turned face down and up again** (*Wall of Deceit*): both are abilities, `A activate $card ability printed 2;` and `printed 3;`.
- **A free cast with a mandatory sacrifice** (*Wild Evocation* into *Village Rites*): `C choose for $card choice 0 = $r;`, `C choose for $r choice 0 = [$m];`, `C payment commit;`.
- **"Unless they pay {N}"** (*Rishadan Footpad*, *Rishadan Brigand*): a player who cannot pay gets only the `choose` line. A `payment cancel` there is taken without an error, and each later line then stops.
- **An attack that each of two players may pay for** (two *Shrouded Serpents*): one payment for each player who can pay, in the order of the triggers. A player whose creature cannot block gets no `block` line.
- **Two "whenever you discard" triggers in the cleanup step**: `A choose for $card choice 0 = [$h1, $h2];` for the discard, then `A choose for $card choice 0 = ordered [1, 2];`.
- **A land from exile** (*You Find Some Prisoners*): `A play $x1;`.
- ***Hardened Scales* beside *Doubling Season***: `A choose for $hs choice 0 = true;` applies the Scales first.
- ***Raging River***: `B choose for $river choice 0 = $b1;` then `B cancel decision;` ends the left pile; A names the attackers of the left pile in the same way.
- **A vote for a color** (*Council Guardian*): the numbers follow white, blue, black, red, green.
- **A creature card that asks as it enters, returned by a spell** (*Ghouls' Night Out* on *Clone*): the question names the card, `A choose for $clone choice 0 = $host;`.
- **`cards_drawn`** counts the current turn only. Over several turns name the cards in the hand and in the library.
- **A land that is animated by its own ability** (*Hive of the Eye Tyrant*): the automatic payment may tap the land itself. Name the other lands with `payment activate`.
- **"An opponent chooses one —" with three players** (*Misfortune*, *Library of Lat-Nam*): `A begin_cast $card;`, `A choose for $card choice 0 = B;` for the opponent, `B choose for $card choice 0 = 2;` for the mode, then the passes. The payment is made alone. The plain `cast` line is refused, which is no fault.
- **"An opponent's choice" on an activated ability with three players** (*Nova Pentacle*, *Cuombajj Witches*): there is no form for it, because an activation has no `begin`.
- **"Choose a creature that player controls" for each opponent** (*Highcliff Felidar*): one `A choose for $card choice 0 = $x;` line for each opponent.
- **A *Clone* that a trigger returns** (*Portal to Phyrexia*): the question belongs to the trigger, `A choose for $created_ability_1 choice 0 = $bear;`.
- **A discard in the cleanup step that triggers twice**: `B choose for $card choice 0 = [$h0, $h1];`, then `A choose for $card choice 0 = ordered [1, 2];`, then the passes.
- **"Each opponent sacrifices ..."** (*Soul Shatter*, *Invoke Despair*): the question comes for each opponent and each kind, also with one candidate.
- **"An opponent chooses two of them"** (*Deliver Unto Evil*): `A choose for $card choice 0 = B;`, then `B choose for $card choice 0 = [$a, $b];`. For a copy of the spell the source is `$created_copy_1`.
- **"You may sacrifice a creature. When you do"** (*Fireblade Artist*): `A choose for $card choice 0 = true;`, also with one creature, then the target.
- **"Discards all the cards in their hand"** (*Robber Fly*): one line for each card, `C choose for $card choice 0 = $c1;`, then `= $c2;`. A list is refused.
- **"Defending player chooses a card in your graveyard"** (*Drana, the Last Bloodchief*): `C choose for $card choice 0 = $giant;`. The card keeps its name on the battlefield.
- **A payment by hand**: `A cast $x targeting $y hold;`, `A payment spend white;` once for each mana from the pool, `A payment commit;`, then the passes. With `begin_cast` in the place of `cast` the targets are answers.
- **Spells in combat**: write `hold` after each cast and each activation, or the script runs on through the combat. `B block [];` is needed also when no attacker is left. After `A assign combat_damage ...` the script runs on to the second main phase, also from the first damage step.
- **A keyword counter in the state** (`counters = {"deathtouch": 1}`) works only in a pack that has a card which names that counter.
- **Two effects that prevent the same damage** (two *Fogs*): the affected player is asked which one applies, or the script stops with `damage replacement choice`.
- **An Aura that returns from exile**: when the ability itself returns the card (*Flickerwisp*, *Felidar Guardian*, *Oath of Teferi*), that permanent asks, `A choose for $wisp choice 0 = $host;`. When "until this leaves" ends (*Cast Out*), the Aura asks, `A choose for $aura choice 0 = $host;`.
- **"For each opponent, exile up to one target ..."** (*Grasp of Fate*): `choice 0` for the first opponent, `choice 1` for the second.
- **Two *Protectors of the Crown*** (two redirections of the same damage): `A choose for $second choice 0 = 2;` gives the damage to the second one. One Protector beside *Furnace of Rath*: `= 1`.
- **A token that enters attacking** (*Shaun, Father of Synths*): target, passes, `= true`, then the player or the planeswalker, `A choose for $card choice 0 = B;` or `= $walker;`. It asks also with one opponent when there is a planeswalker.
- **A trigger that *Panharmonicon* doubles**: first the order, `A choose for $card choice 0 = ordered [1, 2];`, then the target of each one, `A choose for $created_ability_1 choice 0 = $x;`, `A choose for $created_ability_2 choice 0 = $y;`.
- **"You may cast any number of the exiled cards"** (*Smirking Spelljacker*): one card at a time, `A choose for $card choice 0 = $s1;`, then the targets of that spell, then the next card.
- **A commander that returns from exile** (*Alora, Merry Thief*): `A choose for $leader choice 0 = [$leader];` moves it to the command zone.
- **A trampler whose attacked planeswalker has left**: it still asks for an assignment, `A assign combat_damage from $a = [$b: all];`.
- **Bargain that adds a target** (*Brave the Wilds*): the two ways of casting are modes. `choosing { mode_group 1 = [mode 1]; }` is the plain cast, `choosing { mode_group 1 = [mode 2]; target_group 1 = [$land]; sacrifice = $bauble; }` the bargained one.
- **Amass** without an Army on the battlefield asks nothing. The question for the Army comes only if there is one already, also if it is the only one.
- **"You may put a creature card from your hand onto the battlefield and attach this to it"** (*Deathrender*): `A choose for $card choice 0 = true;`, then `= [$giant];`.
- ***Abundance***: no `ordered [...]` line follows when the first revealed card is of the chosen kind already.
- **Flashback without other choices** (*Tidings of War*): a plain `A cast $card;` from the graveyard.
- **Tokens are numbered again when one leaves**: after the first of two tokens is sacrificed, the other one is `$created_token_1`, in actions and in facts.
- **A creature that attacks after "gain control ... until end of turn" ended early**: a creature that comes back needs haste, or it is refused (`illegal_attacker`).
- **Two replacement effects for the same damage** (*Curse of Bloodletting*, *Furnace of Rath*, *Soul-Scar Mage*, two *Hawkeyes*, two *Undead Alchemists*): each number belongs to one source. If `B choose for $first choice 0 = 1;` is right, then the other answer is `B choose for $second choice 0 = 2;`, and the crossed pairs are refused (`choice source does not have the requested damage replacement`). The effect that is named is applied first.
- **A prevention shield beside a doubling effect** (*Healing Salve* beside *Lightning, Army of One* or *Sawhorn Nemesis*): here the number alone decides which one is applied first, also when the line names the doubling card. The shield is 2 with *Lightning* and 1 with *Sawhorn Nemesis*, so work out both results before the run.
- **Two equal triggers after a replacement** (two *Undead Alchemists*): after the answer above, `A choose for $one choice 0 = ordered [1, 2];`.
- **An Adventure card that is cast from the top of the library** (*Ranger Class*, *Bolas's Citadel*, *Gwenom, Remorseless*): a plain `A cast $card;` is the creature, `A cast $card choosing { mode_group 1 = [mode 2]; target_group 1 = [B]; };` is the Adventure.
- **An Adventure card that an ability casts from exile** (*Scarlet Witch, Chaotic Avenger*, a creature that is no Hero): `A choose for $sw choice 0 = $top;`, then the target, `A choose for $top choice 0 = B;`. The face is not asked.
- **A *Clone* that an ability makes or puts onto the battlefield** (*Dino DNA*; *Sculpting Steel* with *Jhoira, Weatherlight Corsair*): what it copies is a choice of that ability, `A choose for $jhoira choice 0 = $suit;`. The name of the Clone is refused.
- **A creature that taps for mana pays automatically** if it is untapped. Start it tapped when its state is a fact.
- **"Assign its combat damage as though it weren't blocked"** that another card gives (*Garruk, Savage Herald*): no question comes first, `B assign combat_damage from $att = [A: 3];`.
- **A choice for a player whom you control** (*The Dominion Bracelet*, *Emrakul, the Promised End*) is written with your own letter, `A choose for $card ...`.
- **"Tap any number of untapped creatures. When you do"** (*Teferi Akosa of Zhalfir*): first yes or no, then the list. *Yotia Declares War* asks for the list at once.
- **A free cast of an Adventure card or of one half of a split card** (*Fires of Invention*): two groups in this order, first the free cost and then the face, `A cast $card choosing { mode_group 1 = [mode 701600]; mode_group 2 = [mode 2]; target_group 1 = [B]; };`. Face 1 is the creature or the left half, face 2 the Adventure or the right half. The other order is refused (`chosen mode is not legal for this spell`).
- **A prevention shield beside a permanent that raises the damage** (*Pollen Remedy* or *Divine Deflection* with *Furnace of Rath*, *Healing Salve* with *Fated Firepower*): name the permanent. `A choose for $furnace choice 0 = 2;` applies the permanent first, `= 1` applies the shield first. The name of the shield takes only 1. *Lightning, Army of One* and *Sawhorn Nemesis* have their own numbers, see above.
- **Two prevention shields for one damage** (*Pollen Remedy* and its *Twincast* copy): `A choose for $card choice 0 = 1;` directly after the damage spell. The copy takes the same target when `A cancel decision;` follows the cast of *Twincast*.
- **A copied activated ability that keeps its target** (*Lithoform Engine*): `A cancel decision;` after the pair of passes that resolves the ability of the Engine.
- **Forage when there is nothing to forage** (*Bushy Bodyguard*): the question comes all the same, `A choose for $card choice 0 = 3;` declines. `cancel decision` is refused there.
- **Mana of two equal permanents with "when you spend this mana"** (two *Jade Orbs of Dragonkind*): `A choose for $orb1 choice 0 = ordered [1, 2];` directly after the cast. To show that a copy lacks the effect, let both triggers resolve before the copy is made.
- **Two discards in the cleanup step that cause triggers** (*Midnight Oil*): `A choose for $oil choice 0 = [$one, $two];`, then `A choose for $oil choice 0 = ordered [1, 2];`.
- **A new host for an Aura** (*Nettlevine Blight*): the enchanted permanent is named, also when only one new host is possible, `A choose for $bear choice 0 = [$land];`.
- **The enters choice of a token copy** is named by the token, `A choose for $created_token_1 choice 0 = [$giant];`.
- **A player who conceded** is `B.participation = conceded;`, not `lost`.
- **A token can take the number of an older one.** After a player has left the game the newest token can be `$created_token_1` although two older tokens are there (*Ghired, Conclave Exile*). Show the token by what it does, for example by the damage that it deals.
- **Another player divides the combat damage** (*Defensive Formation*): that player writes the line, `A assign combat_damage from $x = [$a1: 4, $a2: 0];`. The same player also decides "as though it weren't blocked", `A assign combat_damage from $x = [A: 4];`.
- **"Exile the top creature card of your graveyard" as a cost** (*Zombie Scavengers*): `A activate $z ability printed 1 choosing { exile = $card; };`. Without the card the run says `cannot_pay`.
- **A concession as the first action**: the runner gives priority to the first player that the script names. After `B concede;` as the first line C has priority, and `A cast` is refused with `no_priority`. State the holder, `priority { holder = A; started_with = A; passed = []; }`, or let A do something first.
- **A concession directly after a payment** (`A payment commit;`, `A payment auto;`): the spell is still on the stack then. Write the passes, `A pass priority; B pass priority; C pass priority;`, before the concession when the question of the spell must be open.
- **A concession while "you may pay ... When you do" waits** (*Skyrider Patrol*): the payment is still open. `C concede;`, then `A payment auto;`, then the target.
- **An empty block in a turn without its active player**: a script cannot end with `C block [];` there. Add a pass.
- **A creature whose power counts something** (*Melek, Reforged Researcher*): give it something to count, or it is 0/0 and dies before the first action. The run does not say so.
- **"You may change the target of target instant or sorcery spell to this creature"** (*Hydroelectric Specimen*): the question asks which target of the spell becomes the Specimen. The answer is the OLD target, or `[]` to decline.
- **Two instances of casualty from two permanents** (*Silverquill, the Disputant* and *Anhelo, the Painter*): `choosing { choice 0 = 1; choice 1 = 1; sacrifice = $b1; sacrifice = $b2; }`, then the order of the two abilities, `A choose for $shock choice 0 = ordered [1, 2];`. After each copy comes `A cancel decision;` to keep the target.
- **Half of a card for a cost that another permanent offers** (a Room with *Demon of Fate's Design*, an Adventure with *Access Maze*): the first group is the cost and the second one is the half, `mode_group 1 = [mode 701600]; mode_group 2 = [mode 1];`.
- **An emblem whose ability triggers twice at once** (*Professor Dellian Fel*): the order is named by the planeswalker, `A choose for $pdf choice 0 = ordered [1, 2];`, and each target by the emblem, `A choose for $created_emblem_1 choice 0 = B;`.
- **To show that a player drew no extra card after a search shuffled the library**: give the player exactly as many cards as the rules let them draw. `A.library.objects = [];` and `A.participation = playing;` then fail with one draw too many. The place of a card in a shuffled library is chance.
- **Mana in the pool** is a fact: `A.mana[0].kind = blue;`, `A.mana[1].amount = absent;`.
- **Which half or face, when an effect casts the card free**: after the card is chosen the card itself is asked, `A choose for $etali choice 0 = $halvar;`, then `A choose for $halvar choice 0 = 264002;` (264001 is the front or the left half). With cascade the numbers are 70285001 and 70285002. No question comes when only one half may be cast or only one has a target. A **copied** card (*Flawless Forgery*) is asked by the copy: `A choose for $c choice 0 = $created_copy_1;`, then `A choose for $created_copy_1 choice 0 = 264002;`.
- **Splice onto a spell with a target**: the target of the host first, then the splice, then all targets in one answer: `A begin_cast $host; A choose for $host choice 0 = $x; A payment splice $card; A choose for $host choice 0 = [$x, $y];`. With mana in the pool the spell is paid at once. The copy of such a spell takes `choice 0 = [$x];` and `choice 1 = [$y];` on `$created_ability_1`.
- **Morph on the stack**: `A activate $card ability printed N hold;` leaves the face-down spell on the stack, so that something can copy or counter it.
- **Sneak and a payment in combat**: mana pools empty between the steps. Pay from lands.
- **Riot twice** (*Rhythm of the Wild* and a card that prints riot): one question with a number, `A choose for $x choice 0 = 1;` is one counter and haste, `2` is two counters, `0` is haste.
- **Casualty and conspire, printed and given:** printed casualty is `mode_group 1 = [mode 2]; sacrifice = $f1;`, given casualty is `choice 0 = 1; sacrifice = $f2;`, both go into one line. Two conspires are `choice 0 = 1; choice 1 = 1;` with four `sacrifice` clauses (they only tap the creatures). After the cast the two triggers want `ordered [1, 2]`.
- **Convoke and delve** have no clause: the automatic payment takes the mana and the lands first. Give less mana than the cost, and exactly the creatures or cards that shall pay. Mana for something else can come from a source that pays only for abilities (*Isolinear Processor*, *Oaken Siren*, *The Enigma Jewel*).
- **Borrowed abilities** (*Drana and Linvala*): `ability printed N`, counted on after the paragraphs of the card itself; an ability with "only once each turn" leaves the count of the others as it is.
- **Library of Leng:** the Library asks after each discard by an effect: `A choose for $library choice 0 = ordered [$card];` puts the card on top of the library, `ordered []` puts it into the graveyard.
- **A land that comes with "sacrifice it unless you return a land"** (*Darigaaz's Caldera*): `A choose for $lair choice 0 = true;`, then `A choose for $lair choice 0 = $land;`.
- **A target that is changed as an ability resolves** (*Mizzium Meddler*): first the spell, `A choose for $meddler choice 0 = $spell;`, then the passes, then the old target that Meddler replaces, `A choose for $meddler choice 0 = $old;`.
- **A merged creature that leaves the battlefield:** the name of the lower card follows the creature, the name of the card that mutated is gone. To see that both cards came back, count the creatures with a spell (*Peach Garden Oath*, *Massive Raid*).
- **Two spells in one combat step:** a cast without `hold` lets the combat go on after it. Give the first spell `hold` and the passes, or the second one finds no attacking or blocking creature.
- **Both cards of a merged creature that left**: the name of the lower card follows it, and the second card is `$materialized_component_1`, with zone, name and power as facts. *Parcelbeast* with `choice 0 = 1;` is on top, with `choice 0 = 2;` it is under the other creature.
- **A free cast while a spell resolves** (*Sram's Expertise*): the resolving spell is asked for the card, `A choose for $expertise choice 0 = $rift;`. Then the card itself is asked for its way or mode, `A choose for $rift choice 0 = 1;`, and for its target, `A choose for $rift choice 0 = $giant;`. A spell with X is asked for X first, `= 0`. Then the passes.
- **"Any number of target ..." with one target** (*Clever Concealment*): `hold choosing { target_group 1 = [$walker]; };`. The short form with `targeting [...]` is an error of the script.
- **Loyalty and defense** in the state: `counters = {"loyalty": 5};`, `counters = {"defense": 5};`.
- **"You may pay {R}. If you do" on a trigger** (*Kurkesh, Onakke Ancient*): after the passes `A payment auto;`, then the new target.
- **Copied spells with divided damage** (*Adric, Mathematical Genius*): the new targets in one list, `A choose for $adric choice 0 = [$b2, A];`. The division follows the order of the list.
- **"May sacrifice" that is declined** (*Hei Bai, Spirit of Balance*): `A cancel decision;`.
- **Cipher**: `A choose for $spell choice 0 = $creature;`. **"You may cast that card"** (*Conduit of Worlds*): `A choose for $conduit choice 0 = $card;`.
- **Spree**: the target groups are numbered in the order of the chosen modes.
- **Two halving effects in one combat** (two *Ghosts of the Innocent*): one question for each damage event, answered by the player who is dealt the damage or controls the creature.
- **Two replacement effects for one draw or one counter** (*Thought Reflection* and *Alhammarret's Archive*, *Doubling Season* and *Hardened Scales*): the affected player names the effect that is applied first, `A choose for $archive choice 0 = true;`. `= false` is refused. After some answers the script can end without a message although this question is still open; the spell is then still on the stack.
- *Sylvan Library*: `A choose for $library choice 0 = $library;` draws the two cards, then `= ordered [$la4, $la3];` chooses two, then `A payment cancel;` for each card that goes back or `A payment auto;` for 4 life.
- **Miracle**: the reveal is asked on the drawn card, `A choose for $top choice 0 = [];` or `= [$top];`.
- *Athreos, God of Passage* ("unless target opponent pays 3 life"): `B choose for $card choice 0 = A;` also with one opponent, and after the passes that opponent answers `true` or `false`.
- An emblem or another trigger with a target: the answer belongs to the trigger, `A choose for $created_ability_1 choice 0 = $x;`.
- *Baleful Mastery*: the cost {1}{B} is `mode_group 1 = [mode 2]`, and `A choose for $card choice 0 = B;` names the opponent when it resolves, also with two players.
- *Crystal Shard* ("unless its controller pays {1}"): `B payment auto;` directly after the activation has resolved.
- *Aethersnatch* on a spell with a target: `B cancel decision;` keeps the target.
- A spell with escalate that is cast for free during a resolution (*Savage Alliance*): `= [2, 3];` for the modes, then `choice 0 = $x;` and `choice 1 = B;` for the targets.
- *Omniscience*: `mode_group 1 = [mode 701600]` is the free way and `[mode 701591]` the paid way. Modes and halves are then `mode_group 2`.
- *Muldrotha, the Gravetide* and a card with two permanent types from the graveyard: `mode_group 1 = [mode 701700]` or `[mode 701701]` says as which type it is cast (the order of the types on the card).
- *Pendrell Flux* and other "sacrifice this unless you pay its mana cost": `A payment auto;` pays, `A payment cancel;` does not.
- *Spellskite* on a spell with two targets: `B choose for $spellskite choice 0 = [$a];` names the target that it takes over.
- New targets for a spell with one target for each word "target" (*Seeds of Strength*, *Epic Confrontation*, *Kolaghan's Command*): one line for each, `choice 0 = [$x];`, `choice 1 = [$y];`. For a spell with one list (*Fire*, *Cone of Flame*) it is one line with the whole list, `choice 0 = [$x, $y];`.
- Several spells in response in the same step: `hold` stays at each cast, and a creature with trample that is blocked needs `A assign combat_damage from $x = [$b: 2, B: 4];`. Without that line the case stops with `priority_unavailable`.
- Discover that casts an Adventure or a split card: `A choose for $card choice 0 = 70285001;` for the first face and `70285002;` for the second. `264001` and `264002` are for cascade-like casts by *Sram's Expertise*.
- *Purgatory* ("you may pay {4} and 2 life"): `B choose for $purgatory choice 0 = [$g];` pays from the untapped lands. No `payment` line follows.
- *Nafs Asp* ("unless they pay {1} before that draw step"): `B take special_action;`, at any time before the draw step. With two of these debts the script cannot say which one is paid.
- Two *Hedron-Field Purists* that prevent the same damage: `A choose for $card choice 0 = 1;` once for each creature or player that would be dealt damage.
- *Neoform* that finds *Clone*: `A choose for $neoform choice 0 = $clone;`, then `A choose for $neoform choice 0 = $x;` for the creature that is copied.
- *Shahrazad*: each subgame starts with `keep opening_hand` of both players, and the player who starts comes first.
- Two triggers with modes (*Galadriel* twice): `A choose for $card choice 0 = ordered [1, 2];` first, then one line with the mode for each trigger.
- A commander spell that is exiled by "end the turn": `A choose for $commander choice 0 = [$commander];` puts it into the command zone, `= [];` leaves it.
- A state that starts at `step = upkeep` does not trigger "at the beginning of your upkeep". Start in the turn before and pass, or start in the upkeep for the draw step.
- `hold` stands before `choosing` and before `targeting`: `A cast $card hold choosing { … };`. `B block [...]` takes no `hold`.
- *Fight with Fire*: `mode_group 1 = [mode 1]; target_group 1 = [$x];` is the spell without kicker, `mode_group 1 = [mode 2]; target_group 1 = [B]; divisions 1 = [10];` is the kicked one. New targets for a copy with divided damage are one list: `A choose for $card choice 0 = [B, A];`
- *Conspiracy Unraveler*: `A cast $card hold choosing { mode_group 1 = [mode 701592]; };`, then `A choose for $card choice 0 = [$x, $y];` for the evidence, then the target if there is one.
- "Pay any amount of life" on resolution (*Plague of Vermin*): the number in `choice 0` is a position, so `1` pays 0 and `4` pays 3. As a permanent enters (*Phyrexian Processor*) it is the amount.
- Reveal cards until a nonland card, "the rest on the bottom in any order" (*Goblin Machinist*, *Erratic Explosion*): `A choose for $card choice 0 = ordered [$x, $y];`
- Meld: `A choose for $battlements choice 0 = $garrison;` chooses the other card. The melded permanent then has the name of one of the two, and the other card is `$materialized_component_1` after it has left the battlefield.
- Ninjutsu that another permanent gives (*Satoru Umezawa*): `A activate $card ability printed 4 hold choosing { sacrifice = $attacker; };`
- *Saskia* that returns by *Cloudshift*: the new player is chosen by the spell, `A choose for $cloudshift choice 0 = C;`
- *Mnemonic Deluge* with a card that asks for a discard or a sacrifice: `A choose for $card choice 0 = $created_copy_1;`, then the cost on `$created_copy_1`, then `A payment commit;`
- `$created_token_2` becomes `$created_token_1` when the first token has left. Check the subtypes of a token when others left before it.
- A state block with several cards in a library through `zone = library` does not keep the written order. Use `zone A.library bottom_to_top { … }` when the order matters.
- **Soulbond** (*Druid's Familiar*, *Stonewright*): `A cast $card hold;`, two pairs of passes, then `A choose for $card choice 0 = $x;` pairs and `= [];` does not. The creature that enters later asks through the creature with soulbond.
- **Haunt**: `A choose for $card choice 0 = $x;` chooses the haunted creature when the card with haunt dies. The dying of the haunted creature asks again on the exiled card.
- **Conspire** two times (two *Worts*, or *Burn Trail* with one): `choice 0 = 1; choice 1 = 1;`, then four `sacrifice = $x;` in the same `choosing`. `A cancel decision;` keeps the targets of a copy.
- *Capricious Efreet*: `A choose for $card choice 0 = $own;`, then `A choose for $card choice 1 = [$x, $y];`. Give all targets of one player the same visible result, because the permanent is chosen at random.
- *Skullwinder*: the target, the passes, `A choose for $card choice 0 = B;`, `B choose for $card choice 0 = $x;`. If `$x` is a commander, then `B choose for $x choice 0 = [];` for the hand or `= [$x];` for the command zone.
- *Svella, Ice Shaper* and other casts during a resolution with an additional cost: `A choose for $card choice 0 = $spell;`, then `A choose for $spell choice 0 = [$x];` pays with the object.
- *Lazav, the Multifarious*: `A activate $card ability printed 2 choosing { variable x = 2; target_group 1 = [$x]; };`. After that the abilities of the copied card are counted from 1, and its own ability stays the last one.
- *Hour of Eternity* on a card that asks something as it enters (*Clone*): the question of the token belongs to the spell, `A choose for $card choice 0 = $x;`.
- A spell that asks for a permanent and is copied (*Season of Weaving* with *Twincast*): `B choose for $created_copy_1 choice 0 = [$x];`.
- Morph from the hand: `A activate $card ability printed 1;` casts it face down, and the same line turns it face up later.
- **Fuse**: `mode_group 1 = [mode 3];` casts both halves from the hand. In a cast during a resolution the halves are `A choose for $card choice 0 = 264001;` and `= 264002;`.
- *Sylvan Library*: `A choose for $card choice 0 = $card;` draws and `= [];` does not. Then `A choose for $card choice 0 = ordered [$x, $y];`, and for each card `A payment cancel;` puts it back.
- **A copy that is cast** (*Demilich*, *Jacob Frye*, *Kaervek, the Punisher*): `A choose for $card choice 0 = $created_copy_1;`, then `A choose for $created_copy_1 choice 0 = 2;` for the overload cost or `= 1;` for the mana cost.
- **Assimilate** a card that asks something as it enters (*Borg Queen, Perfection Manifest* with *Clone*): the question belongs to the Queen, `A choose for $queen choice 0 = $x;`. *The Ur-Dragon* and *Genesis Wave* ask for a Clone in the same way.
- **Discover** that finds a split or Adventure card: `A choose for $card choice 0 = $x;`, then `A choose for $x choice 0 = 70285001;` or `= 70285002;`. If only one face is legal, there is no question for the face.
- **Entwine** on a spell that cascade casts: `A choose for $spell choice 0 = [1, 2];`, then `choice 0 = $x;` and `choice 1 = $y;` for the targets.
- *Liliana of the Veil* +1 and other discards of each player: a list, `A choose for $card choice 0 = [$x];`.
- *Nesting Grounds*: the kind of counter is `choice 0 = loyalty;`, `= lore;` or `= "+1/+1";`.
- *Reflecting Pool* when it can produce only colorless mana: `A activate $pool ability printed 1 producing colorless;`.
- *Kozilek, the Great Distortion*: `choosing { variable x = 3; target_group 1 = [$spell]; discard = $x; }`.
- Improvise, convoke or delve that a static ability gives (*Inspiring Statuary*, *Chief Engineer*, *Teval, Arbiter of Virtue*) works only when a card of the pack has the keyword printed. If the payment is refused in a small pack, add such a card to the pack before you call it a fault.
- Meld, where the objects are: after `A choose for $rats choice 0 = $scavengers;` the melded permanent is `$scavengers`. The other card is `$materialized_component_1` when the permanent has left the battlefield. The result of the meld must be in the pack, or the trigger asks nothing.
- **A melded creature attacks**: it is there from the beginning of combat, so `A attack [$scavengers] at B hold;` follows two pairs of passes, the choice, and one more pair.
- **Damage that a shield of a fixed size prevents** (*Remedy* with two attackers): `A choose for $card choice 0 = 1;` or `= 2;` directly before the damage. Beside *Furnace of Rath*, `A choose for $furnace choice 0 = 1;` prevents first and `= 2;` doubles first.
- *Arena* with three players: `A activate $card ability printed 1 hold targeting $x; A choose for $card choice 0 = C; C choose for $card choice 0 = $y;`. With one opponent who has a creature, A is not asked.
- *The Tale of Tamiyo*, last chapter: `A choose for $card choice 0 = $created_copy_1;`, then X, the targets and `A payment auto;` on `$created_copy_1`.
- New targets for a copy, or *Redirect*: targets of **one** group are one list, `A choose for $card choice 0 = [$x, B];`. A spell with two groups (*Arc Trail*) takes two lines, `choice 0 = $x;` and `choice 1 = $y;`, and the list is refused.
- A card name with spaces needs quotes, `choice 0 = "Lightning Bolt";`. A split card is named by one half, `choice 0 = Cut;`. *Time Lord* as a creature type needs quotes as well.
- *Plague Boiler*, *Jinxed Choker*: `A choose for $card choice 0 = 1;` puts a counter on it, `= 2;` removes one.
- **Emerge that another permanent gives** (*Herigast, Erupting Nullkite*): `A cast $card choosing { mode_group 1 = [mode 2]; sacrifice = $x; };`, and `mode 1` is the mana cost.
- A permanent of the state block without `controlled_since` is not summoning sick. Cast it when the sickness matters.
- **Two effects for one event, the forms**: counters and draws take the source of the effect that is applied first, `A choose for $season choice 0 = true;`. Tapped or untapped for a land: `A choose for $land choice 0 = 1;` is untapped, `= 2;` tapped. A card that its own text would shuffle away beside *Rest in Peace*: `A choose for $colossus choice 0 = true;` shuffles it, `A choose for $peace choice 0 = true;` exiles it.
- Two "you would lose the game" effects: `A choose for $x choice 0 = ordered [2, 1];`, one number for each effect. *Lich's Mirror* asks for the order of the cards that go into the library, `= ordered [...]` with every card.
- *Fiend Hunter*: first the target, `A choose for $hunter choice 0 = $x;`, then, when the trigger resolves, `= true;`.
- **Splice with a cost that is not mana**: `A begin_cast $spell; A payment splice $card; A choose for $spell choice 0 = $target; A choose for $spell choice 0 = [$x, $y]; A payment auto;`.
- A discard as a cost that is chosen later is a list with one card, `A choose for $q choice 0 = [$x];`. *Wrench Mind*: `B choose for $spell choice 0 = false;`, then `B choose for $spell choice 0 = $h;` for each card. *Mind Rot* with one card in the hand: `= [$h];`.
- **A blocker of two attackers** deals its damage in its own line after the lines of the attackers: `B assign combat_damage from $y = [$x: 1, $z: 1];`.
- Dredge while a spell resolves: `A choose for $loam choice 0 = true;` after the cast.
- *Pyromancer's Goggles*: `A choose for $created_ability_1 choice 0 = B;` directly after the cast gives the copy its target.
- *The Ever-Changing 'Dane*: `A activate $x ability printed 1 choosing { sacrifice = $y; };`.
- **A Pact that cannot be paid**: with no mana and no land the trigger asks nothing, and the player loses. With lands the answer is `A payment cancel;`.
- **After a player has lost through a trigger** the only fact is `result.B = win;`.
- *Dark Impostor* and other cards that gain abilities: the gained abilities are counted after the printed ones, `A activate $x ability printed 5;` is the third ability of the first exiled card.
- **A land with two effects that change its mana** (*Naked Singularity* and *Infernal Darkness*): `A activate $land ability printed 1 producing red;`. Without `producing` the answer is `mana_source_unavailable`.
- **Two effects that replace one destruction** (two Umbras, an Umbra and a regeneration): for a spell the source of the answer is the spell, `A choose for $murder choice 0 = $umbra;`; for damage it is the creature, `A choose for $creature choice 0 = $umbra;`. For *Wrath of God* with two such creatures: one line for each creature, in the order of the engine (a wrong order is `chosen object is not eligible`).
- **Tokens that enter attacking** (*Hanweir Garrison*, myriad): `A choose for $x choice 0 = C;` or `= $jace;`, one line for each token, directly after the trigger resolves.
- Loyalty abilities on two turns of A: `A attack [] at B;`, two pairs of passes, two pairs that B begins, `B attack [] at A;`, two pairs that B begins, two pairs that A begins. Then it is the precombat main phase of A. Six cards in each library are enough.
- *Panharmonicon* with a trigger that has a target: first `A choose for $x choice 0 = ordered [1, 2];`, then the two target lines.
- "You may distribute" and nobody wants to: `A choose for $card choice 0 = division [];`.
- *Villainous Wealth*: a spell that is cast free asks its own questions under its own name, then `A payment commit;`. No closing `[]` when nothing else can be cast. *Burn at the Stake* cast by *Electrodominance*: the number, the target, the list of creatures, `A payment commit;`.
- **Exactly two cards discarded from a hand of two** (*Kaito's Pursuit*): one line for each card. A list is refused.
- *Annie Flash, the Veteran* returns an Aura: the creature is chosen with *Annie* as the source. Kicker for a card that *Golos* lets you cast: `choosing { mode_group 1 = [mode 2]; }`.
- *Strionic Resonator* asks nothing for the copy of a trigger: resolve its ability, then the copied trigger, then answer.
- *Kinnan, Bonder Prodigy* with "one mana of any type": `A choose for $source choice 0 = 4;` adds red. Ward with a sacrifice that cannot be paid: `B payment cancel;`.
- A companion in the state block: `outside_game = [oracle "ID"]; companion = oracle "ID";`.
- An animated permanent may show its subtypes in any order in a fact; the list must have all of them, also the planeswalker or land type.
- **The pack can change a number.** In a pack with thousands of cards an ability that a copy or a land got from another card can have another number (`printed 1` and not `printed 2`), and three triggers of one creature another order. When a landed case is refused only in a large pack, try the other numbers first.
- **A fault that needs another card in the pack:** put that card into a graveyard of the script, then the small pack has it too. *Hellrider* brings the records of attacked players, *Alhammarret's Archive* the changed draws.
- **Two equal enter triggers** (*Panharmonicon*): `A choose for $card choice 0 = ordered [1, 2];` directly after the cast. Then for each trigger two passes and its answers. Imprint: `= true;` and `= $card;`.
- **Soulbond:** `A choose for $phalanx choice 0 = $partner;`; `true` is refused.
- **Riot:** `choice 0 = 0;` is haste, `= 1;` is the counter. **Tribute:** first `A choose for $giant choice 0 = B;`, then `B choose for $giant choice 0 = 1;` pays and `= 0;` does not.
- **Discard placement of *Library of Leng*:** `A choose for $library choice 0 = ordered [$card];`; `ordered []` leaves all cards for the graveyard.
- *Victimize*: `choosing { target_group 1 = [$a, $b]; }`, then `A choose for $victimize choice 0 = $creature;`. *Ashnod, Flesh Mechanist* and *Dreadfeast Demon* take a list, `[$creature]`.
- *Clone Shell*: `= $card;` for the exiled card, then `= ordered [$x, $y, $z];` for the rest. *Fractal Harness* asks for the token even when there is only one.
- *Dismantle*: `= 1;` for the kind of counter, then `= $artifact;`.
- **Join forces:** each player in turn order `X payment activate $land;` and `X payment commit;`. *Rhystic Study*: `B payment cancel;`, then `A choose for $study choice 0 = false;`.
- **Votes:** `X choose for $card choice 0 = 1;` or `= 2;`, in turn order from A. **Tempting offer:** `B choose for $card choice 0 = true;`, then C.
- *Steam Augury*: `= [$a, $b];` separates the piles, `= B;` names the opponent, then `B choose for $card choice 0 = true;` or `false`.
- **A madness card discarded for a cost:** `A cast $spell hold choosing { discard = $card; };`, both pass, `A choose for $card choice 0 = $card;`, then the target.
- **A suspended card when the last counter is gone:** `A choose for $card choice 0 = $card;`, then its target.
- *Fist of Suns*: `mode_group 1 = [mode 701600];`. The own modes or halves of the card are then in `mode_group 2`.
- *Sun Titan* returns an Aura: the target, two passes, `= true;`, then `= $host;`. *Boonweaver Giant*: `= true;` two times, then `= [$aura];`.
- *Isochron Scepter* with two cards: `= 1;`, the target of `$created_copy_1`, `= 1;` again, the target of `$created_copy_2`.
- **A suspended card in the state block:** `zone = exile; counters = {"time": 1};`. In the next upkeep of its owner: two passes for the last counter, two passes for the trigger, `A choose for $card choice 0 = $card;`, then the target.
- **Hideaway:** the exiled card is `A choose for $isle choice 0 = $card;`, and playing it is the same line after the ability has resolved. With two triggers the second one looks at the next cards of the library, because the first one put its cards on the bottom. *Shelldock Isle*: the play ability is `printed 4`.
- **A turn that another player controls** (*Mindslaver*): the lines still begin with the player whose turn it is, `A cast $card;` and `A choose for $card ...`.
- *Fact or Fiction* with two players: `B choose for $fact choice 0 = [$x, $y];`, then `A choose for $fact choice 0 = true;` or `false`, then `= ordered [...]` for the pile that goes to the graveyard.
- *Redirect* and *Deflecting Swat*: `A choose for $redirect choice 0 = $newtarget;` directly, without a line that says yes.
- *Collective Brutality*: `discard = $card;` inside `choosing`, once for each escalation. *Heart-Piercer Manticore*: `= true;`, the sacrificed creature, the target.
- Morph: the number is that of the Morph paragraph (*Fledgling Mawcor* is `printed 3`).
- **A battle that is defeated:** `counters = {"defense": 1};` in the state, `A attack [$x -> $siege] at B hold;`, two passes, `B block [];`, two passes for the damage, two for the trigger, `A choose for $siege choice 0 = $siege;`, two passes. The mode of the back face needs no line.
- **A spell that is cast with `sacrifice = $x;` and then asks for "up to" targets:** `A choose for $spell choice 0 = [];` directly after the cast is read as an answer to the payment and gives `cannot_pay`. This is a limit of the script runner. Name a target.
- **Cards that a permission offers:** *Light Up the Stage* takes the usual `mode_group 1 = [mode 2];` for evoke. After airbend `mode 1` is the {2} when the card has another cost too, and without such a cost the plain `A cast $card;` is right. *Chandra, Torch of Defiance*: `A choose for $chandra choice 0 = $card;`, `true` is refused.
- **Cipher:** `A choose for $spell choice 0 = $creature;`, after the damage `A choose for $creature choice 0 = 1;`. *Isochron Scepter*: `= true;`, `= $card;`, for each activation `= 1;`, then the questions of `$created_copy_1`.
- **Meld:** `A choose for $gisela choice 0 = $bruna;` at the end step. The melded permanent is then `$bruna`, and the other card is `$materialized_component_1` when it leaves.
- **Commanders:** two that die together are one question: `A choose for $wrath choice 0 = [$x, $y];`. The back face from the command zone: `A cast $x face back;`. *Stinging Study* asks for the commander also when there is only one.
- A shock land that is played: `= 1;` lets it enter tapped, `= 2;` pays 2 life. *Force of Will, Snuff Out*, emerge and casualty: the other cost is `mode 2`.
- **Permanents of the state block have no order of timestamps that you can choose.** Cast the cards when the order matters.
- **A choice as a permanent enters is asked of the spell or ability that moves it:** `A cast $planar targeting $voice;`, then `A choose for $planar choice 0 = …;`. The same holds for the creature that is devoured.
- **Rebound:** in the next upkeep two passes, `A choose for $spell choice 0 = $spell;`, then its targets, one line for each. A split card is first asked for its half: `= 1;` or `= 2;`. *Cast Through Time* gives rebound to each instant and sorcery card.
- **A spell that is cast while something resolves, with kicker:** name the target first, then `choice 0 = true;`. Without the kicker write no line, `false` is refused. Divided damage: `choice 0 = division [B: 2];`.
- **Cascade, suspend, hideaway:** `A choose for $source choice 0 = $card;` (suspend: `for $card … = $card;`), then `A choose for $card choice 0 = B;` for the target.
- **As Foretold, Omniscience, Fires of Invention:** the free cast is a mode of its own, `mode_group 1 = [mode 701600];`, and the half or the Adventure is `mode_group 2 = [mode 2];`.
- **Suspend and plot from the hand:** `A activate $card ability printed N;`, where N is the number of the paragraph.
- **Paradigm:** at the first main phase two passes, `A choose for $spell choice 0 = $created_copy_1;`, two passes.
- **A mana ability with a creature as its cost, before a cast:** `A activate $drum ability printed 1 producing green choosing { sacrifice = $creature; };`. A source that asks for a color cannot be activated by hand inside an open payment (`ambiguous mana choice`).
- **Pox and other effects for each player:** one line for each player who has a choice, in turn order: `A choose for $pox choice 0 = [$creature];`, `B choose for $pox choice 0 = [$swamp];`.
- **Two copies of Zada's kind:** the order of the copies is asked of the creature: `A choose for $zada choice 0 = [$x, $y];`.
- **`checkpoint;`** may stand between a question and its answer. The game is saved and read again there.
- **Exert:** `A attack [$x] at B hold;`, then `A choose for $x choice 0 = [$x];`, or `= [];` for no. Then the triggers and `B block [];`.
- **To the next own upkeep from the main phase:** `A attack [] at B;`, two rounds of passes, two rounds that B begins, `B attack [] at A;`, two rounds that B begins. A trigger in the cleanup step needs two more rounds.
- **Echo:** two passes in the upkeep, then `A payment auto;`.
- **Omens and Adventures:** `choosing { mode_group 1 = [mode 2]; }`, fused split cards `mode 3`. A cast during a resolution takes `= 1;` or `= 2;` for the half.
- **Two replacement effects:** the player who chooses names the source: `B choose for $kalitas choice 0 = true;`. *Library of Leng*: `= ordered [$card];` puts the card on the library, `= ordered [];` does not.
- **Conspiracy, Adaptive Automaton:** the creature type is a text: `choice 0 = "Elf";`.
- **Three players:** a player who has only one opponent left still writes `A attack [] at C;`. After `A concede;` the others pass in turn order.
- **Sneak Attack and "you may put a card":** `= true;` and then `= $card;`.
- **Recover, two triggers:** `A choose for $card choice 0 = ordered [1, 2];`, then `true` or `false` for each. A cost that is a card: `= $card;` pays, `A cancel decision;` does not.
- **Meld and False Orders:** the ability asks for the other card or for the new attacker: `A choose for $source choice 0 = $attacker;`.
- **Blight, "you may":** `A choose for $card choice 0 = true;`, then `A choose for $card choice 0 = $creature;`.
- **"For each opponent, choose up to one target":** `choosing { target_group 65538 = [$creature]; }`, or `= [];`.
- **A copy or a stolen spell that keeps its targets:** `B cancel decision;`. New targets: `B choose for $twincast choice 0 = [$x];`.
- **Tribute:** `A choose for $card choice 0 = B;`, then `B choose for $card choice 0 = 1;` pays and `= 0;` does not.
- **Two triggers of the monarch:** `A choose for $created_ability_1 choice 0 = ordered [1, 2];`. The first venture of the initiative: `choice 0 = dungeon "Undercity";`.
- **A trigger without a source** (monarch, initiative, speed) is `$created_ability_N`. So is a token ability whose token was sacrificed.
- **Morph and megamorph:** the first activation casts the card face down, the second turns it up: twice `A activate $card ability printed 2;`.
- **"Untap no more than two":** one line for each permanent, `B choose for $created_emblem_1 choice 0 = $land;`.
- **Votes:** `A choose for $card choice 0 = 1;` for the first word, `= 2;` for the second, each player in turn order.
- **An unneeded artifact in the state can hide a fault of the player view.** Leave out every card that the case does not need.
- **A mana source that sacrifices another permanent, during a payment:** `A payment activate $altar sacrificing $bears;`, with `producing red` for a choice of color. It works for a spell and for an attack or block tax; for an ability, use the source before.
- **An attack tax by hand:** `A attack [$x] at B hold;`, then the `A payment ...` lines. After it `B block [];` is needed.
- **Assist:** `A payment assist B;`, the sources of B, `B payment contribute 2;`, `A payment auto;`.
- **Cavern of Souls and other lands that choose a type:** `A play $land;`, `A choose for $land choice 0 = "Bear";`.
- **Turning up a manifested card without morph:** `A activate $card ability printed 1;`, whatever abilities are printed on it.
- **Illusionary Mask:** `choosing { variable x = 5; }`, a pair of passes, `A choose for $mask choice 0 = $card;`, a pair of passes.
- **Morph costs with cards:** `choosing { return = [$i1, $i2]; }` (*Fathom Seer*), `discard = $card;` (*Putrid Raptor*).
- **Two triggers from Panharmonicon and the like:** `A choose for $source choice 0 = ordered [1, 2];`, then the targets, one line each.
- **A Room:** cast the left half with `mode_group 1 = [mode 1];`, unlock the other door with the ability number after the printed ones.
- **An ability that another card gives:** `A activate $creature ability granted $aura slot 1;`. It needs `compliance = 5` and cards by their Oracle ID.
- **What no script can name:** a manifested card *with* morph turned face up for its mana cost. `ability printed N` means the morph cost there, and the other number cannot be written. A refusal in such a game is no fault of the engine. In general: before a refusal is called a fault, the game beside it must use the same form of action.
- **Mana in any combination of colors, before the cast:** `A activate $relic ability printed 1 choosing { mode_group 1 = [mode 6]; };`; the modes are the combinations in order.
- **A mana ability that taps or discards something else, before the cast:** `producing green choosing { sacrifice = $helper; }` for a permanent that is tapped, `choosing { discard = $card; }`, `choosing { exile = $card; }`.
- **New targets for a spell with two targets:** `A choose for $redirect choice 0 = $first;`, then `choice 1 = $second;`.
- **X and a target:** `choosing { variable x = 2; target_group 1 = [$x]; }`.
- **A chosen color** is a number when a permanent enters (*Iona*: 1 white, 2 blue, 3 black, 4 red, 5 green), and `producing red` in a mana ability.
- **"Pay or else" of the other player** (*Smothering Tithe*): `B payment cancel;` after the passes that resolve the trigger. Without this line the lands of B pay.
- **The end of a script can hide an open order of triggers:** the result is `ok`, and nothing has happened yet. Answer the order (`ordered [1, 2]`), then look.
- **Abilities borrowed from other cards** (*Experiment Kraj, Myr Welder, Mairsil, Skill Borrower, Robaran Mercenaries*): `ability printed N`, counted after the card's own abilities. Here the first borrowed one is `printed 3`. Crew in this way takes `choosing { sacrifice = $creature; }` for the creature that is tapped.
- ***Mairsil, the Pretender*:** `A choose for $card choice 0 = 2;` (a card from the graveyard; 3 declines), then `choice 0 = $x;`.
- **Bestow, impending, evoke, dash, mutate:** `choosing { mode_group 1 = [mode 2]; target_group 1 = [$host]; }` (the target only for bestow and mutate). A mutating spell asks on resolution: `A choose for $x choice 0 = 1;`.
- **A spell without its mana cost** (*Omniscience, As Foretold, Fires of Invention, Fist of Suns*): `mode_group 1 = [mode 701600]`; the choice of the card itself is then `mode_group 2`. `[mode 701591]` pays the mana cost.
- **Two permissions, or a card of two types with *Muldrotha*:** `mode_group 1 = [mode 701700]` or `[mode 701701]`.
- **Escape that another card gives:** `choosing { mode_group 1 = [mode 1]; exile = $g1; exile = $g2; exile = $g3; }`.
- **Airbend with *Airbender's Reversal*:** `A cast $reversal choosing { mode_group 1 = [mode 2]; target_group 1 = [$x]; };`, then the owner casts `$x`.
- **Votes:** `A choose for $spell choice 0 = 1;` for the first word, `= 2` for the second one, `= B` for a player. The additional vote of *Ballot Broker* is one more line, `= false` declines it.
- **"Choose a permanent for each vote"** (*Expropriate*): one line for each vote, `choice 0 = [$x];`.
- **Four players:** `player C`, `player D`, and `upcoming = [B, C, D, A]`.
- **An Aura cannot be attached in the start state.** Cast it.
- **A payment line after `hold`** belongs to the cast itself: `A payment cancel;` takes the cast back.
- **A trigger after a choice** waits on the stack: write the passes, else the script ends before it is resolved.
- **Kicker** is `choosing { choice 0 = true; }`, multikicker and squad `choice 0 = N;`. An unknown name (`variable kicker`) is ignored without an error, and so is `variable x = 3` in a free cast.
- **Gift in a free cast** (*Omniscience, Fist of Suns*): `mode_group 1 = [mode 701600]; target_group 0 = [B];`, and `[]` declines.
- **A cast while something resolves:** `A choose for $source choice 0 = $x;`, then the lines for `$x`: the modes (`choice 0 = [1, 2]`), the gift (`B` or `[]`), the target, and last the kicker (`choice 0 = true;`, for multikicker one line for each time; `A payment commit;` declines). A cost of cards is a list, `choice 0 = [$h];`. Evidence is `1`, the target, `[$a, $b]`. A second target is `choice 1`.
- **Squad, offspring, replicate, conspire, casualty and bargain** have no form in such a cast: the runner pays by itself.
- **A card name in a resolution** is answered for the spell or ability that resolves, not for the permanent that enters: `A choose for $flickerwisp choice 0 = "Shock";`.
- **Face-down cast:** `A activate $x ability printed N;`, N is the paragraph with morph or disguise. Suspend, foretell and plot are the same.
- **A card with overload** in a resolution: mode 1 for the mana cost, mode 2 for overload.
- ***Lurrus* beside *Serra Paragon*:** `[mode 701591]` is *Lurrus*, `[mode 701700]` is the *Paragon*.
- ***Sylvan Library*:** `= $c;`, `= ordered [$x, $y];`, then one `payment` line for each card. ***Rhystic Study*:** `B payment cancel;`, then `A choose for $study choice 0 = true;`.
- ***Donate*:** `choosing { target_group 1 = [B]; target_group 2 = [$x]; }`. ***Spelltwine*:** `A choose for $twine choice 0 = $created_copy_1;`, then the lines for the copy.
- **Double-faced card in a resolution:** `264001` is the front and `264002` the back; from cascade `70285001` and `70285002`.
- **An "exile, then return" spell with two parts:** let the first trigger resolve before you destroy *Oblivion Ring*, else the card stays in exile.
- **The way to a later turn** from the main phase of A, in pairs of passes: `A attack [] at B;` and one pair is the end step; one more is the upkeep of B; two more (B first) are the main phase of B.
- **Exert and enlist:** `A attack [$x] at B hold;`, `A choose for $x choice 0 = [$x];` (exert) or `= [$helper];` (enlist), and `= [];` declines. Then the payment lines of an attack tax.
- **Bands:** `A attack [$a, $b] at B band [$a, $b] hold;`, for two bands one more `band [$c, $d]`.
- **Paradigm:** `A choose for $x choice 0 = $created_copy_1;`, then the target for `$created_copy_1`; `[]` declines.
- ***Library of Leng*:** one line for each discarded card, `A choose for $library choice 0 = ordered [$card];`, or `ordered []` for the graveyard.
- **"Unless that player sacrifices or discards"** (*Torment of Hailfire*): `B choose for $x choice 0 = true;`, then the card or `[$permanent]`; `false` declines.
- **Forage:** `choice 0 = 2;` and the list of three cards, or `1` and the Food.
- **Optional blight as a cost of casting:** `mode_group 1 = [mode 2]; sacrifice = $creature;`.
- **Omen:** `mode_group 1 = [mode 2]` casts the Omen, `[mode 1]` the creature. **Mayhem:** a plain `A cast $x …;` from the graveyard.
- **Harmonize with a creature:** `choosing { sacrifice = $helper; target_group 1 = [$t]; }`.
- **Riot:** a printed riot takes 0 (haste) and 1 (counter); a copy of a riot creature takes 1 and 2.
- **Miracle:** `A choose for $card choice 0 = [$card];` reveals, `[]` declines.
- **A commander that would move:** `A choose for $commander choice 0 = [$commander];`; under a merged permanent `[$materialized_component_1]`.
- **A combat with an attacker, up to the next upkeep of A:** the attack, one pair of passes, `B block [];`, five pairs (A first), two pairs (B first), `B attack [] at A;`, two pairs (B first).
- **Dredge:** `A choose for $imp choice 0 = true;` on the card in the graveyard, one line for each draw. The library needs enough cards.
- **An attack cost with a choice** (*Exalted Dragon, Leviathan, Flooded Woodlands*): `A choose for $dragon choice 0 = [$forest];`. Two *Exalted Dragons* ask once, for a list of two lands.
- **Two exerted creatures:** one question, `A choose for $x choice 0 = [$x, $z];`, then `A choose for $created_ability_1 choice 0 = ordered [1, 2];`.
- **"Copy it. You may cast the copy":** `A choose for $x choice 0 = $created_copy_1;`, then a line for `$created_copy_1`: the face (`264001` front, `264002` back or second half), then the target as `choice 0 = B;`, X, or `[$creature]` for a sacrifice.
- **Tribute:** `A choose for $giant choice 0 = B;`, then `B choose for $giant choice 0 = 1;` pays and `= 0;` does not.
- **Modal triggers:** `A choose for $source choice 0 = 2;`. The numbers keep their printed places when a mode has been used. Several at once: first `ordered [1, 2, 3];`, then one line for each. `[]` chooses no mode for "up to one".
- **Cascade:** the card is asked on the creature that was cast, `A choose for $elf choice 0 = $card;`, and `[]` declines. Discovered Adventures and split cards: `70285001` and `70285002`.
- **Web-slinging:** `choosing { mode_group 1 = [mode 7021882]; sacrifice = $tapped_creature; }`, and `[mode 7021881]` for the mana cost.
- **Dash and blitz:** `mode_group 1 = [mode 2]`.
- **Escape:** `choosing { target_group 1 = [$t]; sacrifice = $a; sacrifice = $b; … }`; with *Underworld Breach* `exile = $a; exile = $b; exile = $c;`.
- **"Tap an untapped creature you control" as a cost:** `choosing { sacrifice = $creature; }`.
- **Two redirections of damage:** `B choose for $giant choice 0 = 1;`, where the source is the permanent whose effect applies.
- **Ward with collect evidence:** `A choose for $warded choice 0 = [$card];` pays, `A cancel decision;` declines.
- **Craft with several materials:** `exile = $a; exile = $b;`.
- **Teamwork:** `choosing { choice 0 = true; sacrifice = $a; sacrifice = $b; target_group 1 = [$t]; }`; `choice 0 = false` without it. With "choose both instead" the modes are a `mode_group`, and the tapped creatures are the `sacrifice` lines.
- **Recruit, connive and other discards beside *Library of Leng*:** first the card on the source, then `A choose for $library choice 0 = ordered [$card];` for the top of the library or `ordered [];` for the graveyard.
- **"An opponent chooses":** first `A choose for $c choice 0 = B;`, then the line of B. *Fact or Fiction* asks B at once, with a list for the first pile, then A with `true` or `false`.
- **"You may put a card onto the battlefield" in a command:** `choice 0 = true;`, then the card.
- **The same mode more than once:** `mode_group 1 = [mode 2, mode 2]; target_group 1 = [$a]; target_group 2 = [$b];`, in the order in which they happen.
- **Speed:** there is no start state for it. Use `upcoming = [A, A, A, B]` and one creature that hits on each turn; the speed is 4 in the fourth main phase.
- **A trigger of a block:** `A attack [$a] at B hold;`, both pass, `B block [$b -> $a];`, then the response, then the passes.
- **"Pay {N}" in a trigger** is paid by itself when mana is there; `A payment cancel;` declines.
- **Damage of one attacker:** `A assign combat_damage from $p = [$w: 2, B: 4];`.
- **Join forces:** each player in turn `X payment activate $land; X payment commit;`, or only `X payment commit;` for nothing.
- After the last action look at `stack.objects`: a trigger from an earlier action that still waits there can look like the one that you want to see.
- **Two damage replacements for both players** (*Flame Rift* beside *Furnace of Rath* and *Dictate of the Twin Gods*): one line for each player, the active player first. The number belongs to one of the two sources and depends on the setup: when `$dictate choice 0 = 1` is refused, try 2, or the other source.
- **A creature that asks something as it enters, returned by a spell** (*Metallic Mimic* by *Reanimate*, a *Clone*): the answer names the spell, `A choose for $spell choice 0 = "Goblin";`, and not the creature.
- **A spell that is cast for free during a resolution:** first `A choose for $expertise choice 0 = $spell;`, then the targets for the new spell itself, `A choose for $spell choice 0 = [$a, $b];`.
- **New targets for a copy:** give the whole list, `[$a, $b]`, also when only one target changes; `[]` keeps all of them.
- ***Emeria Shepherd* with a Plains:** the target, both players pass, then `true`, then `2` for the battlefield.
- ***Remorseless Punishment* and other "or" costs:** the number of the alternative as printed (1, 2, 3), then the list of cards, `[$bear]`.
- **Counters removed as a cost** (*Sage of Hours*): `choosing { variable x = N; }`.
- **Attacks on a planeswalker and a player together:** `B attack [$a -> $walker, $b] at A;`.
- **"As this enters, choose a color"** (*Coldsteel Heart, Quirion Elves*): a number in the order white, blue, black, red, green, for example `A choose for $heart choice 0 = 2;` for blue. *Thriving Isle* keeps the same numbers and refuses that of its own color (2).
- **"For each player, up to one target"** (*The Curse of Fenric, Demonic Junker*): one line for each player, `choice 0 = [$mine];` and `choice 1 = [$theirs];`, with `[]` for none.
- **Multikicker:** `choice 0 = 3;`. A `variable x = 3` is ignored without a message, and the spell counts as not kicked.
- **An activated ability with X and a target:** `choosing { variable x = 3; target_group 1 = [B]; }`, and not `targeting B choosing {...}`.
- **An answer that has no legal way out:** "sacrifice this unless you ..." (*Hecatomb, Waterspout Djinn*) is declined with `A cancel decision;`.
- **The library in a script:** give the library by itself, `zone A.library bottom_to_top { ... }`; the last card is the top card.
- **Two effects for the same counters** (*Doubling Season* and *Hardened Scales*): the answer is a boolean of one source, `A choose for $season choice 0 = true;` applies this one first.
- **Several equal triggers at once:** `choice 0 = ordered [1, 2, 3];` for their source, then one pair of passes for each. Without the line, a cast with `hold` can end as `ok` with an empty stack and no trigger resolved yet.
- **A replaced draw** (*Abundance*): `A choose for $abundance choice 0 = true;`, then the kind, `1` for land and `2` for nonland. When other cards were revealed first, their order is asked as a list.
- **An optional payment without a line is paid by the runner** when the mana is there. `A payment cancel;` declines it.
- **A response inside a resolution chain:** cast with `hold` and write the passes. Without `hold` the whole stack resolves at once.
- **"You may put a creature card from your hand onto the battlefield"** (*Oviya, Elvish Piper*): `choice 0 = true;`, then a second `choice 0 = [$card];` on the same source. *Kenessos*: `choice 0` for the battlefield, then `choice 1` for the bottom of the library.
- **What a permanent asks as it enters through a spell or ability** (a color, 2 life, riot, a copy) is answered on the spell or ability. *Eureka*: each put is a list, `[$x]`. A land that costs 2 life: `choice 0 = 1;` does not pay, `= 2;` pays.
- **Delve and other cards from the graveyard by hand:** `A payment activate $card;` for each card, after the cast with `hold`.
- **Mana in the pool can end a payment at once.** A case about the payment uses lands, `A payment activate $land;`, and `A payment commit;`.
- **A mana ability with a color choice in a payment:** `A payment activate $altar sacrificing $creature producing black;`.
- **A vote or an offer** (*Magister of Worth, Tempt with Reflections*): one line for each player on the source, a number for a vote and a boolean for an offer.
- **A tap or untap choice:** `choice 0 = untap;`. **Combat damage with two blockers:** `A assign combat_damage from $x = [$y: 3, $z: 3];`.
- ***Call to Arms*** takes two lines `choice 0`: the number of the color, then the player.
- **The cleanup step:** `A attack [] at B;`, then two pairs of passes, then the discard `A choose for $x choice 0 = [$card];` on any source of the player. With madness, `[]` declines and `= $card` casts.
- **Meld at the end step:** the same walk, then `A choose for $gisela choice 0 = $bruna;`. The melded permanent answers to the alias of the second card, and the melded result card must be in the pack.
- **A prepared spell:** `A cast prepared $creature hold;`. **A modal back face or a prototype:** `A cast $x face back hold;`.
- **Mutate:** `choosing { mode_group 1 = [mode 2]; target_group 1 = [$host]; }`, then `choice 0 = 1;` or `2` for over or under.
- **A fused split spell:** `mode_group 1 = [mode 3];` and one `target_group` for each target in the printed order. **Entwine, escalate, spree:** `mode_group 1 = [mode 1, mode 2];`.
- **Divided damage in a cast:** `divisions 1 = [1, 1];` beside the target group.
- **"Each creature's controller may pay"** (*Killing Wave*): one line for each creature, `[$creature]` pays, `[]` does not. ***Global Ruin*:** one line for each land type.
- **A free number** (*Menacing Ogre*) is a position: `1` stands for 0.
- **Piles** (*Truth or Tale*): the list of the first pile, then the player who chooses, then `1` or `2`.
- **An Aura that a trigger returns** (*Sun Titan*): `true`, then the host on the same source. ***Replenish*:** the host on the sorcery.
- **Limits in the untap step** (*Smoke, Winter Orb*): one line for each on its source.
- ***Scroll of Fate*:** `A activate $scroll ability printed 1;`, then `A choose for $scroll choice 0 = $card;`. Face up again: `A activate $card ability printed 1 hold;`.
- **Which of two effects comes first** (616.1): `A choose for $source choice 0 = true;` applies this one first. For two effects that replace losing the game: `choice 0 = ordered [1, 2];`.
- **What a copied token asks as it enters** is answered on the spell or ability that makes the token.
- **An opponent chooses the target of an ability** (*Preacher*, three players): `choosing { target_group 0 = [B]; }`, then `B choose for $x choice 0 = $y;`.
- **The start state does not give timestamps in the listed order.** When the order counts, cast the later card.
- **Which damage a shield prevents** (*Candles' Glow*): a number, the place in the list of amounts taken from the first source of the attack list. **A shield split between a player and a creature** (*Divine Deflection, Harm's Way*): the source first, then the number.
- **Emerge and other costs with a sacrifice:** an answer `choice 0 = [];` right after the cast is read as part of the payment. Name a target, or give the trigger no optional target.
- ***Cleansing*:** each player who can pay answers in turn order with a list of lands, `[]` for none.
- **"You may put counters on target land. If you do":** the target, both players pass, then `true` or `false`.
- **Cumulative upkeep of A from the turn of B:** `B attack [] at A;`, two pairs of passes of B, one pair of A, then `choice 0 = true;`.
- **"Target opponent may have you draw"** (*Combustible Gearhulk*): `A choose for $x choice 0 = B;`, a pair of passes, then `B choose for $x choice 0 = true;`.
- **Miracle:** `A choose for $card choice 0 = [$card];` reveals it, `[]` does not. **Haunt:** the haunted creature is answered on the card that haunts.
- **A battle in the start state** needs `counters = {"defense": 5};`. A Siege that is cast asks for its target right after the cast.
- **Encore** is `ability printed 2`; with three players each token attacks its own opponent, `[$created_token_1 -> B, $created_token_2 -> C]`. **Class levels:** `ability printed 2` for level 2, `ability printed 4` for level 3.
- **Replicate or storm with two copies:** `A choose for $created_ability_1 choice 0 = B;`, then `choice 1 = B;`.
- ***Maze's End*:** `choosing { return = [$maze]; }`. ***Resourceful Defense*:** one line for each kind of counter. ***Heartless Act*:** the total plus 1, then the kind for each counter.
- **A land or a back face is played** with `A play $x;` and `A play $x face back;`.
- **The names that a card may choose come from the pack:** a token name exists only when a card of the pack makes this token.
- **A dungeon with creatures that venture as they enter** (*Cloister Gargoyle*): cast with `hold`, two pairs of passes, `A choose for $gargoyle choice 0 = dungeon "Dungeon of the Mad Mage";` or the number of the next room, one pair of passes for the room. A scry or a target of the room is asked by `$created_ability_1`: scry 1 takes `[]`, scry 2 and 3 take `ordered [...]`.
- **A small pack can hide a fault.** Some paths of the engine are only used when the pack has a card of a kind, for example one that replaces draws. Play a new case once with the large pack too.
- **A free cast with a sacrifice as its cost** (cascade, *Djinn of Wishes*): the card on the source, then the target on the card, then `A choose for $card choice 0 = [$creature];`.
- **A card revealed as a cost** (*Disaster Radius*) is `choosing { sacrifice = $card; }`. An optional reveal (*Scaleguard Sentinels*) needs `variable x = 1;` too.
- **"You may put a land card from your hand onto the battlefield"** (*Sakura-Tribe Scout, Growth Spiral*): `= true;`, then `= $land;`. A land that is played beside two effects for entering tapped and untapped: `A choose for $land choice 0 = 1;` is untapped, `= 2;` is tapped.
- **"You may put that card onto the battlefield"** on *Songbirds' Blessing* takes a list, on *Primal Surge* and *Fishing Gear* `true` or `false`. ***Stonehewer Giant*:** the Equipment, then the creature.
- **The printed number of an ability** counts keywords and "enters with" lines too: *Stonehewer Giant* has `ability printed 2`, *Djinn of Wishes* `ability printed 3`.
- ***Sun Titan* that returns an Aura:** the Aura, a pair of passes, `true`, then the host.
- **Myriad with three players:** `A choose for $creature choice 0 = C;` or a planeswalker of C.
- **Learn with a Lesson from outside the game:** `= true;`, then `= component "Name";`. **Forage from the graveyard:** `= 2;`, then the three cards. **Bolster** asks even when only one creature is possible.
- **"Counter it unless you pay" with nothing to pay:** `A payment cancel;` after the passes.
- **Reconfigure:** `ability printed 3` attaches and `printed 4` unattaches. **Crew and station:** one `sacrifice = $creature;` for each creature.
- **The command zone in place of the hand or library:** `A choose for $commander choice 0 = [$commander];` moves it to the command zone, `[]` lets it go on. Two commanders of one owner take one answer, `[$c1, $c2]`. In the state a commander has the line ` commander = A;`.
- **A creature that is exiled or tapped as a cost** is written `choosing { sacrifice = $creature; }`; several creatures need one line each. During a resolution it is `A choose for $card choice 0 = [$creature];`.
- **Praetor's Grasp:** `A cast $grasp targeting B hold;`, a pair of passes, `A choose for $grasp choice 0 = [$card];`. **Gonti:** the opponent first, then after the passes the card.
- **Dire Fleet Daredevil:** a pair of passes, the target on `$daredevil`, a pair of passes, then the cast.
- **A Shoal for a card, offering, cleave:** `mode_group 1 = [mode 2];`, then `variable x = N; exile = $card;` or `sacrifice = $creature;`. Beside *Fist of Suns* or *Omniscience* cleave is `mode_group 2`.
- **A discover with targets before it** (*Daring Discovery*): `choosing { target_group 1 = []; }`, then the card on the source, the target on the card and its cost on the card.
- **Two Umbras:** the Umbra that is destroyed is named on the spell, `A choose for $spell choice 0 = $umbra;`.
- **A choice as permanents enter together** names the spell that returns them. Colors are 1 to 5 in the order white, blue, black, red, green.
- **Tribute with several creatures:** first all opponents, then each opponent answers `1` or `0`.
- **Two ward triggers:** the controller of the creatures orders them, `B choose for $x choice 0 = ordered [1, 2];`, then a pair of passes and a payment for each.
- **Counters of several kinds** (*Quarry Hauler, Dramatist's Puppet*): one line for each kind, `true` adds and `false` removes.
- **"May pay" on a trigger:** without a line it is paid; `A payment cancel;` declines.
- **Companion:** `player A { outside_game = ["Name"]; companion = "Name"; }` in the state, then `A take special_action;` and `A cast $materialized_component_1;`.
- **Counters as a cost** (*Jetfire*): `choosing { variable x = 1; sacrifice = $source; target_group 1 = [A]; }`. **The Marches:** `variable x = N; variable y = 2; exile = $a; exile = $b;`, where y is the number of exiled cards.
- **Sacrifice unless you discard** (*Fallow Wurm*): `= true;`, then `= $land;`.
- **Aim at the opponent too.** A spell that can have a player or a creature as its target needs one case with the player as the first target: *Electrolyze* was wrong only there.
- **Foretell and the next own turn:** state line `upcoming = [A, B];`, then `A activate $card ability printed 2;`, `A attack [] at B;`, four pairs of passes, `A cast $card;`.
- **Madness by a creature that discards** (*Putrid Imp*): `A activate $imp ability printed 1 choosing { discard = $card; };`, then `A choose for $card choice 0 = $card;`. **Miracle:** `= [$card];` reveals it, after a pair of passes `= $card;` casts it.
- **Splice onto a madness cast:** the card, the target line, then `payment splice $spliced;`.
- **Suspend from the state:** the card in `exile` with `counters = {"time": 1};`, start in the end step of the other player, three pairs of passes, then `= $card;`.
- **A commander as a sacrificed cost:** `A payment auto;` after the cast, then the question of the command zone.
- **Library of Leng with several discards:** all discards first, then one line `$leng ... = ordered [$a, $b];`; the first one ends on top.
- **Agitator Ant:** each player answers `true` or `false` on `$ant`, then the creature as a list.
- **Megamorph:** two activations of the same `ability printed N` cast it face down and turn it up. **Two triggers of one ability:** `= ordered [1, 2];` before the targets.
- **Misleading Motes and "top or bottom":** `true` is the top, `false` the bottom.
- **Clone Shell:** the card, then `= ordered [...]` for the rest. **Summoner's Egg:** `= true;`, then the card.
- **Stream of Thought:** the cards to shuffle as a list on `$stream`.
- **The Tale of Tamiyo, Panoptic Mirror:** `= 1;` chooses the card, the half or X and the target are answered on `$created_copy_1`.
- **Two cumulative upkeeps, two sacrifice triggers of *Zodiark*:** an `ordered` line first, or the script ends with nothing resolved.
- **"Up to three targets", "each of up to N targets"** (*Shower of Coals*): `choosing { target_group 1 = [B, $x]; }`, not `targeting [...]`. Play the list also with the player first.
- **Divided damage of a trigger:** `A choose for $titan choice 0 = division [B: 2, $x: 1];`. **New targets for its copy** (*Strionic Resonator*): the copy asks on the source, `A choose for $resonator choice 0 = [B, $y];`, with the same number of targets.
- **The parts of a mutated creature:** after `A choose for $x choice 0 = 1;` (over) the alias of the target stays on the pile and has the name of the top card. The other card is `$materialized_component_1` as soon as it leaves.
- **Food Coma, Abdel Adrian:** the enters trigger resolves before the question, `A cast $x hold;`, four passes, then `= $y;` or the list `= [$y];`.
- **Halo Fountain** (untap creatures as a cost): `choosing { sacrifice = $w; }` for each creature. **Guardian of the Great Door** (tap four): the same line four times.
- **Thousand-Year Storm with two copies:** `A choose for $storm choice 0 = B;`, then `choice 1 = B;`.
- **An Aura that Starfield of Nyx returns:** `= true;`, then the host; one legal host is taken by itself.
- **Conspire twice (*Wort, the Raidmother*):** `choice 0 = 1; choice 1 = 1;` in `choosing` with the tapped creatures as `sacrifice`, then `= ordered [1, 2];`.
- **A chosen card type** (*Serra's Emissary*, *Arachne*): the word as a value, `= Kindred;`, `= Instant;`; for *Arachne* first the opponent, then `= "instant";`.
- **A trigger of an emblem:** `A choose for $created_ability_1 choice 0 = B;`.
- **A creature that costs 0 and starts a modal trigger** (*Memnite* with *Oltec Matterweaver*): the mode stands in the line of the cast, `choosing { mode_group 1 = [mode 1]; }`.
- **A shock land** (*Watery Grave*): `choice 0 = 2;` pays 2 life, `= 1;` lets it enter tapped. **From the top of the library:** `A play $z9;`, then the same answer.
- **Treasure Keeper, Plargg:** `A choose for $keeper choice 0 = $card;` names the revealed card that is cast. Put a card that does not qualify above it.
- **A plotted card on a later turn** (*Kellan Joins Up*): `= true;`, `= $card;`, then `A attack [] at B;`, four pairs of passes and `A cast $card hold;` with the state line `upcoming = [A, B];`.
- **Camouflage:** `A attack [$x] at B hold;`, `A cast $camouflage hold;`, four passes, then one line for each creature of the pile, `B choose for $camouflage choice 0 = $y;`, and `= [];` ends the pile. The mana comes from a land.
- **The face of a two-part card that is cast while something resolves:** cascade, discover and *Amped Raptor* `= 70285001;` or `70285002`, hideaway, *Villainous Wealth* and a cast copy `= 264001;` or `264002`, rebound and suspend with a split card `= 1;` or `2`.
- **A copied card that is cast** (*Renegade Bull*): the card, a pair of passes, `$created_copy_1` on the source, then the face on `$created_copy_1`.
- **A wrong ability number can pass:** `A activate $x ability printed N targeting $y;` is accepted when ability N has no target. State a fact that only the right ability gives.
- **Keyword counters and protection by number:** *Razor Barrier* and *Apostle's Blessing* 1 for artifacts, 2 to 6 for white, blue, black, red, green; a Siege with two names 1 or 2 in the printed order.
- **The trigger of an emblem** is `$created_ability_1`; an ability that an emblem has is activated on `$created_emblem_1`.
- **Energy Vortex:** `= B;` for the opponent, then in the upkeep of B `B payment activate $land; B payment commit;` or `B payment cancel;`.
- **A cleanup discard with a discard trigger:** `A choose for $h0 choice 0 = [$h0];`, and after two of them `= ordered [1, 2];`.
- **A permanent that asks as it enters:** when another card puts, returns or blinks it, or creates a token copy, the question belongs to that card (`A choose for $piper choice 0 = ...;`), also the host of an Aura. When it is cast, it belongs to the card; for a copy of the spell to `$created_copy_1`.
- **An activation or a cast without `hold`** resolves at once. When its resolution asks something, write `hold` and the passes, or the answer cannot be placed.
- **"Look at an opponent's hand, then choose a card name"** (*Anointed Peacekeeper*): `= B;`, then `= "Shock";`. **A counter of your choice** (*Boot Nipper*): 0 deathtouch, 1 lifelink.
- **Reenact the Crime:** `A choose for $reenact choice 0 = $created_copy_1;`, then the face on `$created_copy_1`, `= 264001;` or `264002`.
- **Blitz, emerge and dash** with a price of a permission: `choosing { mode_group 1 = [mode 2]; exile = $a; exile = $b; exile = $c; sacrifice = $d; }` in one block. The normal cast of a blitz card is `mode 1`.
- **"You may copy it"** (*Spider-Verse*): `= true;`. **"You may pay"** (*Mizzix, Replica Rider*): `A payment auto;`.
- **Multiversal Passage:** `= island;`, then `= 1;` for the life.
- **Crew:** `choosing { sacrifice = $creature; }`. **Scry 2:** `= ordered [bottom cards];`. **A declined optional sacrifice:** `= false;`.
- **A split or Adventure card cast free by an ability** (*Power Pack, Breaching Dragonstorm*): `A choose for $x choice 0 = 264001;` on the card that is cast, then its target.
- **Eladamri, Korvecdal:** tap the creatures with `choosing { sacrifice = $b; sacrifice = $c; }`.
- **Meld:** `A choose for $x choice 0 = $partner;`; the melded permanent has the alias of the partner.
- **Populate:** `A choose for $spell choice 0 = $created_token_1;` names the token, also when there is only one. A question of the new token follows on the same card.
- **The Master, Gallifrey's End:** `= true;`, `= B;`, then `B choose for $master choice 0 = 2;` for the copy.
- **A Court of the monarch:** the upkeep comes after `B attack [] at A;` and two pairs of passes; then the target, a pair of passes, `= true;`.
- **A copy of a copier** (*Clone* on *Quicksilver Gargantuan*): the first answer names the copier, the second the creature behind it, the third belongs to that creature.
- **Two replacement effects for one event:** `A choose for $one choice 0 = true;` names the source whose effect is applied; `false` is refused.
- **Drought:** each Swamp is `sacrifice = $swamp;` in `choosing`, after the objects of the card's own cost.
- **Encore:** the questions of the tokens belong to the encored card, one time for each opponent.
- **A card's behavior can depend on the card pack.** Run a case that surprises with the published pack too (`fixtures/cardpacks/supported-playtest`).
- **Isochron Scepter with kicker:** `A choose for $created_copy_1 choice 0 = true;`. **Fire in a cast during a resolution:** the face, then `= division [B: 2];`.
- **Two identical upkeep triggers:** `= ordered [1, 2];` before their targets.
