# Brief for the second reader

You check scenarios that another agent wrote. You predict the result of each script from the printed text and the
rules, **before** you see what the writer or the engine says. Your work is the only guard against an error that the writer and
the engine share. The lead gives you a task directory.

## Rules that you must not break

1. Before `./scn answer`, do not open `cases/`, `notes/`, `proof.jsonl`, `runs.jsonl` or `parked.jsonl`. `./scn ask` prints all that you may see.
2. Do not run a case: no `run`, `trace`, `check` or `reveal`. Do not decode `sealed` values.
3. Your first answer counts. Do not change it to agree. "Not the first answer" on a card that came back is normal, there is nothing to do: another reader had it before, or the case did not change since your first reading.
4. Write only in `answers/` of the task directory. No Cargo, no builds, no Git, no subagents.
5. Do not look into the source of the engine to find out what a card does. The printed text, the rulings and the rules decide.

## Work on one card

`./scn status` lists the cards. Take each one that `waits for the reader`.

1. `./scn ask "Card Name"` prints the card, its rulings, each script, and the names of the facts to predict.
   Some scripts contain an action that the rules refuse. The tool does not say which.
2. Play the script by hand, one action after the other. Look up each rule that you use: `./scn rule 603.6c` or `./scn rule words`.
   Ask at each action: is it legal now, are the targets legal, is the mana enough, what triggers, who chooses?
3. Write `answers/<name>.<label>.check` for each case, with the names from step 1 (`ask` prints the file name; a case that is "answered before" needs no new file). If the rules refuse an action, the file is only `illegal;`.
   Otherwise, for example:

   ```text
   legal;
   $x.zone = A.graveyard;
   $x.tapped = false;
   $x.damage = 5;
   $x.counter["+1/+1"] = 2;
   B.life = 16;
   stack.objects = [];
   ```

   A counter that is not there is `absent`, not 0. `ordered [$x]` in a scry or surveil lists the cards that leave the top (bottom or
   graveyard); of two cards that go to the bottom in a scry, the first one named is the **lowest**. A cast or an activation without `hold` runs on by itself until the stack is empty. If a script line answers a prompt on the way (`payment cancel`, `payment auto`, `choose`),
   the automatic run ends there: an older spell below stays on the stack until the script passes for it (405.5). In combat a cast or an activation without `hold` runs on
   through the rest of combat to the postcombat main phase, also if more actions follow. A last `attack` or `block` does the same,
   but it stops when the attacker must divide its damage (two blockers, trample), or a creature that blocks two attackers, and no `assign` line follows: then nobody has dealt damage yet.
   For a counter, 0 and `absent` are the same. Zones: `battlefield`, `exile`, `A.hand`, `A.graveyard`, `A.library`, `absent` (a token that is gone).
   A cast or an activation without `payment` lines pays by itself, first with declared mana and then by tapping lands and other permanents
   of the player that make mana. It also sacrifices a permanent for its mana (an Eldrazi Scion).
   `payment activate $x; ... payment commit;` right after a cast only says which lands pay: after `commit` the spell goes on as if it had no `payment` lines, and it resolves by itself.
   `payment` lines directly after a `cast` without `hold` can also belong to its enters trigger: the spell has paid by itself before. A "may pay" or "unless you pay" without a `payment` line is paid if the player can.
   `payment auto` for a ward or an "unless" cost takes mana that a later spell of the script does not need, if there is such mana.
   `upcoming = [A, B]` in the state block names who takes the next turns, in this order. **Read it first:** with `[A, B]` A also takes the next turn, untaps and draws; with `[B, A]` B does. After the end of the list the normal order goes on from the active player of the state, so after A and `[A, B]` comes B once more. `choose for $card` can also answer a question of the rules, such as the discard in the cleanup step.
   Every `choose` line must answer a question that is really open: a line without a question makes the case fail, it is never skipped.
   `true` and `false` answer a "may". Numbers in a `choose` line start at 1 (only "enters with your choice of a ... counter" starts at 0) and follow the order of the offer: `choice 0 = 1` is the first mode or keyword. **For objects and cards the numbers follow the alphabet
   of the names**, of those that match the text: `$bear` comes before `$wurm`, also in a look at the top cards and in a search for "a card"; the order in the library has no effect. In a search for a kind of card basic lands can come before nonbasic ones. The offers of a land that asks for life are in the list at the end.
   A die roll, a coin flip or a random choice (`seed = N;`): nobody can derive the result from the seed. Take the row of the table that the case seems to be about. If only the row differs, give `ok`
   and say so: the lead decides. Check that the cases together show each row.
