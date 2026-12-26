# Brief for a scenario writer

You write scenarios for 12 Magic cards. A scenario is a script (`.mtg`) and the expected facts (`.check`). It proves
that the engine plays the printed card correctly. The lead gives you your
task directory.

## Rules that you must not break

1. **The expected facts come from the printed text and the Comprehensive Rules. Never change a fact to agree with the
   engine.** If the engine differs and you are still sure, park the case. A parked fault is a good result.
2. Write the `.check` before the first run. The first run fixes it. Later changes are logged and read.
3. Use only the `scn` file of your task directory. Do not call the adapter or other scripts. Do not decode `sealed`
   values in `runs.jsonl`, and do not edit that file: the tool finds an edit.
4. Write only in your task directory: `cases/` and `proof.jsonl`. No Cargo, no builds, no Git, no subagents.
   Do not read engine source, other task directories, or other checkouts.
5. Do not repair the engine, the grammar or the kit.

## Work on one card

Go through the cards in the order of `./scn status`. Finish one card before you start the next.

1. `./scn show "Card Name"` prints the text, the rulings, the AST, the points to prove, a file header to copy, and
   a verified case of a similar card.
2. Compare the AST with the printed text. Look for a wrong player, zone, number, duration or "another", and for a
   missing "you may". If it is wrong, write the case that shows it, run it, and park it with `--kind grammar`.
