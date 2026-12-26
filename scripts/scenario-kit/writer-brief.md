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

These are the general facts. About 750 more answer forms, each for one wording of a card, are in `answer-forms.md`. You need not read that file:
`./scn show CARD` prints the forms whose words are nearest to the text of the card, and `./scn form WORD...` prints all forms that have the words
(a word of the card, a keyword, a finding such as `C6-spare`, or a part of an error message such as `illegal_target_decision`).
**Use `./scn form` before you try a second script form, and before you park a refusal.**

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
- Turning a card face up pays from the mana of the state or taps untapped lands by itself. Give exactly the lands that the cost needs, so that no choice is left.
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
- A color as a choice is a number: 1 white, 2 blue, 3 black, 4 red, 5 green (the word is refused). A shock land: `choice 0 = 2` pays, `1` declines.
  "Becomes the color or colors of your choice": a color, then `choice 0 = true;` for one more color, the next color, and `choice 0 = false;` at the end. One line for each answer.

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
Name each answer form that `./scn form` did not know or gets wrong.