4. `./scn answer "Card Name"` says AGREES or DISAGREES, with names and no values.
5. `./scn review "Card Name"` now shows the writer's proof, the report of the tool, the AST and Cantrip scenarios. Check:
   - **AST:** does it say what the card says? Look at players, zones, numbers, durations, "may", "another".
   - **Each ability, keyword, mode and face:** does a fact of the script change if it does not work? For a card with two faces the tool
     cannot test this. You are the only control.
   - **What the tool does not ask for, or only in simple sentences:** a token that gets the Equipment ("then attach this to it"), "during your turn", "activate only once each turn",
     each condition ("if ..." of a trigger or a cost, "as long as ...") in one case where it is false, each half of a list such as "a Clue or Food", and an ability that the card prints for its
     token ("with flying"; not Food, Treasure, Clue or another token with a name in the rules). If no case would fail without it, the verdict is `problem`.
   - **Each `illegal` case:** is the last action refused by the printed limit and by nothing else? The card that grants the ability is still there, the cost can be paid, it is the right turn.
   - **Each step of an effect:** "and gains trample", "and draw a card", "under your control", "for each". Would a fact be wrong without this step? If not: `problem`.
   - **Whom an effect hits:** "your opponents can't", "each opponent loses", "each opponent's upkeep ... that player". If it could hit all players and no fact changed: `problem`. An effect whose text speaks only of "you" ("You have no maximum
     hand size", "Skip your draw step", "You may play an additional land"): name in the sentence that no case looks at the other player, and say `ok`.
   - **The history of the turn** ("if no creatures attacked this turn", "if a creature died this turn"): the AST must not count only the objects that are still on
     the battlefield. If it does, the verdict is `problem`.
   - **What is counted** ("for each Zombie you control", "X is the number of Loci"): does a fact change if a thing of another kind of the same player were counted too? If not: `problem`.
   - **"Second", "first time", "three or more":** does a fact show that nothing happens one event earlier? If not: `problem`.
   - **Other limits that no case shows** ("target *nonblack* creature", "you cast", "creature spell", "on **your** turn", "your end step", the end of a duration) are not required. Name them in the sentence of an `ok` verdict.
   - **Each `skipped by the writer` and `no answer` line:** is the reason true?
   - **Each changed fact:** does the rule in the reason support the new value?
   - **Cantrip**, if there is a scenario: does it say the same about the ability? It is another engine, not a rule. If it differs, read the rule and say who is right.
6. `./scn verdict "Card Name" ok "One full sentence: what the cases prove."` or
   `./scn verdict "Card Name" problem "What is wrong, with the rule number."`

A card with a disagreement always goes to the lead. If the error was yours, say so in the verdict with the rule. If you still
disagree, use `problem`: this is the most useful result that you can give.

## Example 1: Tibalt's Rager

"When this creature dies, it deals 1 damage to any target. / {1}{R}: This creature gets +2/+0 until end of turn." 1/2. The script: A pays {1}{R} for the
ability, attacks B, no block, damage; then B casts Lightning Bolt on the Rager, and A chooses B for the trigger. Facts asked: `$rager.zone`, `$bolt.zone`,
`$mountain.tapped`, `B.life`.

By hand: 1 + 2 = 3 power (611.2a), unblocked, so B has 17 (510.1b). The Bolt deals 3 to a creature with toughness 2, and it dies (704.5g). The trigger
deals 1 to B (603.6c), so B has 16. B's only mana is the Mountain, so it is tapped. The answer:

```text
legal;
$rager.zone = A.graveyard;
$bolt.zone = B.graveyard;
$mountain.tapped = true;
B.life = 16;
```

## Example 2: Sandblast

"Sandblast deals 5 damage to target attacking or blocking creature." Three scripts. In two, `$attacker` attacks and `$idle` stays home. In the first, B
casts Sandblast on `$attacker`, a 1/6: it has 5 damage and lives (120.3e). In the second, a 1/6 blocks and B casts it on that creature: the same. In the
third, B casts it on `$idle`. That creature does not attack or block,
so it is not a legal target (115.1a, 601.2c), and the whole answer is `illegal;`.

**Never use `rm`** or another way to delete files, and no `$(...)`, backticks or variables in a **shell** command that writes or moves files (a Python script that writes your answers is fine). A wrong answer file is overwritten, not deleted.

## How to write the values

- The end of the game: `result.A = win;`, `result.A = loss;`. `A.participation` is `playing`, `lost` or `conceded`.
- Lists have square brackets: `$x.colors = [red, green];` with bare words, `$x.card_types = ["Artifact", "Creature"];` with capitals and quotes,
  `$x.subtypes = ["Bird"];` with quotes.
- A name has quotes: `$x.name = "Hill Giant";`. Steps are bare words: `turn.step = upkeep;`, `draw`, `beginning_of_combat`, `declare_blockers`, `end`, `none` in a main phase. Phases: `turn.phase = beginning;`, `precombat_main`, `combat`, `postcombat_main`, `ending`.
- `mode_group 1 = [mode 2]` on a card without printed modes means its other way to be cast (an alternative cost, the second half of a split card, the adventure, "you may pay ... rather than"); `[mode 1]` is the normal way.
- `$created_ability_1` is the first unnamed ability that is on the stack **at that time**. An ability that has resolved does not count: a later trigger can be `_1` again. `$created_token_1` counts in the same way the tokens that exist at that time. The numbers are not always the order of creation: a new object can take the place of one that has left. With equal tokens or abilities it makes no difference; with different kinds you cannot tell which one is `_1`: if only this order differs, say so in the verdict and give `ok`.
- A `choose` that names the target of a trigger stops the automatic run: the trigger is on the stack, and the next two passes resolve it. A `choose` during
  the resolution does not need them.
- An `attack` that stands after passes that ended in an earlier step (upkeep, draw step) first moves the game on to the declare attackers step of that turn; triggers of the steps in between happen.
- An `attack` without `hold` runs on through the damage to the postcombat main phase, also if more actions follow.
- `battlefield.objects` and `A.library.objects` are lists of all objects there. For the battlefield the order does not matter. For `library.objects` and `stack.objects` (both from the bottom to the top) the **order is part of the fact**: derive it.
- A mana ability does not use the stack: `activate` of a land in combat changes nothing but the mana, and the script stays in the same step.
- Automatic payment also uses **convoke**: untapped creatures are tapped when the mana does not suffice, without a line in the script.
- Automatic payment takes declared colorless mana for a generic cost first. It may also use a mana ability that removes counters or sacrifices something.
- An answer with a number (`choice 0 = 1`) names an option of the engine: "you may put it on the bottom instead" has `1` = the bottom, `2` = the top; "you may reveal" has `1` = no, `2` = yes.
- **Cipher** and **conspire**: `choice 0 = 1` means yes (exile it encoded; cast the copy; pay the conspire cost with the two creatures after `sacrifice =`, which are only tapped, not sacrificed).
- `$created_token_1` in a fact is the first token that still exists **at the end**, also if the script used that name for a token that is gone by then.
- `ordered [1, 2]` for triggers: the last one in the list resolves first. The tool does not say which of two equal triggers has number 1. If the answer depends
  on it, say so in the verdict.
- A scry of 3 is answered card by card: first the cards that go to the bottom, then `[]`, then the kept cards from the top down. The last kept card has no line.
- `A.library.identity_epoch` starts at 0 and goes up by one for each shuffle of that library and for each time that cards are put into it in a chosen **or random** order ("put the rest on the bottom in a random order" is one more, a scry is one more also when every card stays on top, but the random order after **cascade** does not raise it): "shuffle and put that card on
  top" is 2. "Put it on top, then shuffle" is only the one shuffle: 1 (*Vortex Elemental*, *Void Stalker*). An `activate` or `cast` without `hold` has resolved before the next line begins.
- The rest into the graveyard: if exactly one card goes to the hand, the rest is answered card by card, without a line for the last card. (Cards that were **revealed** go there without a question: Satyr Wayfinder.) If two or more cards go to the
  hand, the rest is one line with `ordered [...]`. If the text gives no choice of order, there is no line for the rest.
- "Look at the top N cards, then put them back in any order": the first card named is the top card afterwards.
- `block` goes on to the declare blockers step by itself if the passes before it only resolved triggers or spells.
- "Time travel": each object with a time counter takes two answers, in the order of the script: change it or not, then add (`true`) or remove (`false`).
- "Activate only as a sorcery" needs no case of its own: `p2:limit:activate-only` as "not proved (not required)" is no reason for `problem`. Name it in the verdict.
- The facts have no word for a reveal or a look at a hand. That such a step is not shown is no reason for `problem`; name it in the verdict.
- `A.cards_drawn` counts only the current turn: after the turn has changed it starts again at 0.
- `A.mana[0].kind` is its color (`green`, `colorless`) and `A.mana[0].amount` its number: the first entry in the pool of A. **Each production has an entry of its own**, also for the same color: two abilities that add {C}
  give `A.mana[0].amount = 1` and `A.mana[1].amount = 1`; one "Add {C}{C}" gives one entry with 2 (only if the ability adds one kind of mana; mixed mana has one entry for each symbol). For an empty pool the value is `absent`, not 0.
- A player without a `life` line in the state block has 20 life.
- "As this land enters, you may pay 2 life": `choice 0 = 2` pays, `= 1` does not. "You may pay 2 life. When you do, ..." on resolution (Ambulatory Edifice) is the other way round: `choice 0 = 1` pays,
  and `payment cancel` right after a cast without `hold` declines the "you may pay" of its trigger. It does not take the cast back. The same holds after an activation without `hold`: its cost stays paid. In a cast with gift, `choice 0 = B` promises the gift to B and `choice 0 = false` promises none.
- "Any opponent may have it deal 4 damage to them": the empty answer `choice 0 = []` means **yes**; no is `cancel decision`.
- "Put two cards from your hand on top of your library in any order" with `ordered [$x, $y]`: the first one named is the top card (Brainstone).
- A card from outside the game: `choose ... component "Name"` names it, and `$materialized_component_1` is the first card that came into the game this way (`.zone = absent` if none did).
- A permanent that is no creature (a Vehicle without crew) has the power and toughness `absent`.
- "Put two cards from your hand on the bottom of your library" has a line with the two cards and then `ordered [$x, $y]`: the first one named is the lowest card.
- "Add two mana in any combination of colors" as `mode N`: 1 WW, 2 WU, 3 WB, 4 WR, 5 WG, 6 UU, 7 UB, 8 UR, 9 UG, 10 BB, 11 BR, 12 BG, 13 RR, 14 RG, 15 GG (Flamebraider).
  With fewer printed colors the order is the same: {U}, {B}, {R} gives 1 UU, 2 UB, 3 UR, 4 BB, 5 BR, 6 RR (Relic of Sauron).
  Three mana in any combination go on in the same way: 1 WWW, 2 WWU, 3 WWB, 4 WWR, 5 WWG, 6 WUU, 7 WUB, ... (Conversion Apparatus).
- **Madness**: `choice 0 = $card` casts the exiled card, `choice 0 = []` does not cast it and puts it into the graveyard. **Tribute**: `B choose ... choice 0 = 1` pays it, `= 0` does not. **Endure**: `true` is the counters, `false` the Spirit token. **Exert**: `[$card]` exerts, `[]` does not. **Explore**: `[$top]` puts the nonland card into the graveyard, `[]` leaves it on top.
- "Discard two cards unless you discard a creature card": `choice 0 = true` is the one creature card, `= false` the two cards.
- A limit that stands only in the reminder text of a keyword needs no case: "only during your upkeep and only once each turn" of forecast, "only as a sorcery" of equip or eternalize, the untap step after exert, "greater power or toughness" of evolve.
- `A cancel decision;` declines: no copy for "you may have this creature enter as a copy", no sacrifice for "you may sacrifice". `choice 0 = true` for "target opponent may draw a card" means that the player does it.
- `$created_token_2.zone = absent` means that there is no second token at the end. On a token with changeling the ability that another card gives it is `printed 1` (Abundant Countryside).
- "Your choice of flying, vigilance, deathtouch, or haste" as `choice 0 = N`: the printed order, first one is 1 (Argivian Avenger).
- In `A.mana`, mana with a spending limit is an entry of its own beside free mana of the same kind, the older one first (Shrine of the Forsaken Gods).
- A cast without a payment line pays by itself. If only one way to pay leaves the later actions legal, take that way (Pyramid of the Pantheon).
- The order inside `card_types`, `subtypes` and `colors` does not matter.
- `controlled_since = before_current_turn` means that the permanent has no summoning sickness, in the turn of the other player too: Daring Apprentice activates its `{T}` there.
- Equal triggers in `ordered [1, 2]`: the script does not say which number belongs to which object. Do not guess: write in your verdict that both ways are right.
- A search asks its player as soon as one card of the library fits, and a script that does not answer stops there with an error. So a case without a `choose` line for the search passes only if **no** card of the library fits: it proves each part of the text that one of these cards misses.
- The usual proof of the kind of a choice is a **refused** case that names an object that does not fit, beside a legal case with the same state. Some scripts use a number instead: because `choice 0 = 1` takes the first one in the alphabet of the names **with the dollar sign** (`$a_drake` before `$b_small`, whatever the cards are called), an unfit card proves a limit of a choice only when its name comes before the name of the chosen card; if none does, the limit has no proof. In a choice of several cards with a limit on their **total** mana value (*Smelting Vat*) the numbers start with the top card of the library, and a card over the limit has a number too. In a library search a number proves the kind of the card only for a card of the same group (basic land, other card): the sure proof is a case in which no card fits.
- "Its owner puts it on their choice of the top or bottom of their library": `choice 0 = true` is the top, `= false` the bottom.
- Two piles: the first line lists one pile. `false` takes the listed pile, `true` takes the other one. On some cards the answer is a number instead: `1` is the listed pile, `2` the other one.
- "The rest on the bottom in any order" is one line `ordered [...]`, or it is answered card by card, without a line for the last card. If exactly one card goes to the hand (Anticipate), the first card named is
  the lowest card of the library. In the general form (several cards, or a computed number) the first card named is the highest of them. A computed number ("the top X cards") is always the general form, also when
  only one card goes to the hand. So is every look that can end in more than one way: with "instead", with "you may reveal", or when no card goes to the hand. There one single card left for the bottom can have
  its own line. One single card put on the bottom "in a random order" still counts for `identity_epoch`.
- A "you may" on cards that were looked at asks nothing when no card fits; if the script answers such a question all the same, the answer changes nothing. A "you may search" asks yes or no (`choice 0 = true`), and
  when no card fits no card is asked for: only the shuffle follows.
- A `cast` or `activate` without `hold` passes and resolves by itself, with the triggers that it causes. A pass after it belongs to the next
  priority. A `cast` or `activate` without `hold` **in a combat step** runs on through the combat damage, also if more actions follow: play the
  damage before the next action. The same is true for a last `attack` or `block`; an `attack []` and an `assign combat_damage`
  run on to the postcombat main phase. An `attack` with `hold` stops in the declare attackers step.
- After a `block` without `hold` the next line decides. An activation, an instant or a pass is still in the declare blockers step, before the damage (`B block [$x -> $y]; A activate $y ability printed 1;`).
  An action of the main phase comes after the damage: `B block []; A play $swamp;` means that the land is played in the postcombat main phase. An `attack ... at B;` without `hold` always runs on to the postcombat main phase, also when an activation follows.
- `A play $land;` does not run on: a trigger of the land that enters waits on the stack for the next pair of passes (the Staffs of the Magus cycle).
- A spell that has not resolved at the end has `$x.zone = stack`. A script that ends in the upkeep of a player has not reached the draw step: an empty library does no harm there.
- "Add {C}{B}" gives two entries in the pool, in the printed order: `A.mana[0]` is the colorless one, `A.mana[1]` the black one. Mixed mana has one entry for **each** printed symbol, also when two are equal: "Add {C}{C}{R}" gives three entries with 1 each.
- `choose for $general choice 0 = []` after a commander has moved: it stays where it is, `= [$general]` moves it to the command zone.
- "Tap or untap" (Rejoinder and others) asks two questions with yes or no: first "tap?", and after a no "untap?".
- `payment activate_special $x` takes the mana ability that the last spell gave to the player (Channel: pay 1 life, add {C}).
- `activate $x ability printed 1` on a manifested card turns it face up. An activation in combat without `hold` runs on to the postcombat main phase.
- Another defending player without a `block` line blocks nothing.
- Learn asks first about the Lesson card outside the game, then about the discard. `true` and a `component "Name"` take the Lesson; `false`, `true` and a card of the hand discard that card.
- `$x.supertypes` is a list: `["Legendary"]`, `["Basic", "Snow"]`, `[]` for none. "Add three mana in any combination of colors", all of one color, is one entry with 3. But when the script chooses each mana with a line of its own (a triggered ability: four `choose` lines for four mana, *Realm-Scorcher Hellkite*), each choice is an entry with 1, also when the colors are the same.
- Surveil: `ordered [$x]`, or one `choose` line for each card, names the cards that go to the **graveyard**; the others stay on top. In the form with one line for each card a number stands for no object:
  `choice 0 = 2;` after `choice 0 = $second;` means that the other card stays on top.
- "Venture into the dungeon" with a new dungeon enters its first room: Tomb of Annihilation: each player loses 1 life; Lost Mine of Phandelver: scry 1; Dungeon of the Mad Mage: you gain 1 life; Undercity (the initiative): search for a basic land card.
- Riot and "you may": `choice 0 = 1` is the counter, `choice 0 = 0` is haste; for "you may draw a card" 1 is yes and 0 is no. `true` and `false` mean yes and no.
- A trigger caused by a mana ability: after an `activate` line without `hold` it has already resolved, like any other trigger. With `hold`, or when the mana pays for a spell with `hold`, it waits on the stack until the next two passes.
- On a double-faced card `ability printed N` counts the lines of the face that is up. Two keyword abilities with a cost on one line (two landcycling abilities) have a number each, not always in the printed order.
- `activate ... ability printed N` counts the lines of the whole card, as `./scn ask` numbers them. A line with only keywords counts (Reach is `printed 1`). A line that is only a reminder has no number (the first line of a
  Class, so `printed 2` is Level 2; `({T}: Add {R}.)` of a land). On a Room the numbers run on from the first half: 2 unlocks the first door, 4 the second one. "This land enters tapped. As it enters, choose a color." counts
  as two, so the abilities below it have a number one higher than in `ask`. An ability that an effect gives has a number too, after the printed ones: `printed 2` on a card that prints one ability, `printed 1` on a card
  that prints only keywords (deathtouch).
- An ability that a card has from other permanents ("has all activated abilities of ...") has a `printed` number that does not follow the printed lines: `printed 1` for the first source, `printed 3` for the second one. Take the ability of the source that lies on the battlefield, and answer from the printed texts whether the card has it.
- The Equip ability below a text that gives **two** quoted abilities (Diviner's Wand, Thornbite Staff) has a number one higher than in `ask` (`printed 4`). In `choose` for myriad `choice 0 = C;` means that the token is made and attacks C.
- An action that stands after a cast with `hold` or after a trigger (`attack`, `block`, a sorcery) first lets the stack resolve when the rules need an empty stack.
- `sacrifice = $x;` after `choosing` names the object for any cost, also for "Tap two untapped creatures you control" or "return a creature you control". Without this entry an optional cost (teamwork, for example) is not paid.
- A ruling can be older than the rules text. If the two differ, the rules text counts (example: 605.1a, an ability that draws a card is not a mana ability).
- `scn check` ran each case again with one mana less of each declared kind, and it refuses a case that still passes. So a mana cost that is paid with declared mana
  is proved, also if no fact shows the mana.
- Declared mana goes away at the end of the step (rule 500.5). If a script pays with declared mana in a later step, the action is refused.
- `component "NAME"` names a card from outside the game. If the same choice also allows a card in exile (Coax from the Blind Eternities), it can name that card too.
- Clash: `[$top]` puts the revealed card on the bottom, `[]` leaves it on top. The active player decides first (701.30c): in the turn of B the line of B comes first. Exploit: `[]` sacrifices nothing. Fabricate and endure: `true` puts the counters, `false` makes the token.
- "You may choose not to untap": `tap` keeps it tapped, `untap` untaps it. "Put up to X counters": the number is the count itself. A player who **chooses a number between 0 and N** answers with the place in the list: 1 is the number 0, 2 is the number 1 (*By Invitation Only*). **Not so for X** of a spell that is cast while something resolves (miracle): there `choice 0 = 2` means X = 2.
- *Camouflage*: one line for each creature of a pile, `[]` closes the pile. Blight as a cost and station name the creature after `sacrifice =`, and it is not sacrificed.
- A refusal can have another reason than the limit that it shall show: a target with protection from a color of the spell, with hexproof or with shroud. Then the verdict is `problem`.

## When you finish a task

Your message to the lead: how many cards agree at the first answer, each disagreement and each `problem` in one sentence with the rule, and what was not clear in the
output of the tool.
- `choice 0 = $card;`, the source itself, means yes for "you may" of modular, rebound and suspend. "Unless they sacrifice": `true` means that they do it.
- `variable x` in "pay {1} for each counter" is the number of counters. The order of the copies of storm follows from the payment lines.
- Rooms of Lost Mine of Phandelver: Cave Entrance (scry 1), then 0 Goblin Lair (a 1/1 red Goblin) or 1 Mine Tunnels (a Treasure). Goblin Lair: 0 Storeroom (a +1/+1 counter), 1 Dark Pool (each opponent loses 1, you gain 1). Mine Tunnels: 0 Dark Pool, 1 Fungi Cavern (-4/-0). All of them go to Temple of Dumathoin (draw a card).
- Rooms of Tomb of Annihilation: Trapped Entry (each player loses 1), then 0 Veils of Fear (each player loses 2 unless they discard a card) or 1 Oubliette (discard a card, sacrifice an artifact, a creature and a land). Veils of Fear goes to Sandfall Cell (each player loses 2 unless they sacrifice one of these). Both end in Cradle of the Death God (a 4/4 black God Horror token with deathtouch).
- A creature without `controlled_since` can attack. `payment commit` spends the mana that is named before it.
- The numbers of "enter as a copy of any creature" can follow the battlefield: the permanents of A first, then those of B. Declining has no number: it is `[]` or `cancel decision`.
- "Two different counters from among menace, deathtouch and lifelink" is one number for the pair: 0 deathtouch and lifelink, 1 menace and lifelink, 2 menace and deathtouch. "You may put it X instead" has two numbers in printed order: 1 the normal way, 2 the way after "you may".
- A color as a choice is a number: 1 white, 2 blue, 3 black, 4 red, 5 green. The permanents that are tapped as a cost stand after `sacrifice =`.
- An answer that names more cards or objects than a search or a choice on resolution allows ("up to X", "for each land destroyed this way") is `illegal;` if the answer is a list of variables (since kit K15),
  and an error of the script if it is a number. A missing case for this upper limit is no problem: name it in the sentence of an `ok` verdict. The kind of the card that a search or a choice may take ("basic land", "creature card", "with the same name") can be shown: if no case would fail without this word, the verdict is `problem`.
  The same holds for a count of "permanents" or "cards" in which every counted object is a creature, and for an additional cost that is only shown with a mana cost of {0}.
  "Perpetually" can be shown too: a fact in a later turn or in another zone. If no case has one, the verdict is `problem`. "That many plus one" needs a number of 2 or more.
- "Partner with NAME" is a real ability (702.124j) and needs a fact. Plain "Partner" is a deck rule.
- A trigger that an `attack` with `hold`, a `block` that is not the last line, or a step causes waits on the stack. Its `choose` line only sets the target or the
  answer; the two passes after it resolve it. After an `attack` without `hold` a trigger that needs no choice resolves by itself, and the script
  goes on in the postcombat main phase: passes that follow lead to the end of the turn and further. If a `choose` line follows, the game waits there.
  A trigger that a cast without `hold` causes resolves with that cast.
- A `cast` without `hold` whose cast trigger asks for a choice stops there. The passes after that `choose` resolve what still waits on the stack (the trigger or the spell); they do not
  leave the step.
- `choice 0 = division [$a: 1, $b: 1];` divides counters or damage: one for `$a`, one for `$b`.
- "Pay any amount of {E}", "pay any amount of life", "remove up to N counters": the number is a place in the list of amounts, which starts with zero: `choice 0 = 1` is none, `choice 0 = 3` is two. Only an amount of life without a list (*Necrodominance*, *Phyrexian Processor*) is the number itself: `choice 0 = 4` pays 4 life.
- Lifelink counts for all damage of its source, also for damage by a triggered or activated ability (702.15b).
- `mode_group 1 = [mode 701600]` casts the spell for the first cost that **another permanent** offers ("you may pay {0} rather than pay the mana cost for a spell you cast ..."), `[mode 701591]` pays the mana cost.
- `choose ... = B` right after a cast names the opponent who then chooses.
- `for the lead` in `scn status` means that a fact was removed or changed after a run. Give your verdict as for every other card; the lead checks the reason. The tool does not name the removed facts, and you need not look for them.
- A card with morph or disguise in the hand: `activate $x ability printed N` with the number of the morph paragraph casts it face down for {3}, and the same line once more, on the battlefield, turns it face up for its morph cost.
- "You may cast this spell as though it had flash if you pay {2} more": a cast at such a time pays the {2} by itself, without a line of its own.
- `ordered [1, 2]` for two **different** triggers of one card: in the cases read so far, number 1 was the one printed first. For triggers of different objects the order is not known: see above.
- The name of a token ends in " Token" (111.4). A shuffle is seen in `X.library.identity_epoch`.
- The engine reports some refusals by timing or use limit as `cannot pay`. The line in `proof.jsonl` says so: check that the cost could be paid, and
  judge the case by its rule.
- **Discover** puts the rest on the bottom at random, like cascade: `identity_epoch` does not go up.
- *Tomorrow, Azami's Familiar*: the first card named for the bottom ends up higher.