3. Plan **one legal case that uses every `must` point**. Write a second case (`<name>-WHAT.mtg`) only if one case
   cannot do it.
   - Each printed ability, keyword, mode and face must change a fact in the `.check`. A flying creature must attack
     past a ground blocker, or be blocked by it in an illegal case. Vigilance needs `$x.tapped = false` after an attack.
   - Each printed number must be visible: give a creature enough toughness to live, and check `damage`. For a number to
     compare ("mana value 4 or less"), show that 5 does not work: usually an illegal case.
     An exact number ("mana value 1", "mana value X") needs both sides: one too few **and** one too many are refused.
   - A mana source must produce **each** of its colors once: two copies of the land, or one land that pays for a second spell on the next turn.
     Pay each time for a spell that needs this color. Two copies of a **legendary** card do not work: one goes away (704.5j), and the script stops with
     `decision_pending`. Use one copy on two turns, or another card for the second part.
   - "Partner with NAME" is a real ability (702.124j). Put NAME in the library, accept the search, and check that the card is in the hand.
     If the kit does not have NAME, put any card in the library and check the shuffle: `A.library.identity_epoch = 1`.
     Plain "Partner" and "can be your commander" are rules for building a deck: skip them.
   - "Your choice of a reach counter, a vigilance counter, or a trample counter", "a counter from among flying, first strike, lifelink, or vigilance": one short case for each kind, with the counter as a fact (`$x.counter["reach"] = 1;`) and the others `absent`.
   - "The **next** creature spell you cast", "when you next cast": cast two of them in one case. The second one gets nothing.
   - "Where X is the number of planeswalkers (Wizards, artifacts) you control": A also controls a permanent of another kind, else a count of all permanents gives the same number.
   - "The number of colors among permanents you control" (vivid): two permanents of the **same** color and a colorless one. With one permanent for each color a count of the permanents gives the same number.
   - Ward {N}: a case in which the opponent pays exactly {N} with named lands and the spell resolves, and one in which the opponent declines and it is countered. A decline alone does not show the number. "Activate only once":
     a second activation that is refused although it can be paid. A printed shuffle: `X.library.identity_epoch`.
   - "Each combat", "each end step", "each upkeep": show it on the turn of the other player too.
   - A copy that keeps an ability, a token with a keyword or without a color, a restriction with two halves ("only to cast ... or activate
     ..."): each part needs its own fact.
   - For "other", "another", "you control" and "if", put one more object in the game that must **not** be affected,
     and check it.
   - "Create a token, then attach this to it" (job select, For Mirrodin!, living weapon): show the token's changed power or type **before**
     the Equipment moves, in a second case if the first one moves it. Facts from after the move do not show that it was attached.
   - "Each player who controls ..." and "each player ... for each ...": a case in which the opponent qualifies and you do not. "Players can't ...": both
     players try it, and it is allowed when the condition of the ability ("during combat") is false.
   - "Each creature card in your graveyard has unearth" and the like: the refused card must have the ability if the limit were wrong. Take a card without an
     ability of its own, or find the number of the granted ability first (`ability printed 2` on a card with one ability).
   - "When this creature or **another** creature dies": the other one dies while the source stays. For the source itself use a second copy in the same case. The second copy has the ability
     too: let it be the object that leaves or enters, or answer the order of the two triggers. "..., put a counter on this creature": state `stack.objects = [];` after exactly one
     trigger has resolved, because the dead copy cannot show its own counter.
   - "Triggers only once each turn" hides the other limits: let the objects that do not count (a creature of B, a card of another type) come in a case
     without an object that counts, and state that nothing happened.
   - "During your turn" and other times: show also that it is off on another turn. "Activate only once each turn": show that the second activation is
     refused although the player can pay for it, and name rule 602.5b in the proof. If the first activation transforms or sacrifices the card, activate the
     second time in response (`A activate $card ability printed N hold choosing { ... };` keeps the first one on the stack).
   - **Every condition must be false one time**, and the card must then not have the effect: an "if" that a trigger or a cost depends on ("if a creature
     died this turn", "if you cast it"), "as long as ..." ("as long as this creature is equipped", "as long as you control a Dragon"), "N or more ..."
     at a level. This was the most frequent error of the third wave: 24 of 480 cards had a condition that was true in every case. `scn check`
     finds most of them now. A list in one ability ("a Clue or Food", "attacking or blocking"): use each half.
   - A created token with an ability ("a 1/1 white Spirit creature token with flying"): show the ability, for example with a block that is refused.
     A Food, Treasure, Clue or another token with a name in the rules needs only its subtype. A legendary token needs `$created_token_1.supertypes = ["Legendary"];`
     and its name.
   - "Partner with NAME": the other card is often not in the kit. Then show the search with `A.library.identity_epoch = 1;` (one shuffle).
     `scn check` does not see all of the points from "Create a token" to here. It does ask for these (`./scn show` lists them as `must`):

     | Name | What has to be in a case |
     |---|---|
     | `turn` | the other player's turn, without the effect |
     | `trigger-if`, `effect-if` (also "you may pay. **When you do**"), `activate-limit`, `unless` | the condition is false one time and true one time: paid and declined |
     | `or-first`, `or-second`, `or-third` | each part of "A or B" or "A, B, or C" by itself: one use in which only the first fits, one in which only the second fits. Several copies of the card in one case do this; a card with only one use needs two cases. "The target of a spell **or ability**": a spell, and an activated ability of a permanent (Seal of Fire, Prodigal Sorcerer). "Whenever you cast or copy": both. A list of four ("target artifact, creature, enchantment, or land") needs each kind, also if `./scn show` does not ask for it |
     | `or2-first`, `or2-second` | the same for a second "or" in the same ability |
     | not in `./scn show`: "if you control X **and** Y" | true with both, false with only X, and false with only Y: three cases |
     | `scope-kind`, `scope-with`, `spell-kind` | a creature or spell **outside** the group: no pump, full price. "Untapped **Dragons** you control have hexproof": your untapped creature that is no Dragon is a legal target |
     | `event-kind` ("Whenever you cast a **historic** spell", "whenever another **Spirit** you control enters", landfall) | the same event with a spell or an object of another kind: a creature enters under a landfall card, a noncreature spell under "a creature spell", a Clue token under "a **creature** token leaves", a creature that is not legendary under "a **legendary** creature", a card that is no artifact under "whenever you discard one or more **artifact** cards", a sacrificed land under "whenever you sacrifice an **artifact**", a nontoken permanent under "a **token** you control enters". Nothing triggers |
     | `event-with` ("a creature **with power 2 or less** enters", "you cast a spell **with {X} in its mana cost**", "a spell **that targets this creature**") | the same event with an object outside the limit: a creature with power 3, a spell without {X}. Nothing triggers |
     | `event-zone` ("whenever a card leaves **your graveyard**") | the same event with the graveyard of the opponent, and nothing triggers |
     | `event-player`, `event-attacker` ("a Cat **you control** enters", "a creature **an opponent controls** dies", "a creature **you control** attacks") | the same event with a permanent of the **other** player, while the card is on the battlefield: nothing triggers. The attack of the other player needs a case in that player's turn |
     | all `event-...` and `nontoken` | put the event that does not count into a case where the ability also triggers, else the case passes without the text (`C1-blank`). If the ability triggers only once each turn, do it in **another turn** than the right event, or both texts end in the same state |
     | `scope-player` ("your opponents can't", "each opponent loses") | the player of the card is **not** hit: this player casts on the same turn, or keeps the life total |
     | `leaves` ("Whenever ... **leaves the battlefield**") | an object that goes to exile or to a hand (Swords to Plowshares, Unsummon), not only one that dies |
     | `alone` ("attacks **alone**") | two creatures attack (or block), and nothing happens |
     | `count-owner` ("X is the number of Dragons **you control**", "for each Elf **you control**") | the opponent has such an object too when the number is counted, and it does not count. The **kind** also: you control an object of another kind (a Bear beside the Dragons, a Forest beside the Loci), and it does not count |
     | not in `./scn show`: "the number of green **permanents** you control", "for each **card** in" | one counted object that is no creature, for example an enchantment of the color |
     | not in `./scn show`: "**in addition to** paying their other costs", "as an additional cost" | the spell has a mana cost above {0}, and both costs are paid: `A.mana[0].amount = absent;` and the life |
     | not in `./scn show`: "creatures **attacking you**" | your own creature attacks the opponent and stays without the effect, in a script that also shows the effect |
     | not in `./scn show`: "your **devotion to black**" | you control a permanent of another color too, at the number where one more symbol would change the result |
     | not in `./scn show`: encore, "attacks that opponent this turn if able" | an attack without the token (`A attack [] at B hold;`) is refused, with a legal partner in which the token attacks |
     | not in `./scn show`: "each opponent **sacrifices a creature**", "you may sacrifice a creature" on resolution | a refused case that names a permanent of another kind (`choice 0 = [$land];`), with the legal choice in the same state as its partner |
     | `your-next` ("at the beginning of **your** next upkeep") | the upkeep of the other player passes first and nothing happens there: stop in that turn after its upkeep, or change something (a land leaves) so that the later result differs |
     | `effect-if` ("You may pay {W}. **If you do**, create a token") | the player declines, and the end shows it: there is no token, the card is still in the graveyard. A token that appears after the last fact proves nothing |
     | the same after a cost ("{1}{R}: **If this creature is a Scout**, it becomes ...") | the ability is activated when the condition is false, for **each** of the abilities that has one; nothing changes |
     | `once` ("this ability triggers only once each turn") | the event happens **twice** in one turn, and the facts show one result |
     | "Whenever you draw your **second** card each turn" | show the state after the first card too: draw one, attack (the damage shows the old power), then draw the second one after combat |
     | `toughness`, `x-power`, `x-toughness` ("gets +2/**+2**", "gets **+X**/**+X**") | state `power` **and** `toughness` of the creature while the bonus lasts, with an X that is not 0 |
     | `other` ("up to one **other** target creature", "**other** creatures you control") | a case that names the card itself as the target is refused; or a fact shows that the card itself did not get the effect |
     | "Whenever **one or more** cards leave / creatures die / Heroes deal damage" | two or more of them at the same time (one spell, one combat damage step), and the trigger works exactly once. For a named kind also one object of another kind alone: nothing happens |
     | "greater **power or toughness**" (evolve) | one creature with only the greater power, one with only the greater toughness, one with neither |
     | `nontoken` ("Whenever a **nontoken** creature you control dies", "for each **nontoken** creature") | the same event with a token, or a token in the counted group (Raise the Alarm makes two). Nothing happens for it |
     | `token-scope` ("Creature **tokens** you control have flying") | a nontoken creature of the same player that does **not** get it, with a fact that would differ (for evolve: a nontoken creature smaller than the entering one) |
     | a relation between targets ("from a **single graveyard**", "target player ... target cards from **their** graveyard", "controlled by the same player") | a refused choice that mixes the two players, with a legal partner that has the same number of targets |
     | "spells you cast **from your hand** have cascade" | the first cascade casts a card that would have cascade too if the zone did not matter, and the next card stays in the library |
     | "Spells **your opponents** cast that target this creature cost {1} more" | the controller targets the creature with a spell of its own at the normal cost, in a case where the opponent pays more |
     | "The same is true for flying, haste, hexproof, menace ..." | **every** keyword of the list: one case takes many at once (*Zetalpa, Primal Dawn* gives flying, double strike, trample, vigilance and indestructible; with *Raging Goblin*, *Hullcarver* and *Insatiable Harpy* also haste, deathtouch and lifelink), hexproof, menace, skulk and reach take a pair each |
     | "choose a **nonland** card name" | the name of a land card (`"Forest"`) is refused, with a legal partner that names a nonland card |
     | `cond-kind` ("if you control another **Knight**", "unless you control two or more **basic** lands") | A controls a permanent of another kind when the condition must be false: a Grizzly Bears beside the first Knight, a nonbasic land for the second one |
     | `own-choice` ("return **a creature you control** to its owner's hand", no target) | nothing may be chosen: A controls nothing of the kind and B does, or the creature dies in response to its own trigger (cast it with `hold`, both pass, Murder with `hold`, both pass, both pass). No `choose` line, and the permanent of B stays. Let a second copy do its work afterwards, else `C1-blank` refuses the case |
     | `step-later` (any later sentence: "It can't be regenerated.", "You have no maximum hand size.") | a fact that is wrong without this one sentence. For the hand size the script must go on past the cleanup step into the next turn, with a fact from there (`turn.number`) |
     | "the rest on the **bottom**" (`C7-bottom`) | a card with a name of its own lies below the ones that were looked at; the player draws afterwards (Reach Through Mists, or the next draw step), and this card is in the hand |
     | "Add **{C}**", "Add {B}**{R}**" | the kind of **each** printed mana. Colorless: activate the ability directly and state `A.mana[0].kind = colorless;` (a generic cost can be paid with any color). Two colors: pay a cost that needs both |
     | "**All** creatures get", "**each** creature has" | the same effect on a creature of the **other** player |
     | "damage dealt **to** attacking creatures **you control**", "a counter **on each** Plant **you control**", "untap all creatures you control" | the same group of the other player (their attacking creature on their turn, their Plant) stays without the effect |
     | "create a 1/1 **colorless Thopter artifact** creature token" (`C9-token`) | `.colors` (`[]` for colorless), `.subtypes`, and `.card_types` when the text prints more than "creature" |
     | "**tapped** and attacking" (`C8-tapped`) | a case that stops while the attack is going on, with `$created_token_1.tapped = true;` |
     | `token-ability` | the token uses the ability |
     | `token-first`, `token-second` | "with flying **and** haste": the token shows each of the two |
     | `step-...` | each step of an effect: the second keyword ("and gains trample"), "and draw a card", a later sentence, each entry of a list. A fact must be wrong without it |
     | `cost-tap` (`{T}` in the cost) | `$card.tapped = true;`, before the next untap step of its player. If the main case goes on to a later turn, add a short case that ends in the same turn |
     | `later` ("return it **at the beginning of the next end step**", "at the next upkeep") | a second case that stops before that time: nothing has happened yet. If that is `C1-blank`, let the main case do something in between that is possible only before that time: a creature that will be destroyed attacks first |
     | `for-each`, `x-one` | two or more of the counted objects. With one object a fixed number passes too |
     | `targets` | the full printed number of targets, and for "up to N" a refused case with N + 1 |
   - Yes or no as a number in `choice`: 2 is yes and 1 is no (pay life for a shock land, reveal a card; tribute is the exception, 1 is yes and 0 is no). Kicker is `choice 0 = true` or `false`. Some kicker cards answer "modal cast requires exactly one mode group per decision": then write `mode_group 1 = [mode 2]` (kicked) or `[mode 1]` (not kicked). A kicker spell on which you choose several modes takes no kicker line: the modes alone decide it. Teamwork takes one `sacrifice = $x;` line per tapped creature. If the cast then stops with "chosen object cannot pay the additional cost", add `choice 0 = true` before it. Gift ("you may promise an opponent a gift") is `choice 0 = B` (promised to B) or `choice 0 = false`. The back face
     of a two-faced card is cast with `A cast $x face back;`. In a `.check`, a card type or subtype is a quoted string with a capital (`["Rabbit"]`, `["Artifact", "Creature"]`), a color is a bare
     word (`[white]`). A reflexive trigger or several cards into a graveyard can need their own `choose` line.
   - Each `run` takes seconds. A command that takes longer than a minute hangs: most often a `cat > FILE` without `<<'EOF'`, which waits for input forever.
     Do not wait for it with `sleep`; stop it and write the file again.
   **What readers send back most often** (wave 13: nearly each card that came back had one of these gaps). Look at this list before you write the proof line:

   1. The **kind** of a card or permanent that a search, a choice or a sacrifice on resolution may take ("basic land", "creature card", "nonland", "with the same name"). For a **search of a library**: a short
      case with a library in which **no** card fits, and each wrong card misses one part of the text. There is no `choose` line for the search, and `A.library.identity_epoch = 1;` shows the shuffle. For a
      **choice** among permanents, cards in a hand or cards that were looked at: a refused case that names an object that does not fit (`choice 0 = $land;`, or `[$land]` for a list), and the legal choice in
      the same state as its partner. `scn run` must say `refused: object-group answer is outside the pending choice` or `chosen target is not eligible`. **Name the object, never a number,** when the language allows
      it: the numbers can change with the complete pack or with a new engine, and nine cases of older waves failed for this reason. Only if the named answer is an error of the script, use the older form: the wrong
      object has the first variable name in the alphabet (`$a0`), and the answer is `choice 0 = 1;`. Numbers stay right for modes, amounts, colors and keywords.
   2. The same for a **cost** ("sacrifice another creature"): one refused case with an object of another kind, one with `$card` itself.
   3. A **count** of permanents, cards or devotion needs a counted object that is no creature; "instant or sorcery" needs one of each. A count of one kind needs objects outside each word
      of the text, in a case that is one too few without them.
   4. "**All** cards with", "each creature with": two objects that fit.
   5. An **amount** that is equal to a mana value, a power, a toughness, the life gained or the number of something: two cases with different amounts, and the three numbers of the object differ.
      If the amount is the same in all cases, a fixed number passes. "Mana spent" needs a spell whose mana spent is not its mana value (flashback of *Geistflame*, {3}{R} for mana value 1).
      "The greatest" needs a second object above 0, else a total gives the same number.
   6. "**If you do**": the player declines, and a fact shows that the second part did not come.
   7. A **condition** is false one time, and nothing else stops the effect in this case.
   8. "Once each turn" with a kind ("one artifact spell from your graveyard"): the card of the wrong kind is tried **first**. After the first use each card is refused.
   9. "**Perpetually**": one case shows that the change is still there later (`turn.number = 3;` in the next turn, or the card in another zone). Without this fact "until end of turn" would pass too.
   10. "**That many plus one**", "twice that many": the number that is changed is 2 or more, because 1 plus 1 and 2 times 1 are the same.
   11. An additional limit of an **owner** in a condition ("while you control another creature with ..."): the opponent has the only one that fits, and nothing happens.
   12. "**Equal to the number of**", "X is the number of": two cases with different numbers, or one number that differs from every number printed on the card. One case with 2 also passes with a fixed 2.
   13. **Hexproof** needs a case in which the controller targets it with an own spell. Without it shroud would pass too.
   14. A **condition on the state of an object** ("attacking Ninjas", "tapped creatures", "each player being attacked"): one object of the same kind that is **not** in this state, in the same case if possible (a Ninja that blocks, an opponent who is not attacked).
   15. "Choose a creature card in your hand", "exile a random creature card from the library": a card of another kind is there at the moment of the choice, also after the draws of the script. For a choice from the hand write a refused case that names it.
   16. "Exile it, then copy it", "conjure ... then": a fact for each step. State the zone of the exiled card, not only the copy.
   17. "**Expend 4**" and other thresholds that are counted during a turn: one case stops one below the number (three mana spent, and nothing happens). `scn check` does not report this one.
   18. "**You may ... If you do**, ... for each card you've discarded this turn": a case in which the player declines although the number is not zero, and one with a card that was discarded in an earlier turn.

4. Find other cards with `./scn helper WORD...` (name, type, text word, `2/2`, `{R}`). Only the wave's cards and these helpers exist.
   Find syntax with `./scn like WORD...`: it prints verified scripts, for example `like flashback`, `like split mode`,
   `like adventure`, `like divisions`. They are old: they use names and `compliance = 3`. You use Oracle IDs and 5.
   Find rules with `./scn rule 702.9` or `./scn rule words`.
5. Write the `.mtg` and the `.check`. Then `./scn run "Card Name"`. For an illegal case it prints `PASS   refused: ...` with the reason of the engine: read it. (Kit K14 prints
   only `PASS`: there `./scn trace CASE` names the reason.)
   `not_in_hand`, `cannot_pay` or an earlier action than the last one means that the case is refused for the wrong reason.

   | Answer | What you do |
   |---|---|
   | `PASS` on both boundaries | go to 6 |
   | code 2, setup or syntax error | repair the script. If the script language cannot say it, park with `--kind harness` |
   | `REFUSED` and `stops at action N` | first look for your own error in the list below. If the rules allow the action, park |
   | `DIFFERS in $x.power` | the value is hidden. Read the rule and the script again. `./scn trace CASE` shows the game after each action, without the values of your facts |

   If **your** fact was wrong by the rules: correct it and run with `--why "RULE-NUMBER reason"`. If your fact was
   right: park.
6. Add one line for the card to `proof.jsonl` (see the examples). Then `./scn check "Card Name"` (without a name: every card of the task that has cases; if an older kit prints only its help text, check one card each time). It takes parts of the
   card's text away and runs your cases again. Repair each finding. If a part really cannot be shown, add
   `"skip": {"p1:limit:other": "reason of five words or more"}`; the reader must agree. Do not skip to save time. The key is
   the name that `scn show` lists: a static paragraph is `p2`, only triggers, activations and spells have `:effect`.
   **Renamed points:** a skip that was written with an older kit can have a name that is gone now (`trigger-kind`, `trigger-owner`, `or-ability`, `tap-cost`). `scn check` reads it as the new name
   (`event-kind`, `event-player` or `event-attacker`, `or-second`, `cost-tap`), so change nothing.
   The other half, `or-first` (the spell), is a point of its own. If `./scn show` lists no such point for the card ("attacks **while** you control ..."), delete the skip.
7. After `CHECK PASSED`, do not touch the card again.

**Before you park**, search this brief for the words of the card ("any number of times", "you may pay", the name of the keyword): most cards that seemed to be engine faults only missed an answer form, such as named
`payment` lines. A fault is certain if `./scn trace CASE` prints `ENGINE FAULT`, or if the trigger is missing from `stack.objects` after a cast with `hold`.

**Park:** `./scn park CASE --kind engine --rule 603.6c --note "What must happen by this rule, and what happens."`

A case that stops with a script error cannot be parked. If the fault leaves an answer without its question (a trigger that never comes, then `A payment auto;` fails with
"payment action has no pending payment"), take this line out, park the case, and name the missing line in the note.
Kinds: `grammar` (the AST is wrong), `lowering` (a wrong or missing program for a right AST), `engine` (wrong
play), `harness` (the script language cannot say it, or `scn check` has a finding that no script can repair), `unsure` (you do not know which).
Do not spend more than 15 minutes on one fault. Do not write a detour that hides it.

## Facts about case scripts

- A set case **must not contain `checkpoint;`**. The tool adds a final checkpoint and a replay.
- `A cast ...` and `A activate ...` without `hold` pass and resolve by themselves. Do not write the two passes after
  them. With `hold`, the player who cast or activated passes first (rule 117.3c), also on the turn of the other player. `hold` comes before `choosing`:
  `A cast $card hold choosing { mode_group 1 = [mode 2]; target_group 1 = [$x]; };`. The other order is refused with "expected an identifier".
- A trigger resolves only after both players pass: `A pass priority; B pass priority;`.
- A cast or activation pays by itself, unless the next statement is a `payment` action. This also taps lands and other mana
  sources: to prove a mana ability, let the source pay for a spell, and write no `activate` line for it.
  A source of several colors: one copy for each color and one cheap spell of each color, also **without any `activate` line** (`C3-action` calls such lines unused), and each copy
  is tapped at the end. To pay by hand, name each source and commit:
  `A payment activate $forest; A payment activate $wastes; A payment commit;`. The tool refuses `payment auto` after a named source. Automatic
  payment can tap any land that gives the right mana, and it also sacrifices a permanent for mana ("{1}, Sacrifice this creature: Add {G}{W}{U}") if
  nothing else can pay. If it matters which land is tapped, pay by hand.
- Declare **exactly** the mana that a player spends, else a wrong cost can hide (`C6-spare`): `mana A = { red: 1, colorless: 2 };`. Without a line, mana is free and the
  tool refuses the case. Write `mana A = {};` for none, and a line for **each** player. **Declared mana goes away at the end of the step** (rule 500.5). A player who pays after an
  `attack`, a `block` or a pass to another step pays with untapped lands (`mana A = {};` and the lands on the battlefield).
- Card in a hand: `{ owner = B; zone = hand; }`. Cards in an ordered zone:
  `zone A.library bottom_to_top { card oracle "ID" as $second; card oracle "ID" as $top; }`. Put cards in the library if somebody draws.
- A creature that attacks or uses `{T}` needs `controlled_since = before_current_turn;`.
- One target: `targeting $x`. Modes, more targets, X and costs: `choosing { mode_group 1 = [mode 2]; target_group 1 = [$x];
  variable x = 3; discard = $y; sacrifice = $z; exile = $w; choice 0 = true; }`. With `variable x`, an `activate` line takes the target only as `target_group 1`,
  not with `targeting`. The halves of a split card, an adventure and
  an alternative cost are modes of `mode_group 1`. A split card needs the mode at every cast, also if only one half can be cast.
- A choice on resolution, or the target of a trigger: `A choose for $source choice 0 = $x;`. Other forms: `true`, `false`, `B`,
  `3`, `[$x, $y]`, `[]`. Two triggers of one player at the same time:
  `A choose for $source choice 0 = ordered [1, 2];` (the last one resolves first). Two creatures that each trigger on the same damage are such a case, and also the two draws of a *Divination* with "whenever you draw a card". If two triggers of a script show
  **no** effect at all, the script ended before this line (after an `attack` or `block`: `hold`, all pass lines, then the order). It looks like an engine fault, but it is none: `./scn run` names the open question.
  If a **wrong** text would leave a question open after your last action (two triggers instead of one, a target that nobody should be asked for),
  add `A pass priority; B pass priority;` as the last actions: then the wrong text stops with an error, and the case proves the word.
- "Return another creature you control" on resolution: a wrong object gives a setup error, not `illegal;`. Let the ability resolve while only the wrong objects are there: nobody is asked, and they stay.
- Combat: `A attack [$x] at B hold;`, passes, `B block [$b -> $x];` or `B block [];`. A last `attack` or `block` without more passes
  runs on to the end of combat. If any action follows, write every pass through the rest of combat too, and count the pairs with `./scn trace CASE`.
  A `cast` or `activate` without `hold` during combat runs on to the postcombat main phase, also if more actions follow. It stops when the spell asks for a
  choice on resolution. With a `block` after it, it needs `hold`.
- **Menace** needs a case with one blocker (refused) and a legal partner in which TWO creatures block it.
- An attacker with trample, or one with two blockers: `A assign combat_damage from $x = [$blocker: 2, B: 6];` at the damage step. It may also follow the `block` line at once, without the
  passes: so the legal partner with two blockers of a menace creature stays short.
- Scry 1 and surveil 1: `choice 0 = $top;` moves the card, `= [];` keeps it. (The trigger of *Clockwork Droid* takes `= ordered [$top];`.)
  If `= [];` gives `illegal_object_decision` (*Umbral Collar Zealot*, an activated ability with a sacrifice as its cost), the number `= 2;` keeps the card and
  `= 1;` moves it. A surveil 2 of this kind (*Kishla Village*) takes one line per card: `= $second;` for the card that goes, `= 2;` for the card that stays.
  A search for "up to X" cards takes the list; one card too many, a card of the wrong kind and two cards of one name are refused with `illegal;` (kit B30: *Three Dreams*, *Gifts Ungiven*), so **each of these limits needs its case**.
- Scry and surveil: `= ordered [$x]` lists the cards that go to the bottom (or to the graveyard); `= []` keeps all on top. A scry of 3 refuses this
  form. Answer it card by card: one line for each card that goes to the bottom, then `= [];`, then one line for each kept card from the top down (the
  last kept card needs no line).
  If a scry of 2 refuses `ordered` (activated abilities: *Arwen Undómiel*, the Omens): one line per card, `= $x;` for the card that goes to the bottom, then `= [];` if the run still waits.
  If a scry or surveil of 3 refuses this too (*Grim Flayer*, *Cryptic Annelid*, *Battle of Frost and Fire*: `requires an object-list value`): `= ordered [$x];` with the cards that leave the top, then one line for each kept card but the last.
- The number of a scry or surveil is a number like any other, and a case must prove it. If the script moves only the top card, "scry 2" and "scry 1" give the
  same facts. For "scry 2" and "surveil 2" move the **second** card and keep the top card (`= ordered [$second];`); for 3 move the third card too.
- Proliferate asks also when nothing has a counter: `A choose for $card choice 0 = [];`. A legal partner case needs this line too.
  If a surveil of 3 refuses this too (*Grim Flayer*): `= ordered [$x];` with the cards for the graveyard, then one line for each kept card.
- Surveil 2 with **both** cards into the graveyard: one line `= ordered [$first, $second];`. If it is refused, one `choose` line for each card and no closing line.
- Scry 3 with cards for the top and the bottom: `= ordered [$c];` (the bottom), then `= ordered [$b, $a];` (the top).
- Surveil 1 or scry 1 of an **activated** ability can refuse both forms ("object choice requires an object or one-based candidate ordinal", `illegal_object_decision`). Then `choice 0 = $top;` puts the card
  into the graveyard (or on the bottom) and `choice 0 = 2;` keeps it on top.
- Turning a card face up does not tap lands by itself (`cannot_pay`): use the mana of the state, or activate the lands first.
- A search of "partner with": `choice 0 = A;` names the player, `choice 0 = true;` accepts, and `choice 0 = $partner;` takes the card. If the partner is a card
  of the wave, put it into the library and show it in the hand. `./scn show` and
  `./scn helper` list only this task and the helper cards: search the name in `cards.jsonl` and `helpers.jsonl` of the kit folder (`cat ./scn` prints its path).
- A commander is `commander = A;` in the block of the card. Only a legendary creature can be one, or a planeswalker whose text says so (`./scn helper "can be your commander"`). "Move it to the command zone?" is answered with
  `A choose for $card choice 0 = [];` to leave it where it is.
- The initiative: `A choose for $card choice 0 = dungeon "Undercity";`. The choices of a room name `$created_ability_1` as their source.
- "That player ... or ...", "unless that opponent ...": the options have the numbers `1` and `2` in the order of the text, not `0` and `1`.
- "Tap or untap": `choice 0 = tap;` or `= untap;`. "Up to N cards": the answer is the number.
- "Up to N" (cards, targets) needs two proofs: a legal case with fewer than N, and an illegal case with N + 1. The "it has ended" case can be the one with fewer.
- **Lure in a refused block:** every creature that **can** block the creature with Lure must be in the `block` line, else the block is refused for that reason (509.1c) and the case proves nothing.
  Right: `B block [$flyer -> $card, $bear -> $card];`, so that only the Bears' block is wrong.
  Menace changes this only when one creature alone could block: two creatures of the opponent can block a creature with menace and Lure together, and then they must (509.1c).
- Two equal triggers of two copies: the tool does not say which one is number 1. If only one of them pays, use **one** copy, else no fact can say where the card goes.
- Cards in a library: write `zone A.library bottom_to_top { … }`. Without it the order follows the names of the variables.
- `ability printed N` counts the paragraphs of the card, and `./scn show` prints these numbers. A paragraph with several keywords is one. A paragraph that is only a reminder has no number: the first
  line of a Class (its level abilities are `printed 2` and `printed 4`), `({T}: Add {R}.)` on a land, `({U/B} can be paid with either {U} or {B}.)`.
  One exception: "This land enters tapped. As it enters, choose a color." counts as two, so the abilities below it have a number one higher.
  An Equipment that gives quoted abilities (*Swashbuckler's Whip*) counts them too: its Equip is `printed 3` and not 2.
- "Whenever an enchantment you control enters, this gains flying until end of turn": to show "you control", let an enchantment of the opponent enter on the opponent's turn and then
  resolve *Tremor*. The creature without flying takes the damage, so no refused case and no partner are necessary.
- Delve: no line names the cards that it exiles, and `native` and the player view can choose different ones. Give the graveyard exactly the cards that must pay. Leave A no untapped land either: the automatic payment taps lands before it exiles cards. A card that a later trigger
  needs in the graveyard must come there after the cast (cast with `hold`, then a *Seal of Fire* on the creature).
- "Instant **or sorcery**" and every other "A or B": a case for each half, and one thing that is neither (Memnite, a creature spell). *Shock* is the instant, *Scorching Spear* the sorcery.
- "Whenever this creature becomes blocked **by a creature**" triggers once for each blocker (509.3d): a case with two blockers (two Ornithopters). After the `block`: `A choose for $card choice 0 = ordered [1, 2];`,
  three passes of each player, then `A assign combat_damage ...`.
- A creature turned face up in combat (morph) by `A activate $x ability printed N;` without `hold` runs on past the combat. Write `hold` before a `block`.
- "Activate only once" (power-up, monstrosity): the refused second activation and a legal partner with one activation; declare for each case exactly the mana that it needs. Write 602.5 in the proof.
  For the lower cost of a power-up **cast** the creature in the case; a permanent of the state block has not entered this turn, whatever the engine says.
- One limit must not hide another: if "once each turn" and "a Zombie" both limit a cast, refuse the card of the wrong kind **first**, before the permission is used, and show in the next turn that the permission is there again.
- Triggers with a target at the same time: the target lines name `$created_ability_1` for each; if that is refused, `_1`, `_2`, `_3` (*Scurry of Squirrels*). Two exile triggers of myriad at the end of combat need an `ordered [1, 2]` line too.
- Ward, the opponent does not pay: `B cast $shock targeting $x hold;`, one pass of each player, then `B payment cancel;`. Without this the run says only `cannot_pay`.
- "Start your engines!" and "Max speed": a Memnite that attacks and is not blocked in three turns of A (`upcoming = [A, A, B]`) brings the speed from 1 to 4.
- A crew ability before an attack: `hold`, one pass of each player, then the `attack`. Without `hold` the run stops with "combat needs an assignment choice".
- `./scn helper` cuts long texts. Read the full text of a helper card with `./scn helper "Name"` before you park a case: *Nighthaze* also draws a card, and casting *Seal of Strength* triggers prowess.
- "You may pay {E}{E}{E}. When you do, ... target" (*Cyclops Superconductor*): `choice 0 = 1;` pays, then the target; `A payment cancel;` declines. `A payment auto;` leaves the run at `decision_pending`.
- "You may remove a counter from this creature. If you do, ..." in the upkeep (*Ingenious Prodigy*): `choice 0 = $card;` for yes, `A cancel decision;` for no.
- Threshold and other counts of a graveyard when a creature dies by damage or -X/-X: your own Shock is in your graveyard **before** the creature dies (608.2n, 704.3), so it counts;
  the dying creature does not count itself (603.10a). Six cards and your own Shock are seven. With the Shock of the opponent it is simpler.
- An `attack` without `hold` runs on to the postcombat main phase, also when a sorcery or a creature spell follows. From there four passes of each player lead to the
  precombat main phase of the next turn. So one case can show "unpaired" or "without the condition" in the first attack, and the condition in the next turn.
- Mayhem: discard the card in the same turn (`A activate $tribe ability printed 1 choosing { discard = $card; };` with *Tireless Tribe*), then a plain `A cast $card;` from the graveyard
  with exactly the mayhem cost as declared mana. The illegal case discards another card and has $card in the graveyard from the start.
- Suspend: `A activate $card ability printed N;` (the line of the suspend ability, its cost as declared mana) exiles the card with its time counters. With
  `upcoming = [A, A, A, B]` each next turn is one of A, and `A attack [] at B;` with passes for both players goes through a turn. The upkeep trigger that removes a counter needs
  one pass of each player. After the last counter: one more pass of each player, then `A choose for $card choice 0 = $card;` casts the card (`true` is refused), then one line for a
  target, and one pass of each player. Declare enough library cards for the draw steps. Example: *Arc Blade* in `SCN_HOME/task/A509`.
- Splice onto Arcane: `A begin_cast $mists;`, `A payment splice $card;`, then `A choose for $mists choice 0 = $bear;` for the target of the spliced text, and `A payment auto;`. `begin_cast` takes no
  `targeting` and no `choosing`.
- Assist: `A cast $card;`, then `A payment assist B;`, one `B payment spend colorless;` for each mana of B, `B payment contribute 5;` with the number of generic mana that B pays, and
  `A payment auto;`. Targets and modes stay in the `cast` line. `contribute 0` declines.
- A spell whose target **an opponent** chooses, with buyback or kicker (*Evangelize*): `A begin_cast $card;`, `B choose for $card choice 0 = $bear;`, then `A choose for $card choice 0 = true;` on the open payment pays the optional cost, then `A payment auto;`. Without the `true` line the cost is not paid.
- "Can't block unless you control another Wolf": a case in which the card simply blocks passes without the text. Use two turns: it blocks while the other Wolf is there, the other Wolf
  dies, and on the next turn of the opponent the same block is refused.
- "Can't be activated": the engine also says `cannot_pay`. Name rule 602.5 in the proof line, and add the legal partner in which the card that forbids it is in a hand.
- "Activate only as a sorcery" needs no case: it is only reported. The engine refuses it with `cannot_pay`, and `C5-payment` rejects such a case.
- A printed alternative cost ("you may pay {1} and return a basic land you control ...") is `mode_group 1 = [mode 2]` with `sacrifice = $land;` for the returned land.
- "Look at the top N cards. Put one into your hand and the rest ...": one card is `choice 0 = $x;`, two cards are `choice 0 = [$x, $y];`. The rest into the graveyard:
  if exactly one card goes to the hand, one line for each card, without a line for the last card; if two or more go to the hand, one line `= ordered [$a, $b, $c];`.
- "Becomes the color or **colors** of your choice": one line with the number of the color, then `true` for another color or `false` to stop, and so on.
- A scry of 2 that keeps both cards: `= ordered [];`, then one line with the card that shall be on top.
- "Look at the top N cards, then put them back in any order" (Spire Owl): one line for each card from the top down, without a line for the last card.
- **The kind of card that a search may find** ("a basic land card", "up to X creature cards"): a card of another kind that merely stays in the library proves nothing, the reader returns it. Write a second case with a
  library in which no card fits (the end of this section says how). A number as the answer is not safe in a search.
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
  **Searches and "you may put a green creature card from your hand onto the battlefield" (Norwood Priestess, Jhoira, Dragon Arch) are the exceptions**: a card that may not be
  chosen gives a setup error ("outside the pending choice"), so write no illegal case. For the hand: a legal case in which only the wrong card is there, `true` and no object line, and the card stays in the hand.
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
- Morph: the state block has no field for a face-down creature. `A activate $x ability printed N;`, with the number of the Morph paragraph, casts the card face down for {3}. The same line turns it face up later for its morph cost. Disguise has the same two lines (Forum Familiar). Its ward {2} is asked inside the `cast` of the opponent, so `B payment cancel;` follows at once, without passes.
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
- "Sacrifice this creature unless you discard a card" in the upkeep: `A choose for $card choice 0 = $x;` discards, `A cancel decision;` declines.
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
- "Can't lose the game", "can't win the game": an opponent wins with four *Biovisionary* (`./scn helper Biovisionary`) at the beginning of any end step. Four triggers need `ordered [1, 2, 3, 4]`. Then `result.ended = false;`.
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
  is the number 0, `choice 0 = 4;` the number 3, and N + 2 is refused. Show it with a case for zero and a case for N. "Choose odd or even": `1` is even, `2` is odd. "Choose creature or land" (*Winding Way*): the word, `choice 0 = Creature;`. `cancel decision;` declines a "you may choose". (Only "remove up to N counters" may have a list that starts with zero.)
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

## Example 1: a permanent with a trigger and an activated ability

*Tibalt's Rager*, {1}{R}, 1/2. "When this creature dies, it deals 1 damage to any target. / {1}{R}: This creature gets +2/+0
until end of turn." File `cases/sets/JMP/tibalt-s-rager-example.mtg`:

```text
compliance = 5;
id = "set.JMP.tibalt-s-rager-example";
case = "Tibalt's Rager grows by two for its combat damage, and deals one damage to a player when it dies";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["set:JMP", "Tibalt's Rager"];
covers = ["602.2b", "611.2a", "510.1b", "603.6c", "120.3a"];

state {
  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }
  mana A = { red: 1, colorless: 1 };
  mana B = {};
  card oracle "0d7d8f4f-abf3-408b-a289-1dd6a3ebdbf6" as $rager { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
  card oracle "a3fb7228-e76b-4e96-a40e-20b5fed75685" as $mountain { owner = B; controller = B; zone = battlefield; }
  card oracle "4457ed35-7c10-48c8-9776-456485fdf070" as $bolt { owner = B; zone = hand; }
}

actions {
  A activate $rager ability printed 2;
  A attack [$rager] at B hold;
  A pass priority;
  B pass priority;
  B block [];
  A pass priority;
  B pass priority;
  A pass priority;
  B cast $bolt targeting $rager;
  A choose for $rager choice 0 = B;
  A pass priority;
  B pass priority;
}
```

The `.check`. By the rules: the Rager deals 1 + 2 = 3, its trigger deals 1, and 20 - 3 - 1 = 16.

```text
legal;
$rager.zone = A.graveyard;
$bolt.zone = B.graveyard;
$mountain.tapped = true;
B.life = 16;
```

The line in `proof.jsonl`:

```json
{"card": "0d7d8f4f-abf3-408b-a289-1dd6a3ebdbf6", "ast": "Two abilities as printed: a trigger from battlefield to graveyard with 1 damage to any target, and {1}{R} for +2/+0 on the source until end of turn.", "cases": {"set.JMP.tibalt-s-rager-example": "602.2b, 611.2a: paying {1}{R} gives +2/+0, so the unblocked 1/2 deals 3 (510.1b). 603.6c: it dies to the Bolt and its trigger deals 1 to the chosen player (120.3a). 20 - 3 - 1 = 16."}}
```

One fact, `B.life = 16`, proves both abilities and both numbers. Without the pump it is 18, without the trigger 17.

## Example 2: a spell with a target

*Sandblast*, {2}{W}. "Sandblast deals 5 damage to target attacking or blocking creature." File `cases/sets/FRF/sandblast-example.mtg`:

```text
compliance = 5;
id = "set.FRF.sandblast-example";
case = "Sandblast deals five damage to an attacking creature and not to the other one";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["set:FRF", "Sandblast"];
covers = ["120.3e", "506.4", "608.2b"];

state {
  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }
  mana A = {};
  mana B = {};
  card oracle "075fd933-689c-4199-85bd-e7994d936145" as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
  card oracle "075fd933-689c-4199-85bd-e7994d936145" as $idle { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
  card oracle "bc71ebf6-2056-41f7-be35-b2e5c34afa99" as $plains_1 { owner = B; controller = B; zone = battlefield; }
  card oracle "bc71ebf6-2056-41f7-be35-b2e5c34afa99" as $plains_2 { owner = B; controller = B; zone = battlefield; }
  card oracle "bc71ebf6-2056-41f7-be35-b2e5c34afa99" as $plains_3 { owner = B; controller = B; zone = battlefield; }
  card oracle "41ed9b02-5926-4af0-bcee-7f41bbb3fdd6" as $sandblast { owner = B; zone = hand; }
}

actions {
  A attack [$attacker] at B hold;
  A pass priority;
  B cast $sandblast targeting $attacker;
}
```

```text
legal;
$attacker.damage = 5;
$idle.damage = 0;
$sandblast.zone = B.graveyard;
$plains_1.tapped = true;
$plains_2.tapped = true;
$plains_3.tapped = true;
```

The creature is 1/6, so it lives and its damage shows the number 5. `$idle` is the creature that does not attack.

"Attacking **or** blocking" has two halves, so a second case, `sandblast-example-blocker`, targets a blocking 1/6 of B, `$blocker`. Its actions:

```text
  A attack [$attacker] at B hold;
  A pass priority;
  B pass priority;
  B block [$blocker -> $attacker];
  A pass priority;
  B cast $sandblast targeting $blocker hold;
  B pass priority;
  A pass priority;
```

With `hold` and two passes the game stays in the declare blockers step, so `$blocker.damage = 5;` and `$attacker.damage = 0;`. Without `hold` the
combat damage would come too. A third, illegal case (not required) is the first script with the last line `B cast $sandblast targeting $idle;` and the
`.check` `illegal;`.

```json
{"card": "41ed9b02-5926-4af0-bcee-7f41bbb3fdd6", "ast": "One spell as printed: one target, a creature that attacks or blocks, and 5 damage to it from the spell.", "cases": {"set.FRF.sandblast-example": "120.3e: the attacking 1/6 has 5 marked damage and lives, the other creature has none.", "set.FRF.sandblast-example-idle": "115.1a, 601.2c: a creature that does not attack or block is not a legal target, so the cast is refused.", "set.FRF.sandblast-example-blocker": "509.1g, 120.3e: the blocking 1/6 is a legal target and has 5 marked damage, before any combat damage."}, "partner": {"set.FRF.sandblast-example-idle": "set.FRF.sandblast-example"}}
```

`"partner"` stands beside `"cases"`, not inside it: each illegal case points to its legal partner. Every value of `"cases"` is one plain text.

## When you finish

Run `./scn status`. Each card must be `waits for the reader` or `parked`. `accepted`, or `for the lead` with "no verdict",
is also right: a reader is already at work on that card. Your last message to the lead has: the status
line, each parked case with one sentence, each skip, each changed fact, and what in the tool or this brief cost you time.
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
- A dungeon: `hold`, two passes, `= dungeon "Tomb of Annihilation"`, two passes. A room with one next room still asks `choice 0 = 0`. The Oubliette takes lists with one item. Kill a Goblin token before the end, so that the number of the last token is not open.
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
- A color as a choice is a number: 1 white, 2 blue, 3 black, 4 red, 5 green (the word is refused). A shock land: `choice 0 = 2` pays, `1` declines.
  "Becomes the color or colors of your choice": a color, then `choice 0 = true;` for one more color, the next color, and `choice 0 = false;` at the end. One line for each answer.
- If the **last** action needs one more answer (above all the order of two triggers), the run can stop there, and the facts show the state before the triggers. `./scn run` notes this. Count the triggers of your last action, answer them, and end with a fact that they have changed.
- An unanswered choice at the end shows `ENGINE FAULT: in_flight_outcome_mismatch`. It is often the commander that dies: `choose for $x choice 0 = [];`
  leaves it in the graveyard, `= [$x]` moves it to the command zone.
  For a commander that goes to the **hand or library** the engine never asks (903.9b, known fault, parked with *Sanctum of Eternity*): do not return or shuffle away a commander in a case unless the card is about it.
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
- **"Permanents enter untapped" or "enter tapped"** (*Archelos*): write the case with a land that enters tapped by its own text (*Rakdos Guildgate*). Its controller chooses which effect is applied first (616.1), the last one decides. The engine does not ask: a known fault, park it (kind `harness`, "engine fault" in the note). Read each ruling and write a case for each one that names a choice.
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
- "Any player may discard three cards" when you cast it (*Phantasmagorian*): the line names `$created_ability_1`, not `$card`: `true`, then `[$b1, $b2, $b3]`. "You may sacrifice a land. If you do" (*Tenured Tethermage*): `[$f1]` at once without `true`; `A cancel decision;` declines.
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
