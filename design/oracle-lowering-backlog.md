# Oracle AST lowering backlog

Status: active

Track the [Oracle lowering reset](oracle-lowering-reset.md) here. The reset
replaces whole-ability matchers with one typed lowering per AST node type
that emits [verified effect IR](spec.md#6-typed-effect-ir-and-rule-programs)
directly. Cards acquire support wherever their AST uses lowered nodes.
Each packet adds or extends foundation compliance using printed Oracle
identities under the [printed-card compliance contract](real-card-compliance.md).

Lowering and verification are two passes. This tracker measures catalog
admission. A card enters the verified cardpack only in the
[second pass](oracle-lowering-reset.md#second-pass-card-verification),
after its AST is checked against the printed card and it has
card-specific set cases or template instances. Use as a foundation
witness does not promote a card.

## Current checkpoint

Thirty batches and twelve parts of a parallel pilot after `57f4e980f7`
admit 26,949 of 33,565 in-scope cards on Oracle Grammar 0.25.4. Nodes
cover 26,946 and dungeons cover three. All 47,655 printed abilities on
these cards pass node checks. The pilot added 9,489 cards and lost one:
Sudden Reclamation waits for a move that takes two separate choices. The
6,616 remaining cards include Sole Performer.

The witnessed forms rose from 1,883 to 2,348. Of those, 469 still have
refusals in other contexts. Another 308 forms have only refusals and 762
occur in blocked abilities. Verified membership rose to 18,968 cards, and
the other 7,981 admitted cards wait for their own cases.

| Lowering batch | Minutes | Ability shapes cleared | New schema forms | New admissions | Cases passing on each boundary |
| --- | ---: | ---: | ---: | ---: | ---: |
| Simultaneous tapped and counter entry, attached combat rules and protection | 22.2 | 33 | 0 | 31 | 52 |
| Controller spell discounts by card type and color, kicked destruction | 18.5 | 28 | 0 | 32 | 47 |
| Lone attackers, land type activation limits, conditional blocking and kicker branches | 19.9 | 29 | 1 | 29 | 119 |
| Spell subtype discounts, combat damage to players, required blockers and kicked returns | 25.1 | 45 | 0 | 45 | 104 |
| Mana spending alternatives and activated Lander and Mutagen tokens | 14.2 | 34 | 2 | 29 | 393 |
| Becoming monstrous, Gold and Vibranium tokens | 18.0 | 14 | 3 | 11 | 365 |
| Draw then discard, graveyard filters, shared targets and spell cost increases | 34.8 | 64 | 0 | 66 | 176 |
| Counter, keyword and modified filters, life loss receipts and postcombat triggers | 37.6 | 58 | 3 | 51 | 225 |
| Counted tap costs, return payments, static conditions and targeted untap restrictions | 28.4 | 62 | 0 | 56 | 312 |
| Crew and Saddle power bonuses on creatures and tokens | 26.5 | 11 | 3 | 7 | 117 |
| Per-turn spell limits and cost reductions for controlling a subtype | 9.1 | 17 | 1 | 21 | 170 |
| Color-based evasion, attack prohibitions and tokens that block only flying creatures | 10.6 | 10 | 0 | 17 | 152 |
| Protection and color changes chosen on resolution | 15.7 | 21 | 0 | 26 | 185 |
| Repeated investigations, keyword choices, counter checks and combat restrictions | 11.5 | 18 | 0 | 16 | 155 |
| Activation conditions on board state and turn history, discard before draw | 16.8 | 31 | 0 | 31 | 167 |
| Turn counts, graveyard types and the properties of entering and sacrificed objects | 24.7 | 53 | 0 | 40 | 182 |
| Party size, equipped creatures and opposing permanent conditions | 22.1 | 22 | 0 | 20 | 265 |
| Counter removal results and properties of sacrificed and discarded objects | 26.3 | 16 | 3 | 12 | 212 |
| Optional fights and life gained or lost in a single event | 28.7 | 32 | 0 | 28 | 168 |
| Filtered creature deaths, life gained this turn and cast spell mana value | 37.9 | 31 | 0 | 22 | 231 |
| Draw thresholds and simultaneous discards by all players or opponents | 35.9 | 18 | 0 | 23 | 301 |
| Death trigger subjects, numeric filters and static spell counts | 33.1 | 23 | 0 | 20 | 318 |
| Entering permanents, discarding players and draw ordinals | 23.6 | 15 | 0 | 14 | 825 |
| Optional returns, hand placement and delayed token exile | 23.2 | 17 | 0 | 18 | 323 |
| Combat damage per hit and X on source entry | 51.7 | 21 | 1 | 12 | 194 |
| Printed ability labels and combat counters on the dealer | 37.7 | 4 | 2 | 106 | 266 |
| Starting life, source counters after placement and land entry after a draw | 27.1 | 17 | 5 | 14 | 358 |
| Delayed returns of committed exile arrivals | 23.6 | 37 | 0 | 30 | 355 |
| Cycling costs and discard triggers | 35.7 | 49 | 1 | 46 | 661 |
| Hand limits, whole-hand discard and cast mana value thresholds | 26.1 | 23 | 1 | 26 | 71 |
| Parallel pilot: shared predicates, condition frames, costs, protection and subtypes | 129.3 | 1,187 | 59 | 944 | 275 |
| Parallel pilot: object states, move history, computed values and game actions | 97.0 | 424 | 19 | 358 | 66 |
| Parallel pilot: created and granted triggers, player actions and guarded rules | 94.3 | 299 | 11 | 262 | 99 |
| Parallel pilot: emblems, object values, counted sacrifices, grouped events and prohibitions | 92.0 | 202 | 6 | 158 | 85 |
| Parallel pilot: payments with objects, damage prevention, play permissions, token copies and turn history of objects | 82.0 | 482 | 20 | 438 | 135 |
| Parallel pilot: choices in a sequence, moved cards, chosen values and counter kinds, on Oracle Grammar 0.25.3 | 223.0 | 339 | 10 | 294 | 193 |
| Parallel pilot: payments on resolution, reflexive triggers, turn events, partner abilities and entry questions | 91.0 | 331 | 21 | 323 | 147 |
| Parallel pilot: mana payments, groups of cards, copies, damage rules, next spells, attachments, damage and discard triggers, and counters | 341.0 | 1,240 | 39 | 1,032 | 398 |
| Parallel pilot: events, moved objects, numbers, decisions of several players, created triggers, replacements and object costs | 230 | 714 | 24 | 614 | 202 |
| Parallel pilot: branches and loops of a program, cost branches, layers, timed sets, players and events, stack copies, combat, play rules, mana, library steps, keywords and digital mechanics | 1,325 | 4,709 | 217 | 4,340 | 2,424 |

From 01:37:36 to the 14:24:13 UTC audit on 2026-12-20, the process
cleared 853 ability shapes and admitted 899 cards in 12 hours 46 minutes.
The first six batches averaged 93 shapes and 90 cards per hour. The
next twenty-four averaged 62 shapes and 67 cards per hour. Minutes measure
elapsed time between retained audits, including integration and reruns.
Rust tests and compliance replays can finish after the audit.

A shape clears when its last refused instance clears on the pinned
snapshot. Filter every audit to the same Oracle IDs marked `gap` in
`cards.tsv` before counting. Earlier totals included 497 shapes with
refusals only on excluded cards. The batch gains are unchanged.
Use the amount grouping in `oracle_ast_inventory.py` for program bodies
and the exact AST for other abilities. Shapes with a refusal fell from
18,465 to 17,612. These gains span 103 top-level instruction patterns.
Eleven patterns have no refusals left.

Of 20,042 previously refused printed ability checks, 1,034 cleared.
Of those, 215 are on cards with other blockers. No previously passing
check regressed. Of the 899 new admissions, 801 started with a single
refused printed ability, nine had two and 89 had none. Another
13,383 cards still have one refused ability, which can have several
node refusals. A further 2,639 cards have multiple refused abilities,
82 pass their individual ability checks but fail card assembly or
admission, and one has an input error.

The [ranked node queue](#node-lowering-and-card-review) covers all
16,022 cards with printed refusals. It lists 1,660 distinct combinations
of form, reported unit and required capability. Of the 8,087 cards
with one such combination, 7,895 also have just one set of nested
variants. Check the operands before sharing a lowering.

The new foundation cases use `boundary:recipient-root-order`. The
PlayerView run reconstructs independent recipient roots after reversing
hand and payment offer order. This includes a library search after
sacrificing the Lander and payments with restricted mana.

### Parallel pilot, 21 and 22 December

Three workers wrote patches at the same time on base `449d5a9648`. One
integrator owned the shared predicate, all builds and all tests. Six
audits between 22:14 and 00:24 UTC cleared 1,187 shapes and admitted
944 cards. The refused shapes fell from 17,612 to 16,425. The minutes in
the table include setup, integration and reruns.

- [Trigger subjects](../compliance/cases/foundation/subject-predicates),
  [intervening conditions](../compliance/cases/foundation/intervening-objects)
  and [conditions while an ability resolves](../compliance/cases/foundation/condition-frame)
  read the shared object predicate. A departed object answers from last
  known information under CR 603.10a. An atom that the snapshot does not
  hold is refused.
- One condition frame lowers each read-only condition. Triggers check it
  twice under CR 603.4. Costs, activations and
  [static abilities](../compliance/cases/foundation/static-guards) use the
  same programs. A static guard reads only what layers 1 to 5 settle.
  The query keeps one answer for each source, and checked mode compares
  that answer with a new evaluation.
- Costs that move cards, tap or sacrifice permanents, and spell cost
  changes select with the same predicate. Older encodings and hashes stay.
- [Protection](../compliance/cases/foundation/protection) from an object
  quality and [literal subtype changes](../compliance/cases/foundation/subtype-change)
  each have one engine operation.

All 275 changed foundation cases pass on Native and PlayerView. The
compiler, engine, rules, content and codec unit tests pass. The structure
check passes. The architecture check needed the later census and cluster
update in `ff3d1e0506`. Workers wrote one case for each rules
interaction, not for each card, so 143 of the 944 cards appear in a case.
The other 801 rely on a case with another card and await card
verification.

#### Second part

The audit at 02:01 UTC adds 424 shapes and 358 cards.

- The shared predicate reads [object states](../compliance/cases/foundation/state-atoms)
  and compares a characteristic with a
  [computed value](../compliance/cases/foundation/dynamic-compare).
- One query counts the [moves of this turn](../compliance/cases/foundation/event-history)
  that satisfy the predicate. A pack without such a program records no
  move facts and keeps its history hashes. The acts of players now follow
  the same rule.
- Four [game actions](../compliance/cases/foundation/game-actions) win the
  game, exchange control, skip a part of a turn and add phases.
- One ability can create a
  [second continuous effect](../compliance/cases/foundation/second-effect).
  One program gives a [static bonus its value](../compliance/cases/foundation/static-count).
- The pack loader refuses a condition that asks for a fact which only a
  resolution holds. Such a condition stopped the game before.

All 341 changed foundation cases since `449d5a9648` pass on Native and
PlayerView. Each of the 1,302 pilot cards also ran in a small game, for one
round of passes and for one full turn, on both boundaries. No run had an
engine fault. In 98 of the 5,208 runs the script stopped at a choice that
it does not answer. Clippy passes with warnings denied.

#### Third part

The audit at 03:35 UTC adds 299 shapes and 262 cards.

- A resolving ability can [create](../compliance/cases/foundation/created-trigger)
  or [grant](../compliance/cases/foundation/granted-trigger) a triggered
  ability that is a linked child. [Delayed triggers](../compliance/cases/foundation/delayed-trigger)
  take each step that the engine can schedule.
- One event kind covers [actions of players](../compliance/cases/foundation/player-event),
  such as scry, surveil, crimes and completed dungeons.
- Attack, block and tap triggers name their permanents with the
  [shared object predicate](../compliance/cases/foundation/group-trigger).
  A [condition in the event](../compliance/cases/foundation/event-condition)
  is tested once under CR 603.2.
- [Static conditions](../compliance/cases/foundation/static-condition)
  also guard [restrictions, permissions and costs](../compliance/cases/foundation/conditional-rule).

The cases found two engine faults, now fixed. A recipient rejected each
completed dungeon. A bonus for a permanent tapped for mana applied to
lands only.

All 440 changed foundation cases since `449d5a9648` pass on Native and
PlayerView. The compiler, engine, compliance, wire and content unit tests
pass, as do Clippy with warnings denied and the structure and
architecture checks. Eight admitted cards have a new catalog hash. Three
are verified (Lifetap, Lifeblood and Thoughtleech), and their packs are
rebuilt.

#### Fourth part

The audit at 05:07 UTC adds 202 shapes and 158 cards.

- An [emblem](../compliance/cases/foundation/emblem) keeps its layer time
  in the recipient graph and can hold static abilities and triggers of
  zone changes and casts.
- One path reads a [characteristic of a bound object](../compliance/cases/foundation/object-property).
  [Sacrifices](../compliance/cases/foundation/sacrifice-count) of a count,
  of a complete group or of created tokens are one event.
- [Player loops](../compliance/cases/foundation/player-loop) without a
  decision and more [mana restrictions](../compliance/cases/foundation/mana-spending)
  lower through the ordinary operation path.
- A [battlefield move](../compliance/cases/foundation/battlefield-move)
  holds its entry state. A [grouped event](../compliance/cases/foundation/batch-events)
  triggers once under CR 603.2c.
- One [prohibition](../compliance/cases/foundation/prohibit) operation
  covers described spells, acts of players and blockers.

The cases found that no ability in a graveyard could watch a permanent
enter. The engine now collects these triggers. A negative power or
toughness of a cost object counts as zero under CR 107.1b. This changed
the hash of Dina, Soul Steeper and Atogatog. Golgothian Sylex is a
verified card, and its packs are rebuilt for the one sacrifice event.

All 525 changed foundation cases since `449d5a9648` pass on Native and
PlayerView. Each of the 158 cards also ran in the small game with no
engine fault. The script stopped at a choice of two cards. The compiler,
engine, compliance, wire, rules, codec and content unit tests pass, as
do Clippy and the structure and architecture checks.

#### Fifth part

The audit at 06:29 UTC adds 482 shapes and 438 cards.

- One declaration states the cost parts of a spell that are not mana.
  [Alternative and additional costs](../compliance/cases/foundation/casting-cost)
  exile, discard, return, tap or sacrifice described objects.
- A resolving effect can ask for a
  [payment with instructions or objects](../compliance/cases/foundation/object-payment)
  under CR 118.12. The test is the choice to pay, not the result.
- One resolution can create a [prevention effect](../compliance/cases/foundation/prevention)
  for described sources and recipients. A static ability can give a
  [permission to play cards](../compliance/cases/foundation/play-permission)
  from a zone.
- A [token copy](../compliance/cases/foundation/token-copy) takes any
  object that is not an Aura, with stated changes. Later instructions
  read exactly the [created tokens](../compliance/cases/foundation/created-tokens),
  and a token can have size X/X.
- Conditions read what an [object did this turn](../compliance/cases/foundation/object-history).
  [Color changes](../compliance/cases/foundation/color-change) take any
  set of colors. Combat and targeting rules apply to a described group.

Predefined tokens were named after their subtype. CR 111.4 adds the word
"Token". The new names changed 342 catalog hashes and 270 review rows. The
70 verified cards among them were checked again, and their packs are
rebuilt. The event hashes of 24 characterized cases changed because the
catalog is larger. All their events and command traces stay the same.

The small game found that the PlayerView export failed for an attack
trigger that creates a token and sacrifices it later. The recipient root
accepted linked triggers from a list of five known forms. One rule about
the link replaces the list.

All 135 cases that changed in this part and whose cards are admitted pass
on Native and PlayerView. Six more cases wait for cards that are still
refused. Each of the 438 cards ran in the small game with no engine
fault. The unit tests of the compiler, engine, wire, compliance, rules,
codec and content crates pass, as do Clippy and the structure and
architecture checks.

#### Sixth part

The audit at 10:12 UTC adds 339 shapes and 294 cards.

- One rule in `vizier-rules` names the
  [places where a resolution can wait](../compliance/cases/foundation/choice-sequence).
  The compiler, the engine and each recipient root use it, so one program
  can ask for several choices between effects. "You may" is one of these
  choices. Shapes blocked only by a decision within a sequence fell from
  340 to 70, and by an optional resolution from 71 to 17.
- A later instruction reads the
  [cards that a mill or an exile moved](../compliance/cases/foundation/move-results).
- A filter reads the [value that its source chose](../compliance/cases/foundation/chosen-self)
  or that its resolution chose. A spell can exile itself or put itself
  into a library as its last step.
- Eleven [counter kinds](../compliance/cases/foundation/counter-kinds)
  now work. Shield and finality counters replace events, and rad
  counters trigger under CR 728.
- [Oracle Grammar 0.25.3](oracle-grammar-cutover.md#oracle-grammar-0253)
  names exile in "exiled this way". The local rule for these words is
  removed.

A rebuilt recipient root linked a resolved spell to the wrong permanent
when the same card moved again. One rule now names that
[permanent](../compliance/cases/foundation/event-history/permanent-cast-again.mtg)
on both sides. This error was in the tree since the fifth part.

All 194 changed cases whose cards are admitted pass on Native and
PlayerView. Five more cases wait for refused cards. All 21,093 authored
and instantiated cases also ran with the new pack.

#### Seventh part

The audit at 11:43 UTC adds 331 shapes and 323 cards.

- A resolution can offer a [payment](../compliance/cases/foundation/payment-actions)
  that discards, removes counters or chooses an object. The payer can use
  [mana](../compliance/cases/foundation/offered-mana) or
  [act](../compliance/cases/foundation/offered-action) in the middle of a
  sequence. Shapes blocked only by the lowering of `Operation::PayCost`
  fell from 423 to 272.
- "When you do" is a [linked child ability](../compliance/cases/foundation/reflexive)
  and not a part of the effect before it.
- One query reads the [events of a turn](../compliance/cases/foundation/turn-history)
  by player, object and measure. More
  [actions of players](../compliance/cases/foundation/player-events)
  trigger abilities: land plays, shuffles, taps and life changes.
- [Partner with](../compliance/cases/foundation/partner) searches for the
  named card, and rules can
  [change how often an ability triggers](../compliance/cases/foundation/trigger-rule).
- A permanent can offer a
  [payment or a reveal as it enters](../compliance/cases/foundation/entry-payment).
  An ability can [cast a spell from a hand](../compliance/cases/foundation/play-cards)
  while it resolves.

The cases found two engine faults, now fixed. A search or a put effect
moved a land with an [entry question](../compliance/cases/foundation/entry-question)
to the battlefield without the question. Places that cannot ask it now
stop with `UnsupportedSpellProgram`. Storm the Festival stopped the game,
because the choice among
[permanent cards](../compliance/cases/foundation/library-movement/observed-permanent-cards.mtg)
could not read the battle type. No retained catalog hash changed.

All 147 changed cases whose cards are admitted pass on Native and
PlayerView. Six more wait for refused cards.

These new checks still accept a fixed set of forms:

- payments: `counter_payment::ends_block`, `counter_unless_pays` and the
  pair "discard or sacrifice". An offer to any player must be the whole
  activated ability
- searches by another player: `search::searcher_decides` and
  `announced_player_searches`
- `trigger_rule` accepts only "a creature" or "a creature you control" as
  the cause, and `restriction_guard.rs` accepts one rule
- a reflexive ability reads one result and one discard. It is refused if
  it has its own target after a target of the parent, as on Venom,
  Deadly Devourer
- an entry payment has one program without another offer.

#### Eighth part

The audit at 17:24 UTC adds 1,240 shapes and 1,032 cards.

- A resolution can offer a [mana payment](../compliance/cases/foundation/mana-payment)
  and then continue. Costs with
  [several parts](../compliance/cases/foundation/cost-parts) use one list
  of components.
- One object predicate now selects the objects of
  [sacrifices and damage sources](../compliance/cases/foundation/shared-filters),
  [cards in several zones](../compliance/cases/foundation/zone-choice),
  [groups of cards](../compliance/cases/foundation/zone-groups) and objects
  [attached to a permanent](../compliance/cases/foundation/attachments).
  [Mana limits](../compliance/cases/foundation/mana-limits) use the same
  predicate.
- [Each player can choose](../compliance/cases/foundation/each-player)
  objects before they all move, and an instruction can
  [repeat for each player](../compliance/cases/foundation/player-loops).
- An ability can be [granted](../compliance/cases/foundation/granted-abilities)
  by one route. The engine counts each granted instance.
- [Damage replacement](../compliance/cases/foundation/damage-replacement)
  has one typed rule.
- A permanent can enter as [a copy](../compliance/cases/foundation/copies)
  of any object that the predicate accepts, or
  [become a copy](../compliance/cases/foundation/become-copy) later.
- A trigger names its stored values [by role](../compliance/cases/foundation/event-values).
  The next instruction can use
  [the card that the event moved](../compliance/cases/foundation/returned-card).
- An effect can change the [next spell](../compliance/cases/foundation/next-spell)
  that a player casts.
- A condition can test an object
  [after an earlier effect](../compliance/cases/foundation/object-moments)
  of the same resolution.
- A [casting restriction](../compliance/cases/foundation/cast-costs) is one
  condition program. Declared costs and kicker costs can have parts that are
  not mana.
- An effect can move the [top card](../compliance/cases/foundation/library-top)
  of a library, or shuffle a group of cards into one.
- A later instruction can use
  [what an earlier one did](../compliance/cases/foundation/result-objects):
  the number of cards discarded or permanents sacrificed, and the object
  that was chosen or moved.
- One [watch](../compliance/cases/foundation/event-triggers) observes each
  damage event, and one observes each discard, with the shared predicate.
- A test can apply to
  [each player of a set](../compliance/cases/foundation/player-sets).
- A later instruction can ask for a decision
  [after an earlier effect](../compliance/cases/foundation/sequence-decisions).
  This includes a search after a paid offer and a free cast from a hand.
- One owner each doubles, removes and counts
  [counters](../compliance/cases/foundation/counter-objects).

The cases found these faults, which are now fixed:

- After a cast trigger, "this creature" could name the
  [cast spell](../compliance/cases/foundation/cast-source). Kodama of the
  South Tree gave its bonus to the wrong object. The fault is older than
  the pilot. The source of an ability now has a mark when its trigger
  stores another object.
- An ability read the power of an object before its own earlier counter
  changed that power.
- The view of another player could show the size of a hidden choice from a
  hand.
- A draw after a shuffle could use the order before the shuffle.
- After a madness or miracle cast, the player who cast the spell received
  priority. Rule 117.3b gives it to the active player. Four older cases
  recorded the wrong order. The fault is older than the pilot.
- The view of a player stopped when two objects became attached in one turn,
  and when a card with "when you discard this card" was discarded.
- A pack without another first strike card stopped the combat of Goblin
  Flotilla and Tidal Flats.
- A copy effect that a flicker or a search caused let the permanent enter
  without a copy. These paths now ask, or stop with
  `UnsupportedSpellProgram`.

One rule is not exact. If the payer uses a mana ability that destroys what
another part of the cost needs, the mana is spent and the offer counts as
declined. Rule 732.1 returns the game to the moment before the payment.

No admission was lost. 265 programs changed, and 85 of them
are on verified cards. All
398 changed cases whose cards are admitted pass on Native and PlayerView.
Four more wait for refused cards.

This part uses one format version for the card packs (envelope 107). The
analysis profile has new pins, because the action `DeferSpellAbility` was
removed. The next spell effect replaces it.

These new checks still accept a fixed set of forms:

- payments: only one part can name objects, the parts must use different
  resources, and the mana part is paid first
- groups: `zone_groups::admit_move` and `shuffle_in`; one joint choice in
  each resolution; a loop over players starts with the choice of the loop
  player
- triggers: a body with modes or a stored number cannot read the source
  beside an event value. The checks are in `event_roles.rs`
- `event_successor.rs::admits_after_move` and `check_order`
- damage replacement: one instruction, or subtype constants before one
  `EmitDamageRule`
- `object_condition`: no test after an effect in a mana ability or beside
  another procedure. Static guards accept three relations
- casting: "being attacked" only in the declare attackers step, and a cost
  that discards X cards is the only additional cost
- `library_top.rs` examines each earlier operation, and
  `moves_then_shuffles` examines the whole program
- a damage watch does not accept a second watch that overlaps it
- a body that doubles or changes counters of the event's object has one
  instruction (`event_subject::accepts`)
- attached abilities: one grant in each ability, and the body of equip is
  the attach program.

Whole-body checks removed in this part: `after_draw`, `recovery`, two
owners in `hands.rs`, `discard_hand_draw`, `discard_payment`,
`control_payment`, the Orcish Squatters program, four arrangements of a
returned card, the mana-and-cascade program with its schedule, the
comparison of equip programs, the table of attached rule pairs, the table
of casting windows, the combat-only damage collector, and the program that
adds a counter and then doubles it.

#### Ninth part

The audit at 20:01 UTC adds 668 shapes and 596 cards.

- An ability can grant [an activated or triggered ability, or remove all
  abilities](../compliance/cases/foundation/temporary-grants), for a turn or
  for another interval.
- One reduction counts the
  [distinct values](../compliance/cases/foundation/distinct-values) of a
  quality: names, colors, powers, mana values and types.
- An effect can arm a [trigger that watches one
  object](../compliance/cases/foundation/delayed-created) or later damage.
- An instruction in a trigger can name each
  [part of its event](../compliance/cases/foundation/event-operands): the
  dealer, the damaged object, the player and the discarded card.
- An offered cost can be [repeated mana, a tap, a hand, a graveyard or a
  blight](../compliance/cases/foundation/pay-offers).
- Static conditions read [counters, the top card of a library and more facts
  about a player](../compliance/cases/foundation/live-conditions).
- [Rules about players and spells](../compliance/cases/foundation/player-rules)
  have one owner each: when a player casts, what a player cannot do, which
  creature must attack or block, and which spells have convoke, delve or
  improvise.
- The object predicate reads [shared qualities, keyword families, attacked
  players, blocks, history and sets](../compliance/cases/foundation/filter-facts).
  Triggers, block rules, play permissions and graveyard replacements
  [use it](../compliance/cases/foundation/filter-readers).
- [Any supported number](../compliance/cases/foundation/number-readers) can
  set a cost reduction, entry counters, tokens, a keyword action or the loop
  of a player.
- "Cards put into a graveyard this way" does not count a card that a
  replacement sent to another zone.

This part pins Oracle Grammar 0.25.4. It corrects 23 cards. Sudden
Reclamation is refused until one move can take two separate choices. Its
earlier reading moved the cards one after the other.

No other admission was lost. 227 programs changed, and 35 of
them are on verified cards. The changes are counted cost reductions, entry
counters and graveyard replacements, which now use one general program each.
All 216 changed cases whose cards are admitted pass on Native and
PlayerView. The full corpus of 21,828 cases also passes on both, except
for 15 cases that name cards that still refuse.

Card packs use envelope version 108. The older closed forms for these rules
are removed: three spell cost reductions, two entry counter quantities, two
graveyard replacements and the predicate atom for a shared name.

These new checks still accept a fixed set of forms:

- `chosen.rs::open_for_creation`: which created tokens read a chosen value
- distinct counts: the battlefield only, and fixed positions for a damage
  total
- `created_trigger.rs::departure`, `return_after::pair` and
  `captured_target_boundary`
- `event_operands`: `host_beside_targets`, `dealer_alone` and
  `targeted_damage`
- offered costs: each alternative is one mana cost, "any number" applies
  only to optional costs, and a zone moves whole only if it belongs to the
  payer
- conditions: parity only at the start of a program, and no negated count of
  hosts or defenders
- player rules: `activation_class`, `frequency`, `split_origin` and
  `temporary`
- filters: a filtered blocker rule is its own instruction, a subtype union
  compares the branches of one alternative, and "from anywhere" applies only
  to a card
- numbers: a computed amass count or search limit is the first instruction.
- `mill_walk.rs` accepts the whole body of Helm of Obedience.

#### Tenth part

This part works through the AST by type. Each variant ends in one of two
states: it lowers, or a named engine gap refuses it. The audit at 21:25
UTC adds 104 shapes and 131 cards.

- [One owner reads each object
  reference](../compliance/cases/foundation/object-refs): a target, the
  source, a host, a dealer or a damaged permanent, now or as it last
  existed. A damage trigger keeps the damaged permanent when its body names
  it.
- [One owner reads each
  condition](../compliance/cases/foundation/condition-reads) in
  triggers, costs, activations, guards and resolving instructions. A player
  fact answers the enduring story and night.
- A permanent can enter tapped under any supported condition. The engine
  asks that condition before the permanent moves (rule 614.12).
- One printed sentence can hold several player rules, such as "You may play
  lands and cast spells from the top of your library".

A cast permanent ignored its printed "enters tapped unless" exception. The
cast path now asks it, as the land play path did.

These new checks still accept a fixed set of forms:

- a damage trigger stores one named object, and only for a permanent or an
  attached host that deals the damage
- a value of an "up to one" target needs a group of one and no earlier move
- `entry_condition::only_taps`, and `OtherReads`, which refuses an entry
  condition over hands, histories and zones outside the battlefield
- "one of" conditions, when the repeated branch asks for a decision.

Rules text does not yet render a conditional tapped entry.

#### Eleventh part

This part finishes one AST type or operation family in each lane. The
audit at 01:16 UTC adds 714 shapes and 614 cards.

- [Event triggers](../compliance/cases/foundation/events) read shared
  filters for each part of the event. Unsupported events name their engine
  gap.
- An instruction keeps [the set of objects that it
  moved](../compliance/cases/foundation/object-sets), and later
  instructions read that set.
- [Numbers](../compliance/cases/foundation/number-values) include die
  rolls with modifiers, kicks and mana that a spell used.
- [Keyword actions](../compliance/cases/foundation/keyword-actions) and
  [library choices](../compliance/cases/foundation/library-choices) take
  any supported player, number and filter.
- [Play permissions](../compliance/cases/foundation/play-permissions) and
  [timed player rules](../compliance/cases/foundation/timed-rules) keep
  their duration and their player.
- A resolving effect can ask for [several decisions in
  sequence](../compliance/cases/foundation/decisions). A replay uses the
  recorded answers.
- [Several players](../compliance/cases/foundation/player-domains) can
  choose, sacrifice, discard or pay in one instruction.
- [Delayed and reflexive
  triggers](../compliance/cases/foundation/created-triggers) can start
  inside an accepted option, after a payment or after a move.
- [Replacement effects](../compliance/cases/foundation/replacement-bodies)
  read any supported condition for entry counters and tapping. Coin
  outcomes use the ordinary instruction owners.
- An [additional cost](../compliance/cases/foundation/payments) can offer
  alternatives, take several objects or remove counters.

A number above 1,024 stopped an effect that takes cards from the top of a
library. The effect now takes the whole library (rule 609.3).

Declared starting mana in a compliance case now goes away at the end of
the step (rule 106.4). About 1,120 of 21,828 cases relied on the old
behavior, and so did 71 Rust tests. They now name lands or pay in the
same step. `payment auto` is
refused after a script names a mana source.

[scripts/scenario-kit](../scripts/scenario-kit) builds card scenarios
without a Rust build. One agent writes the cases, and a second agent
predicts the results without seeing them.

These new checks still accept a fixed set of forms:

- `disjoint_from_sacrifice`, `chosen_parts` and `cast_by_controller` in
  the event and object set owners
- `asks_first`, `always_possible` and `waits_only_where_possible` for
  decisions in a sequence
- `keeps_one_part_each`, an exile zone filtered by its cause, and a
  required discard cost read as a discard, for instructions of several
  players
- `moves_objects` and `casts_no_spell` for created triggers, with one
  creating object
- `captured_target_boundary` still accepts one arrangement for "if it
  attacked this turn"
- an alternative cost has at most one option of each kind, and an offered
  {X} is the whole resolution
- `ExileTopForPlay`, `RegisterTopExilePlayGrant`, `alternate_top` and
  `paid_exile_cast_permission` for play permissions.

These parts need the engine:

- a modal reflexive trigger: it asks for an object that the text does not
  name, and its PlayerView root is refused
- a counter with a payment that ends in another instruction, as Spell
  Contortion has
- a generic hybrid activation cost, such as {3} or {B}, paid with generic
  mana
- a body that runs as damage or a zone change is replaced, and replaced
  token or counter creation
- a delayed trigger that waits for an event, and more than one stored
  object for each created trigger
- a search of several zones, and one found card for each description
- one batch of several players within a sequence, and a decision inside a
  loop over players
- a spell cost, a skipped step or a visibility rule as a timed effect.

#### Twelfth part

This part finishes one AST type or operation family in each lane, and
puts the supported cards into a pack of parts. The audit at 23:21 UTC
adds 4,709 shapes and 4,340 cards.

- A resolution can stop for each choice of a sequence, a branch or a
  [loop](../compliance/cases/foundation/player-loops2). The program
  cursor holds the committed steps, and one rule decides whether a
  program can stop at a choice.
- [Alternative and additional
  costs](../compliance/cases/foundation/cost-branches) and [counted
  costs](../compliance/cases/foundation/costs3) offer each supported
  branch of a cost.
- [Conditions and characteristics in
  layers](../compliance/cases/foundation/layers) read counts, zones and
  the turn, with the dependency rule (613.8).
- [Groups that change with time](../compliance/cases/foundation/timed-sets)
  and [linked exile](../compliance/cases/foundation/exile-links) keep the
  locked objects of their effect.
- [Triggers of players and
  events](../compliance/cases/foundation/player-events2) and [records of
  the turn](../compliance/cases/foundation/history3) read one shared set of
  event facts.
- [Copies on the stack](../compliance/cases/foundation/stack-copies),
  [combat rules](../compliance/cases/foundation/combat3), [play
  rules](../compliance/cases/foundation/play-rules), [mana
  rules](../compliance/cases/foundation/mana3) and [library
  steps](../compliance/cases/foundation/library4) take any supported
  filter and number.
- [Replacement effects](../compliance/cases/foundation/replacements3) and
  [events that name an object](../compliance/cases/foundation/event-objects)
  keep the object of the event in a record.
- [Keywords](../compliance/cases/foundation/keywords4), [ring and other
  designations](../compliance/cases/foundation/ring) and [digital
  mechanics](../compliance/cases/foundation/digital) use the ordinary
  instruction owners.

The supported pack is a directory of parts now
(`fixtures/cardpacks/supported-playtest`). A new card changes one part of
each index. The single file had a limit of 16 MiB.

The script runner no longer keeps its own copy of an open question. It
asks the engine for the open decision, so a script fails when it does not
answer a question. Its author and reader see the same question.

A payment planner that could not finish its search called a payable spell
unpayable: Craw Wurm with six Mana Confluences. Equal sources are one
group now, and a search that stops early assigns the sources directly.

The pack holds 18,968 supported cards, 8,960 more than before, and loses
none. The whole corpus ran on the native and the player view boundary with
the real gate: 44,953 cases, of which 8 foundation cases do not pass. Seven
of them name a card that the compiler still refuses. The eighth
(`foundation.token_copy.quoted_sacrifice`) also failed before this part.
No supported card creates a token copy with a quoted step ability.

The gate for verified cards now needs a foundation case that a reader has
judged for a shared mechanic of the card
([cited-nodes.tsv](../scripts/scenario-kit/cited-nodes.tsv)).

These checks still accept a fixed set of forms. Replace each one with a
general rule before widening it:

- library and hand: `split_source_set`, `wish_filter`, the look at the
  hand of another player, a seek that names one card, and the search of
  two zones
- history: a counter total by kind, actor and filter, two `Kicker`
  declarations with mana, and `KickedWith` against printed costs
- replacement: one target pair in `check_opponent_choices`, and the
  stored entry amount for "life paid"
- layers: perpetual and card-zone grants only for activated abilities,
  base power and toughness only for the card's own text
- combat: three block requirement forms, and "block a named attacker"
- players: "create unless" only for tokens of the controller, a coin
  loop up to 1,024 flips, and one vote for each player
- tokens: the recipe of a predefined token (rule 111.10) by cost and body
- play permissions: a special action that is exactly one play, and a turn
  limit that equals the number of cards.

#### Checks that still read a fixed form

Every admitted card uses the node path, and no code reads a card name or
printed text. These places still compare several nodes or instructions
with one fixed form. Replace each with a general rule before widening it.

- `frame.rs` tries several owners that accept one whole body:
  `hand_choice::entry`, `selected_move::entry`,
  `staged_choice::lower`, `choose::measured_draw`,
  `hands::resource_payments`, `clash::spell`, `mana::land_bonus` and
  `library_tops::counted_reveal`. "You may put a card from your hand onto
  the battlefield" passes through one of them on eight cards and refuses
  on 50.
- Payment modules that accept one arrangement of a payment and its
  result: `attached_payment`, `counter_stages`,
  `draw_settlement`, `conversion_payment`, `energy_payment`,
  `hand_resources`, `hand_resource_payments`, `inspection_placement`,
  `event_combat_cost`, `linked_payment`,
  `spent_x_payment` and `inspection_receipts`.
- `movement/library.rs` (`resumable_shuffle`, `resumable_edge_choice`),
  `simultaneous_sacrifice::leads`,
  `delayed_created.rs::register`,
  `operation/sacrifice.rs::sacrifices_created_at_end` and
  `objects.rs::entry_exile_receipt`.
- `frame/resume.rs` lists the sequences that can wait for a player in the
  middle of a resolution. `flow.rs` and `flow_optional.rs` have separate
  forms for one optional draw, life gain and a draw by the defending
  player. The general choice rule covers these. Remove them.
- `trigger.rs::check_damage_inputs` compares whole programs for older
  damage observers. `turn_history.rs` and `created_trigger.rs` have fixed
  recognizers for some counts and created death triggers.

#### Largest remaining dependency

Of 13,108 refused shapes, 7,502 have one cause. By AST type, the causes
are operations (1,672), abilities (783), object filters (670), expressions
(549), object references (352) and conditions (301). A variant that lowers
in some contexts and refuses in others blocks most shapes. Work through one
AST type at a time, and finish each variant or name its engine gap.

The largest single causes are perpetual effects (118) and conjure (64),
which are digital only, unlowered keyword actions (109), `Operation::PayCost`
(120), other mechanics (81), the event subject (58), and a decision within a
sequence (52).

CR 118.12 makes "if you do" a test of the choice to pay. A payment without
mana is then a test that the option is possible, a yes-or-no choice, an
object choice if the cost names one, and ordinary effects. Only mana needs
a new engine request.

#### Engine gaps found by the pilot cases

These gaps are older than the pilot.

- A payment recomputes its cost after each mana ability. Sacrificing a
  counted permanent for mana can then make the cost unpayable, although
  CR 601.2f locks it. Gust of Wind with Krark-Clan Ironworks shows this.
- An activated ability is not offered when only a mana ability with a
  sacrifice cost can pay for it. Tamiyo's Logbook with Ashnod's Altar
  shows this.
- Rebuilding the recipient root fails after a token dies to a trigger
  that captures the successor card. The game result is right. The
  Cauldron of Eternity and Patron of the Vein show this.
- An added combat phase during the ending phase returns
  `UnsupportedTurnBoundary`.
- A one-time skip is used before a continuous one without the choice of
  CR 616.1.
- A recipient history holds at most 1,024 facts for each game flow.
- A spell elects its kicker in the payment stage, after its targets,
  although CR 601.2b puts that choice first. Kicked spells with different
  targets stay refused.

### Hand limits, whole-hand discard and cast thresholds

On base `f6c9b716bf` three groups in the full node queue supplied 26 new
cards and 28 faces. The audit cleared 31 printed abilities across 23
shapes. Five of the abilities belong to cards with other blockers.
No previous admission, passing printed check or catalog hash changed.

- [Whole-hand discard](../compliance/cases/foundation/hand-restock)
  cleared four cards from rank 157. Three entered the catalog.
  Under CR 608.2c and 701.9, the draw reads the number of cards
  discarded by the same instruction. A land paid for retrace does
  not count. Library of Leng can put a discarded card back on top.
  Rebuild the placement from the controller's complete private hand
  before applying a replacement or drawing.
- [Maximum hand size](../compliance/cases/foundation/hand-limits)
  cleared 12 cards from rank 636. Nine entered the catalog. CR 613.11
  puts changes in timestamp order. The last fixed or unlimited value
  supersedes earlier effects. Later adjustments add to a finite value.
  Cleanup computes the excess under CR 514.1 with two linear scans of
  live restrictions. Eight cards witness `HandSizeRule::Adjust`.
- [Cast triggers](../compliance/cases/foundation/cast-threshold)
  cleared 19 cards from rank 603. Fourteen entered the catalog,
  including five that also reported a source binding at rank 27.
  The observation uses the spell on the stack under CR 202.3e and
  601.2i. It includes
  the chosen X and ignores casting discounts. Countering the spell
  leaves its cast trigger on the stack.

The hand-size encoding preserves fixed limits and unlimited. Player
tags 3 and 4 select opponents and all players. The signed adjustment
uses a separate range based at 2^32. Cast observation tag 198 carries
an inclusive lower bound. The previous tags retain their meanings.
At P32, C4 and L200, the cast check uses one event reference and the
discard uses the existing bounded hand movement and draw plan.

All 71 focused cases passed in Native and PlayerView. The 30 new
foundation cases cover all 26 new cards. The 80-card witness pack
renders completely. Five new cards differ from a single Oracle text
field because of reminder text or Adventure layout. The separate
review queue retains both faces of each Adventure card. Rebuilding
the verified pack reproduced its bytes, evidence and rules text report.

### Cycling costs and discard triggers

On base `9fc59bd579`, the first 64 rows of `node-queue.tsv` held
895 shapes whose remaining refusals shared a single signature.
Scanning the full queue found a group of 39 shapes on 40 cards at
rank 151. That contract, `EventSpec::Discard` with one unfiltered
discard per card, had 118 cards in total. After lowering cycling,
44 still report it, 28 have other blockers and 46 entered the catalog.
The batch cleared 50 printed abilities across 49 shapes. Four of the
abilities are on cards with other blockers. `DiscardKind::Cycling`
has its first witness.

[Printed cycling cases](../compliance/cases/foundation/cycling-events)
cover the following rules.

- The activation origin distinguishes cycling and typecycling from
  Channel and other discard costs under CR 702.29a and 702.29e–f.
  Paying that cost produces one discard with cycling provenance.
  General discard observers still see one event under CR 702.29d.
- A battlefield observer checks the player who discarded the card.
  The card's own trigger uses the new incarnation in the zone where
  it arrived under CR 702.29c. Dryad Militant sends Renewed Faith to
  exile and its life trigger still resolves.
- The trigger goes above the cycling ability under CR 603.3. Stifle
  can counter the cycling draw without canceling the life gain.
  Savai Thundermane takes its target only after its controller pays.

The activation disposition uses catalog tag 4 and the trigger filter
uses tag 7. Event and checkpoint discard cause 4 carries the same
meaning through hash, replay and recipient cost comparison. Rebuild old
packs to distinguish cycling from ordinary source discards. At P32,
C4 and L200, processing the cost inspects the actual successor and
its abilities. It adds no search of hands, graveyards or event history.

The full audit found no lost admission or passing printed check. All
291 previous cards whose hash changed have a typed cycling declaration.
The replay of 602 existing cases includes all 193 affected verified
cards and eight generated instances. The 59 new foundation cases
include all 46 new cards. All 661 cases passed on Native and PlayerView.
The 46 cards and 46 faces enter the separate review queue.

Of the other 98 previously admitted cards, eight have direct cases.
A separate pass exercised 94 activations on the other 90 cards. It
covered both typecycling options on four cards and simultaneous
madness and cycling triggers on Ichor Slick. All 94 temporary checks
passed on each boundary. They do not confer verified status.

Rebuilding 75 packs refreshed 621 cycling records without changing
membership or order. The supported pack remains 7,208,668 bytes and
renders the same rules text. The focused Rust runs passed 1,807 compiler tests,
134 engine tests, 21 content tests and 23 wire tests. Structure and
architecture checks passed with the middle tier refresh deferred.

### Delayed return from exile at the next end step

On base `7cd1ae824a`, rank 41 in `node-queue.tsv` was
`ObjectSet::Transition` with the move arrivals binding. Its group in
`work-groups.tsv` held 45 cards and all outstanding refusals for
42 shapes. Of the 120 cards reporting the binding, 66 still report
it, 24 have other blockers and 30 entered the catalog. The batch
cleared 39 printed abilities across 37 shapes. Nine of those abilities
are on cards still awaiting admission. The schema form count held.

[Delayed arrivals](../compliance/cases/foundation/delayed-arrivals)
link the next end step to the result of one exile move. A replacement
can redirect an arrival under CR 614.6. Keep only public nontoken
exile arrivals, in receipt order. A token cannot return under CR 111.8.
Resolve the linked trigger once under CR 603.7. Recheck the exact
objects in exile under CR 400.7 and 603.7c. Move them simultaneously
under their owners' control, tapped when specified. A card that left
exile and returned has a different identity.

The delayed body uses the ordinary node compiler with one object set
parameter. The catalog checks the producer, link, capture tag, end
step and consumer. The existing scheduled object references carry
the set across checkpoints and recipient roots. No wire tag changed.
Koya's additional payment, Argent Sphinx's controller binding and
Otherworldly Journey's entry counter still require separate work.

At P32, C4 and L200, filtering visits each of N arrivals once and
uses a hash set for duplicate detection. The test visits 50, 200 and
800 arrivals and retains 25, 100 and 400 respectively. Validating K
retained references uses O(K log K) comparisons. The return uses
at most K owner queries and K move proposals.

All 30 new cards have printed foundation witnesses. All 44 new cases
and the broader set of 355 cases including those 44 passed on Native
and PlayerView with a 296-card pack for the broader set. The focused
runs passed 1,838 compiler tests and 160 engine tests. Structure and
architecture checks passed with the middle-tier refresh deferred.
The full runtime audit preserved every prior admission, compiled hash
and passing printed check. The 30 cards and 31 faces await separate
card verification.

The first 64 queue rows went from 999 to 962 cards with one contract
and from 961 to 924 with one signature. The refreshed groups contain
all remaining refusals for 895 shapes in those rows and 7,275 across
the full queue. Rank 151 still has 39 cycling shapes that require the
activation identity. The
[exile count issue](oracle-grammar-cutover.md#count-cards-exiled-this-way)
concerns a separate use of move arrivals. Those counts require the
destination at commit even if the object has since left exile.

### Starting life, source counters and a land after a draw

On base `adeda47bd4`, the first 64 rows of `node-queue.tsv` held
1,005 cards with one refusal contract. Joining the Oracle IDs to
`work-groups.tsv` found 967 with a single signature. All 14 new
admissions came from that group. The refreshed counts are 999 and 961.

| Previous rank | Contract | Cards before | Sole contract before | Cards after | New admissions |
| ---: | --- | ---: | ---: | ---: | ---: |
| 23 | Count counters after a change | 21 | 9 | 13 | 5 |
| 36 | Starting life | 10 | 4 | 0 | 3 |
| 57 | Decision within a sequence | 396 | 126 | 389 | 6 |

Eighteen printed checks cleared across 17 shapes. Doctor Strange,
Surgeon, The Endstone, The Magic Mirror and Out of the Tombs cleared
one each but still have other blockers. The latter two supply the
first Knowledge and Eon counter witnesses. Cecil, Dark Knight still
needs a damage controller and total binding.

- [Starting life](../compliance/cases/foundation/starting-life)
  reads the requested player's setup total under CR 103.4 and 119.1.
  Query tag 114 takes a player and returns an integer. Programs using
  it require the new reader. Test different setup totals at identical
  current life. Check thresholds again on resolution and resume the
  selected draw branch across replacements.
- [Source counters](../compliance/cases/foundation/source-count-after-placement)
  link one positive, fixed placement to a following controller draw,
  mill or token amount of the same counter kind under CR 608.2c.
  Guard the placement by battlefield presence. Read the committed
  count or the original object's last known information under
  CR 608.2h. A permanent that returns is a new object under CR 400.7.
  Dredge can replace the second draw or a draw after the source left.
- [Land entry](../compliance/cases/foundation/draw-hand-entry) offers
  a private selection from the controller's current hand after a
  fixed draw finishes. An existing land and a newly drawn land are
  both eligible. Putting a land onto the battlefield this way leaves
  the land play available under CR 305.4.

No matcher or alternate evaluator was needed. At P32, C4 and L200,
the setup read is one player lookup. The source check, placement
proposal and post-placement read each use one object. The existing
region selector filters the controller's hand once and sorts only
the eligible IDs. With 50, 200 and 800 cards in each hand, it visited
50, 200 and 800 candidates, collected 25, 100 and 400 lands and made
zero proposal queries. The test compared the IDs with a direct filter.
There is no new index or cache.

Commits `47471a5ee0`, `6f75efa398` and `c9252bc003` passed
1,843 focused compiler, 324 engine and 136 rules tests. The combined
278-card pack included all 14 admissions. Each has a direct printed
case. The broader 356 cases and the final 35 new cases overlap by 33,
giving 358 distinct passes on each boundary. The compiler module split
preserved the pack and evidence byte for byte. Structure and architecture
checks passed with the middle-tier refresh deferred. All earlier printed
passes, admissions and compiled hashes held. The 14 cards and 15 faces
await separate card verification.

To check the reach of the shortlist, join the refreshed queue to all
single-signature groups. Split a group by queue row when a dispatcher
has distinct typed children. Count a shape only if every remaining
refused instance belongs to that group. This finds 7,293 shapes in
the full queue, including 929 in the first 64 rows. These are upper
bounds. Operands in the same group may need different bindings.

Rank 41 has 42 such shapes on 45 cards. A delayed trigger must
return the cards that actually entered exile under their owners'
control. Rank 151 has 39 on 40 cards. Cycling triggers need to
distinguish cycling from other discards and identify the card
discarded to pay the cost. Rank 548 has 17
on 27 cards, including reductions for noncreature spells and spells
cast from a graveyard. Rank 3 still needs subtype history for all
qualifying deaths. Rank 56 includes a named search across private
and public zones.

### Printed ability labels and combat counters on the dealer

On base `e148d31f77`, 1,010 cards had just one refusal contract in
the first 64 rows of `node-queue.tsv`. The join to `work-groups.tsv`
found 972 with one signature. All five combat admissions came from
that group. The refreshed counts are 1,005 and 967.

Rank 30, `ObjectRef::EventSubject` with the event subject binding,
fell from 204 to 197 cards. Sixteen originally had that contract
alone. Seven printed checks cleared across four shapes. Duchess,
Wayward Tavernkeep and Cazur, Ruthless Stalker still have other
blockers.

- [Combat counters](../compliance/cases/foundation/combat-hit-dealer)
  bind each hit to the creature that dealt it under CR 603.2c.
  Necropolis Regent uses the amount after prevention. Rakish Heir
  filters for Vampires. Separate hits work in either trigger order.
  If the attacker leaves and returns, the new permanent receives no
  counters from the earlier hit under CR 400.7.
- [Printed labels](../compliance/cases/foundation/presentation-label)
  resolve a separate admission problem found through `cards.tsv`.
  A keyword hint can name an ability word or flavor word under
  CR 207.2c and 207.2d. Require an exact label on the selected AST,
  keep the printed label with its ability and lower the ability.
  Restore the printed order of the remaining keywords. Githzerai
  Monk keeps flash and flying and can enter on the opponent's turn.

All 101 label admissions already passed the printed checks on the
previous audit. Twelve needed node work in earlier batches, and
89 passed those checks at the 0.25.0 baseline. They explain the
difference between the admission and shape counts. The audit used
unchanged sources. All 101 retained their labels without duplicate
keyword lines and matched the diagnostic compiled hashes from
omitting only those hints. Falcon, Winged Wonder still needs Surveil.
The newly admitted cards supply the first witnesses for
`SubType::Gith` and `SubType::Inquisitor`.

At P32, C4 and L200, combat collection borrows the dealer on each
hit and skips capture lookups on an empty result. It adds no history
scan. The compiler builds a label set only for an unrecognized hint.

Commits `cdf414d5d8` and `af807f588d` passed 266 cases on each
boundary, including 26 new printed cases. All 106 new cards loaded
in the combined pack. Fifteen have direct cases. The other 91 are
label admissions. All 106 enter the separate card review queue.
The 2,235 focused compiler and engine tests passed, as did the
structure and architecture checks with the middle-tier refresh
deferred. Every previously passing printed check, admission and
compiled hash held against the previous audit and the 0.25.0 base.

Next, check source counters after placement at rank 23, starting
life at rank 36 and optional decisions after a draw at rank 57.
Name comparisons need a dynamic selector with a bound reference.
Alternative costs need a record of how the spell was cast.
Unleash needs independent entry decisions and a blocking restriction.

### Combat damage per hit and X on source entry

On base `884de3efa4`, the first 64 rows of `node-queue.tsv` included
1,016 cards with one refusal contract. Of those, 978 had a single
signature in `work-groups.tsv`. All 12 new admissions came from
that group. The refreshed first 64 rows have 1,010 cards with
one contract, 972 with one signature.

| Prior rank | Form and binding | Cards before | Sole contract before | Cards after | New admissions |
| ---: | --- | ---: | ---: | ---: | ---: |
| 7 | `Expr::EventAmount` for combat damage | 88 | 5 | 78 | 5 |
| 24 | `Expr::CastX` on source entry | 19 | 9 | 2 | 7 |

Twenty-one printed ability checks cleared, including nine on cards
with other blockers. Venarian Gold still has other blockers, but its
entry ability now supplies the first witness for `CounterName::SleepCounter`.
Kangee, Aerie Keeper still needs X from its kicker payment under an
intervening condition. It now reports the missing trigger binding.

- [Combat damage](../compliance/cases/foundation/combat-hit-amount)
  retains the positive amount dealt after prevention for each source
  and player. Starwinder tests separate draw decisions in either
  trigger order. Shroofus Sproutsire filters the damage source by
  subtype. Scepter of Celebration uses the equipped creature's hit.
- [Source entry](../compliance/cases/foundation/entry-cast-x) reads
  the chosen X from the spell's last known information, or zero when
  the permanent entered without being cast. The trigger keeps X
  after the source leaves. The Goose Mother rounds up the Food count.
  Awakened Awareness tests the enchanted object's type before setting
  base power and toughness, then applies counters.

At P32, C4 and L200 each observed hit uses at most one extra integer.
Entry reuses the spell lookup for Ravenous. Neither change scans
history or adds an index. Catalog capture tag 32 requires the new
reader. Previous tags retain their encoding.

The 183 cards with clear printed checks need a separate review of
`cards.tsv` and the runtime diagnostics. Of the 127 with only
`unsupported_keyword` diagnostics, 102 have an exact top-level
`WithPresentation` label for every rejected keyword. These include
Exocrine and Zoanthrope. In a diagnostic run with only those labels
removed from the keyword metadata, 101 of the 102 loaded. Falcon,
Winged Wonder still failed its Surveil check. None counts as a new
admission here. Check the labels against the selected reading and
require the underlying abilities to lower on the unchanged sources.

Rank 11 needs a receipt for life actually lost by a targeted player.
Group discards inside a sequence need to preserve the surrounding
effects across the pending decisions. For the next unwitnessed forms,
check name comparisons at resolution, alternative cost elections and
the independent entry and blocking rules of Unleash.

Together, `2231c8fe86` and `4c313e7ed6` passed 194 cases on each
boundary, including 36 new printed cases. All 2,405 tests in the focused
compiler and engine runs and the content library suite passed. The structure
check passed, as did the architecture check with the middle-tier
refresh deferred. No previously passing printed check, admission or
compiled hash regressed against the previous audit or the 0.25.0 base.
All 12 new faces enter the separate card review queue.

### Optional returns, hand placement and delayed token exile

On base `dde834ad1b`, the first 64 rows of `node-queue.tsv` included
1,034 cards with one refusal contract. Joining those Oracle IDs to
`work-groups.tsv` found 996 with one signature and 38 with several.
The three selected rows had 49, 56 and 30 cards respectively with
that row as their only contract. All 18 new admissions came from
the single-signature group.

| Prior rank | Form and binding | Cards before | Cards after | New admissions |
| ---: | --- | ---: | ---: | ---: |
| 43 | `ObjectSet::Transition` for committed move arrivals | 126 | 120 | 4 |
| 59 | `Instruction::Optional` for placement from hand | 110 | 97 | 10 |
| 60 | `ObjectSet::Created` for delayed exile | 127 | 120 | 4 |

Twenty-one printed ability checks cleared. Soulherder, Monster Manual
and Angelic Favor each cleared one check and still have other blockers.
Stormsplitter now reaches a separate refusal for lowering
`TokenRecipe::Copy`. The refreshed first 64 rows have 1,016 cards
with one contract, of which 978 have one signature. All 18 new faces
enter the separate review queue.

- [Optional returns](../compliance/cases/foundation/optional-return)
  use one decision for a sequence of moves. Only committed arrivals
  can return. Felidar Guardian returns a borrowed creature under its
  owner's control. Restoration Angel returns it under the ability
  controller's control. Targets are chosen before the decision.
- [Placement from hand](../compliance/cases/foundation/hand-placement)
  uses a private choice of up to one card of the named type on
  resolution. Llanowar Scout can put a land onto the battlefield
  after a normal land play. Skyshroud Ranger retains its timing
  restriction. Elvish Piper can put Elvish Visionary onto the
  battlefield and trigger its draw.
- [Delayed exile](../compliance/cases/foundation/created-at-end)
  retains the exact tokens created by each spell or trigger. Copies
  from replicate and conspire produce separate delayed triggers.
  When an earlier token leaves, a later query and target conversion
  must clear the previous iteration's invalid output. Feral Lightning
  covers both a missing first token and a missing middle token.

At P32, C4 and L200 the optional action reuses its resolution frame.
The hand choice examines one hand. Each delayed trigger retains and
visits only its own bounded list of created objects. These changes
add no history scans or indexes.

In the refreshed queue, counting discards this turn at rank 3 needs
a count that survives replacements and later zone changes. Rank 6 needs the
lethal threshold at the time damage was dealt. Full toughness alone
cannot measure excess damage to a creature with damage already
marked. For rank 7, test whether the existing typed amount input
can preserve one positive combat hit per source and player.

Commits `5c84c2917f`, `cbc6259363` and `e2102ebe42` passed 323 cases
on each boundary, including 38 new printed cases. The batch also
refreshed the schema 241 Flamecaller fixture, checked repeated
investigation after a tap effect through a cardpack round trip and
split large helpers to pass the workspace structure check. The final
runtime audit matched all 39,248 records byte for byte. The compiler,
content, protocol and rules library suites and focused engine tests
passed 3,210 checks. The release capacity gate is ignored in this
profile. The architecture check passed with the middle-tier refresh
deferred. No previously passing printed check, admission or compiled
hash regressed.

### Entering permanents, discarding players and draw ordinals

On base `bd78acd428`, the first 64 rows of `node-queue.tsv` included
1,046 cards with a single refusal contract. Joining their Oracle IDs
to `work-groups.tsv` identified 1,008 with one signature and 38 with
several. The two rows below covered 326 distinct cards across all
operands. Only 36 had one of these rows as their sole blocker. All 14
new admissions came from those 36.

| Prior rank | Form and binding | Cards before | Cards after | New admissions |
| ---: | --- | ---: | ---: | ---: |
| 30 | `ObjectRef::EventSubject` for an entering permanent | 215 | 204 | 9 |
| 64 | `PlayerRef::EventSubject` for a discard or numbered draw | 111 | 104 | 5 |

Eighteen printed ability checks cleared. Sword of the Squeak,
Quintessential Katana, Entropic Battlecruiser and Ian Malcolm,
Chaotician each cleared one check and still have other blockers.
All 14 new faces enter the separate review queue. The refreshed first
64 rows have 1,034 cards with one contract, of which 996 have one
signature. The player binding moved to rank 65.

- [Chosen discards](../compliance/cases/foundation/chosen-discard-placement)
  preserve the selected hand cards for the next Library of Leng
  decision. The player can put one of two cards discarded to Mind
  Rot on top of the library. A card kept in hand cannot be placed
  there. The engine preserves the pending choice after rejecting an
  illegal placement.
- [Discard triggers](../compliance/cases/foundation/discarding-player)
  capture the player whose hand the card left. Catalog tag 31 adds
  this capture. Existing tags retain their meanings. Megrim sees
  discarded cards placed on top of the library. Healing Salve
  prevents its damage and leaves Liliana's Caress life loss intact.
- [Numbered draws](../compliance/cases/foundation/ordinal-player)
  retain the drawing player at a positive ordinal. Princess Irulan
  Corrino distinguishes each opponent's second draw from her
  controller's second draw.
- [Entry triggers](../compliance/cases/foundation/entry-subject)
  bind the new battlefield object for an attachment or optional
  counter placement. Ronin Warclub can attach to Elvish Lookout
  despite shroud. If the entrant leaves in response, the Warclub
  stays on its previous host.

At P32, C4 and L200 these operations read the player or object from
one event. A pending hand choice reuses the selected discard set and
its chooser. Neither change adds a history scan or index.

At rank 29, a resolving spell that exiles itself needs a distinct
source binding and a finalization check after the move commits.
Juniper Order Ranger needs separate checks on the entrant and source
so either can receive a counter after the other leaves.

Commits `f25a5ac9b4`, `377fc0af72` and `a9a71ac762` passed 825 cases
on each boundary, including 46 new printed cases. The batch used
focused Rust tests, the complete protocol and rules library tests and
the architecture check with the middle-tier refresh deferred.
No previously passing printed check, admission or compiled hash
regressed.

### Death trigger subjects, numeric filters and static spell counts

On base `fa391248a8`, the first 64 rows of `node-queue.tsv` included
1,066 cards with one refusal contract. Grouping by the first refused
node missed additional sets of nested variants on 38 cards. Joining
the Oracle IDs to `work-groups.tsv` separates those cards from the
1,028 with one signature. Check the actual operands on each printed
face. Keep cards with several signatures in the compiler probe.
After this batch, the first 64 rows include 1,046 cards with one
contract. Of those, 1,008 have one signature and 38 have several.

| Prior rank | Form and use | Cards before | Cards after | New admissions |
| ---: | --- | ---: | ---: | ---: |
| 1 | `Expr::ObjectProperty` on a dying creature | 169 | 167 | 2 |
| 41 | `ObjectFilter::AllOf` on a trigger subject | 533 | 507 | 12 |
| 42 | `Condition::Compare` on a static ability | 188 | 175 | 6 |

The counts cover each contract across all operands. Nineteen of the
new cards had one signature. Bounty Board also needed the event
subject for the dying creature's controller. Seven of the 27 printed
ability checks that cleared belong to cards with other blockers.
All 21 newly admitted faces enter the separate review queue.

- [Targeted death triggers](../compliance/cases/foundation/death-subject)
  bind the battlefield predecessor and one announced target separately.
  Death's Presence uses the last power even if the graveyard card moves
  again. Returning the target to hand prevents the counters. Dying Wish
  uses the enchanted creature's last power for both life changes.
- [Numeric death filters](../compliance/cases/foundation/death-numeric)
  check power, toughness, mana value or a named counter on that
  predecessor. Sultai Flayer counts itself and another qualifying
  creature dying simultaneously. A single merged permanent contributes
  at most once. Bounty Board identifies the opponents of the creature's
  last controller even when the Board has a different controller.
- [Static spell counts](../compliance/cases/foundation/static-spell-count)
  use the current controller's total or qualified casts this turn.
  A countered spell counts. Changing control can change the result.
  Casting the second spell after attackers are declared prevents a
  block on Illvoi Infiltrator. Casting the first at that point leaves
  it blockable. The separate attack restriction on Silburlind Snapper
  remains unsupported.

At P32, C4 and L200 each numeric filter reads the snapshot for one
departure. The guard for a spell count reads one existing turn counter
after resolving control. Neither path scans the event history or
adds an index.

Commits `ebc037e18a` and `967e9b9778` passed 318 cases on each
boundary, including 57 new printed cases. No previously passing
printed check, admission or compiled hash regressed.

### Draw thresholds and simultaneous discard

On base `5aee49f5a3`, three rows of `node-queue.tsv` identified
printed examples with compatible operands. Joining the Oracle IDs in
`work-groups.tsv` to the published ASTs distinguished these groups
from other uses of the same nodes. For example, 101 cards had only
the static comparison refusal. Nine shared the same draw threshold.
Both player sets could use the same hand selection procedure.

| Rank | Refusal | Cards before | Cards after | Admissions |
| ---: | --- | ---: | ---: | ---: |
| 42 | `Condition::Compare` on a static ability | 197 | 188 | 9 |
| 61 | `PlayerSet::OpponentsOf` | 56 | 52 | 2 |
| 62 | `PlayerSet::All` | 49 | 32 | 12 |

The three rows count cards reaching each refusal. A card can have more
than one refusal or expose a later one. Of 28 printed ability checks
that cleared, five belong to cards with other blockers. All 23 new
faces enter the separate review queue.

- [Draw thresholds](../compliance/cases/foundation/static-draw-count)
  compare the current controller's turn counter with a constant.
  The source's controller comes from the control layer, so a change
  of control can change the result. Enduring Renewal replacing a draw
  keeps Eyekite at its printed power. A second draw after attackers
  are declared prevents a block on Tome Anima. A first draw at that
  step still permits the block. The guard uses the existing static
  contribution and combat restriction paths.
- [Group discards](../compliance/cases/foundation/group-discard)
  generalize the opponent trigger program to spells and activated
  abilities, with a second player set for everyone. A whole mandatory
  discard with a positive constant count collects private choices in
  turn order before moving the cards together. Random discards, mixed
  instructions and other player sets stay outside this program.
  Checkpoints cover both players using Library of Leng and a chooser
  conceding before or after another player has chosen. Recipient
  export, wire validation and independent roots retain the spell or
  ability that owns the choices. Random placement still requires a
  spell.

At P32, C4 and L200, the static guard reads one turn counter after
controller resolution. It scans no draw history. The hand selection
test replays all five prefixes with four players choosing three cards
each. It reads each hand once per reconstruction and builds 200, 800
and 3,200 candidate entries at 50, 200 and 800 cards per hand. The
existing collector checks each selected card against its hand and
earlier selections. For fixed player and discard counts this work
grows linearly with hand size. The completed choice produces one
simultaneous discard batch. Neither change adds a cache or index.

Commits `89a3ab88d4` and `7fc1eff4ff` passed 301 cases on both
boundaries, including 57 new printed cases. The repeat runtime audit
matched all 39,248 records byte for byte. No earlier admission or
catalog hash changed.

Higher-ranked work still needs specific inputs. Rank 24
`Expr::CastX` needs a capture from the predecessor spell at entry.
Reading the permanent later would lose the chosen X. The refreshed
queue also points to these prerequisites.

- Rank 3 needs event-time land entry and discard records. Gaining
  control of an existing land cannot count as an entry. A later zone
  change must not erase a discard.
- Rank 6 needs the lethal amount for an excess damage result, including
  damage already marked and deathtouch. Raw toughness is insufficient.

### Death filters, life totals and cast mana value

On base `b2c444ff7b`, ranks 1 and 3 in `node-queue.tsv` were
`Expr::ObjectProperty` and `Expr::EventHistory`. Joining the queue to
`work-groups.tsv` by Oracle ID identified nine cards whose only
reported contract read an event subject's mana value. Seven now
compile. The Frightful Four also needs a binding for the caster.
Keeper of Secrets clears its printed node checks. Catalog assembly
still rejects its “Symphony of Pain” label. Die results ranked
second and appeared on 51 cards, each with another reported contract.

The property row fell from 188 to 169 cards and the history row
from 178 to 159. These changes cleared 33 printed ability checks,
including 11 on cards that still have other blockers. Seven admissions
use the spell property and 15 use history.

- [Filtered deaths](../compliance/cases/foundation/filtered-deaths)
  count each creature that died this turn once. The history retains
  its controller, effective owner and token status just before it
  left the battlefield. A borrowed creature can count for Denethor
  and for its owner's Caller of the Claw. A dead Soldier token counts
  for Body Count and is excluded by Rise of the Dread Marn. Vile
  Redeemer requires payment before creating Scions.
- [Life gained this turn](../compliance/cases/foundation/life-total-after-gain)
  includes a preceding life change on the same controller during
  resolution. Fortifying Draught uses the actual gain after prevention
  or replacement. Taking damage leaves earlier gains in the total.
- [Cast mana value](../compliance/cases/foundation/cast-mana-value)
  reads the spell identified by a cast trigger. When a response
  counters Blaze, Erratic Cyclops still uses the chosen X from the
  spell on the stack. Manaplasm uses that same object for both reads.
  Target selection and the optional choice on resolution remain
  separate for Cloudhoof Kirin.

At P32, C4 and L200 the death query makes one pass over the game's
retained history and reads one snapshot per death receipt in the
current turn and flow. The structural test checks 50, 200 and 800 receipts
for all five filters. The life total reuses the existing staged query.
A cast trigger binds one spell reference regardless of player,
permanent and library counts.

Commits `7cc0d0d772`, `e466442f4f` and `1e080a9520` passed
the architecture check, 1,436 selected compiler tests, all 136 rules and
27 protocol tests, and 1,005 selected engine tests with scan profiling.
All 231 cases passed on both boundaries, including 48 new printed
cases. All 22 admissions await the separate verification pass.

### Optional fights and life amounts

On base `3a8361f082`, ranks 6 and 23 in `node-queue.tsv` were
`Expr::EventAmount` and `ObjectRef::Target`. The latter row covered 492
cards. Of its 26 cards with no other missing contract, 19 shared the
optional fight operand. Life amounts admitted nine cards. Target
binding now blocks 460 cards, down from 492. Event amount binding
blocks 88, down from 104. A card can move to a later refusal after
one binding succeeds. Eleven more ability checks cleared on cards
with other blockers.

- [Optional fights](../compliance/cases/foundation/optional-fight)
  bind the second fighter to a group of at most one legal permanent.
  Choosing none leaves earlier instructions intact. Primal Might uses
  the announced X. Struggle for Skemfar and Abomination, Terrifying
  Titan use power after placing the counter. If a fighter leaves,
  neither creature deals fight damage. The same lowering covers the
  enchanted creature, the source and a separately targeted creature.
- [Life amounts](../compliance/cases/foundation/life-amount)
  bind the positive difference between the committed totals after
  replacements. Ageless Entity counts the increased gain. Two copies
  of Sunbond grant independent triggers to the enchanted creature.
  Sanguine Bond keeps the amount while choosing an opponent. Vilis
  draws for damage and life payments. Transcendence gains twice the
  amount lost even when damage put its controller below zero.

At P32, C4 and L200 the fight loop visits zero or one target. A life
change computes one checked difference. The observer examines current
battlefield abilities, reusing the combat trigger lookup to count
matching printed and granted instances. Both paths extend the existing
node owners. There was no whole-ability matcher to retire. Neither
path scans turn history or libraries. Catalog tag 30
is `LifeGained`. Existing constant triggers keep their empty payloads.
Direct reads of life lost reuse tag 3 without repeating instructions.
The recipient uses the existing integer representation.

Commits `4290f1e094` and `5d06b8311c` passed the architecture check,
all 136 rules and 27 protocol tests, 1,433 selected compiler tests,
137 content tests and 1,003 engine tests with scan profiling. The 168
paired cases include 34 new printed cases. After sharing trigger
instance lookup, all 64 focused engine tests passed. All 168 cases passed
again on both boundaries. The 28 admissions await card verification.

### Counter removal results and paid object properties

On base `2db4da591e`, the first two rows of the ranked queue were
`Expr::CountersRemoved` and `Expr::ObjectProperty`. Three cards now
use the removal result. Nine more can read a single paid object's
properties. A further three printed abilities cleared on cards that
still have blockers. One is Wick, the Whorled Mind's activated ability,
which supplies the first Snail witness.

- [Counter removal](../compliance/cases/foundation/counter-receipt)
  reuses the counter change proposal. A later read of the same result
  requests an integer output. The instruction cursor binds the actual
  number removed after staging. The step accepts its own resolution
  marker and at most one change to the exact recipient and counter
  kind. Multiple recipients, multi-kind removals and aggregated
  receipts remain unsupported. Programs without a reader retain
  their ordinary proposal and encoding.
- Take draws for the counters that Give put on their shared target
  when fused. An illegal sole target prevents resolution. Leeches
  removes only the target player's poison counters. Bounty of the Luxa
  draws if its source left before the trigger resolved, even if that
  enchantment previously had flood counters. Its mana branch requires
  positive removal.
- [Paid object properties](../compliance/cases/foundation/paid-properties)
  use the exact component's stored pre-move characteristics. The cost
  retains its type, subtype and controller requirements. Airdrop Condor
  reads the sacrificed Goblin's modified power. Forge Armor and
  Mercurial Chemister read mana value, including zero. The cases also
  exercise a mana ability, a Boast activation and token creation.

The receipt occupies one integer register. At P32, C4 and L200 the
runtime examines at most two events without a board, history or player
scan. The compiler finds the named proposal on first use and reuses its
output. The property reads use the existing payment snapshot. No new
wire tags or card-specific dispatch are required.

Commits `1a8bc34dfc` and `577b110461` passed the architecture check,
all 136 rules and 27 protocol tests, 1,269 selected compiler tests and
813 engine tests with scan profiling. The 210-case packet and two
response cases passed on both boundaries, including 27 new printed
cases. No previously admitted card changed its compiled hash.

### Party size, equipped creatures and opposing permanent conditions

On base `22755f3ed7`, rows 23, 25 and 43 of the node queue exposed
new uses of `ObjectFilter::State`, `Expr::PartySize` and
`Condition::Compare`. The old compiler refused these operands. No
matcher remained to remove.

- [Party size](../compliance/cases/foundation/party-size) uses query
  tag 112 for the ability controller. The cost and effect paths share
  a maximum assignment of four roles to distinct creatures. The query
  reads current characteristics and stops at a full party. Duplicate
  roles, a Rogue Warrior, changeling and removal in response distinguish
  it from a count of matching types. In a three-player game, Malakir
  Blood-Priest gains the party size once while both opponents lose it.
- [Equipped creatures](../compliance/cases/foundation/equipped-subject)
  use static relation tag 16. An Equipment can have a different
  controller than the creature. Read types before ability grants and
  exclude phased-out attachments. Attaching an Aura, moving Equipment
  and changing control test the predicate independently. Earlier
  relation and query tags are unchanged. Unknown tags remain errors.
- [Opponent conditions](../compliance/cases/foundation/opponent-permanent)
  reuse a live permanent set when the condition requires at least one
  matching permanent controlled by at least one opponent. Negating the
  test covers zero opponents with a match. Counting two qualifying
  opponents or requiring two permanents per opponent still needs
  separate counts. The compiler checks the bound player explicitly.

For L200 and C4, the party query replaces a vector of masks and a scan
of all games with one battlefield pass and 16 reachable role subsets.
It visits 50, 200 and 800 candidates for repeated single-role creatures
and four for creatures with all roles. Exhaustive assignment checks all
4,096 combinations of three masks. For P32, the opponent condition
uses one battlefield set without a scan for each player. The new reads
add no proposals.

The characteristic index builds a host-to-attachment lookup on demand
from the current game's relations. It stores one source per attachment,
leaving control, phasing and type checks live. At 50, 200 and 800 hosts
with one attachment and one unrelated pairing each, the scan visits
100, 400 and 1,600 relations respectively. Checked mode compares the
index with a complete relation scan. A branch and rollback test covers
invalidation when the relation changes.

The focused packet and three additional cases cover 265 distinct cases
on both boundaries, including 34 new printed cases. The review queue
gained 20 cards. Earlier compiled hashes are unchanged.

Commits `432f164f4e`, `22055b8beb` and `4aea10df09` passed the architecture
check, all 135 rules and 27 protocol tests, plus 1,084 selected compiler,
114 catalog and 588 engine tests. The engine run enabled scan profiling.

### Turn counts, graveyard types and object properties

On base `9f90009b21`, `075fe5cae6` extends `Expr::ObjectProperty` and
`dee7b29e69` extends `Expr::EventHistory` and `Expr::CountDistinct`.
These were rows 2, 4 and 9 in the ranked node queue. All three had previous
witnesses. These operands used to be refused and have no matcher to
retire. Query tags 110 and 111 append the controller's spell count and
single-graveyard card type count. Earlier encodings are unchanged.

- [Cast history](../compliance/cases/foundation/cast-count) uses the
  total or a recorded spell class. [Intervening conditions](../compliance/cases/foundation/history-trigger)
  check the controller's turn again at resolution. The
  [life total cases](../compliance/cases/foundation/life-gain-pump)
  read actual gains twice before applying a change. History reads
  after effects and inside player loops remain outside this extension.
- [Graveyard type counts](../compliance/cases/foundation/graveyard-type-count)
  take the union across one player's cards. The
  [trigger recheck](../compliance/cases/foundation/graveyard-trigger/recheck.mtg)
  removes two types with one response.
- [Entry triggers](../compliance/cases/foundation/entrant-property)
  read the observed object's current or last known characteristics.
  A missing incarnation still fails the query. A known object without
  toughness supplies zero. [Sacrifice costs](../compliance/cases/foundation/paid-object-property)
  preserve the single mandatory input and its printed cost position.
  The tests distinguish another creature, an artifact or creature,
  and a creature controlled by an opponent.

For P32 and C4, cast counts read the existing turn tally in constant
work. Each life gain query visits 50, 200 and 800 history facts in
the corresponding fixtures. Two modifiers can each read that total.
Trigger and payment properties use one object per read. For L200, the
shared graveyard traversal visits 50, 200 and 800 candidates for exact
counts and stops after two on the alternating two-type threshold
fixture. It stores at most the distinct card types. Each query emits
one scalar and no proposals. There is no new index or cache. The
178-case packet and four additional printed cases passed on both
boundaries. The focused compiler, catalog and engine runs passed
1,081, 113 and 504 tests. All 135 rules and 27 protocol unit tests
passed. Admission adds 42 faces to the separate review queue.

### Activation checks and discard before draw

On base `33c36b4e6e`, `2962f88ef8` and `394572071d` extend
resolution programs and activation conditions respectively. Both
paths used to refuse these operands, so there is no matcher to remove.
Catalog tags 18 through 24 preserve
all earlier encodings. The new activation cases cover current power
and combat status, raid, morbid, spell counts, delirium and corrupted.
The [discard cases](../compliance/cases/foundation/discard-before-draw)
check that the player chooses from the original hand and still draws
when the hand is empty. The continuation has one discard choice and
one fixed draw instruction.

For the P32 and C4 workloads, a poison threshold uses the opponent
count query with a per-player predicate. It visits the player ring and
one team, without building a player list. At 50, 200 and 800 players
with two-player teams, the count visits 52, 202 and 802 entries.
The team tests compare the result with pairwise evaluation. For L200,
the graveyard check visits each card at most once, retaining only
distinct card types. With 50, 200 and 800 alternating creature and land
observations it visits two for a two-type threshold and all observations
for four. No additional index or cache is involved. Source attack and
death checks use one pass over attackers or history respectively.
Raid and cast checks read existing turn counters.

### Oracle Grammar 0.25.0 baseline

The 2026-12-20 runtime audit on [Oracle Grammar 0.25.0](oracle-grammar-cutover.md#oracle-grammar-0250)
loads 16,561 of 33,565 in-scope cards. Nodes cover 16,558 cards, the
dungeon path covers three and no cards use matchers. All 27,890 printed
abilities on admitted cards pass node checks. Of the 17,004 unsupported
cards, Sole Performer still has the one input error, color symbol `T`.

Of 4,194 forms, 1,857 have a positive witness. Of these, 1,387 have no
observed refusal and 470 are refused in other contexts. Another 306 have
direct refusals only, 1,210 occur inside blocked abilities, 101 occur
outside checked abilities and 720 lack a unique in-scope example. A
witness establishes one use. Operand and context coverage remain separate.
The first successful examples cover 88 more `CounterName` variants
and 14 more `SubType` variants. No form lost its last witness.

The [two queues](#node-lowering-and-card-review) separate grammar work
from verification. The verified pack retains 8,640 Oracle IDs. The card
queue has 7,918 unverified node cards with 8,110 faces. Compared with
`43dd8649cb`, 106 cards with 107 faces gained admission. No admissions
were lost and no catalog construction or runtime loads failed. Of 171
previously admitted cards with changed catalog hashes, 95 are verified
and 76 are in the review queue. The tracked sets have 122 more compiled
printings of 105 cards. Hemmer, Fixing What Is Broken is outside those
set inventories.

### December 19 source and schema 241

The new snapshot retains all 39,245 previous source identities. The three
additions have no published face and remain outside the gap. Compared
with 0.23.2 at `e9c16329f3`, all 33 changed readings are on unsupported
cards. The [training marker](oracle-grammar-cutover.md#training-counter-identity)
now lowers on Sensei Golden-Tail. Granting Bushido and adding the Samurai
subtype still block the ability.

The snapshot changes 111 catalog hashes through printing data and linked
components. Using the previous source rows with the new compiler reproduces
all 111 original hashes. With the new rows, all 242 programs in the
comparison packs are unchanged. In the verified pack, only the linked
printing IDs and URLs on Mind Stone and Darksteel Plate change. All 14,102
programs are identical. The combined batch covers 665 cases in both Native
and PlayerView, including 46 replayed on the refreshed verified pack.

### Counter counts, subtypes and activation conditions

The batch adds 157 ordinary counter identities, comparisons of the
source's named counters and the activator's hand size, and conditions on
the number of matching objects or distinct graveyard card types. Counts
below a threshold use the inverse of an inclusive lower bound. A
condition that counts other objects excludes the source.

Permanent selectors preserve explicit card types and subtypes separately.
For example, Bitterblossom satisfies a check for a Faerie even though it
is an enchantment. Only an explicit creature constraint requires a
creature. Spell subtypes such as Lesson can be counted among graveyard
cards. The [printed foundation cases](../compliance/cases/foundation/count-conditions)
check selection, control, counter kinds, layer changes and activation
timing. None of the 31 readings changed by the earlier 0.23.2 release
gained or lost admission.

### Validate combined lowering batches

Collect independent node changes and their printed foundation cases in one
integration tree. Keep the workers on code and example selection. Have one
integrator run focused Rust tests for the touched modules, then use the
[batch command](../scripts/oracle_lowering_batch.py) once for the combined
changes. Reuse the Cargo target directory across batches. The command
defaults to two jobs. It keeps the `fast` profile for shared dependencies
and uses incremental builds at optimization level zero for `vizier-magic`
and `vizier-content-magic-compiler`. These overrides apply only to the
batch command. Use the normal build for performance measurements.
On two cores, successive trials took 6m37s and 4m13s to rebuild with
the engine alone and then both crates at level zero. The second audit and
pack took about 53 seconds longer combined. These were different batches,
so use the timings as a guide.
The packet runner parses edited fixtures before the build. When the
selection contains only direct foundation cases, it runs those case files
on both boundaries with the comprehensive checkpoint and replay policy.
Other selections, including generated set instances, prepare the corpus in
a temporary directory under the batch output. Both paths leave the shared
compliance indexes available for publication.

```sh
python3 scripts/oracle_lowering_batch.py "$sources" "$previous" "$out" \
  --base "$previous_commit" --witness-pack --include counter-placement/ --include activation-limit
```

Use the full ordinary source JSONL and the last accepted runtime audit.
Choose a fresh output directory under `target/`. The audit covers the whole
pool and rejects lost admissions, catalog errors and runtime failures.
The paired run selects changed cases, references to changed cards by name,
face or Oracle ID, and the corresponding foundation, set and template
evidence. Use `--include` for related case paths and `--case` for specific
IDs, especially when a shared engine change leaves the catalog unchanged.
For direct foundation cases, `--witness-pack` builds the scratch pack
from referenced cards, their verified meld partners and results, and
the five basic lands used as mana sources.
On the seventh batch, this reduced the pack from 8,687 to 156 cards.
The same 176 cases passed on each boundary. Omit this flag for checks
that depend on the whole verified catalog. Generated and set cases always
use the full verified base. Both paths include unverified witnesses from
earlier batches and leave verified membership unchanged. The runtime
audit still covers the full corpus.

Review `case-ids.txt`, `without-case.tsv`, the two boundary reports and
`changes.tsv`. A card without a direct case stays in the second-pass
queue. To inspect selection alone, pass `--plan-from` with an existing
runtime audit. For publication checkpoints, refresh the tracked artifacts
and run the full suites against the verified pack. A dependency or format
change also warrants a checkpoint.

### Matcher retirement on 2026-12-15

The final five were Soundwave, Goblin Flotilla, Touch of Vitae,
Hedge Whisperer and Venomous Breath. Their programs bind optional
casts to copies, scope combat triggers to observed pairs, distinguish
grants, retain activated color words and remember earlier blocks.
All 5,394 selected cases passed in Native and PlayerView. After removing
the matcher modules, all 19,415 cases passed in both modes on Oracle
Grammar 0.22.3. The release fixes repeated color spans in
[oracle-grammar#64](https://github.com/vishvananda/oracle-grammar/issues/64).
Removing the local workaround preserved every admitted catalog hash.
The compiler module budget now permits zero old grammar modules.

Cardpack v106 shares equal syntax-form and mechanic ID sets within a
coverage record. Sections 86 and 87 carry the official and local encodings.
Rebuild earlier packs with `scripts/update-publication-artifacts.sh`.
All 217 published packs retain the same decoded coverage and byte-identical
ruleset, catalog and manifest sections. The 10,000-definition fixture
shrinks from 8,418,168 to 8,239,668 bytes under the 8 MiB limit.

Freyalise's Winds exposes a separate engine issue. At untap the engine
removes wind counters before it checks stun. Under CR 616.1 the controller
needs a choice between applicable replacements. Exercise both orders
and check that only committed removals notify counter observers.

Meloku's land-return cost belongs in phase 4. Preserve controller,
destination and replacement checks. Keep the
29 earlier trigger and attack cards in the separate review queue.
Sixteen have unexecuted drafts and 13 still need drafts.

### Reset baseline

Oracle Grammar 0.21.0 uses schema 240. The 39,245-card audit of 2026-12-11
on 0.21.0 admits 11,380 catalogs and records 27,865 refusals and zero
catalog errors. Node lowering admits 587 of the 33,565 cards in the gap.
The verified cardpack contains 8,640 Oracle IDs. The 2026-12-07 schema 240
inventory lists 4,193 forms and named refinements. At least one admitted
card supplies a witness for 1,696 forms. The admitted pass records six complete literal
color mappings, 195 scoped partial reviews, 1,493 provisional partial
assessments from catalog witnesses, and two scoped correctness findings.
All 107 operation variants with admitted witnesses have scoped reviews or
findings.
See the [release record](oracle-grammar-cutover.md#oracle-grammar-0210).

Every admitted ability in this checkpoint comes from the matcher pipeline.
Refusals divide into 22,367 for syntax, 4,214 for layout, 1,289 for
keywords, 35 for invalid sources and 13 for unpayable costs. The reset
page gives the [composition measurements](oracle-lowering-reset.md#why)
that set the order of work.

## Reset progress

Record the base commit, audit delta and exit evidence when a phase closes.

| Phase | State | Exit |
| --- | --- | --- |
| [0. Measurement and gates](oracle-lowering-reset.md#0-measurement-and-gates) | Closed 2026-12-11 on `oracle-lowering-reset` | One audit run names every blocker of every refused card: 33,565 cards in the gap, 49 refused forms |
| [1. Operand owners and the body](oracle-lowering-reset.md#1-operand-owners-and-the-body) | Active | Instruction-sequence spells compile through node lowering; replaced selectors and count queries are deleted |
| [2. Frames, control flow and continuous effects](oracle-lowering-reset.md#2-frames-control-flow-and-continuous-effects) | Closed 2026-12-12 on `oracle-lowering-reset` | Legacy hits cover less than half of admitted abilities: 9,166 legacy abilities, 46.7% of 19,645 admitted, before the trigger event merge |
| [3. Retire the matcher pipeline](oracle-lowering-reset.md#3-retire-the-matcher-pipeline) | The matcher compiler and fallback are gone. Shared structured fixtures and IR decoding still need work. | No matcher module, `EffectSpec` on the Oracle path or shape decoder remains |
| [4. Burn down blockers](oracle-lowering-reset.md#4-burn-down-blockers) | Remaining grammar work follows matcher retirement | Blocker report worked in order |
| [5. Close](oracle-lowering-reset.md#5-close) | Waiting on 3 | Reset entries recorded, packs regenerated, consumers re-pinned |

Phase 1 so far:

- The spell frame and the owners of `Announcement`, `ObjectFilter`,
  `PlayerRef`, `PlayerSet`, `ObjectRef`, `ObjectSet`, `Recipients`, `Expr`,
  `Instruction`, `Operation` and the counter vocabulary live in the
  compiler's `oracle_node` module. Draw, life gain, life loss, damage,
  destroy, tap, untap, counter, counter placement, mill, discard,
  single-object moves and destruction of a battlefield set lower. A move
  goes to a hand, a graveyard, the top or bottom of a library or face-up
  exile, and a hand, graveyard or library resolves
  through the owner (rule 400.3). An object's controller and owner are
  player references.
- A counter placement proposes `CounterChange` on one object or player.
  The counter vocabulary resolves an Oracle counter by its printed name to
  the engine's `CounterKind`. Named markers have distinct tags under
  rule 122.1. They confer no intrinsic effects. The table of choices for
  effects that randomly select a missing keyword counter stays separate.
  [Oracle Grammar issue 74](https://github.com/vishvananda/oracle-grammar/issues/74)
  blocks training counters that currently parse as Samurai counters.
  A query of an announced target, such as
  "its controller", runs in the frame prelude before the body's first
  effect, so after a destruction it reads the creature as it last existed
  (rule 608.2h). Resolution applies a later read after the earlier
  effects, so the query would otherwise fail on the moved creature.
- Mill selects the top cards of the player's library and moves them to
  that player's graveyard in one simultaneous batch. A discard of one
  chosen card applies `DiscardChosen`, whose decision names one object; a
  larger count applies `TargetHandDiscardByChooser`, whose decision names
  a list; a random discard applies `DiscardRandom`. The discarding player
  chooses. The programs equal the matcher programs and also cover the
  controller's own mill and discard. Work is linear in the count.
  `DiscardChosen` retires when the counted decision accepts one object.
- The engine resumes an action that waits for a player decision only when
  that action is the program's one effect. The spell frame refuses a body
  that puts such an action in a sequence, with the engine capability
  "decision within a sequence", so "Draw two cards, then discard a card."
  stays on the matcher. Resolution that continues a sequence after a
  decision is Phase 2 work. An engine test loads one node-lowered spell
  for each operation through engine admission.
- Resolution applies a draw before a later mill selects and a mill before
  a later draw; engine tests cover both orders. It applies random discards
  before the draws and zone moves of the same program, so the frame
  refuses a random discard after a draw or a move ("random discard after
  a draw or move"). Applying them in instruction order retires that
  refusal and admits "Draw four cards, then discard three cards at
  random."
- Keyword metadata that names a keyword action, such as "Mill", is
  witnessed by the owner that lowers the action.
- Mana of one fixed kind applies `AddResource` with the kind's engine tag.
  A combination of productions, a choice and a spending restriction are
  refused until the mana owner lowers them as one production; Oracle's
  `All` must not split into separate additions. The node vocabulary owns
  the color, creature type and permanent type words; the matchers read
  the creature types from it.
- Token creation proposes `CreateToken` over a definition parameter. The
  node ability lists its token definitions in parameter order, and the
  catalog, token compiler and evidence hash read them through
  `CompiledAbility::referenced_tokens`. A creature token with keyword
  abilities lowers from its Oracle definition. A token the rules define,
  such as a Treasure, reads the matcher's recipe until token abilities
  lower through node frames. Tapped entry sets the definition's entry mode
  and the proposal's fourth input, as the matchers do. Programs and token
  definitions equal the matchers'; the node owner also admits a target
  player who creates the tokens. A token ability other than a keyword, two
  kinds of token in one instruction, a count that is not a constant and an
  entry with counters or another controller are refused.
- The engine predicate tree is IR 140's `SelectMatching`. It keeps the
  members of an object set that satisfy an `ObjectPredicate`: a
  conjunction, disjunction or negation of card type, supertype,
  subtype, color, keyword, controller, owner, token, tapped, attacking and
  blocking atoms. A subtype or player atom reads a typed input register.
  The verifier bounds the tree at 64 nodes and depth 8 and requires every
  input to be read; the codec refuses a deeper or larger tree while
  decoding. Work is linear in the set size times the node count, and each
  atom answers one query per member. A subtype atom reads a `ConstSubtype` name
  until programs carry typed IDs. The card type atom is a mask of region
  card type bits: the five permanent types, battle, instant and sorcery.
  It reads the layered characteristics and both halves of a split card.
- The `ObjectFilter` owner lowers to that predicate. "All creatures you
  don't control" is the conjunction of the creature type and the negated
  controller atom; permanent types in a disjunction merge into one mask.
  A battlefield `ObjectSet::Zone` selects the region's objects and then
  the matching members; a player-scoped battlefield adds the controller
  atom. Destroy acts on that set with one `DestroyObjects` batch. A move,
  damage or counter placement on a set is one `Simultaneous` block: a
  `ForEach` over the set of the single-object proposal, so trigger
  collection runs once for the batch. A card that goes to a hand or
  graveyard reads its owner (rule 400.3); several cards that go to one
  library need an order (rule 401.4), so a library destination for a set
  is refused. The node owner also admits forms the matchers refuse, such
  as "Destroy all nonland permanents." and "Return all creatures to their
  owners' hands." A simultaneous block cannot hold tap state proposals,
  so a tap of a set is refused with the slot "one object" until the
  engine batches them. The matchers' twin selectors retire as their
  consumers move to node lowering.
- Sacrifice waits on the predicate tree. The engine's chosen sacrifice is
  ability metadata whose chooser is the controller or an opponent the
  controller picks, so it cannot express "Target player sacrifices a
  creature of their choice." The matchers do not compile those spells
  either. Sacrifice lowers as a selection over the predicate and a player
  decision.
- Moves and taps propose `ZoneMove` and `TapState` directly. The
  `RelocateObject` action without riders and the single-target
  `SetObjectTapped` action duplicate those proposals; they retire with the
  matchers that emit them. Target-outcome analysis reads both forms. Each
  operation acts on one object, so its work is constant.
- A single-face card whose every ability node lowering admits compiles
  through node lowering before the matcher pipeline runs. Its abilities
  carry the `oracle.spell` mechanic and a
  [display template](oracle-lowering-reset.md#rules-text) that Oracle
  Grammar attributes from their Oracle source. Color words and basic land
  types in it follow text-changing effects. A card whose text does not
  attribute compiles through the matchers.
- A target keeps the catalog's fixed form when one expresses its lowered
  predicate: player, any target, permanent, permanent types and spell.
  Another battlefield permanent target is the catalog's
  `PermanentMatching`: the object predicate and its inputs. The filter
  keeps the ability's controller and subtype constants symbolic; a body
  materializes them as registers, and a target reads them from the
  announcing frame. An input the body computes is refused, since the
  target is chosen first. Target legality evaluates the predicate with
  the same atoms as `SelectMatching`; an atom the state cannot answer
  makes the target illegal. A text-changing effect maps the words of the
  predicate while it is evaluated: a color atom reads its bits through
  the source's color substitutions, a subtype register through the
  literal operand substitution and a target's subtype input through the
  basic land type substitution. The predicate is not rebuilt.
  "Colorless" is its own atom, so it names no color word. Trigger
  observations and the uncounterable-spell query do not read the
  predicate. The fixed permanent forms retire when their remaining
  consumers read it.
- A slot that announces up to or exactly a constant number of targets
  other than one is a target group. The body reads the group's
  still-legal targets with `LegalTargetsInGroup` and `ObjectsFromTargets`
  as one object set (rule 608.2b), so a set effect acts on them in one
  batch and an empty "up to" group affects nothing. The engine binds
  announced targets to target parameters in order, and a group binds
  none: a single target after a group is refused with the slot "target
  order", and a group of players with the slot "object group", since a
  player target would bind the controller parameter. A count from X or
  "any number" is refused.
- A count of objects is the size of its selection, read where the
  instruction that uses it is performed (rule 608.2h). Sums, sums of a
  characteristic and maxima go through `query_aggregate` when a consumer
  moves. Addition, subtraction and multiplication are checked.
- A draw or life change for each player, or each opponent of a player,
  visits the players in turn order and tests "opponent" for each one.
  The amount is read once. A mill, discard or zone move for each player
  is refused: one event per player would split a simultaneous batch.
  `ForEachPlayer` bodies wait on that batch.
- Modes, a Phase 2 item, lower ahead of the rest of Phase 2 because the
  engine and catalog already hold them. The frame lowers each mode as a
  spell frame of its own: its targets, its body and its program. The
  catalog reads the choice's bounds and repetition, each mode's targets
  and program, and the first mode as the ability's program and targets.
  Resolution performs the chosen modes in printed order (rule 700.2), and
  a mode's target groups are numbered within the mode. A mode's bullet
  line belongs to the ability above it, so the display template is the
  whole modal text. A choice by another player or at random, a history,
  budget or per-mode cost, a declinable choice, targets distinct across
  modes, a mode requirement, a shared program or target and a mode that
  creates tokens are refused with the slot that holds each. Mode
  templates of their own wait on a consumer that prints one mode.
- Continuous effects, a Phase 2 item, lower ahead of the rest of Phase 2
  because they are the largest sole blocker of spell bodies. The engine
  finds an ability's contributions by the ability, so a body creates at
  most one effect, and its source is the spell. The resolution program
  captures the affected object and each change's values, then creates
  the effect; each change is one contribution program that loads its
  values. A power and toughness change, a base power and toughness and a
  granted keyword lower until end of turn or of combat. A set is locked
  as the spell resolves (rule 611.2c) and gets one effect for each
  member. The catalog registers the keywords a node program grants. The
  targeted programs equal the matchers', so their shape decoders still
  read them. A set selects through the object predicate, so the
  spell-only `decode_spell_pump_controlled` lost its last input and is
  deleted with its class coverage unit. Other changes and durations, a
  player subject, a live set and a second effect are refused with the
  slot that holds each.
- Activated abilities, a Phase 2 frame, lower when the origin is
  ordinary. The cost lowers to the catalog's activation: mana, `{T}`,
  `{Q}`, and sacrifice or face-up exile of the source; the limits lower
  to sorcery timing, once and once each turn. Any other cost part or
  limit is refused with the slot that holds it. The body is a spell
  body whose source is the ability's source. An ability with no target
  binds its source as the live-source target parameter, so an effect on
  a source that left does nothing (rule 400.7); an ability with targets
  refuses a reference to its source with the binding "source" until the
  engine supplies both. An ability without targets whose only effect adds one
  fixed kind is a mana ability with an `ActivatedCost` program (rule
  605.3a); any other body that adds mana is refused. A non-mana ability
  without a mana cost has an empty one. Engine tests activate the
  costs, limits, a mana ability that pays a cost and a source that
  left. Catalog admission now verifies a `PermanentMatching` target: its
  inputs are typed and read, and its supertype, keyword, color and
  subtype values are registered. A display template names a creature
  type by its registered name, such as "Assembly-Worker". A count pump
  queries the battlefield once for power and once for toughness; one
  count register for both retires the second query. This batch moved
  1,830 abilities: 3,245 of 19,186 admitted abilities (16.9%) and 1,717
  whole cards lower through node frames.
- A printed keyword line is a node frame. The `ir::Keyword` owner maps a
  flag with a runtime keyword, Flash and Plainswalk to the face's keyword
  list and compiles no ability. A line such as "Flying, vigilance" holds
  one node per keyword, and the card driver pairs each node with its
  printed line. The AST node declares its keyword, so the binding check
  refuses a keyword list that loses it, as it refuses an erased matcher
  frame. The node's line is the keyword's presentation ordinal, and a
  keyword group orders the list by printed position, as the matcher
  orders one. Protection, ward, prowess, flanking, changeling, devoid and
  a printed hexproof from are refused. Keyword grants, token keywords
  and keyword filters share the owner, and the matcher's `granted_flag`
  calls it. Frame syntax tests that used a plain keyword line now use a
  card the matcher still compiles. This batch moved 3,479 abilities:
  6,724 of 19,245 admitted abilities (34.9%) and 2,631 whole cards lower
  through node frames.
- Activation costs and limits lower beyond the source, each to the
  catalog field the matcher fills for the same text. The program does
  not change, because a cost is paid as the ability is activated (rule
  602.2). Sacrifice of another permanent keeps the catalog's fixed forms
  for a type, subtype, color, untapped, snow or token pool, and any other
  filter is a `PermanentMatching` predicate. Discard, a constant life
  payment and counter removal from the source lower. The limits add step
  and combat windows, "during your turn", counted objects, city's
  blessing, comparisons of named counter counts on the source and the
  activator’s hand size, twice each turn and who may activate. Several additional costs, a variable life
  payment, other counter removals, several chosen discards of any card
  and a window the catalog has no field for are refused with their slot.
  Engine tests pay each cost on activation and refuse an activation that
  cannot pay. A parity test compares 47 texts with the matcher.
- Mana abilities with a choice lower, such as "{T}: Add {R} or {G}.",
  "Add one mana of any color." and "Add two mana of any one color." The
  choice is made as the ability is activated (rule 605.3a). The chosen
  kind is the program's second parameter, and the activation lists the
  kinds in printed order, as the matchers do. Alternatives of one amount
  emit one `AddValidatedResource`; alternatives of different amounts
  compare the chosen kind and add that alternative's mana. Tests compare
  program and activation with the matcher. An alternative of several
  kinds is refused, because the IR lists its kinds in color order and
  the matcher recovers the printed order. Also refused with their slot:
  alternatives that begin with the same kind, fewer than two or more
  than six alternatives, a choice for each mana, a variable amount and a
  choice outside a mana ability.
- A triggered ability is a node frame. The `ir::EventSpec` owner lowers
  the source's entry, death and attack, and its controller's upkeep,
  draw step, beginning of combat and end step, to the matcher's trigger.
  "Dies" names no creature filter, because the source is the object
  itself (rules 201.5 and 700.4). The body reads the live source only
  after an entry or an attack; after a death the source is a new object
  (rule 400.7), so a body that reads it is refused. The program kind is
  `TriggerResolution`. Another object's event, another player's step, an
  intervening if, a trigger limit and triggered modes are refused with
  their slot. Engine tests resolve each trigger, show that a returned
  source does not take the pump, and show that an upkeep trigger waits
  for its controller's turn. Tests that pin a matcher decoder or typed
  form now compile through the matchers. This batch moved 913 of 3,084
  triggered abilities; with the costs and mana merges, 8,801 of 19,554
  admitted abilities (45.0%) and 3,810 whole cards lower through nodes.
- Regeneration, keyword actions, scry and surveil lower in a body.
  "Regenerate" applies `RegenerateObject` to the live source or one
  target (rule 701.19); a set of shields is refused. Investigate,
  proliferate, populate and explore lower for the controller with no
  count; an explicit count is refused with the slot "action count",
  because each repetition is a separate event, and other keyword
  actions stay refused. Scry and surveil reorder or inspect the top of
  the library for a constant count. The programs equal the matcher's,
  except that an effect on the source validates the live source (rule
  400.7). Scry, proliferate and populate wait for a decision, so the
  frame admits them only as the one effect. "{2}: This creature
  explores." now lowers, which the matchers refuse. Engine tests cover
  each action.
- An Aura's enchant ability is a node frame. The Aura spell announces
  its host as its one target (rule 303.4a), and its program validates
  the target, which the engine attaches the Aura to as it resolves (rule
  608.3b). The catalog marks the ability as the Aura spell, and the node
  declares the "Enchant" keyword. A card in a graveyard, a face that is
  not an Aura and a second enchant ability are refused. A host such as
  "creature you control" is a `PermanentMatching` predicate, so the
  engine's Aura legality check (rules 303.4d and 704.5m) now evaluates
  that predicate for the Aura's controller. Engine tests attach an Aura,
  refuse an illegal host, keep a controlled host and trigger on entry.
- Control flow lowers in a body (`oracle_node/flow.rs`). "Counter
  target spell unless its controller pays {N}" (generic mana) emits the
  matcher's `CounterTargetUnlessControllerPays` program (rules 118.12,
  118.12a). "You may discard a card. If you do, draw N cards" and its
  mandatory form emit the operations of the canonical programs the
  engine decodes (hand-size guard, the answer, `DiscardChosen`, the
  draw), with the matcher's registers and continuation slots; the frame
  admits this one shape with a decision. A controller's optional draw or
  life gain in a triggered ability is `MayDrawCards` or
  `OptionalLifeGain`, whose program kind admits only a trigger. `If`
  lowers a comparison of two integer expressions to `CompareInt` and one
  `If` with a block for each branch; the condition reads when the
  instruction runs (rule 608.2c). Where the matcher compiles the same
  text it reads bespoke queries (such as
  `ControlledCreaturesPowerAtLeastCount`), so those programs differ and
  the text lowers when the count filter lowers. Refused: other payments
  (`Lowering` at `PayCost`; the engine holds them in the ability spec),
  `{X}` payments, other conditions (`Lowering` on the condition), an
  optional decider other than the controller (slot "optional decider"),
  other optional effects (`Engine("optional resolution")`), an optional
  effect in a sequence or a decision in a branch
  (`Engine("decision within a sequence")`) and a random discard in a
  branch (`Engine("random discard in a branch")`). Engine tests play
  each shape accepted, declined, held and not held.
- Library search, shuffle and chosen object sets lower in a body. A
  search is lowered with the instructions that reveal, move and shuffle
  what it found (rules 701.23 and 701.24), because the engine resumes
  `SearchRegion` or `SearchBasicLandToBattlefield` and the
  `ShuffleLibrary` after it only as the whole program of a spell. A spell
  emits the matcher's programs for any card to the hand, a revealed basic
  land or creature card to the hand, a basic land card to the battlefield
  tapped or not, and a land of one subtype to the battlefield. A card
  that may be declined names its cards in the ability's resolution
  choice, which the bridge copies into the spec, and a found card is a
  new object (rule 400.7). A search for several cards, another quality,
  a revealed card of any quality, a tapped subtype land, an ability or a
  mode, and any other effect around the search are refused with the
  engine capability "decision within a sequence"; a scope the shapes
  lack is refused with the slot "search scope", "search quality". A
  shuffle lowers as the whole of a spell or an activated ability and a
  target player's shuffle reads the player from the announced target,
  where the matcher queries the target's controller. Any other shuffle
  in a sequence is refused with "shuffle within a sequence", and a
  shuffle in a trigger with "shuffle in a trigger". A choice among
  battlefield objects (rule 608.2d) lowers in a triggered ability as
  `ObjectSelection`, a `LoadCapture` of the chosen set and the moves of
  its members, as the matcher compiles "return a creature you control to
  its owner's hand"; node lowering selects with the predicate tree, so
  its selecting operations differ from the matcher's. A choice in any
  other frame is refused with "decision within a sequence", and a
  source's entry that returns a land keeps the matcher's program, which
  captures the source for a rider. `ObjectFilter::InZone` stays refused:
  the matchers compile no text that needs it. Engine tests search for a
  tapped basic land, decline a search, find nothing, search to the hand
  and choose a controlled creature. Tests that pin the matcher's typed
  form now compile through the matchers.
- A static ability is a node frame. A live definition applies while its
  source is on the battlefield, to the objects that match it at each
  moment (rules 604.1 and 611.3), so the catalog holds the affected set as
  a permanent selector and not as a captured set. The frame lowers an
  ordinary static ability whose changes are a constant power and
  toughness change, one keyword and a rule about blocking: "Creatures you
  control get +1/+1.", "Other Elf creatures you control have flying.",
  "Attacking creatures you control get +2/+0 and have trample." and
  "Enchanted creature gets +2/+2." The affected filter is read atom by
  atom into the selector: one permanent type or one excluded type, one
  creature type, one supertype, one color or its negation, the controller
  or its opponents, tapped or untapped, attacking or blocking, "other
  than the source" and nontoken. A repeated atom is refused. The
  program is one `ContinuousContribution` program with a contribution for
  each change, a `ModifyPowerToughness` or a `GrantKeyword`, which the
  engine places in its layer by kind (rule 613) with the catalog's layer
  left empty, as for the matchers. It equals the matcher's, as does the
  spec: a lone
  keyword on every creature or on the controller's creatures is a selected
  permanent effect, and on any other set it follows a zero change of power
  and toughness. "This creature can't block", "can't be blocked", "can't
  be blocked by Walls" and "can't block creatures with power N or
  greater" emit the matcher's restriction programs. An Aura's "enchanted
  creature" takes its permanent type from the card's Enchant ability;
  only an enchanted creature gets a change of power and toughness, as in
  the matchers. The catalog reads an ability's affected set from its
  effect list, so the frame fills `AbilityAst::StaticEffects` with the
  matcher's effects; the display template is the ability's text and has
  no reminder text. Refused with their slot: a characteristic-defining
  or lingering static ability, an affected player, a count in a
  change, more than one change of a kind, a rule beside another change,
  a change on the source or on an enchanted object whose type is
  unknown, a filter the selector cannot hold and any other change. Engine
  tests cover an anthem for the controller and not the opponent, a
  creature that enters later, the end of the effect with its source, a
  keyword grant and "can't block". This batch moved the static
  abilities of single-line cards and of cards whose other lines already
  lowered. Tests that pinned a matcher's mechanic names or reminder text
  for these cards now assert the node form or compile through the matchers.
- Trigger events lower to the trigger the matchers emit for the same text,
  with the same zones, targets and program operations. They are landfall
  and another object's entry (a land, a creature, "another", nontoken,
  a creature or basic land type, "you control" or "an opponent
  controls"); a creature's death (`reads_source` false, rule 603.10a);
  spells cast (a noncreature, a card type, an instant or sorcery, a
  subtype, a color, "your second spell"); a creature's combat damage to a
  player; an upkeep, draw step, beginning of combat or end step of the
  controller, each player or each opponent; leaving the battlefield;
  "enters or attacks", which emits one ability for each event, and
  "once each turn" where the catalog tallies that event. An intervening
  "if" lowers for kicked, bargained, tribute, cast, revolt, morbid, raid
  and a tapped or untapped source (rule 603.4); the catalog reads the
  first as a flag and the condition programs equal the matcher's. A
  step on another player's turn and combat damage observe that player, so
  the body captures the controller (`ControllerAtCreation`) and "you"
  stays the controller. The node owner also admits what the matchers
  refuse, such as "Whenever a creature you control dies, you gain 1
  life." and "Whenever an opponent casts a spell, you gain 1 life."
  Refused: another object's event with a keyword, power or other filter
  (slot "trigger subject"); a limit other than once each turn, a limit on
  an event the catalog does not tally ("once each turn on this event")
  and one limit shared by several events ("shared trigger limit");
  other intervening conditions (slot "intervening if"); a player target
  on a step of another player's turn (binding "turn player"); and the
  other turn points and player events. Engine tests cover each event for
  its controller, a near miss (an opponent's land, a creature spell, a
  blocked attacker) and a tapped-source "if" that is false on resolution.
- Replacement abilities lower in `oracle_node/replacement.rs` to the
  matcher's catalog effect and replacement program. The frame lowers a
  permanent's replacement of its own entry (rules 614.1c and 614.12):
  "enters tapped", "enters tapped unless" a player has N or less life, you
  have N or more opponents, or you control N or more (or fewer) permanents
  of one type, optionally basic or other than the source, "if you control
  N or more ..., it enters tapped" (the exception is the negated count
  bound), "enters with N counters" and "enters with X counters", and "as
  it enters, choose" a color, creature type, basic land type, card type or
  opponent. The condition reads the game before the permanent enters, so
  "other" lands never counts the entering land. An ability body that
  creates a replacement lowers a damage shield on one announced target
  ("Prevent the next N damage that would be dealt to target ... this
  turn", rule 615.7), "Prevent all combat damage that would be dealt this
  turn" and "If that creature would die this turn, exile it instead."
  The last installs after the damage as the text orders it, where the
  matcher installs before it; the engine exiles the creature either way
  because death is a state-based action after resolution (rule 704.3).
  Refused: another object's event or a replacement that works on the
  battlefield (slot "replacement of another event"); entering tapped with
  counters or after a choice, which is two changes of one event (slot
  "entry replacement combination"); a condition on a count of several
  types or on another quantity (slots "entry count condition", "entry
  condition"); kicked, raid and other conditional counters (slot
  "conditional entry replacement"); counters counted from the game (slot
  "entry counter amount"); a counter the engine has no kind for (engine
  "counter kind"); a choice of two values or a hidden choice (slots
  "entry choice terms", "entry choice kind"); and a prevention of damage
  from some sources, to several recipients or by an X amount (slot
  "prevention shape"). A land with a basic land type stays with the
  matchers because the matcher adds its intrinsic mana ability (rule
  305.6); node lowering emits none yet. Oracle Grammar leaves the closing
  period of "enters with N counters on it." outside the ability's span, so
  the card lowering restores it from the printed line. Engine tests play a
  land that enters tapped, a conditional land with 0, 1, 2 and 3 other
  lands, a creature that enters with counters, a shield that stops the
  next damage and a dying creature that is exiled.
- The mechanic owner (`oracle_node/mechanic.rs`) lowers a mechanic that
  the face's keyword list holds and that compiles to no ability, with no
  cost, amount or filter: assist, ascend, bargain, banding, convoke,
  daybound, nightbound, delve, improvise, jump-start, phasing, retrace,
  start your engines!, umbra armor and storied (rule 702.1). The compiled
  card lists the keyword as the matcher lists it; the metadata that drops
  keywords without a frame origin no longer drops a printed node keyword.
  Aftermath and fuse are refused (slot "split card faces"), a parameter
  the owner does not read is refused (slot "keyword parameter"), and every
  other mechanic (kicker, echo, exalted, cascade, storm, affinity and the
  rest) is refused with capability "lowering" until its program is
  lowered. Crew lowers through the activated frame: the cost is one
  `TapCreaturesTotalPower` additional cost that excludes the source (rule
  702.122a), and the body adds the artifact and creature types until end
  of turn. `Change::AddCardType` lowers as one retaining contribution of
  the added types, which holds its mask, mode and subtype as constants
  because the catalog decodes that shape; crew's contribution reads a
  locked target where the matcher's reads the source. An engine test
  crews a Vehicle with a creature and checks convoke pays a spell's cost.
- Body bindings lower in their owner modules. A target card in a
  graveyard (rule 115.1; rule 404.1) lowers to the catalog's zone-card
  predicate: "your graveyard" is `SourceControllerZoneCards`, or
  `SourceControllerZoneCardTypes` when a type is not a permanent type, and
  "a graveyard" is `ZoneCards`. A filter names its zone only to a caller
  that reads it, and any other condition on the card is refused with
  engine "target predicate". "Other" (a negated same-object filter on the
  source) removes the source from a battlefield set with
  `ObjectsInSetOtherThanObject`, which reads the source as an object
  parameter; it is read only in a conjunction, so an exclusion under "or"
  or "not" is refused with slot "other". A source read in a frame that
  announces targets now binds that object parameter instead of refusing.
  `BecomeMonarch` (rule 725.1, 725.3) and `TakeInitiative` (rule 726.1,
  726.3) emit the matcher's programs. `Fight` (rule 701.14a) emits the
  matcher's spell program, and its entry program has the same operations
  with the source parameter after the target. `Attach` of the source to an
  announced host (rules 701.3a, 701.3b, 702.6a) emits the matcher's
  operations as `TriggerResolution`, where the matcher emits `Resolution`.
  Refused: `LookAt`, other keyword actions, other attachments and hosts
  (slot "attachments", "attach host"), a positive same-object filter, an
  exclusion of another object (binding "source"), and graveyard filters
  beyond card types. A node-lowered card prints its Oracle text without
  token reminder text, so the Blood Fountain tests expect that text. The
  object parameter binds the source only when no chosen object claims it,
  so a search that also reads "other" would need its own binding. Engine
  tests cover each lowered form. This batch moved 273 abilities and 192
  whole cards: 11,560 of 20,004 admitted abilities (57.8%) and 5,166 cards.
- Scoped and conditional abilities, and the static abilities that name an
  attached object, live in `oracle_node/scoped.rs` and
  `oracle_node/static_ability.rs`. A scoped ability lowers its inner
  ability through the owner of its kind and sets the catalog's active zones
  (rule 113.6b): the battlefield, hand, graveyard, stack and exile. Cycling
  is an activated ability in the hand whose cost discards the source (rule
  702.29a), with the matcher's program, activation and keyword
  witnesses; a "Discard this card" cost lowers only in the hand. "This
  spell can't be countered" is a static restriction on the stack
  (`SpellCantBeCountered`, rule 101.2). A conditional static ability wraps
  its effects in the catalog's `Conditional` as the matcher does, for "during
  your turn", counts of permanents the controller controls (a type, a land
  or creature subtype, a color, "nontoken"), cards in the controller's
  graveyard, an opponent's permanent of a color, a counter on the source, the
  city's blessing, the enduring story and maximum speed. "As long as it's
  untapped" sets the tapped state of the source's selector. A static change
  of the source itself lowers for a creature, and an Equipment names the
  creature it attaches to (rule 301.5) and a Fortification the land. An Aura
  with a qualified host ("Enchant creature you control") names its type.
  Refused: a scoped zone the engine does not function abilities from (library,
  command zone, ante, outside the game) and nested scoped abilities (slot
  "scoped zone", "nested scoped ability"); a condition on an activated or
  triggered ability (slot "scoped condition"); a condition the catalog has
  no query for, such as a power threshold, life total, an attacking
  source, a counter of any kind, a two-color permanent set (the matcher
  reads its color order from the printed text), "otherwise" branches and
  several abilities under one condition (slots "static condition",
  "conditional otherwise", "conditional abilities"); a conditional rule
  (slot "conditional rule"); `Change::GrantAbility` stays refused with
  `Lowering`, because the granted ability becomes a second compiled ability
  with a companion ordinal that the catalog reads without a display, and
  cycling that searches (typecycling) stays with the search owner ("engine:
  decision within a sequence"). Equipment cards with an Equip ability and
  Auras with an Attach body stay with the matchers until those lower; their
  static abilities lower and are proved from the audit. Engine tests cover
  cycling from the hand, a conditional pump that stops with its condition, a
  turn condition on each player's turn, a spell that can't be countered
  against a counterspell and an attached Equipment.
- Decisions within a sequence: `oracle_node/sequence.rs` fuses the
  controller's "draw N cards, then discard M cards" (rules 608.2c, 608.2d)
  into the matcher's one `DrawThenDiscardChosen` action, for spells,
  activated and triggered abilities (a trigger's body keeps the trigger
  resolution kind; the matcher gives some the plain kind). A scry or
  surveil with other effects ("Draw a card. Scry 2.", "Destroy target
  creature. Surveil 1.", "Scry 2, then draw a card.", pump then scry) lowers
  to the matcher's operations, with registers and continuation slots
  numbered by emission order. One owner now answers whether the evaluator
  stages such a program: `vizier_content_magic::sequence_staging`, called
  by the engine's `resolution_evaluation::handles` (which lost its
  scattered reorder clauses) and by the `resumable` check in `frame.rs`, so
  the node check admits exactly what the engine stages. Engine tests are in
  `node_sequence_tests.rs`. Still refused with "decision within a sequence"
  or "optional resolution": a decision in a sequence of other effects
  that the engine does not stage, optional effects in spells and activated
  abilities, the look at the top N and "you may reveal" family, and any
  optional search other than a basic land to hand. A trigger's optional
  mana payment ("When this enters, you may pay {2}. If you do, ...",
  generic and colored symbols only) lowers through a body payment slot
  carrying the matcher's `resolution_payment`; payments with a decline
  branch, non-mana costs and payments with targets stay refused. An
  optional basic land search on a source's entry or exit trigger lowers
  with the catalog's optional search effect, so the engine keeps its
  accept or decline prompt and a declined search does not shuffle (rule
  701.23b). The other selected-library forms need the full selected-effects
  emitter. Together the lane moved 210 abilities and 159 whole cards: 13,453
  of 20,267 admitted abilities (66.4%); legacy abilities held by refusals
  fell from 6,542 to 6,419. The tests of the typed matcher forms of these
  texts now compile through the matchers.
- Granted abilities, Equip and attached hosts lower through nodes
  (`oracle_node/attachment.rs`). A static ability that grants an ability
  (rule 113.3) emits the matcher's pair: the other changes as one static
  ability, then the grant as a second whose one contribution names the
  companion ordinal `u32::MAX` minus the printed ordinal, then the granted
  activated or triggered ability as a non-intrinsic companion. The
  companion's text is the quoted part of the line's display, and the
  renderer prints one block of a clause whose abilities share a display.
  Only one granted ability, on the attached host, is lowered; every other
  host ("all artifacts", "creatures you control", "other Zombies") is
  refused with slot "grant host", because the matcher refuses those forms or
  compiles "other Zombies" with a differently shaped companion, so no node
  program is provably equal; several granted
  abilities (slot "several granted abilities"), a granted kind other than
  activated or triggered (slot "granted ability kind") and a grant beside a
  condition (slot "conditional grant") are refused. Equip (rule 702.6a)
  lowers when the body is the attach program, the cost is mana alone, the
  timing is a sorcery and the target is a creature its controller controls;
  the ability then carries the matcher's target, effect and trait, which the
  catalog and the engine read (slot "equip contract" otherwise).
  `ObjectRef::AttachedToCurrentOrLastKnown` of the source reads
  `QueryKind::AttachedObject` of the source object, so a source that has
  left reads its last-known host (rule 608.2h). Its programs differ from
  the matcher's, which capture the source for each shape. Still refused:
  a pump with more than one keyword beside it, and a bestow host (slot
  "attached host type"). The Equip builders live in the node module and `compiler_equip` calls them.
  Engine tests cover equip, a granted ability
  that leaves with the Equipment, a trigger on entry and a sacrificed
  Equipment that reads its last-known host.

- Rule changes lower in `oracle_node/rule_change.rs`: a source or attached
  permanent that doesn't untap (rule 502.3), attacks each combat, must be
  blocked, can't attack, can't block, or can't be blocked by walls, a
  color, a power or a keyword (rules 508.1c, 508.1d, 509.1b, 509.1c); and
  the battlefield untap restrictions. Each emits the catalog spec and the
  `EmitRestriction` program of the matcher. A static condition (delirium,
  descend, celebration, snow land, an opponent's permanent) lowers into the
  conditional static wrapper. A color pair in a condition keeps the export's
  order, where the matcher restores the printed one. A spell, ability or trigger that makes a creature unable to
  block or be blocked this turn creates a rule effect or a contribution of
  the matcher's form (rule 611.2a); the node program keeps the legality
  check of the target the matcher omits. Static rules about the controller
  or all players (no maximum hand size, additional land plays, skip the
  draw step, hexproof, players can't gain life) lower with the matcher's
  spec. Engine tests cover a
  creature that doesn't untap, one that must attack, a refused block and a
  delirium bonus, and a spell that stops one block for one turn.
- Triggered, static and replacement mechanics lower through `NodeAbility::Mechanic`
  (`oracle_node/mechanic_trigger.rs`): toxic, dredge, bloodthirst, modular, fading,
  echo, bushido, exalted, storm, casualty, persist, undying, soulshift, evolve,
  renown, fabricate and cumulative upkeep with a mana or life cost (rules 702.x). Each carries the matcher's `EffectSpec` and an
  op-for-op program, proved equal by `compile_through_matchers`. Several
  casualty instances, other cumulative upkeep costs, soulbond, myriad, offspring,
  scavenge, level up and station, still refuse. A node ability prints
  without its reminder text. Toxic, echo, bushido, exalted, casualty, soulshift,
  evolve and renown carry no `EffectSpec`. Phase 3 debt: dredge
  (`effect_has_mill`), fabricate (the catalog builds the Servo from the effect), bloodthirst, modular and fading (`is_entry_replacement`,
  rules text check) and persist, undying and storm (`for_spec` in
  `catalog_builder_trigger_captures.rs`) still carry the effect their consumer reads.
- Keyword abilities lower through `NodeAbility::KeywordAbilities` in
  `oracle_node/keyword.rs`. Protection, ward, prowess and flanking emit the
  matcher's programs and display the printed keyword line, so a card keeps
  its keyword metadata and mechanic ids. A werewolf's upkeep transform reads
  the two last-turn spell clauses as typed intervening conditions. Transform
  and amass lower as one `ApplyAction` each, with the Army token as an
  ability token and the amass choice as the resolution object choice.
  Discover, bolster, venture, manifest dread, monstrosity, recruit, incubate
  and adapt refuse with slot "keyword action frame" until their
  matcher-pinned tests move to the matchers. Learn, detain, endure and the
  actions with a count or another subject stay refused.
- Casting mechanics lower in `oracle_node/mechanic_cast.rs`: cascade,
  rebound, madness, evoke, morph, megamorph, disguise, surge, plot, ninjutsu,
  unearth, dash, warp, blitz and miracle as `NodeAbility::Cast`, whose parts are printed, scheduled (rule 603.7) or
  internal abilities. Madness, evoke and miracle declare a face cost bound to
  its printed clause as frame evidence. Unearth keeps the matcher's effect
  list because the engine reads it. `oracle_node/casting.rs` lowers the
  conditional spell cost reductions (targets a tapped creature, raid,
  bargained); other `CastingRule` forms refuse with a `Slot`. A casting
  keyword that shares a line with another keyword stays with the matcher.
  Phase 3 debt: the catalog and the engine read `EffectSpec` lists beyond the
  program, so each part carries the matcher's list (`read_effects` in
  `mechanic_cast.rs`): the AST hash and `effect_structure`, the trigger
  capture derivation in `catalog_builder_trigger_captures::for_spec`, the
  static tables in `catalog_builder_static`, and the unearth, warp, madness,
  miracle, rebound and cascade resolution that finds its effect by spec. Parts
  with engine-read effects: unearth, dash, blitz, warp, ninjutsu, evoke,
  cascade, rebound, madness, megamorph, disguise, plot and miracle. Morph and
  surge carry none. Foretell, split second and affinity refuse until an
  engine test plays them; `mechanic_trigger.rs` owns storm. The engine tests
  of evoke, cascade, madness, miracle, morph, megamorph, disguise and plot do
  not show that the scenario ran the node path; full spec equality covers
  them. A cost of {0} stays one generic
  symbol for the keywords the matchers keep it for.
  Suspend, kicker, flashback, buyback, entwine, escape, emerge, prowl,
  spectacle, bestow, overload, squad, offspring, additional and alternative
  costs, flash and restriction rules remain legacy.
- The card path audit at `d7c507131e` corrects the earlier estimate of
  7,614 node cards. Of the cards with clear nonempty printed abilities,
  1,018 used the fallback and five failed catalog admission. Four of those
  errors lose matcher admissions. The frozen comparison covers 11,367
  successful catalogs, including three dungeons. The report counts 8,943
  programs on admitted fallback and dungeon cards. It compares Oracle IDs
  before ranking the remaining work by whole-card refusal sets.
- The first integrated round 5 checkpoint at `511bd13c9b` retains every
  admission from `d7c507131e` and the 11,367-card matcher control. It adds
  246 successful catalogs relative to the former and moves 1,423 existing
  cards from matchers to nodes. No catalog error remains. There are 7,309
  programs on admitted fallback and dungeon cards. These are catalog counts.
  Publication and paired conformance remain separate checks.
- Node assembly handles vanilla creatures and intrinsic mana from basic
  land types (rule 305.6). Savai Triome and Sapseep Forest exercise land
  types beside other abilities. Attributed displays can span several lines,
  with a single printed ordinal, or share a keyword line. Instill Infection,
  Shoulder to Shoulder, Thor Odinson and Apex Devastator exercise those
  cases. Every instance of a repeated trigger owns a program.
- Ordinary token and combo-piece links retain their component checks.
  Cartographer's Companion exercises Explore through the referenced Map.
  Global keyword grants now select the correct recipients. Pipsqueak,
  Rebel Strongarm still refuses the negated counter condition before catalog
  admission. Special component kinds, Rooms and Prototype retain their
  existing contracts.
- Adventure, split, transform and modal double-faced printings lower only
  when every printed face lowers. The card owns the program ranges and each
  face owns its keyword positions and printed ordinals. Faerie Guidemother,
  Integrity, Clearwater Pathway and Shady Traveler cover all four layouts.
  Breakneck Rider transforms in the engine from a node-checked pack.
- Grouped keywords, mechanics and casting use `NodeAbility::Group` and
  `NodePart`. Typed trigger captures bind the event data for undying,
  persist and storm and are part of evidence even for an explicit empty
  capture list. Static program kind selects the entry replacement slot.
  Remaining trigger readers still use `for_spec`.
- The cost owner checks fixed counts, controller, state, color and types
  when tapping permanents for an activation (rules 107.5 and 602.2).
  Azami, Lady of Scrolls exercises its own Wizard payment and refusal
  when only an opponent controls an untapped Wizard. Matcher activations
  now share the same tap predicates.
- The combined audit through `db6c367891` moves 2,322 existing admissions
  from matchers to nodes since `d7c507131e` and adds 913. Neither the
  branch baseline nor the frozen control lost an admission. The 3,568
  cards outside the node path account for 6,012 programs. Every successful
  catalog loaded in the engine. A counted discard after activation was
  missing from engine admission on five cards including Brain Weevil.
- The first publication refresh at `edd9b3d157` retained the 8,640 playtest
  records and every verification status. In set records 1,109 imports
  became compilable. Pipsqueak, Rebel Strongarm went from a catalog error
  to a compiler refusal for the negated source counter condition. Its
  previous import did not reach catalog admission.
- The first paired run at that snapshot failed 24 Native and 27 PlayerView
  cases out of 19,122 in each mode. The handoff commit failed 13 in each,
  ten of which also failed in the batch. At `d5012f0579` all 19,122
  passed in each mode. The second refresh again preserved membership
  and verification. Of the 24 behavior cases, 19 event hashes changed
  and all command hashes stayed fixed. Keep the batch open until both
  the paired run and workspace gate pass on the combined revision.
- Returning a permanent precedes a subsequent Army choice. A departed
  Explorer uses its last controller. Orc General excludes the ability
  source from its effect even when another Orc paid the activation cost.
  These cases exercise both recipient roots.
- The prototype inset supplies both sets of characteristics before the
  compiler binds their shared printed lines. Frogmyr Enforcer emits
  the same affinity program on each face as the matcher. The compiler
  and evaluator share the boundary between life gain and bolster for
  Honor's Reward. The two integer registers follow their printed order.
- A zone count reads hand and library sizes without inspecting the
  cards. Graveyard counts after milling read the updated zone. Tormod's
  Crypt exiles one targeted graveyard in a simultaneous move after paying
  the sacrifice cost. Mandatory casting costs can require one or two
  chosen discards. Larger payments still need a shared disclosure proof.
- Fixed mana combinations preserve symbol order when the printed and
  typed quantities agree. The cost and damage programs for a pain land
  use its controller directly. Painful mana choices and the two
  independent Cascade instances exercise resolution and recipient roots.
- The target frame distinguishes opponents, players or planeswalkers,
  spells on the stack and cards in a specific or arbitrary graveyard.
  Negate and Odunos River Trawler exercise spell type and the intersection
  of enchantment and creature. The graveyard test at 50, 200 and 800
  candidates counts one predicate visit per candidate and no proposals.
  A separate test rechecks Defeat's power bound after a response.
  Stromkirk Mentor binds the source as an object input to exclude itself.
  Selection and targeting use the same object identity predicate.
- Damage and counters on player sets share a bounded simultaneous batch.
  Prologue to Phyresis exercises the follow-up draw. Discover, Venture,
  Recruit, Incubate, Bolster and manifest dread use the keyword action
  frame. Affinity and split second carry restriction programs. Foretell
  exercises payment and timing with the card face down.
- Search selections survive suspension on multi-card activations, Channel
  and entry triggers. Evolving Wilds exercises one checked library card,
  refusal, decline, checkpoint and shuffle. Escape Tunnel also needs the
  numeric target predicate for its second ability. Reveal followed by a
  move into a hidden hand still needs observer knowledge of the successor.
- Entry replacements now carry only their programs. Creature-type entry
  choices supply the vocabulary from the typed entry domain. Trigger
  captures and optional resolution replace effect records for modular,
  undying, persist, storm and optional library searches. Search and entry
  cleanup retained every catalog hash.
- A controller can decline a whole triggered effect (rule 603.5). Affectionate
  Indrik chooses a fight target before the decision. The Ally pump exercises
  the same decision without a target. Both tests check acceptance and
  decline after a checkpoint and validate the recipient roots. Additional
  decisions in the body still need a continuation.
- A fixed mana payment on resolution can run the effect on payment or
  decline (rule 118.12a). Phantasmal Forces requires the controller to
  still control the sacrificed source. Force of Nature binds the player
  directly for damage. Both match the old payment and program. The payment
  cannot guard a sequence's other instructions.
- Travel the Overworld counts Towns through the affinity owner. The player
  rule programs no longer need effect records. The extra-land test checks
  the number of land plays before and after the source leaves.

- A public search reveal follows the card into its owner's hand only
  when the move has one unambiguous successor. The opponent retains
  the card's identity without its former library position. A private
  search grants the opponent neither observation.
- Mana-only Flashback and Suspend use face declarations. A countered
  Flashback spell goes to exile. Durkwood Baloth pays from hand and
  removes the last time counter before its free cast. Loyalty abilities
  share a per-permanent limit. Freyalise binds the commander clause
  separately from the three abilities and the token's mana program.
- An intervening comparison runs at observation and again on resolution.
  Static source conditions check tap state and attacking status. Hand
  size and life thresholds update with the player's state. The controller
  observes each draw and each life gain. Repeated Incubate actions use
  the same resolved count. Learn owns its choices when it is the whole
  effect of a spell or trigger. Energy uses player counter proposals.

- At `cb68f1fb2a` the combined audit adds 1,133 cards since `d7c507131e`
  and moves 2,558 from matchers to nodes. All successful catalogs load
  in the engine. Both baselines retain all their admissions. The 3,332
  cards outside the node path account for 5,722 programs.
- The third publication check at `622fa16709` retained 8,640 playtest
  records and all verification statuses. All 19,122 cases passed in
  Native and PlayerView. Five compiler assertions failed. The workspace
  gate remains open.
- Swords to Plowshares and Crumble read the departing permanent's
  characteristics before the zone change. A spell shares one announced
  X across modes, amounts and token counts. Buyback returns the spell
  only on resolution. Pipsqueak, Rebel Strongarm now loads and checks
  counters on the attacker at declaration. Successive tap and untap
  instructions re-evaluate the second set after the first action.
- At `3d4cd0fb48` the engine loads 1,272 more cards than at `d7c507131e`.
  Another 2,687 cards moved from matchers to nodes. Neither baseline lost
  an admission. The 3,203 remaining cards account for 5,511 programs.
- Entwine pays for both modes together. Rude Awakening registers Creature
  even in a catalog containing only the spell and lands. Selected library
  cards can enter the battlefield tapped or untapped. Delayed draw waits
  for the next turn's upkeep. A creature observes damage even when it dies
  before the trigger goes on the stack.
- The fourth publication check at `d3a124900f` retained all 8,640 playtest
  cards and their verification statuses. All 19,122 cases passed in each
  of Native and PlayerView. A stale test helper blocked the workspace
  build. The census found a single remaining Recruit effect on Great
  Gilded Boat. Both checks need a fresh run.
- The fifth publication check at `e68db0ce22` kept all 8,640 verified
  cards. Native passed 19,122 cases. PlayerView failed on Balduvian Rage.
  The delayed draw and power boost now share an ability parameter and all
  246 affected cases passed in both modes at `b612e8a806`. The function
  size, compiler assertions, lint and Venture census changes still need
  the complete workspace gate.
- Scavenge reads the exiled card's power. A search can select a card by
  mana value. Pack tactics records total power at declaration. Connive
  binds the current or last known controller and puts counters only on the
  original creature. All 27 affected cases passed in both modes at
  `6448f074fd`.
- At `b6f8ddd110` the engine loads 1,373 more cards than at `d7c507131e`.
  Another 2,783 cards moved from matchers to nodes. No admission was lost
  against the previous audit or the frozen matcher inventory. The 3,107
  remaining cards account for 5,367 legacy abilities. The latest changes
  cover fixed Adapt and Monstrosity activations and optional trigger
  payments made by discarding cards.
- The sixth publication check at `6448f074fd` kept all 8,640 cards with
  no demotions. All 19,122 cases passed in both Native and PlayerView.
  The workspace build, architecture checks, Clippy and doctests passed.
  Two compiler tests and a live program assertion failed. Focused reruns
  passed after the discard, poison reminder and Shahrazad fixes.
- At `8462cda5d3` the engine loads 1,436 more cards than at `d7c507131e`.
  Another 2,845 cards moved from matchers to nodes. The audit lost no
  admissions against the previous checkpoint or the frozen inventory.
  The remaining 3,045 cards account for 5,280 legacy abilities. An
  observer reads its own source separately from the departing object
  and any announced target. The latest 84 affected cases passed in
  both Native and PlayerView.

- The seventh publication check at `8462cda5d3` retained all 8,640
  cards with zero demotions. Both recipients passed all 19,122 cases.
  Clippy and doctests passed. Two capture assertions and a wire test
  failed after delayed draws stopped carrying unused targets and a
  single-role sacrifice learned player scope. The architecture check
  found one remaining consumer of the legacy Fabricate effect.
- At `77155ebcf8` the engine loads 1,696 more cards than at `d7c507131e`.
  Another 2,944 moved from matchers to nodes. No admissions were lost
  against the previous checkpoint or the frozen inventory. The remaining
  2,946 cards account for 5,113 legacy abilities. The work group report
  ranks cards with one outstanding blocker by nested grammar variants,
  keeping new cards and matcher exits separate.
- The latest changes bind damage to its source and observed quantity,
  handle tap, untap and face-up events and preserve the identity of a
  card moving to the graveyard. After fixing the first hit in a sequence
  with multiple damage sources, 155 affected cases passed in both Native
  and PlayerView. Separate Hornet Nest and Dog Walker fixtures passed
  through both recipients, as did the named-counter grants. Cayth now
  grants Fabricate through the same node program used by its own trigger.
- The eighth publication measurement at `a0cd88925f` retained all 8,640
  cards with no demotions. Native and PlayerView each passed all 19,122
  cases. The workspace build failed the size check on `lower_ability`.
  Extracting the trigger frame in `3270197412` cleared that check.
- Through `9abae2b4ec`, trigger bodies can read the caster or drawing
  player independently of the controller. Opponents choose discards or
  sacrifices in turn order. Three existing cases caught a regression in
  the single-controller sacrifice command. All nine affected cases passed
  through both paths after restoring its single-object choice.
- At `d21576dd0b`, the step trigger binds the observed turn player in
  comparison conditions. Indefinite continuous effects use the permanent
  duration under rule 611.2a. The audit sees 904 forms with node evidence,
  including 211 with direct refusals in other contexts. Another 591 have
  direct refusals without a witness. The remaining 2,698 need inspection
  of a blocked ability, a different kind of check or an example.
- Through `6a13d9e971`, the duration owner handles the next turn and
  control of the source. Zone references follow the post-move object
  on a direct exile and return. A bounded library prefix can be exiled
  face up. Energy costs bind positive fixed counts in activations,
  additional spell costs and optional triggered payments. Other costs
  and later decisions keep their own gates.
- A zone trigger can read an observed permanent's owner or controller.
  Printed cases distinguish live control, last known control and the
  owner's graveyard. A nontoken filter with no type restriction now
  handles both a borrowed card and the token exclusion. A single entry
  action can deal damage or apply several snapshot changes to the new
  object. An attacking source can bind its defender separately from its
  controller under rule 508.5. A single target supplies the player hit
  or the controller of the permanent hit.
- The tenth publication run on `ddb8ca8a30` retained all 8,640 cards.
  All 38 test binaries and both 19,122-case compliance runs passed.
  Clippy flagged two local names and a cloned slice in the flicker
  tests. Commit `ddbcc517dd` addresses all three findings. The private
  fixture tests now keep the root audit on the PlayerView run and
  explicitly exercise Native without its path override.
- The eleventh publication run on `12fc8dd885` retained the same pack
  and passed all 38 binaries, both 19,122-case runs, doctests and
  architecture. The workspace Clippy rerun passed after the test-only
  fixes in `591cd91ac8` and `88f6324916`. The 19 changed event hashes
  kept their command identities.
- Through `57efd054f4`, the player set owner visits two singleton
  members of a union once each, excludes a named player, and combines
  identity and opponent checks in one turn-order pass. The new
  `SamePlayer` query compares two player registers. No old comparison
  distinguished teammates from the same player. For a pair there are
  at most two comparisons and one effect per player, with one collection.
  The evaluator checks the emitted loop against a direct membership
  filter at 50, 200 and 800 candidates and with identical bindings.
  The printed three-player examples passed Native and PlayerView.
- Damage observations bind the amount independently of the damaged
  player and the controller. Entry observations preserve an opposing
  permanent's controller at the event. Private discard as an activation
  cost visits the hand after mana payments and commits one batch.
  Exile activation offers scan visible definitions once and require
  a face-up source owned by the recipient. A permanent card gift binds
  its opponent in the entry program, with one casting declaration.
  Each of these owners reuses an existing rules operation. The runtime
  audit lost no cards against either the previous or frozen inventory.

- The publication check at `57efd054f4` kept the same 8,640 Oracle IDs.
  All 38 workspace test binaries, 19,122 cases in each of Native and
  PlayerView, doctests and the architecture check passed. Nineteen of
  the 24 event hashes changed with the same commands. After the test
  fix in `c5489c4fc6`, workspace Clippy and the five affected tests
  passed on the publication worktree.
- At `b3b89ba1e8`, flash with a cleanup sacrifice binds the permanent
  that the spell became. Fixed mana and Behold payments bind to the
  spell, while waterbend keeps its generic assistance separate from
  other mana. Exert records its source as a cost. The first three
  paired reruns covered 19 cleanup, 13 paid flash and exert, and 24
  Behold cases. Another 12 covered waterbend. All passed both ways.
- A player loop computes a personal draw or life change on the
  visited player. Personal damage uses one simultaneous batch.
  A reference to the acting player is scoped to its operation.
  Division by a positive constant records the rounding direction.
  Unequal three-player counts and odd totals passed both paths.
  A set difference can exclude the source or event subject by
  identity. A recorded choice reuses its selection, and a filtered
  zone-change result checks the actual successor.
- The separate card review caught an illegal creature target for
  Null Brooch. The compiler emitted `SpellNoncreature`, but the engine
  checked for a battlefield permanent. The repair in `ebef20b285`
  reads the spell's type on the stack. The two artifact controls
  and 22 independent damage and discard draft cases passed in both
  modes. The drafts remain outside the published pack.

- Publication at `b3b89ba1e8` kept all 8,640 cards and passed all
  38 test binaries, doctests, architecture and 19,122 cases per mode.
  The 19 changed event hashes kept the same commands. Strict Clippy
  and 12 affected tests passed after three local lint fixes.
- `OpponentCount` supplies a cardinality where the existing opponent
  test returned a Boolean. It scans the active ring and team membership
  once, with no allocation or proposals. The reference counts cover
  50, 200 and 800 players, teams and departures (C4). Integer extrema
  and colored spell payments reuse verified comparisons and payment
  queries. Their cost is bounded by the expression and the five colors.
  Existing paired cases and 19 rounding and 13 opponent draft cases passed.
- Placing source counters and paying Blight reuse the existing cost
  choices. A source power read keeps its own incarnation when a second
  object pays the cost. Removing all counters visits the counter kinds
  on one announced permanent. A standalone triggered Blight offers one
  controlled-creature choice. Composed choices remain refused. A
  library-top selection reads at most one card per player (P32, C4).
- Blocking, becoming blocked and remaining unblocked use the role
  observations at blocker declaration. Each ability fires once per
  change under rule 509.3, independent of the number of pairs. Its
  defender is captured once. Literal color replacement on a spell
  emits one contribution per selected object and honors changes to
  the spell's color words. The 51 affected existing cases passed in
  both modes (C4, L200).
- The card review of Rally for the Throne exposed a stale creature
  count. `1ddc31685c` stages token creation before a later region
  selection, including selection in a conditional branch (rules 608.2c
  and 608.2h). The cursor reuses the existing creation and selection
  operations, with one bounded program scan and no extra proposals
  (T500). Zero and one preexisting creatures and the unpaid branch
  passed. All 38 payment draft cases passed in Native and PlayerView
  with their original pack. No draft entered the verified pack.
- Conditions read cast timing and the active player, invert branches
  for negation and test a single validated permanent before the first
  effect (rules 608.2b–h). Prismatic Ending can target a two-mana
  permanent with either payment. Only the two-color payment exiles it.
  Comparing two registers at resolution leaves announcement legality
  intact. It takes constant work and no proposals. All 16 timing and
  condition review faces have paired drafts (C4).
- One register holds a bound number across groups. Mana symbols of a
  single color, distinct basic land types, creature powers and permanent
  colors use existing battlefield queries for the exact qualifying set.
  Each query scans once outside player loops. All 59 affected cases
  passed both paths, including hybrid symbols, duplicates and changes
  in response. The separate ward, negation and devotion review covered
  34 faces with 68 paired cases (C4, L200).
- Discard ward, a source counter payment and a turn-player mana payment
  use existing decisions. The latter requires an unconditional step
  trigger. Only the turn player can pay. Removing Snow uses a single
  captured supertype. An absent supertype has no effect and invalid
  tags still fail. Paired tests cover mana production and expiry.
  Neither owner adds scans beyond the existing choices (C4).
- Damage totals read the current turn's history before the first effect.
  One pass sums damage to a specified player or their opponents without
  allocating a collection or emitting proposals. Occurrences, prevention
  and combat-only filters remain separate. These reads reuse the
  verified history queries (C4).

- `Operation::AggregateObjects` (tag 42) reads signed power, toughness
  or mana value over a bounded selection. Existing counts cannot
  compute a minimum, maximum, total or number of distinct values over
  an arbitrary filtered set. No matcher owner retired. The verifier
  charges the bound and rejects an independent scan in an iteration.
  Empty selections give zero (CR 107.2). Each of 50, 200 and 800
  candidates contributes one characteristic read. Extrema and sums
  need constant auxiliary space. Distinct values use an ordered set
  with one entry per distinct key and logarithmic insertion cost.
  Neither path proposes events. Identical consecutive reads share
  a register before the first change, including both axes of a
  modifier (CR 608.2h). The reference checks use the full selection
  and compare the captured values with the resolved state (C4, L200).
- `ContributionKind::SwitchPowerToughness` (tag 49, effect kind 35)
  applies after base changes, modifiers and counters (CR 613.4e).
  A set or modifier cannot express the layer 7d operation. No matcher
  owner retired. Each selected object receives one effect. Applying it
  checks identity and swaps two values without allocation or proposals.
  The full ordering reference agrees on 50, 200 and 800 applications.
  Generic ordering of independent parts on the same object still uses
  1,225, 19,900 and 319,600 dependency comparisons respectively (L200).
- Caster payments reuse the triggered cost decision. The captured caster
  controls payment and can decline or lack the mana. No new scan or
  proposal kind is needed (C4).
- Review of the distinct-power condition found that a staged spell
  discarded the creatures' damage assignments. The resolver now sends
  both assignments to the same damage path as triggered fights
  (CR 701.14a). The ordinary and no-coven replays both pass, with
  55 cases on each recipient path. Of 49 faces in this review, 48
  have paired drafts. Guiding Hydra still lacks an independent FRA
  source in the pinned inventory. No promotion is included.

- A caster binding records the supported payment outcome. An opposing
  creature caster can pay or take the declined consequence. Separate
  probes cover life loss and damage, prevention and a departed source.
  The existing trigger, cost and damage proposals suffice (C4).
- Power-only and toughness-only base changes reuse layer 7b contributions.
  No additional traversal or vocabulary. Six paired cases cover later
  modifiers, switches, counters, expiration and a noncreature subject
  (CR 208.3). Five admissions and two matcher exits (L200).
- `ObjectPredicate::CardName` (tag 20) binds a semantic identity once per
  selection. A separate name selector cannot compose under negation or
  disjunction in a single predicate. The node graveyard owner now uses
  the same predicate for one or all graveyards, replacing its two
  card-type selectors. Matcher consumers still need their selectors.
  The name test compares both split names and exclusion with the
  original selector. At 50, 200 and 800 objects it records one lookup
  and 50, 200 and 800 candidate reads respectively. Auxiliary storage
  is bounded by predicate size plus one result set, with no proposals.
  Full and incremental catalog admission reject unresolved identities.
  The target path still refuses the atom (CR 201.2a, C4, L200).
- Independent review through the first object reductions added 27 drafts
  and 41 successful replays per mode. The publication measurement at
  `bd0f30b2eb` retained 8,640 verified cards. All 19,122 cases passed
  in both modes. The two stale compiler assertions passed on rerun
  after testing positional parameter binding and the active-player
  branch. The refreshed census passed architecture checks.

- The cold linker registers literal names from successfully lowered
  selections. Rufus Shinra and Jiang Yanggu now compile through nodes.
  Separate card drafts check whether the correct controller has the
  named permanent. Nine cases pass in each mode.
- A Saga bar binds one through ten distinct numbered triggers (CR 714.2).
  A shared line requires identical lowered bodies. Read ahead uses the
  highest printed number as the upper bound of the existing entry choice
  (CR 702.155). Ten printed declarations pass the node check even where
  a chapter body still refuses. The separate granted form needs its
  recipient's chapter binding. Twelve new admissions and five matcher
  exits come from chapter lowering. Three more matcher exits use an
  immediately preceding source exile receipt for a transformed return
  under the ability controller (CR 400.7, 712.14).
- A static source can block an additional fixed positive count of
  creatures. A resolving effect can require a single captured creature
  to attack if able (CR 508.1d, 509.1a). Live subject queries outside
  fixed source and target identities remain refused. The two owners
  reuse existing rules and add no battlefield scan. Ten matcher exits
  and seven new admissions include Kookus with its named condition.
  The block and initial chapter reruns passed 33 cases per mode.
- Downstream review through the named selections recorded 28 face
  drafts. The 26 with supported shards passed 32 cases per mode.
  Compound Fracture and Baloth Packhunter still need ANB execution.
  The two wording differences for Wall of Tombstones and Riptide
  Mangler remain open. None of these drafts changes pack membership.
- The sixteenth measurement on `c901aae373` retained 8,640 cards and
  passed 19,122 cases in each mode. The compiler assertion and lint
  repairs passed targeted reruns. The saved measurement is `1792281601`.
- Class bars use sorcery timing and the preceding class level (CR 716).
  Level up gates contributions and nested abilities on nonoverlapping
  bands of level counters (CR 711, 702.87). Together the two owners
  added two cards and took 19 off matchers. The Class and Level Up
  reruns passed nine and 27 cases respectively in each mode.
- Temporary defender exceptions for fixed recipients use the existing
  restriction (CR 702.3). The source can also use its toughness to
  assign combat damage. Temporary and selected toughness assignments
  remain refused. The two owners added nine admissions.
- IR 141 stores the actual positive amount of each life gain in turn
  history. A single initial query adds one player's amounts in one
  checked pass (CR 119.3, 119.9). Separate losses, other players and
  reset at the next turn have independent controls. The query adds 13
  admissions with 15 faces. A verified definition whose hash changed
  only because of versioning still goes through the paired rerun.
- The chapter review recorded 14 face drafts. Thirteen passed 45 cases
  per mode. Year of Hell lacks an independent printed record and the
  TRK shard. The attack packet passed 22 cases per mode with two
  additional Kookus checks pending Keeper of Kookus's protection grant.

- From `a186443071` to `639a11b723`, the combined runtime audit adds
  30 cards and moves Kaheera and Sporecrown Thallid from matchers to
  nodes. No admissions were lost. The 83 focused cases passed in Native
  and PlayerView. [Historic](../compliance/cases/foundation/historic-cast)
  and [color alternatives](../compliance/cases/foundation/cast-color-union)
  compare the spell on the stack once per observer, including overlap
  (CR 603.2c and 700.6). The color list uses the existing catalog operand.
  [Nonmana activations](../compliance/cases/foundation/node-observers/opponent.mtg)
  distinguish the activator from the source controller. Static subtype
  alternatives reuse one selector and apply once to a Cat Beast. The
  token owner shares literal characteristics with rules-defined tokens
  and binds a promised gift to its recipient. Spell gift branches remain
  refused. No new query, action or selector was needed.
- [Graveyard cast triggers](../compliance/cases/foundation/graveyard-cast)
  use the owner's identity and the live source (CR 108.4a and 113.6m).
  The previous battlefield and stack scan missed these subscriptions.
  Catalog admission indexes printed abilities by face. Prefix extension
  indexes only appended faces. A cast visits each graveyard card once,
  with one index lookup per face and one ability vector per matching
  card. No other event scans the graveyards for these abilities. Checked
  builds compare the index to the full face scan. The extension test
  visits 50, 200 and 800 cards and finds 10, 40 and 160 subscriptions.
  The printed response case exiles the source before payment.
- Separate review branches hold 19 sacrifice-cost drafts, 13 cast-target
  drafts and 70 spell-filter drafts. The first two passed 49 and 30
  cases per mode. Of the 70 spell-filter drafts, 68 passed 170 cases
  per mode. Necklace of Girion lacks a HOC shard. Traxos, Scourge
  Eternal lacks a FRA shard and an independent pinned record. None
  of these drafts changes verified pack membership.

- From `639a11b723` through `87c8dfb268`, 87 cards gained admission
  and 44 moved off matchers. The audit recorded no lost admissions or
  runtime load failures. [Static type conjunctions](../compliance/cases/foundation/static-types)
  require every positive card type. The selector has an explicit match mode
  in artifact version 105. [Trigger subjects](../compliance/cases/foundation/trigger-types)
  test one union per object, so an artifact creature dying causes one
  occurrence even when both types match (CR 205.2b and 603.2c). The
  simultaneous case orders two distinct occurrences under CR 603.3b.
- Optional tap or untap uses the public tapped-state decision with decline.
  Paying an activation can exile one matching card from the payer's
  graveyard. A type list uses the zone's card-type registry. A declaration
  can observe the source and two other attackers once for the whole
  batch. Goad of one announced permanent keeps the controller capture.
  Optional goad retains its separate Boolean decision on the matcher path.
  The combined runs passed 271, 90 and 123 focused cases respectively in
  each mode. The inspection owner lowers the initial hand or bounded
  library prefix and records the viewer separately from the owner.
- The previous publication check on `c85a24a7a1` retained all 8,640
  verified IDs and passed 19,148 cases per mode. Six tests that still
  assumed the previous representations passed on targeted rerun. The
  saved publication snapshot is `6db8023038`.
- The version 105 regeneration through `dc24c13f77` retained 8,640
  verified cards. Clairvoyance checks the emitted inspection and scheduled
  draw directly. The library cursor repair in `6156b84d79` passed all
  37 sequence tests and the 77 review cases passed in both modes,
  including Inverted Iceberg. The fixture snapshot is `e3680d4aed`.
- Through `fb7db40bf1`, 59 cards moved off matchers and 20 new cards
  gained admission. No card was lost or promoted. Destruction counts
  in `f94fdaa0c5` read the committed move receipt once per count,
  with the before-move filter. This covers seven matching sets and two
  transitions on the matcher path. See [movement results](../compliance/cases/foundation/movement-results).
- In `25aadd8ba4`, 14 cards use one mandatory paid creature. Power,
  toughness and mana value read its pre-sacrifice reference. The cost
  belongs to its own face and a wrong component or phase is refused.
  [Damage before draw](../compliance/cases/foundation/sacrificed-power-card-flow/damage-before-draw.mtg)
  caught the input-order dependency when resuming prevention. The shared
  program and strict decoder now use the node order (`3dd002358d`).
  Six verified consumers left `EffectSpec::ObjectValueChange`. Remove
  its single-consumer registration when Delif's Cone can capture the
  target for a delayed unblocked-attacker trigger.
- The other 36 exits use existing IR. Thirteen entry triggers choose
  lands in one bounded scan and return them to their owners, including
  [the entering land](../compliance/cases/foundation/public-object-selection/entry-returns-itself.mtg).
  An independent rider still needs its own body. Eleven damage triggers
  read the controller and actual total per source. An attached source
  supplies no recipient in this binding. Seven static abilities read
  the chosen creature type. Three quantities use death or cast history.
  Twitch and Elite Interceptor resume a tap, untap or decline decision
  before drawing. These reads and decisions add constant work per
  event or frame. There is no new selector or query.
- The combined pack at `fb7db40bf1` passed 254 affected cases and then
  all 19,187 cases in each mode. Strict Clippy for the compiler and
  content crates and the refreshed architecture census passed. The
  compiler suite passed 1,299 tests with one ignored. Snapshot
  `ae8a16abf9` contains the supported pack, census and refreshed SOC
  evidence. Other sets await the next full publication run.
- The next batch moved another 30 cards off matchers and admitted
  14 more. In `fad05ae4e5`, 19 exits share the activated library
  selection. An inclusive fixed mana ceiling uses a revealed choice
  followed by a check that the card remains in the searched library.
  Other typed filters bind a private set during resolution. The existing
  selectors make one linear pass per filter, choose at most one card,
  move it once and shuffle once. See [bounded recruitment](../compliance/cases/foundation/rebel-search)
  and [permanent subtype](../compliance/cases/foundation/library-movement/moggcatcher-permanent.mtg).
- In `83f99b9a85`, 11 exits share the attached host's death event.
  Its previous incarnation supplies the last controller and signed
  properties. The same immutable input is available across steps with
  constant work per read. An explicit return from the graveyard uses
  the successor. See [controller and toughness](../compliance/cases/foundation/05-effects/attached-death-uses-lki-toughness-and-controller.mtg)
  and [life and draw](../compliance/cases/foundation/05-effects/attached-death-toughness-life-draw-lki.mtg).
  The audit caught an invalid arrival capture on Seed the Land. Keep
  that token definition refused until the successor contract supports
  it. The repair changed no admitted catalog. All 182 affected cases
  passed in each mode, 26 focused compiler tests passed and the
  refreshed architecture check passed. Snapshot `01797d2976` retains
  the combined pack and census. The Aura checks at `31fce399b2`
  follow the damage operands directly through the emitted programs.
- The batch ending at `26ea750fa9` moved 36 cards off matchers. Two
  history filters bind the turn of each candidate's controller or the
  departed payment source. Two static conditions use the registered land
  subtype names. Fourteen cards share literal subtype edits. A replacement
  clears its domain once, then subsequent names retain the earlier ones.
  Static and resolving effects use the same type-change operands. See
  [attack history](../compliance/cases/sets/ICE/halls-of-mist.mtg),
  [payment history](../compliance/cases/sets/FEM/vodalian-war-machine.mtg)
  and [animation](../compliance/cases/foundation/05-effects/artifact-creature-animation-retains-types.mtg).
- Sixteen trigger migrations share entry, tap, departure or combat-pair
  filters. Each event checks its available characteristics. The first
  paired run caught a missed trigger on a borrowed Elf. The observer
  now checks [the destination graveyard](../compliance/cases/foundation/nontoken-death-tokens/destination-and-choice.mtg)
  separately from the former controller. Power and keyword checks require
  live objects. Two more migrations bind a single receipt for a group
  of legal targets, then visit the actual [exile arrivals](../compliance/cases/foundation/move-successors)
  once to return them. The corrected batch passed 98 cases in both modes,
  the structure check and strict compiler Clippy. Validation snapshot
  `c4b121f700` passed the architecture check and 1,310 compiler tests.
  The separate release capacity test was ignored. No card was promoted.
- The batch ending at `fd582baf1b` moved another 22 cards off matchers
  and admitted 23 more. Commander and enchanted states gained their
  first node witnesses. The commander must be both owned and controlled
  by the controller of the ability. See [foreign commander](../compliance/cases/foundation/lieutenant/foreign-commander.mtg)
  and [Celebration](../compliance/cases/foundation/celebration/end-step.mtg).
  A cast with [several legal targets](../compliance/cases/foundation/06-stack/repartee-multiple-targets.mtg)
  still triggers once. The continuous selector retains its controller
  restriction when checking whether a permanent is enchanted.
- A damage query can [filter the source type](../compliance/cases/foundation/05-effects/filtered-turn-damage-life-gain.mtg).
  Two consecutive effects can share the [controller's total](../compliance/cases/foundation/05-effects/turn-damage-transfer-accumulates.mtg)
  across a life change. A damage proposal invalidates the read.
  Combat triggers for [controlled subtypes](../compliance/cases/sets/MH1/ingenious-infiltrator.mtg)
  and attached creatures distinguish the damaged player from the
  controller. An Equipment uses the attached-object observer because
  the enchanted-creature observer requires an Aura. [Curiosity](../compliance/cases/sets/EXO/curiosity.mtg)
  keeps its controller binding for damage to an opponent.
  All 216 cases from the two batches passed together in normal and
  PlayerView execution on the final validation pack. Snapshot
  `d31b9f72c3` passed the architecture check and 1,312 compiler tests.
  The separate release capacity test was ignored. Strict compiler
  Clippy and the structure check passed. No card was promoted.
- The batch ending at `41d5441ff2` moved 56 cards off matchers and
  admitted 15 more. In `959487a88f`, one guard can cover several
  [static changes](../compliance/cases/foundation/lieutenant/static-loss.mtg)
  or an ability granted to the source. Both the grant and its companion
  use the [declared zone](../compliance/cases/foundation/max-speed/graveyard-activation-at-four.mtg).
  The grammar independently attributes a missing range only when the
  corresponding printed line matches the selected AST. All 14 cards
  blocked on conditional abilities now use nodes.
- The [other Aura](../compliance/cases/sets/MH1/face-of-divinity.mtg)
  check excludes the source. The other creature check excludes the host.
  A [basic land](../compliance/cases/sets/DRK/goblin-shrine.mtg) must
  have both the named subtype and the basic supertype. In `712b6fb940`,
  a dying host can trigger a return of the Aura's own successor to
  [its owner's hand](../compliance/cases/foundation/05-effects/attached-source-return-owner.mtg).
  [Token creation](../compliance/cases/sets/40K/nurgle-s-rot.mtg)
  still resolves independently.
- Six mechanics gained their first node witnesses. [Outlast](../compliance/cases/foundation/outlast/activation.mtg)
  uses an ordinary sorcery-speed activation. [Mentor](../compliance/cases/foundation/03-combat/mentor-rechecks-after-counter.mtg)
  rechecks relative power. [Enlist](../compliance/cases/foundation/enlist/last-known-power.mtg)
  uses the captured creature's power. Living weapon, For Mirrodin! and
  job select each create and [attach to their own token](../compliance/cases/foundation/05-effects/living-weapon-reattachment.mtg).
  Enduring Sliver still needs the ability to grant Outlast to others.
- Validation snapshot `8306b54e7f` retains the combined pack, refreshed
  SOC evidence and census. All 247 affected cases passed in normal and
  PlayerView execution, covering all 53 verified cards that migrated.
  The other three migrations and 15 new admissions await card review.
  The compiler suite passed 1,315 tests and ignored the separate release
  capacity test. Strict compiler Clippy, structure and architecture checks
  passed. No card was promoted.
- The batch ending at `34a8bfbc30` moved 67 cards off matchers and
  admitted 12 more through nodes. Damage triggers bind the
  [enchanted creature](../compliance/cases/foundation/05-effects/attached-damage-backfires-controller.mtg),
  [Aura controller](../compliance/cases/foundation/05-effects/attached-received-damage-gains-aura-controllers-life.mtg)
  or [amount dealt to a player](../compliance/cases/foundation/05-effects/attached-combat-player-damage-tokens.mtg)
  as required. Destroying the damaged creature still needs a binding
  for the event object alone, as in Mortal Wound.
- [Protection](../compliance/cases/sets/TSP/pentarch-ward.mtg) keeps the
  granting Aura attached and reads a fixed color or a single choice on
  entry. Land mana checks the [basic supertype](../compliance/cases/foundation/land-qualified-mana/basic-land.mtg),
  [controller](../compliance/cases/foundation/land-qualified-mana/opponent-effective-type.mtg)
  and [color restriction](../compliance/cases/foundation/land-qualified-mana/colors-only.mtg).
  Both forms now have witnesses. Other uses still have refusals outside
  the matcher queue.
- Seven mechanic forms gained their first witnesses. Repeated
  [Myriad](../compliance/cases/foundation/myriad/multiple-instances.mtg)
  and [Mobilize](../compliance/cases/foundation/mobilize/multiple-instances.mtg)
  instances link separate sets of attacking tokens. [Battle cry](../compliance/cases/foundation/03-combat/battle-cry-resolves-current-attackers.mtg)
  checks attackers at resolution. [Extort](../compliance/cases/foundation/extort/multiple-instances.mtg)
  offers payment per trigger. [Reinforce](../compliance/cases/foundation/reinforce/discard-is-cost.mtg)
  discards as a cost. Vanishing works with [entry counters](../compliance/cases/foundation/vanishing/entry-counts.mtg)
  and [without a number](../compliance/cases/foundation/vanishing/numberless-last.mtg).
- Validation snapshot `bd9a0f4d82` retains the pack, SOC evidence and
  census. All 239 cases passed in Native and PlayerView, covering all
  55 verified migrations. The other 12 migrations and 12 new admissions
  await card review. No card was promoted. The compiler suite passed
  1,318 tests and ignored the separate release capacity test. Strict
  compiler Clippy, structure and architecture checks passed. Four
  existing effects each have one verified matcher user left. See
  `24a29e4fa1` for those users. The vocabulary budget did not change.
- The batch through `b2de0d0d46` moved 98 cards off matchers and added
  14 admissions. Fourteen forms gained a first witness. The matcher
  queue lost 13 contracts. [Damage](../compliance/cases/foundation/05-effects/attached-damage-destroy-source-reattaches.mtg),
  [tapping](../compliance/cases/foundation/05-effects/attached-tap-draw-repeat.mtg)
  and [leaving play](../compliance/cases/foundation/05-effects/attached-leave-token-source-leaves.mtg)
  bind the host observed at trigger time. An Aura that enchants several
  permanent types checks whether the [host is a creature](../compliance/cases/foundation/07-turn/enchanted-permanent-phasing-no-grant.mtg)
  when applying its bonus.
- Mana abilities read a [recorded color](../compliance/cases/foundation/04-mana/recorded-color-absent-produces-nothing.mtg)
  and may offer a [fixed alternative](../compliance/cases/foundation/04-mana/fixed-or-chosen-all-kinds.mtg).
  Tapped entry and the color choice occupy separate printed positions
  even when the parser groups them. The next activation keeps its ordinal.
- [Bestow](../compliance/cases/foundation/02-casting/bestow-illegal-target-resolves-creature.mtg)
  registers Aura and binds an enchant creature target. [Disturb](../compliance/cases/foundation/02-casting/disturb-countered.mtg)
  pairs the front cost with the back's graveyard replacement.
  [Escape](../compliance/cases/foundation/02-casting/escape-self-rejected.mtg)
  excludes the source from its graveyard cost. Face declarations also
  cover [Freerunning](../compliance/cases/foundation/02-casting/freerunning-variable-cost-zero.mtg),
  [Harmonize](../compliance/cases/foundation/02-casting/harmonize-power-reduction.mtg),
  [Mayhem](../compliance/cases/foundation/02-casting/mayhem-new-incarnation.mtg),
  [Sneak](../compliance/cases/foundation/sneak/modal-alternative.mtg),
  [Spectacle](../compliance/cases/foundation/spectacle/combat-damage.mtg)
  and [Prowl](../compliance/cases/foundation/prowl/blocked.mtg). Ten Prowl
  abilities pass individually. Other blockers still prevent a whole card
  from using that node.
- The audit found 3,760 abilities on matcher cards across 1,245 syntax
  families, down from 3,946 and 1,261. The 16 families that dropped out
  include both recorded-color mana forms and the graveyard replacement.
  Check shared compiler, fixture and renderer uses before deleting them.
- Validation snapshot `c3538f805c` retains the rebuilt pack, SOC evidence
  and census. Native and PlayerView both passed all 421 cases, covering
  all 92 verified migrations. Six other migrations and 17 newly admitted
  faces await card review. No card was promoted. The compiler suite passed
  1,321 tests and ignored the separate release capacity test. Strict
  compiler Clippy, structure and architecture checks passed.
- The batch through `64821346e3` moved 164 cards off matchers and added
  12 admissions. Ten forms gained a first witness, including observed
  sets, set difference, set union and random order. The selection binding
  blocked 68 matcher cards, down from 221. Search scope and library
  choices in triggers dropped out of the queue. Two searches exposed a
  missing binding for announced X.
- A library search can bind [an announced count of zero](../compliance/cases/foundation/library-movement/spell-search-announced-count-zero.mtg)
  or [an announced mana value](../compliance/cases/foundation/library-movement/spell-search-announced-mana-value.mtg).
  The searcher and [the library owner](../compliance/cases/foundation/library-movement/spell-search-opponents-library.mtg)
  can differ. Selected cards retain their identities through
  [graveyard ordering](../compliance/cases/foundation/library-movement/spell-search-orders-graveyard-arrivals.mtg)
  or [counted exile](../compliance/cases/sets/ICE/jester-s-cap.mtg).
- Inspection checks [which cards may move](../compliance/cases/foundation/library-movement/observed-entry-mixed-eligibility.mtg)
  within the observed set, even for a [short library](../compliance/cases/foundation/library-movement/inspection-entry-short-library.mtg).
  The [single-card hand choice](../compliance/cases/foundation/05-effects/inspected-library-hand-accept.mtg)
  precedes [ordering the remaining cards](../compliance/cases/foundation/05-effects/library-choice-moves-before-order.mtg).
  The audit found 3,558 abilities on matcher cards across 1,238 syntax
  families, down from 3,760 and 1,245.
- Validation snapshot `403bf12220` retains the pack and census. Native and
  PlayerView both passed all 205 cases, including the three verified
  migrations. The other 161 migrations and 13 newly admitted faces await
  review. No card was promoted. The compiler suite passed 1,324 tests
  and ignored the separate release capacity test. Strict compiler Clippy,
  structure and architecture checks passed.
- The batch through `30e9403cf7` moved 32 cards off matchers and added
  29 admissions. `Count::Between`, `ObjectFilter::InSet` and
  `Expr::DistributedShare` gained first witnesses. The missing target
  group binding affected 12 matcher cards, down from 41. The audit found
  3,521 abilities on matcher cards across 1,235 syntax families.
- A [bounded range](../compliance/cases/foundation/bounded-owner-hand/counterintelligence-empty.mtg)
  and [announced X](../compliance/cases/foundation/dynamic-target-count/reject_fewer_than_x.mtg)
  constrain the target count at announcement. Each [mode](../compliance/cases/foundation/dynamic-target-count/modal_announced_x.mtg)
  keeps its own legal set. A sole variable group can be absent when
  [X is zero](../compliance/cases/sets/TSP/magus-of-the-candelabra.mtg)
  or [the source has no counters](../compliance/cases/foundation/verse-counters/zero-counters.mtg).
  A [later instruction](../compliance/cases/sets/LEG/winter-blast.mtg)
  rechecks the zone and flying within the original legal group.
- A damage division checks the [announced total](../compliance/cases/foundation/05-effects/chosen-divided-damage-rejects-wrong-total.mtg).
  Each [remaining target](../compliance/cases/foundation/05-effects/chosen-division-keeps-allocations.mtg)
  keeps its original share. A [separate player target](../compliance/cases/sets/ICE/fiery-justice.mtg)
  has its own legality check.
- Validation snapshot `0905553a79` retains the pack and census. All 134
  cases passed in Native and PlayerView, including five templates with
  default bindings. The cases cover all 17 verified migrations. The other
  15 migrations and 29 newly admitted faces await review. No card was
  promoted. The compiler suite passed 1,327 tests and ignored the separate
  release capacity test. Strict compiler Clippy, structure and architecture
  checks passed.
- The batch through `d6db7f56bc` moved 32 cards off matchers and added
  20 admissions. `ObjectFilter::Condition`, `ObjectRef::Result`,
  `ObjectRef::BlockPair`, `BlockRole::Blocker`, `BlockRole::Other` and
  `TurnPoint::CombatEnds` gained first witnesses. Matcher cards still use
  3,451 abilities across 1,223 syntax families. Mammoth Harness needs
  an immediate effect on the opposing creature. Infinite Authority needs
  a second scheduled effect if that creature was destroyed.
- The [block pair](../compliance/cases/foundation/03-combat/combat-block-delays-destruction-and-excludes-walls.mtg)
  supplies the opposing creature to the delayed resolution. Other
  triggers bind the permanent that [entered tapped](../compliance/cases/foundation/05-effects/controlled-tapped-entry-untaps.mtg)
  or [triggered destruction by tapping or taking damage](../compliance/cases/sets/EOE/cryoshatter.mtg).
  [Damage history](../compliance/cases/foundation/03-combat/damaged-creature-death-source-dies.mtg)
  restricts the death trigger to creatures damaged by its source this turn.
- A land chosen for [mandatory reattachment](../compliance/cases/foundation/05-effects/attached-reattach-indestructible.mtg)
  must be the sole object in the result of that choice.
  [Optional reattachment](../compliance/cases/foundation/05-effects/attached-land-destroy-then-reattach-replaced.mtg)
  keeps the controller's decision after destruction or its replacement.
- Validation snapshot `d2a3c379b3` retains the pack and census. All 234
  cases passed in Native and PlayerView, covering the 30 verified
  migrations. The two other migrations and 20 newly admitted faces
  await review. No card was promoted. The compiler suite passed 1,331
  tests and ignored the separate release capacity test. Strict compiler
  Clippy, structure and architecture checks passed.
- The batch through `e2f67e9c8f` moved 36 cards off matchers and added
  18 first witnesses. These include all four ballot types,
  `Expr::Votes`, `ObjectSet::Created`, `ObjectSet::MovedBy` and
  `Operation::Together`. Eight matcher contracts cleared. Matcher cards
  still use 3,397 abilities across 1,209 syntax families.
- [Controller-first voting](../compliance/cases/foundation/voting/dilemma-controller-starts-voting.mtg)
  binds word counts, winning objects and colors. Subsequent decisions
  retain each [voter's identity](../compliance/cases/foundation/voting/dilemma-money-preserves-voter-identity.mtg).
  Hand resets keep each player's draw tied to the
  [cards actually moved](../compliance/cases/foundation/05-effects/entry-hand-shuffle-receipt-replacement.mtg).
- A public choice can [select nothing](../compliance/cases/foundation/bounded-public-choices/untap-none.mtg)
  or bind the [spell caster](../compliance/cases/foundation/bounded-public-choices/caster-chooses-land.mtg)
  as chooser. A [joint sacrifice](../compliance/cases/foundation/simultaneous-sacrifice/structural-collapse-overlap.mtg)
  resolves both roles before dealing damage to the same player.
- A [minus-X loyalty cost](../compliance/cases/foundation/planeswalkers/chosen-x.mtg)
  binds the amount at activation. A [fixed token batch](../compliance/cases/foundation/planeswalkers/elementals-end-step.mtg)
  and a [source-power batch](../compliance/cases/foundation/05-effects/power-token-batch-delayed-exile.mtg)
  retain the created incarnations until the next end step. PlayerView
  accepts these captures only with the linked exile program. The
  [optional crafted attacker](../compliance/cases/foundation/05-effects/craft-throne-linked-return.mtg)
  uses the position after all sacrifices.
- Validation snapshot `9beb253fe2` retains the pack and census. All 125
  cases passed in Native and PlayerView, including coverage for all
  20 verified migrations. No card was promoted. The compiler suite passed
  1,337 tests and ignored the separate release capacity test.
  Both recipients reconstructed the delayed exile from serialized views.
  Structure, strict Clippy and architecture checks passed.
- The batch through `4b39b42a63` moved 40 cards off matchers and added
  15 first witnesses, including `ObjectFilter::AbilityOf`,
  `Operation::Retarget`, `KeywordAction::PhaseOut` and
  `ObjectFilter::BlockingObject`. Eight matcher contracts cleared.
  The remaining 3,352 abilities use 1,191 matcher syntax families.
- An announced X can determine [activation damage](../compliance/cases/foundation/keyword-damage/activation-x.mtg)
  or a spell's additional cost. An [illegal target](../compliance/cases/foundation/05-effects/chosen-divided-life-payment-target-departure.mtg)
  loses its share without refunding the original payment. An
  [entry sacrifice](../compliance/cases/sets/MBS/kuldotha-flamefiend.mtg)
  gates damage after the shares are assigned.
- A [target change](../compliance/cases/foundation/06-stack/target-change-preserves-source-controller.mtg)
  keeps the original spell's controller. A [counter followed by a choice](../compliance/cases/foundation/bounded-public-choices/counter-then-untap.mtg)
  resolves in printed order. Each [entry mode](../compliance/cases/sets/NPH/tormentor-exarch.mtg)
  has its own targets and resolution program.
- Combat queries distinguish current blockers from both sides of a
  block. A [sacrificed Aura](../compliance/cases/foundation/03-combat/attached-blocker-destruction-loses-attacker.mtg)
  uses its last known attachment and that creature's current blockers.
  [Temporary rampage](../compliance/cases/sets/LEG/rapid-fire.mtg)
  shares the keyword's blocked trigger.
- Validation snapshot `ac91ce711c` retains the pack and census. All 143
  cases passed in Native and PlayerView, including coverage for all
  22 verified migrations. No card was promoted. The compiler suite passed
  1,343 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `231300e4cb` moved 85 cards off matchers and added
  16 first witnesses, including `Mechanic::Soulbond`,
  `ObjectRef::PairedWith`, `Change::ChosenAbility` and
  `Condition::AnyOf`. The matcher queue shrank by 11 contracts.
  The remaining 3,226 abilities use 1,167 matcher syntax families.
- A live pair shares bonuses and granted abilities until a
  [partner leaves](../compliance/cases/foundation/05-effects/soulbond-partner-leaves.mtg).
  An [activation already on the stack](../compliance/cases/foundation/05-effects/soulbond-granted-activation-source-leaves.mtg)
  still resolves if the creature granting the ability leaves.
- A [temporary bonus](../compliance/cases/foundation/05-effects/chosen-type-bonus-temporary-snapshot.mtg)
  locks in the creatures of the chosen type on resolution.
  [Dream Coat](../compliance/cases/sets/LEG/dream-coat.mtg) binds its
  colors to the enchanted creature. [Illusionary Terrain](../compliance/cases/foundation/05-effects/chosen-basic-land-type-pair-distinct-control.mtg)
  reads two distinct land types from a single entry choice.
- [Devoid](../compliance/cases/foundation/05-effects/devoid-colored-card-in-hand.mtg)
  defines color in hand. [Hexproof from a color](../compliance/cases/foundation/05-effects/hexproof-from-last-known-source.mtg)
  can use a source's last known colors. [Ingest](../compliance/cases/foundation/ingest/combat-player.mtg)
  uses the damaged player's library. [Void](../compliance/cases/foundation/void/warped-spell.mtg)
  can also read a spell's warp history this turn.
- Validation snapshot `feeaa2fe19` retains the pack and census. All 273
  cases passed in Native and PlayerView, including coverage for all
  53 verified migrations. No card was promoted. The compiler suite passed
  1,345 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `fad0a07c4b` moved 107 cards off matchers and added
  17 first witnesses, including `CostPart::Repeated`, `Expr::Performed`,
  `Operation::WithReflexive` and `Operation::DoubleCounters`.
  The matcher queue shrank by 15 contracts. The remaining
  3,040 abilities use 1,138 matcher syntax families.
- A cast trigger reads the payment for its own ability.
  [Conspire](../compliance/cases/foundation/02-casting/conspire-paid.mtg)
  copies the original once. [Replicate](../compliance/cases/foundation/02-casting/replicate-energy-paid.mtg)
  counts each payment. [Squad](../compliance/cases/foundation/02-casting/squad-exile-paid.mtg)
  carries the count through entry. [Offspring](../compliance/cases/foundation/02-casting/offspring-direct-entry.mtg)
  makes no copy when the creature enters without a cast.
- [Converge](../compliance/cases/foundation/converge-consumers/entry-draw.mtg)
  reads the colors spent to cast the creature and discards only after
  a draw succeeds. [Graft](../compliance/cases/foundation/05-effects/graft-moves-one.mtg)
  transfers one counter. [Solarion](../compliance/cases/foundation/counter-doubling/solarion.mtg)
  doubles the current number of matching counters.
- [Skeleton Scavengers](../compliance/cases/foundation/regeneration-riders/skeleton-second-activation.mtg)
  pays one mana for its first regeneration shield. Using the shield adds
  a counter, so the next activation costs two mana.
- Validation snapshot `122a640ff4` retains the pack and census. All 443
  cases passed in Native and PlayerView, including coverage for all
  73 verified migrations. No card was promoted. The compiler suite passed
  1,346 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `4fbaa8c454` moved 71 cards off matchers and added
  17 first witnesses, including `ObjectRef::MoveArrivalAt`,
  `EnchantHosts::GraveyardCards` and eleven mechanics. The matcher queue
  shrank by 13 contracts. The remaining 2,904 abilities use
  1,121 matcher syntax families. Granted Melee and Training on a
  token still need their respective ability slots.
- [Animate Dead](../compliance/cases/foundation/05-effects/animate-dead-source-leaves-before-return.mtg)
  checks its source again before returning the creature. [Dance of the Dead](../compliance/cases/foundation/05-effects/dance-of-the-dead-cannot-reattach.mtg)
  remains linked to the same return after control changes.
  [Incendiary](../compliance/cases/foundation/05-effects/aura-incendiary-typed-contract.mtg)
  reads the Aura's fuse counters when its host dies.
- [Champion](../compliance/cases/foundation/05-effects/champion-early-leave.mtg)
  keeps the exile and return linked even if the source leaves first.
  [Transmute](../compliance/cases/foundation/05-effects/transmute-matching-value.mtg)
  compares mana values after discard. [Embalm](../compliance/cases/foundation/05-effects/embalm-copy.mtg)
  and [Eternalize](../compliance/cases/foundation/05-effects/eternalize-copy.mtg)
  exile their source as a cost and apply distinct copy exceptions.
- [Training](../compliance/cases/foundation/03-combat/training-power-changes-after-observation.mtg)
  and [Dethrone](../compliance/cases/foundation/03-combat/dethrone-life-changes-after-observation.mtg)
  compare power and life when attackers are declared. [Provoke](../compliance/cases/foundation/03-combat/provoke-untaps-target.mtg)
  and [Annihilator](../compliance/cases/foundation/annihilator/actual-defender.mtg)
  use the defending player for the attacking source. [Afflict](../compliance/cases/foundation/03-combat/afflict-multiple-blockers.mtg)
  triggers once when several creatures block the same attacker.
  [Firebending](../compliance/cases/foundation/firebending-controller.mtg)
  gives mana to the attacking controller. The [Melee](../compliance/cases/foundation/melee/expiry.mtg)
  bonus expires at cleanup.
- [Unlimited block capacity](../compliance/cases/foundation/03-combat/unlimited-block-capacity-admits-three.mtg)
  lets one creature block three attackers. This also removes the last
  Champion fallback, Thoughtweft Trio. [Assigning as unblocked](../compliance/cases/foundation/assign-as-unblocked/multiple-blockers.mtg)
  lets an attacker deal damage to the defending player while its blockers
  still deal damage to it.
- Validation snapshot `37b3fbcc03` retains the pack and census. All 408
  cases passed in Native and PlayerView, including coverage for all
  65 verified migrations. No card was promoted. The compiler suite passed
  1,360 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `4065617ae1` moved 46 cards off matchers and admitted
  8 more. It added 19 first witnesses, including `Instruction::ForEachObject`,
  `ObjectSet::Unpaid`, `Operation::DiscardObjects` and `Expr::AmongPlayers`.
  The matcher queue shrank by 4 contracts. The remaining
  2,850 abilities use 1,091 matcher families.
- [Heroism](../compliance/cases/foundation/combat-attacker-payment/heroism-split-payments.mtg)
  prevents damage from the attacker whose controller declined payment.
  The second attacker deals damage after payment resumes from a checkpoint.
  [Winter's Chill](../compliance/cases/foundation/combat-attacker-payment/spell-chooser-orders-full-payment.mtg)
  limits X to the caster's snow land count. The attacking player
  chooses the payment order. The [set case](../compliance/cases/sets/ICE/winter-s-chill.mtg)
  checks that partial payment prevents combat damage and that the
  spell destroys the unpaid attacker at end of combat.
- [Supreme Will](../compliance/cases/foundation/library-movement/modal-inspection-second-mode.mtg)
  stages a private library selection on its second mode. Inspections
  on attack and death also use the controller's library. A trigger that
  needs a separate event player still requires a controller capture
  the inspection cannot restore. Dragonlord Ojutai remains refused.
- [A revealed hand](../compliance/cases/foundation/05-effects/revealed-nonland-discard-triggered.mtg)
  binds the chooser independently of the target. A discard can also
  read a [draw receipt](../compliance/cases/foundation/05-effects/draw-reveal-discard-obeys-discard-replacement.mtg).
  [Truce](../compliance/cases/foundation/bounded-draw/truce-replaced-draw.mtg)
  measures each player's successful draws before granting life.
- [Preparing the source](../compliance/cases/foundation/05-effects/prepared-trio-unprepares.mtg)
  permits one cast of its prepared spell. [Crush Dissent](../compliance/cases/foundation/05-effects/amass-after-counter-cost-payment.mtg)
  resolves amass after the counter payment. Evoke can exile a card of
  the required color from the controller's hand.
- Validation snapshot `63311dad1a` retains the pack and census. All 508
  cases passed in Native and PlayerView, including coverage for all
  30 verified migrations. No card was promoted. The compiler suite
  passed 1,376 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `829ae924cb` moved 80 cards off matchers and admitted
  114 more. It added 12 first witnesses, including `Count::PerPlayer`,
  `Operation::SeparatePiles` and `Operation::MoveTopCard`. The queue
  shrank by 14 contracts. The remaining 2,743 abilities use
  1,060 matcher families.
- [Fact or Fiction](../compliance/cases/foundation/library-piles/opponent-partitions.mtg)
  and [Steam Augury](../compliance/cases/foundation/library-piles/opponent-chooses.mtg)
  swap the roles of the separator and chooser. [Browse](../compliance/cases/foundation/library-movement/observed-window-exile-remainder.mtg)
  exiles the live remainder without an ordering decision. [Lantern of Revealing](../compliance/cases/sets/CLB/lantern-of-revealing.mtg)
  can offer the bottom of the library after the first offer is declined.
  [Plot](../compliance/cases/foundation/02-casting/plot-library-choose.mtg)
  follows the selected card to its new identity in exile.
- [Per-opponent targets](../compliance/cases/foundation/per-opponent-targets/controller_changes.mtg)
  retain their opponent through a control change. The spell reads the
  legal targets of all occurrences. [Enchant](../compliance/cases/sets/THS/chained-to-the-rocks.mtg)
  binds the subtype and controller to the same host.
- [Nightmare Incursion](../compliance/cases/foundation/library-movement/spell-search-controlled-subtype-count.mtg)
  counts the caster's Swamps before the search. A [checkpoint case](../compliance/cases/foundation/library-movement/search-count-borrowed-swamps.mtg)
  counts two Swamps the caster controls even though the target owns both.
  [Harvest Season](../compliance/cases/foundation/library-movement/spell-search-tapped-creature-count.mtg)
  counts tapped creatures. Modal and chapter searches retain their
  own selection filters. The runtime still needs to bind a battlefield
  count to a targeted discard decision for Honden of Night's Reach.
- [Essence Filter](../compliance/cases/sets/ICE/essence-filter.mtg)
  chooses a filter on resolution. [Urza's Bauble](../compliance/cases/sets/ICE/urza-s-bauble.mtg)
  inspects one random card in the targeted hand and schedules the
  controller's draw. [Specimen Freighter](../compliance/cases/sets/EOE/specimen-freighter.mtg)
  excludes Spacecraft from the return targets. The Station renderer
  checks the granted trigger's defending-player capture.
- Validation snapshot `3d0b74aae7` retains the pack and census. All 3,691
  cases passed in Native and PlayerView, including coverage for all
  30 affected verified cards. No card was promoted. The compiler suite
  passed 1,382 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `4266d2bbb1` moved 37 cards off matchers and admitted
  11 more. It gave 13 grammar forms their first witness, including
  `EventSpec::State`, `ManaProduction::SameTypeAsProduced`,
  `ObjectEvent::TappedForMana`, `PlayerEvent::PutsOntoBattlefield` and
  `PlayerEvent::TapsForMana`.
  There are 490 contracts left, down from 493. Those cards have
  2,676 abilities across 1,044 matcher families.
- [A successful flip](../compliance/cases/foundation/05-effects/deterministic-permanent-choice-and-source-destruction.mtg)
  uses the contact set from the same flip. The reviewed digital rule
  lets the controller [decline](../compliance/cases/foundation/05-effects/deterministic-destruction-declines.mtg),
  [excludes tokens](../compliance/cases/foundation/05-effects/deterministic-destruction-rejects-token.mtg)
  and [checks the source is still present](../compliance/cases/foundation/05-effects/deterministic-destruction-source-leaves.mtg).
- [A tied minimum](../compliance/cases/foundation/05-effects/upkeep-least-power-indestructible-tie.mtg)
  keeps all creatures tied for least power until the destruction filter
  runs. [A state trigger](../compliance/cases/foundation/05-effects/state-trigger-sacrifices-source-without-subtype.mtg)
  checks for a missing subtype before sacrificing its source.
- [The player putting a permanent onto the battlefield](../compliance/cases/foundation/bounded-public-choices/entry-actor-chooses-land.mtg)
  chooses a land. [An attacking creature from hand](../compliance/cases/foundation/03-combat/pack-tactics-entry-defender.mtg)
  keeps the defender of the original attacker. [Survival](../compliance/cases/foundation/06-triggers/survival-optional-permanent.mtg)
  lets the controller choose a permanent from hand.
- [Wild Growth and Mana Flare](../compliance/cases/foundation/04-mana/stacked-land-mana-sources.mtg)
  add mana for the same activator across controllers. [Utopia Sprawl](../compliance/cases/foundation/04-mana/aura-packet-chosen-mana-foreign.mtg)
  reads the Aura's chosen color. [Parley](../compliance/cases/foundation/parley/mana-life.mtg)
  counts the nonlands revealed before the draw for both mana and life.
- Validation snapshot `8b3fe9d96a` retains the pack and census. All 242
  cases passed in Native and PlayerView, including coverage for all
  35 affected verified cards. No card was promoted. The compiler suite
  passed 1,384 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `d6b75e4263` moved 21 cards off matchers and admitted
  11 more. This batch gave 6 forms their first witness, including
  `AttackDefenders::Players`,
  `AttackDefenders::PlayersAndPlaneswalkers`, `Designation::Monarch`,
  `EventSpec::FirstEachTurn`, `PlayerRef::Holder` and
  `StackTrait::TapSymbolInCost`. The queue fell from 490 to 486
  contracts. Remaining cards have 2,634 abilities across
  1,031 matcher families.
- A trigger that observes [an attacking creature](../compliance/cases/foundation/monarch/attacked-controller-changed.mtg)
  looks up its controller on resolution. If the creature
  [has left](../compliance/cases/foundation/monarch/attacked-controller-departed.mtg),
  it uses last known information. [Fealty to the Realm](../compliance/cases/foundation/05-effects/attached-monarch-attack-control.mtg)
  keeps control by the monarch separate from the attack requirement.
- [Artifact Possession and Haunting Wind](../compliance/cases/foundation/05-effects/borrowed-artifact-tap-observers.mtg)
  each damage the controller of a borrowed artifact when it taps.
  [An activation without a tap cost](../compliance/cases/foundation/05-effects/artifact-activation-trigger-distinguishes-tap-cost.mtg)
  supplies the same player. [Backfire](../compliance/cases/sets/LEG/backfire.mtg)
  binds the dealer's controller and the amount from the same event.
- [Cracked Skull](../compliance/cases/sets/DSK/cracked-skull.mtg)
  binds the chooser separately from the player discarding a nonland card.
  [Glowspore Shaman](../compliance/cases/sets/GRN/glowspore-shaman.mtg)
  can choose a land from the graveyard after milling. [Vildin-Pack Alpha](../compliance/cases/sets/SOI/geier-reach-bandit-vildin-pack-alpha.mtg)
  offers to transform the Werewolf that entered.
- Validation snapshot `4355b816e1` retains the pack and census. All 245
  cases passed in Native and PlayerView, including coverage for all
  20 affected verified cards. No card was promoted. The compiler suite
  passed 1,385 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `8a9b17f7e3` moved 36 cards off matchers and admitted
  2 more. The 12 new witnesses include `Change::RemoveAllAbilities`,
  `Change::SetCardTypes`, `CostObjectView::Performed`,
  `Expr::PaidCountersRemoved`, `Operation::AttachChosen` and
  `SubtypeReplacement::Artifact`. The queue fell from 486 to 482
  contracts. Remaining cards have 2,545 abilities across
  1,025 matcher families.
- [A storage land under another player's control](../compliance/cases/foundation/04-mana/variable-storage-land-trigger.mtg)
  removes two counters and adds two mana. Mana Flare adds one more
  for the single tap. [Mana Batteries](../compliance/cases/foundation/04-mana/counter-base-output.mtg)
  keep the base unit even when no counters are removed.
- [Bloodfire Infusion](../compliance/cases/foundation/05-effects/attached-cost-power-mass-damage.mtg)
  reads the sacrificed creature's power before payment.
  [Necropolis](../compliance/cases/sets/DRK/necropolis.mtg)
  reads the exiled card's mana value afterward.
  [Stinging Study](../compliance/cases/sets/C21/stinging-study.mtg)
  binds one commander's mana value to both draw and life loss.
- [Frogify](../compliance/cases/sets/ELD/frogify.mtg)
  replaces the host's creature subtype, color, abilities and base stats.
  [Imprisoned in the Moon](../compliance/cases/sets/EMN/imprisoned-in-the-moon.mtg)
  removes the host's old abilities and grants a mana ability.
  [The Equipment choice](../compliance/cases/foundation/05-effects/optional-equipment-after-target-pump.mtg)
  checks the subtype of the original target.
- Validation snapshot `c63a7088cf` retains the pack and census. All 417
  cases passed in Native and PlayerView, including coverage for all
  33 affected verified cards. No card was promoted. The compiler suite
  passed 1,387 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `0c5dfdf60f` moved 39 cards off matchers and admitted
  6 more. The 11 new witnesses include `ObjectRef::Damage`,
  `ObjectFilter::Shares`, `ObjectFilter::AttackingDefender`,
  `ModeMechanism::Implied`, `Operation::ChangeSpell` and
  `Change::ReplaceWord`. The queue fell from 482 to 477
  contracts. Remaining cards have 2,480 abilities across
  1,008 matcher families.
- [Hunting Kavu after Cloudshift](../compliance/cases/foundation/05-effects/attacker-exile-returned-source.mtg)
  exiles the attacking creature and leaves the returned Kavu in play.
  [Ice Floe](../compliance/cases/sets/ICE/ice-floe.mtg) restricts untapping
  while the source remains tapped.
- [Charisma](../compliance/cases/foundation/05-effects/attached-damage-control-source-leaves-pending.mtg)
  checks the Aura's presence separately from the damage recipient.
  [Farrel's Mantle](../compliance/cases/foundation/03-combat/attached-unblocked-damage-controller-chooses.mtg)
  leaves the choice to the attacking creature's controller.
- [Shared color](../compliance/cases/foundation/radiance/damage-colorless.mtg)
  includes the original target even when colorless.
  [Shared creature type](../compliance/cases/foundation/05-effects/attached-type-pump-locked-set.mtg)
  excludes creatures that arrive after resolution.
  [Balduvian Shaman](../compliance/cases/sets/ICE/balduvian-shaman.mtg)
  changes a color word and grants cumulative upkeep to the same enchantment.
- [Magical Hack on a landwalk grant](../compliance/cases/foundation/05-effects/static-landwalk-follows-source-text.mtg)
  changes the land type used to check blocking. The ruleset and catalog
  both read the word domain from the compiled choice program.
- Validation snapshot `0fd29f9520` retains the pack and census. All 293
  cases passed in Native and PlayerView, including coverage for all
  37 affected verified cards. No card was promoted. The compiler suite
  passed 1,390 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `eba3313a11` moved 31 cards off matchers and admitted
  17 more. The 8 new witnesses cover haunt, a paid prowl cost
  and a turn replacement. The queue fell from 477 to 474
  contracts. Remaining cards have 2,426 abilities across
  985 matcher families.
- [Spell Blast countering Spell Burst](../compliance/cases/foundation/06-stack/chosen-x-counter-excludes-buyback.mtg)
  checks that a spell's mana value includes its chosen X and excludes
  the fixed buyback payment. A countered spell does not return to hand.
  [Mana Vortex](../compliance/cases/foundation/06-stack/source-cast-sacrifice-does-not-observe-response.mtg)
  keeps the cast trigger on the original spell when its caster responds.
- [Flayer of Loyalties](../compliance/cases/sets/CMM/flayer-of-loyalties.mtg)
  and [Hideous Taskmaster](../compliance/cases/sets/M3C/hideous-taskmaster.mtg)
  grant annihilator to the creatures they take. Each grant has its own
  trigger. [Haunt](../compliance/cases/foundation/haunt/instant.mtg) follows
  a card into exile and observes the linked creature's death.
- [Icequake](../compliance/cases/sets/ICE/icequake.mtg) reads the land and
  controller before destruction. [Notorious Throng](../compliance/cases/foundation/prowl/notorious-throng-payoff.mtg)
  uses the prowl payment to award an extra turn.
  [Time Vault](../compliance/cases/sets/2ED/time-vault.mtg) checks a
  separate choice to skip a turn while tapped.
- [Goblin Wizard](../compliance/cases/sets/DRK/goblin-wizard.mtg) binds a
  selection in hand and grants protection through a second activation.
  [Jeering Homunculus](../compliance/cases/sets/CN2/jeering-homunculus.mtg)
  announces a target before its controller decides whether to goad it.
- Validation snapshot `a54938e9f4` retains the pack and census. All 302
  cases passed in Native and PlayerView, including coverage for all
  30 affected verified cards. No card was promoted. The compiler suite
  passed 1,395 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `3b59868718` moved 41 cards off matchers and admitted
  11 more. The 10 new witnesses include amplify, reconfigure,
  bands with other, clash, the granting object and an untap limit.
  The queue fell from 474 to 461 contracts. Remaining cards have
  2,350 abilities across 967 matcher families.
- [Spoils of War](../compliance/cases/foundation/05-effects/chosen-divided-counters-target-departure.mtg)
  divides three counters between two targets. Returning one creature to
  hand leaves the other with its announced share.
  [Waxmane Baku](../compliance/cases/sets/BOK/waxmane-baku.mtg)
  binds the number of targets to the counters paid.
  [Drafna's Restoration](../compliance/cases/sets/ATQ/drafnas-restoration.mtg)
  binds a card group to a target player who orders the cards.
- [Gyruda](../compliance/cases/sets/IKO/gyruda-opponent-arrival.mtg)
  chooses from actual mill results. [Yorion](../compliance/cases/sets/IKO/yorion-declines-exile.mtg)
  can choose an empty set. Its delayed return uses the objects that
  reached exile.
- [Hold for Ransom](../compliance/cases/foundation/aura-granted-controls/ransom-other-controller.mtg)
  keeps the granting Aura's controller for the draw.
  [Reins of the Vinesteed](../compliance/cases/sets/MOR/reins-of-the-vinesteed.mtg)
  finds the Aura after the enchanted creature dies.
  [Xenic Poltergeist](../compliance/cases/sets/ATQ/xenic-poltergeist.mtg)
  uses the ability controller's next upkeep to end the animation.
- Validation snapshot `5d3dd9cc3f` retains the pack and census. All 336
  cases passed in Native and PlayerView, including coverage for all
  42 affected verified cards. No card was promoted. The compiler suite
  passed 1,399 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `1e49027935` moved 27 cards off matchers and admitted
  18 more. The 19 new witnesses include restricted payments for X,
  clamped damage, a second event object, name changes, affected sets,
  manifest, endure and earthbend. The queue fell from 461 to 452
  contracts. Remaining cards have 2,301 abilities across
  955 matcher families.
- [Merseine](../compliance/cases/foundation/07-turn/last-net-counter-releases-untap.mtg)
  lets the enchanted creature's controller pay that creature's mana cost
  to remove a net counter. At untap one Aura has a counter and the other
  has none. Only the creature under the second Aura untaps.
- [Drain Life](../compliance/cases/foundation/05-effects/drain-life-counts-unprevented-damage.mtg)
  uses the damage actually dealt. [Soul Burn](../compliance/cases/foundation/05-effects/soul-burn-caps-redirected-damage.mtg)
  also limits the gain by black mana spent on X.
- [Earthbend](../compliance/cases/foundation/05-effects/earthbend-exile-return-controller.mtg)
  records the new object in exile for its delayed return.
  [Endure](../compliance/cases/foundation/endure/departed-source.mtg)
  checks the token choice after the source leaves. [You Meet in a Tavern](../compliance/cases/foundation/library-movement/modal-inspection-any-number.mtg)
  binds the private choice to its mode.
- Four draft cases for Rallying Roar, War Flare, Rally to Battle and
  Gleam of Resistance checked the affected creatures, an opposing
  creature and a later arrival in both views with an isolated pack.
- Validation snapshot `c76469d277` retains the pack and census. All 277
  cases passed in Native and PlayerView, including coverage for all
  20 affected verified cards. No card was promoted. The compiler suite
  passed 1,401 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `69e88c2bdf` moved 38 cards off matchers and admitted
  16 more. The 17 new witnesses include combat history, the damage
  recipient, filtered transitions, damage from each source, exert,
  increment, decayed, airbend and time travel. The queue fell from 452
  to 441 contracts. Remaining cards have 2,249 abilities across
  933 matcher families.
- [Elvish Healer](../compliance/cases/foundation/05-effects/prevention-tests-damage-recipient.mtg)
  prevents two damage to a green creature and one to a white creature
  or player. [Volcanic Eruption](../compliance/cases/foundation/05-effects/destruction-counts-graveyard-arrivals.mtg)
  counts only Mountains that reached a graveyard.
- [Wiitigo](../compliance/cases/foundation/05-effects/upkeep-combat-history-counter-removal.mtg)
  checks combat history since the last upkeep. [Watchful Naga](../compliance/cases/sets/AKH/watchful-naga.mtg)
  draws on exert and skips its next untap. [Monk Gyatso](../compliance/cases/sets/TLE/monk-gyatso.mtg)
  can airbend another controlled creature when it becomes a target.
- Validation snapshot `af164205b4` retains the pack and census. All 284
  cases passed in Native and PlayerView, including coverage for all
  26 affected verified cards. No card was promoted. The compiler suite
  passed 1,403 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `a83563ef1a` moved 38 cards off matchers and admitted
  21 more. The 18 new witnesses include combined durations, attached
  Roles, haunt, fuse, aftermath, tribute, web-slinging, spell copies,
  counter distribution and mana replacement. The queue fell from 441
  to 433 contracts. Remaining cards have 2,177 abilities across
  913 matcher families.
- [Cosmic Horror](../compliance/cases/foundation/05-effects/indestructible-stops-destruction-damage.mtg)
  deals no damage when indestructible prevents destruction.
  [Wake the Past](../compliance/cases/foundation/move-successors/arrival-keyword-excludes-other.mtg)
  gives haste only to arrivals. [Absolver Thrull](../compliance/cases/sets/GPT/absolver-thrull.mtg)
  observes entry from the battlefield and the haunted death from exile.
- [Become Brutes](../compliance/cases/sets/WOE/become-brutes.mtg)
  creates one attached Role per legal target.
  [Feast of the Victorious Dead](../compliance/cases/foundation/resolution-counter-distribution/feast-frozen-total.mtg)
  reuses the death count for life and counters.
  [Chaos Moon](../compliance/cases/sets/ICE/chaos-moon.mtg) replaces
  Mountain mana on an even count. The compiler checks the shared pump
  and both mana contributions against the matcher programs.
- The count test makes one battlefield query. A grant reads only
  the arrival set and Role creation visits each legal target once.
  The 93 focused engine tests passed. The graveyard predicate test
  measured one visit per candidate and no proposal queries at 50,
  200 and 800 cards.
- Validation snapshot `e5e653b1e5` retains the pack and census. All 333
  cases passed in Native and PlayerView, including coverage for all
  24 affected verified cards. No card was promoted. The compiler suite
  passed 1,406 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `d7e000ff6a` moved 35 cards off matchers and admitted
  25 more. The 17 new witnesses include linked combat selections, Saddle,
  reflexive triggers, token copies, mana loss and graveyard position.
  The matcher queue fell from 433 to 419 contracts. Remaining cards have
  2,123 abilities across 890 matcher families.
- [Dread Wight](../compliance/cases/foundation/03-combat/noted-blockers-keep-separate-grants.mtg)
  records both blockers once for counters, tapping, untap restrictions
  and grants. One blocker removes its counter while the other keeps it.
  Each operation visits the selected creatures once. The graveyard
  predicate fixture checks one visit per candidate at 50, 200 and
  800 objects. All 91 focused engine tests passed.
- [Curse of the Werefox](../compliance/cases/sets/WOE/curse-of-the-werefox.mtg)
  uses the host of the new Role for the reflexive fight.
  [Living Lectern](../compliance/cases/sets/WOE/living-lectern.mtg)
  gives another creature a Sorcerer Role.
  [Splinter Twin](../compliance/cases/sets/ROE/splinter-twin.mtg)
  exiles the hasty copy at the next end step.
- [Drain Power](../compliance/cases/sets/2ED/drain-power.mtg)
  transfers unspent mana after land activations.
  [Nether Shadow](../compliance/cases/sets/2ED/nether-shadow.mtg)
  counts only creature cards above it in the graveyard.
- Validation snapshot `ccf225172d` retains the pack and census. All 308
  cases passed in Native and PlayerView, including coverage for all
  29 affected verified cards. No card was promoted. The compiler suite
  passed 1,409 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `b2d17977e4` moved 9 cards off matchers. The 7 new
  witnesses include `Change::GainAbilitiesOf`, `Change::ReplaceCardTypes`
  and `StaticKind::ContinuesAfterLeaving`. Those three contracts left
  the queue. The remaining cards have 2,104 abilities across 880 matcher
  families.
- [Mirran Safehouse](../compliance/cases/foundation/05-effects/mirran-safehouse-graveyard-abilities.mtg)
  gains abilities from land cards in both graveyards and skips a creature
  with an activated ability. [Myr Welder](../compliance/cases/foundation/05-effects/imprint-all-activated-abilities.mtg)
  uses one link from its own exiler. The collection and keyword checks
  now have a shared owner. The graveyard predicate fixture still visits
  each of 50, 200 and 800 candidates once. A material grant uses the
  existing collection lookup and emits no event proposals.
- [Animate Artifact](../compliance/cases/foundation/05-effects/static-attached-animate-artifact-ends-with-source.mtg)
  reads one mana value for the host. [Titania's Song](../compliance/cases/foundation/05-effects/global-artifact-animation-lingers.mtg)
  reads each affected artifact's value and preserves both contributions
  after departure. [Darksteel Mutation](../compliance/cases/sets/C13/darksteel-mutation.mtg)
  replaces both types and grants indestructible after removing abilities.
- Validation snapshot `a072dd8a36` retains the pack, census and refreshed
  SOC evidence for Darksteel Mutation. All 231 cases passed in Native
  and PlayerView, including all 9 affected verified cards. The 33
  focused engine tests passed. No card was promoted. The compiler suite
  passed 1,409 tests and ignored the separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `ead1673ef7` moved 24 cards off matchers, added 3 admissions
  and produced 11 first witnesses. The matcher queue lost seven contracts.
  [Clockwork Beast](../compliance/cases/foundation/05-effects/bounded-source-counter-cap-rechecks.mtg)
  chooses a number up to the X paid at activation. The program reads
  the current count once and caps the addition before proposing it.
  The [participation check](../compliance/cases/foundation/03-combat/participation-removes-source-counter.mtg)
  uses attack and block history for this combat. [Spirit en-Dal](../compliance/cases/foundation/forecast/creature-source-shadow.mtg)
  reveals itself from hand in upkeep and grants shadow. [Tarmogoyf Nest](../compliance/cases/foundation/05-effects/named-token-distinct-graveyard-types.mtg)
  binds the token's mana cost and characteristic expressions.
- The [activation threshold](../compliance/cases/foundation/05-effects/activated-threshold-pump-sacrifices.mtg)
  guards delayed registration for mana and pump abilities. The
  [combat sacrifice](../compliance/cases/foundation/03-combat/end-of-combat-sacrifice-blocker.mtg)
  captures the source. [Nettling Imp](../compliance/cases/foundation/03-combat/targeted-attack-destroys-nonattacker.mtg)
  locks one target and checks whether it attacked at the end step.
  [Frenzy](../compliance/cases/sets/FUT/frenzy-sliver.mtg) pumps the
  unblocked attacker. [Poisonous](../compliance/cases/foundation/05-effects/aura-granted-poison-uses-host.mtg)
  gives counters to the damaged player. Attributed displays omit the
  parenthetical reminders on Frenzy Sliver and Tarmogoyf Nest.
- Validation snapshot `092c8046c2` retains the pack and census. All 105
  cases passed in Native and PlayerView, including coverage for all
  17 affected verified cards. The 102 focused engine tests passed. No card
  was promoted. The compiler suite passed 1,421 tests and ignored the
  separate release capacity test.
  Structure, strict Clippy and architecture checks passed.
- The batch through `899c083cec` moved 110 cards off matchers and admitted
  40 more through nodes. Eight forms gained first witnesses, including
  `Operation::ChooseAndPay`, `ObjectSet::Earlier` and `PlayerRule::SpellCost`.
  Four fewer contracts remain. The 1,038 fallback cards have 1,884
  abilities in 836 matcher families.
- [Ruby Leech](../compliance/cases/foundation/04-mana/controller-colored-spell-tax-opponent.mtg)
  taxes only its controller. [Spellwild Ouphe](../compliance/cases/foundation/04-mana/spell-target-reduction-source.mtg)
  reduces an opponent's spell that targets it. [Helm of the Gods](../compliance/cases/foundation/05-effects/equipment-enchantment-count-controller.mtg)
  uses the Equipment controller's count. Source and attached modifiers
  share the typed count builder. The [combat shield](../compliance/cases/foundation/05-effects/activated-combat-source-prevention-creature-control.mtg)
  filters the damage source separately from the recipient.
- [Logic Knot](../compliance/cases/foundation/06-stack/delve-chosen-x-counter.mtg)
  keeps the announced X after delve. [Force Void](../compliance/cases/foundation/06-stack/counter-payment-next-upkeep-draw.mtg)
  schedules its draw for the next upkeep. [Mudslide](../compliance/cases/foundation/paid-untap/mudslide-selection.mtg)
  binds the payer and untaps only the paid selection. [Arid Archway](../compliance/cases/foundation/land-entry-return/another-desert.mtg)
  checks the destination and the pre-move identity of the returned land.
  [Returning itself](../compliance/cases/foundation/land-entry-return/self-desert.mtg)
  skips surveil. The [targeting trigger](../compliance/cases/foundation/06-stack/target-sacrifice-controller-not-owner.mtg)
  binds the source for sacrifice.
- [Entry modes](../compliance/cases/foundation/05-effects/entry-modal-defined-and-treasure-tokens.mtg)
  retain separate token definitions in proposal order. [Birthing Boughs](../compliance/cases/foundation/fixed-token-owners/changeling-token.mtg)
  grants changeling. [Sleep with the Fishes](../compliance/cases/foundation/05-effects/attached-token-sleep-with-the-fishes-rejects-block.mtg)
  links the token's own restriction program. Token identity still uses
  the catalog declaration. The linker verifies the emitted program once
  per definition and rejects conflicting programs for one declaration.
  [Return from the Wilds](../compliance/cases/sets/WOE/return-from-the-wilds.mtg)
  omits the Food reminder in its attributed display.
- The affected workloads are L200, U100, P32, X and T500. Counts scan
  once per predicate with no proposals. Upkeep selection stores at most
  one reference per candidate and untaps once per chosen permanent.
  A token batch uses one proposal per instruction. Move receipts,
  targeting and counter continuations use fixed inputs. Name and
  graveyard predicate fixtures still visit each of 50, 200 and 800
  candidates once. No new engine operation, index or cache was needed.
- Validation snapshot `da64cdd21f` retains the pack, census and Stormcatch
  Mentor's SOC evidence. All 342 cases passed in Native and PlayerView,
  including all 84 affected verified cards. The 65 focused engine tests
  passed. No card was promoted. The compiler suite passed 1,447 tests
  and ignored the separate release capacity test. Structure, strict
  Clippy and architecture checks passed.
- The batch through `35881e585c` moved 55 cards off matchers and admitted
  20 more through nodes. `Instruction::ChooseOne`, `ObjectFilter::BandedWith`,
  `Expr::PartySize` and `KeywordAction::Awaken` gained first witnesses.
  Seven queue entries cleared and five more became visible. The 983
  fallback cards have 1,801 abilities in 814 matcher families.
- [Dwarven Armorer](../compliance/cases/foundation/resolution-modes/target-leaves.mtg)
  announces the same target for both choices and chooses the counter on
  resolution. [Dig Up](../compliance/cases/foundation/02-casting/cleave-dig-up-printed-basic.mtg)
  keeps the search predicate and reveal in the chosen casting form.
  [Awaken](../compliance/cases/foundation/02-casting/awaken-original-target-illegal.mtg)
  appends one land target and its action to the ordinary spell program.
- [Revolt](../compliance/cases/foundation/05-effects/revolt-entry-counters.mtg)
  checks the entering permanent's controller. [Adamant](../compliance/cases/foundation/adamant/entry-two-blue.mtg)
  reads the actual mana spent. [Party](../compliance/cases/foundation/party/duplicate-roles.mtg)
  and [graveyard](../compliance/cases/foundation/graveyard-cost/scaled-discount.mtg)
  discounts use the existing cost operands. [Nature's Revolt](../compliance/cases/sets/TMP/nature-s-revolt.mtg)
  adds a card type while retaining land types.
- [Icatian Skirmishers](../compliance/cases/foundation/03-combat/bandmate-keyword-source-leaves.mtg)
  reads the band relation after the source leaves. [Songs of the Damned](../compliance/cases/foundation/04-mana/repeat-songs-of-the-damned.mtg)
  counts the controller's creature cards. [Spoils of Evil](../compliance/cases/foundation/04-mana/repeat-spoils-of-evil.mtg)
  uses one count for both mana and life. A temporary rule may follow a
  contribution when the rule carries its own recipient. Two contribution
  lists still need separate bindings. An activated mana payment that
  reads a sacrificed object still needs its own receipt.
- The affected workloads are L200, P32 and X. One search runs in
  the selected mode. Entry conditions use a fixed number of queries.
  The graveyard count scans once and adds mana once per instruction.
  Bandmates use one bounded set and a single filter pass. Selected
  sets require at most one reference per candidate. Name and
  graveyard predicate fixtures still visit each of 50, 200 and 800
  candidates once. No new engine operation, index or cache was needed.
- Validation snapshot `44c20d1cf1` retains the pack and census. All 382
  cases passed in Native and PlayerView, including all 47 affected
  verified cards. [Incite](../compliance/cases/foundation/05-effects/color-and-attack-requirement.mtg)
  changes the creature's color. [Omitting it](../compliance/cases/foundation/05-effects/color-and-attack-requirement-omission.mtg)
  from combat fails. The adapter uses the printed foundation candidate.
  No card was promoted. The compiler suite passed 1,468 tests
  and ignored the separate release capacity test. All 66 focused
  engine tests passed, along with structure, strict Clippy and
  architecture.
- The batch through `2b34ee5cc6` moved 52 cards off matchers and admitted
  11 more through nodes. Eight contracts cleared and six became visible.
  The 931 fallback cards have 1,708 abilities in 791 matcher families.
  First witnesses cover `Operation::CreateEmblem`, `Operation::DelayedUnlessPaid`,
  `Operand::Player`, `CopyException::Colors`, `CopyColors::Listed`,
  `CreatureType::Treefolk` and `CreatureType::Fish`.
- A [private reorder](../compliance/cases/foundation/05-effects/fixed-library-reorder-target-controller.mtg)
  binds the exact observation and the player whose library was inspected.
  [Twincast](../compliance/cases/foundation/targeted-spell-copy/twincast-opponents-spell.mtg)
  copies a validated spell target. An [optional copy](../compliance/cases/foundation/06-stack/optional-copy-declined.mtg)
  takes one captured cast spell and gates the whole resolution.
- The [emblem](../compliance/cases/foundation/emblem/target-opponent-draws.mtg)
  has a distinct command-zone owner and quoted trigger. [Nafs Asp](../compliance/cases/sets/ARN/nafs-asp.mtg)
  binds the damaged player to the next draw step and the payment that
  cancels the registration. [Infinite Authority](../compliance/cases/foundation/03-combat/delayed-counter-original-host.mtg)
  arms the reward only after successful destruction and retains the
  original combatant. Scheduled tokens keep their definition on
  the linked program. [Leonin Warleader](../compliance/cases/foundation/05-effects/token-attacking-lifelink.mtg)
  creates the whole batch in one proposal. Each token enters tapped and
  attacking. A Role attached to its creator reads that source directly.
- [Almost Perfect](../compliance/cases/foundation/05-effects/attached-base-indestructible.mtg)
  contributes a base and a keyword in separate layers.
  [Short Circuit](../compliance/cases/foundation/05-effects/attached-type-keyword-loss.mtg)
  checks the enchanted object's type for both loss of flying and the
  modifier. [Icatian Infantry](../compliance/cases/sets/FEM/icatian-infantry.mtg)
  grants banding until end of turn. Musician still needs a linked
  upkeep payment that counts the recipient's music counters.
- Workloads L200, L200-conditions and X use the existing selectors and
  staged actions. A reorder stores one bounded window and its permutation.
  One copy consumes one stack reference. A token batch allocates one
  entry per token. Static selectors visit each candidate once per
  contribution. Name and graveyard predicate fixtures retain one visit
  per candidate at 50, 200 and 800. No new index or cache was needed.
- Validation snapshot `135dfe2898` retains the pack and census. All 260
  cases passed in Native and PlayerView, covering all 31 affected
  verified cards. The adapter uses a printed candidate for Short Circuit.
  No card was promoted. The compiler suite passed 1,493 tests and ignored
  the separate release capacity test. All 54 focused engine tests,
  structure, strict Clippy and architecture passed.
- The batch through `603a3f23ce` moved 46 cards off matchers and admitted
  11 more through nodes. Four contracts cleared and two became visible.
  The 885 fallback cards have 1,645 abilities in 772 matcher families.
  First witnesses cover `Operation::InOrder`, `ObjectAction::Regenerate`,
  `CastCost::Spectacle`, `CastCost::WebSlinging`, `BattlefieldState::CopyOf`,
  `Change::CopyOf` and the `KeepColors`, `AddCardTypes` and
  `AddCurrentAbility` copy exceptions.
- A [copy exception](../compliance/cases/foundation/05-effects/enter-as-copy-preserves-color-and-retains-recopy.mtg)
  links a [granted upkeep trigger](../compliance/cases/foundation/07-turn/upkeep-recopy-targets-then-optionally-copies.mtg)
  with its own target and decision. A [library search](../compliance/cases/foundation/05-effects/entry-subtype-search-top.mtg)
  preserves the subtype union, revelation and order of shuffle and placement.
  [Rag Man](../compliance/cases/foundation/05-effects/reveal-hand-random-creature-discard.mtg)
  binds the random selection to the same revealed hand.
- [Necrotic Fumes](../compliance/cases/foundation/02-casting/additional-exile-permanent.mtg)
  separates paying with a controlled creature from the announced target.
  [Tower of Coireall](../compliance/cases/foundation/03-combat/temporary-wall-block-allows-nonwall.mtg)
  still permits a non-Wall blocker. The [turn guard](../compliance/cases/foundation/05-effects/turn-conditional-controlled-creatures.mtg)
  compares the active player to the controller of each source.
- Workloads L200, L200-conditions and X keep the existing selectors
  and choice procedures. One entry copy links at most one companion.
  A search inspects one library and a random discard inspects one hand.
  Static conditions use existing turn or counter queries. The name and
  graveyard predicate tests retain one visit per candidate at 50, 200
  and 800. No new cache or index was needed.
- Validation snapshot `8e5e4f860a` retains the pack and census. All 342
  cases passed in Native and PlayerView, covering the 26 affected
  verified cards. No card was promoted. The compiler suite passed 1,522
  tests and ignored the separate release capacity test. The 72 focused
  engine tests, structure, strict Clippy and architecture passed.
- The batch through `80dafa4879` moved 45 cards off matchers and admitted
  58 more through nodes. Three contracts cleared and eleven became visible.
  The 840 fallback cards have 1,569 abilities in 753 matcher families.
  First witnesses cover `PlayLimit::EachTurn`, `PlayCost::Normal`,
  `ManaUse::Persists` and `SubType::Sarkhan`.
- Repeated power and toughness changes share a definition with separate
  captures for each target. Control and haste use one object, which is also
  the subject of the untap. An attached defender exception retains its live
  subtype selector. Created damage triggers preserve the captured source.
- [Study Break](../compliance/cases/foundation/learn/partial-targets.mtg)
  taps its remaining legal target before the controller learns. The
  [attacker filter](../compliance/cases/foundation/05-effects/attacking-nonflying-prevention.mtg)
  distinguishes flying from nonflying sources. A mandatory sacrifice of
  another creature takes the failure branch only if payment is unavailable.
- Workloads L200, L200-conditions and X keep existing state queries and
  procedures. Each target gets one capture group. Learn adds a fixed
  number of choices and queries the existing hand and Lesson candidates.
  The name and graveyard predicate tests retain one visit per candidate
  at 50, 200 and 800. No new cache or index was needed.
- Validation snapshot `ff83e49952` retains the pack and census. All 707
  cases passed in Native and PlayerView, covering the 41 affected
  verified cards. No card was promoted. The compiler suite passed 1,551
  tests and ignored the separate release capacity test. The 90 focused
  engine tests, structure, strict Clippy and architecture passed.
- The batch through `0959b655ea` moved 77 cards off matchers and admitted
  29 more through nodes. Fourteen contracts cleared and eight appeared.
  The 763 remaining fallback cards have 1,426 abilities in 708 matcher
  families. Sixteen forms gained their first positive witness, including
  named conjure, counter copying, teamwork, activation cost changes and
  goading a group of creatures.
- Casting declarations retain mandatory additional costs, including the
  sacrifice on [Finish](../compliance/cases/foundation/02-casting/aftermath-additional-sacrifice.mtg).
  Triggers with zero modes chosen keep no target or action from the
  first mode. An Aura's damage trigger uses the damaged player even when
  the opponent controls the host. A dying creature's controller chooses
  which of their lands to sacrifice.
- [Zirda](../compliance/cases/foundation/04-mana/zirda-nonmana-activation-floor.mtg)
  preserves the nonmana restriction and payment floor. The
  [attached control case](../compliance/cases/foundation/05-effects/attached-control-pump.mtg)
  checks that control and the bonus expire together. Combat payments keep
  separate attack and block restrictions.
- Workloads L200, L200-conditions and X reuse the existing target, counter
  and payment queries. A group action iterates the legal members of its
  bounded selection. The name and graveyard predicate tests retain one
  visit per candidate at 50, 200 and 800. No new cache or index was needed.
- Validation snapshot `2b6017bad9` retains the pack and census. All 598 cases
  passed in Native and PlayerView, covering the 58 affected verified cards.
  No card was promoted. The compiler suite passed 1,591 tests and ignored
  the separate release capacity test. The 133 focused engine tests,
  structure, strict Clippy and architecture passed.
- Through `24f1e9bf03`, 50 cards moved off matchers and 10 gained admission.
  The remaining 713 cards have 1,345 matcher abilities in 682 families.
  Seven contracts cleared and one appeared. Six forms gained a first
  positive witness, including damage redirection, source sets and the
  choice of power and toughness.
- Optional payments for Buyback, Splice and Entwine carry nonmana costs.
  A spell trigger identifies the spell's caster as payer separately from
  the controller who may draw. Modular can count distinct colors spent
  on the spell. The spell target owner retains its controller restriction.
  Both choices of an attached creature modifier use the ordinary host
  query and continuous contributions. Moving an object then shuffling
  still needs a guarantee that the move commits before the shuffle.
- Five printed foundations cover [paid](../compliance/cases/foundation/payment-draw/paid-caster-no-draw.mtg)
  and [declined](../compliance/cases/foundation/payment-draw/declined-caster-draw.mtg)
  caster payments, [controlled creature exile](../compliance/cases/foundation/05-effects/activated-controlled-creature-exile.mtg),
  [delayed sacrifice](../compliance/cases/foundation/05-effects/celestial-sword-captured-sacrifice.mtg)
  and [counters on Equipment](../compliance/cases/foundation/source-counter-pump/attached-equipment.mtg).
  The scaling checks at 50, 200 and 800 passed.
- Validation snapshot `59e30b9039` retains the pack and census. All 408 cases
  passed in Native and PlayerView, covering all 41 affected verified cards.
  No card was promoted. The compiler suite passed 1,622 tests and ignored
  the separate release capacity test. The 89 focused engine tests,
  structure, strict Clippy and architecture passed.
- Through `b807c8eed9`, 45 cards moved off matchers and 55 gained admission.
  The remaining 668 cards have 1,293 matcher abilities in 674 families.
  Six contracts cleared and one appeared. Four forms gained a first
  positive witness, including per-unit mana choices and copied spells.
- A token's quoted ability retains its own program, ordinal and display.
  Audits use the same quotation as compilation. Independent target groups
  contribute their legal members to a single set. An object chosen in
  both groups appears once. Other changes cover Escalate payments, searches
  after an activation cost, mana splits, and triggers on casting or copying.
- Firemind Vessel still needs a grammar correction. Unrestricted production
  of two different colors currently reads as two independent choices
  among five colors, which permits repeats. Its matcher also permits this.
  Node lowering refuses the ambiguous repeat. The distinct operand has
  separate coverage. The printed [same-color case](../compliance/cases/foundation/04-mana/sacrifice-mana-one-color.mtg)
  checks production where repetitions are legal.
- Four more foundations cover [payment](../compliance/cases/foundation/06-stack/colored-cast-target-payment.mtg),
  [declining payment](../compliance/cases/foundation/06-stack/colored-cast-target-declined.mtg),
  [two destruction targets](../compliance/cases/foundation/atomic-target-destruction/plague-spores-regeneration.mtg)
  and [a search after discarding](../compliance/cases/foundation/library-movement/activation-search-after-artifact-discard.mtg).
  Scaling checks at 50, 200 and 800 passed.
- Validation snapshot `4c1ec50fb9` retains the pack and census. Only Archmage
  Emeritus changed in the 67-card SOC evidence. All 365 cases passed in
  Native and PlayerView, covering all 22 affected verified cards. No card
  was promoted. The compiler suite passed 1,644 tests and ignored the
  separate release capacity test. All 65 focused engine tests, structure,
  strict Clippy and architecture passed.
- Through `e81c5a6679`, 37 cards moved off matchers and 75 gained admission.
  The remaining 631 cards have 1,223 matcher abilities in 650 families.
  Five contracts cleared. Cipher, the defending player, door unlocks,
  wind counters and the Brikar subtype gained first positive witnesses.
- A static grant binds the recipient as the source of its companion.
  A [delayed sacrifice](../compliance/cases/foundation/05-effects/captured-sacrifice-ability-controller.mtg)
  retains the original target. When another player gains control, the
  ability controller cannot sacrifice it. The [banding case](../compliance/cases/foundation/03-combat/cooperation-grants-banding.mtg)
  exercises the grant after a checkpoint. Prevention now covers a
  [specific dealer](../compliance/cases/foundation/05-effects/source-dealer-prevention.mtg)
  and [creatures with flying](../compliance/cases/foundation/05-effects/flying-dealer-prevention.mtg).
- Counted proliferate reads the announced X. Each Room door gets its
  own unlock cost, event and ordinal. For [payments per counter](../compliance/cases/foundation/07-turn/upkeep-staged-counter-payment.mtg),
  preparation commits before the total is counted. The paid and declined
  programs have independent registers. These three changes retired the
  last verified uses of three legacy effects without a policy exception.
- Validation snapshot `04d547b0b9` retains the pack and census. Only Expansion
  Algorithm changed in the 67-card SOC evidence. All 567 cases passed in
  Native and PlayerView, covering all 38 affected verified cards. No card
  was promoted. The compiler suite passed 1,676 tests and ignored the
  separate release capacity test. All 75 focused engine tests, scaling
  checks at 50, 200 and 800, structure, strict Clippy and architecture passed.
- Through `6cebded884`, 35 cards moved off matchers and 58 gained admission.
  The 596 remaining cards have 1,172 matcher abilities in 629 families.
  Nine contracts cleared and three appeared. Nine forms gained first
  positive witnesses, including a fixed power and toughness on copies,
  target counts beyond the first, library positions and Urza land types.
- Endless Evil now copies the enchanted creature and observes the death
  of its host through nodes. Nettling Curse reads the host's controller
  for both attacks and blocks. [Snow forestwalk](../compliance/cases/foundation/land-subtype-lowering/snow-forestwalk-separate-lands.mtg)
  requires both traits on the same land. The [control change](../compliance/cases/foundation/05-effects/borrowed-control-loss-taps-captured-permanent.mtg)
  checks the captured permanent with Ray of Command and Turn Against.
  Ray still uses its matcher. The node tests cover the delayed trigger
  separately from the initial change of control.
- Validation snapshot `c3f97394a8` retains the pack and census. All 1,216
  cases passed in Native and PlayerView, including all 31 affected
  verified cards. No cards were promoted. The compiler passed 1,708
  tests with one ignored. All 35 focused engine tests, structure,
  strict Clippy and architecture passed.
- Through `4c7b9a6065`, 46 cards moved off matchers and 31 gained admission.
  The remaining 550 cards have 1,091 matcher abilities in 606 families.
  Sixteen contracts cleared and four appeared. Seven forms gained first
  witnesses across life exchange, counter adjustments, the enchanted
  player and unblocked attackers.
- An [activated mana ability](../compliance/cases/foundation/04-mana/sacrificed-mana-delayed-draw-current-upkeep.mtg)
  can schedule a draw for the next upkeep after its source leaves.
  [Cumulative upkeep](../compliance/cases/foundation/07-turn/granted-cumulative-upkeep-controller.mtg)
  uses the controller of the permanent receiving the ability. A permanent
  can protect its controller's [creature spells](../compliance/cases/foundation/06-stack/controller-creature-spell-uncounterable.mtg)
  on the stack. Psychic Possession filters draws by the enchanted player.
  The catalog still rejects capturing the drawing player in this scope.
  The frame refuses that combination before admission.
- Validation snapshot `00fb9eaf99` retains the pack and census. Only Chains
  of Custody changed in the SOC evidence. All 348 cases passed in both
  modes, including all 34 affected verified cards. No cards were promoted.
  The compiler passed 1,760 tests with one ignored. All 49 focused engine
  tests, structure, strict Clippy and architecture passed.

- Through `639a0e49cb`, 25 cards moved off matchers and 13 gained admission.
  The remaining 525 cards have 1,040 matcher abilities in 580 families.
  Nine forms gained their first witnesses, including block exchanges,
  shared controller constraints and additive color changes.
- [Combat reassignment](../compliance/cases/foundation/03-combat/false-orders-declines-reassignment.mtg)
  removes the defending creature even if the controller declines to
  block again. A [blocker exchange](../compliance/cases/foundation/03-combat/swap-blockers-reject-mixed-opponents.mtg)
  checks the common controller. Repeated populate reads announced X.
  [Splice](../compliance/cases/foundation/02-casting/splice-mill.mtg)
  retains the spell program. [Scavenge](../compliance/cases/foundation/scavenge/battlefield-static.mtg)
  reads power in the graveyard. Meld faces bind the other physical part.
- Validation snapshot `a147b1753b` retains the pack and census. All 819
  cases passed in both modes, including all 25 affected verified cards.
  No cards were promoted. The compiler passed 1,790 tests with one
  ignored. All 60 focused engine tests, structure, strict Clippy and
  architecture passed.

- Through `ab380539d8`, 74 cards moved off matchers and 36 gained admission.
  The remaining 451 cards use 919 matcher abilities across 541 families.
  Six forms gained a first positive witness. Each new lowering binds
  the typed predicates once and uses the existing runtime operations.
  No new game collection scans or proposal loops were introduced.
- [Grouped blockers](../compliance/cases/foundation/03-combat/grouped-color-blocking.mtg)
  check the other creature's color. Leviathan's attack cost selects
  its source and charges two Islands. [Scalding Viper](../compliance/cases/foundation/caster-damage/opponent-mana-value.mtg)
  checks the opposing caster and the announced value of X across a
  checkpoint. [Chosen upkeep](../compliance/cases/foundation/07-turn/chosen-player-upkeep-missing-hand-damage.mtg)
  uses the chosen player. The [snow count](../compliance/cases/foundation/05-effects/cda-drift-of-the-dead.mtg)
  excludes lands controlled by other players.
- Validation snapshot `2566208358` retains the pack and census. All 625
  cases passed in both modes, including all 90 affected verified cards.
  No cards were promoted. The compiler passed 1,825 tests with one
  ignored. All 156 focused engine tests, structure, strict Clippy and
  architecture passed.

- Through `2c2ccf3bde`, 41 cards moved off matchers and 41 gained admission.
  The remaining 410 cards use 847 matcher abilities across 518 families.
  Eleven forms gained their first positive witness.
- [Two control loans](../compliance/cases/foundation/05-effects/overlapping-control-watchers.mtg)
  reproduce the earlier fault with two copies of Ray of Command.
  Each delayed trigger retires once. The next watcher stays active.
  The engine indexes prior controllers by flow and effect, then visits
  effects in their original order. This removes the linear search for
  each observed watcher. [Wrenn's Resolve](../compliance/cases/foundation/05-effects/top-exile-next-turn.mtg)
  checks the casting permission during the opponent's turn. The
  [life leader case](../compliance/cases/foundation/05-effects/life-leader-rechecks-tie.mtg)
  checks the tie on resolution.
- Validation snapshot `9b68f43554` retains the pack and census. All 681
  cases passed in both modes, including all 29 affected verified cards.
  No cards were promoted. The compiler passed 1,865 tests with one
  ignored. All 57 focused engine tests, structure, strict Clippy and
  architecture passed.

- Through `45a0c15960`, 44 cards moved off matchers and 39 gained admission.
  The remaining 366 cards use 761 matcher abilities across 476 families.
  Twenty forms gained their first positive witness. The dungeon path
  preserves room layout and connections while nodes lower the room bodies.
- Validation snapshot `159a922f5b` retains the pack and census. All 1,146
  cases passed in both modes, including 11 new cases and coverage for
  51 affected verified cards. No cards were promoted. The compiler passed
  1,923 tests with one ignored. Structure, strict Clippy and architecture
  passed. Of 156 focused engine tests, 153 passed. The [three earlier
  failures](#open-engine-dependencies-from-node-review) also reproduce
  on the previous validation snapshot.

- Through `b8878ccb38`, 49 cards moved off matchers and 57 gained admission.
  The remaining 317 use 649 matcher abilities across 429 families.
  Nineteen forms gained their first positive witness. The new programs
  include reversible Auras, linked casting costs and Riot choices.
- Validation snapshot `d62d3ed926` retains the pack and census. All 1,577
  selected cases passed in both modes, covering 53 affected verified
  cards. No cards were promoted. The compiler passed 1,981 tests with
  one ignored. All 368 focused engine tests passed. Structure,
  strict Clippy and architecture passed.

- Through `291be31036`, 30 cards moved off matchers and 22 gained admission.
  The remaining 287 use 595 matcher abilities across 393 families.
  Thirteen forms gained their first positive witness. Shared printed
  clauses retain their ordinal. The compiler now binds optional damage,
  coin outcomes and conditional scry decisions through nodes.
- Validation snapshot `9e897cf717` retains the pack and census. All 2,113
  cases passed in both modes, including seven new foundations and
  coverage for 13 affected verified cards. No cards were promoted.
  The compiler passed 2,033 tests with one ignored. Structure, strict
  Clippy and architecture passed. Of 156 focused engine tests, 155
  passed. The [known Rampage failure](#open-engine-dependencies-from-node-review)
  reproduced in the remaining test.

- Through `207fd76dba`, 29 cards moved off matchers and 17 gained admission.
  The remaining 258 use 540 matcher abilities across 367 families.
  Seven forms gained their first positive witness. The nodes bind
  inspection and reveal payments, Aura controllers, counter amounts,
  mana ability costs, graveyard targets and delayed destruction.
- Validation snapshot `9aad71dc1a` retains the pack and census. All 2,775
  cases passed in both modes, including eight new foundations and
  coverage for 27 affected verified cards. No cards were promoted.
  The compiler passed 2,072 tests with one ignored. Structure, strict
  Clippy and architecture passed. Of 667 focused engine tests, 664
  passed. The three [known engine failures](#open-engine-dependencies-from-node-review)
  reproduced on the previous snapshot.

- Through `a7e9d5ff98`, 31 cards moved off matchers and 16 gained admission.
  The remaining 227 use 489 matcher abilities across 338 families.
  The nodes now bind meld partners and their exile receipt, repeated
  payments, draw replacements, land types and deferred control changes.
  Another 23 forms have a positive witness.
- Validation snapshot `d39bdc50d4` retains the pack and census. All 3,977
  cases passed in both modes, including four new foundations and
  coverage for 29 affected verified cards. No cards were promoted.
  The compiler passed 2,119 tests with one ignored. Structure, strict
  Clippy and architecture passed. Of 846 focused engine tests, 843
  passed. The [existing mode and Gravebind failures](#open-engine-dependencies-from-node-review)
  account for the other three.

- Through `ef9a22f556`, 24 cards moved off matchers and 29 gained admission.
  The remaining 203 use 444 matcher abilities across 310 families.
  The nodes now bind library choices, repeated searches, flip transitions,
  source activation history and event subjects. Another 12 forms have
  a positive witness.
- Validation snapshot `4d0ec7c6df` retains the pack and census. All 4,143
  cases passed in both modes, including five new foundations and coverage
  for 24 affected verified cards. No cards were promoted. The compiler
  passed 2,173 tests with one ignored. Structure, strict Clippy and
  architecture passed. All 984 focused engine tests passed including
  the three [previous failures](#open-engine-dependencies-from-node-review).

- Through `91c51d7b1f`, 22 cards moved off matchers and seven gained
  admission. The remaining 181 use 402 matcher abilities across 283
  families. Typed bindings cover exploit rewards, source sacrifices,
  intervening conditions, payment branches and modal continuations.
  Eight more forms have a positive witness.
- Validation snapshot `f092099219` retains the pack and census. All 4,552
  cases passed on Native and PlayerView, including nine new foundations
  and coverage for 25 affected verified cards. The compiler passed 2,213
  tests with one ignored. All 1,102 focused engine tests passed. Structure,
  strict Clippy and architecture passed. No cards were promoted.

- Through `7720313580`, 19 cards moved off matchers and nine gained
  admission. The remaining 162 use 364 matcher abilities across 257
  families. Twelve more forms have a positive witness. Attached host
  bindings now cover static effects, damage and upkeep. Scheduled
  restrictions keep their event subject.
- Validation snapshot `322ecccad3` retains the pack and census. All 5,514
  cases passed on Native and PlayerView, including seven new foundations
  and all 529 set cases for 506 affected verified cards. The SOC pack
  retained all 67 identities with 13 evidence updates. The compiler
  passed 2,252 tests with one ignored. All 1,124 focused engine tests
  passed. Structure, strict Clippy and architecture passed. No cards
  were promoted.

- Through `db00b4b4ff`, 19 cards moved off matchers and eight gained
  admission. The remaining 143 use 327 matcher abilities across 229
  families. Eight more forms have a positive witness. Search choices
  preserve their region and cardinality. The new entry profiles apply
  on permanent spell resolution. Entering by other means still needs
  separate support.
- Validation snapshot `fb1f195d3f` retains the pack and census. All 4,836
  cases passed in Native and PlayerView, including three new foundations
  and checks for all 18 affected verified cards. SOC retained all 67
  identities. The compiler passed 2,292 tests with one ignored. All
  1,176 focused engine tests passed. Structure, strict Clippy and
  architecture passed. No cards were promoted.

- Through `4f439ac32f`, 19 cards moved off matchers and 25 gained admission.
  The remaining 124 use 287 matcher abilities across 199 families.
  Eight more forms have a positive witness. The [0.22.1 pin](oracle-grammar-cutover.md#different-colors-in-unrestricted-mana-production)
  restores the distinction between different colors and unrestricted
  combinations. Captured activations and delayed choices now retain
  their original objects.
- Validation snapshot `24e55ccd45` retains the supported, SOC, smoke and analysis
  packs and the refreshed census. All 5,025 cases passed in Native and
  PlayerView, including five new foundations and cases for all 18 affected
  verified cards. The compiler passed 2,330 tests with one ignored.
  All 1,295 focused engine tests passed. Structure, strict Clippy and
  architecture passed. No cards were promoted.

- Through `37fb229836` and `5a298f1411`, 18 more cards moved off matchers.
  Of the original 525, 106 remain on 242 matcher abilities across 166
  families. Twelve more forms have a witness. Distinct granted ability
  ordinals admitted Wolfhunter's Quiver and Swashbuckler's Whip for
  card review. Neither was promoted.
- Validation snapshots `9f15b6f320` and `2362d222ac` retain the generated
  packs and census. All 5,034 and 5,090 selected cases passed in Native
  and PlayerView, including all nine affected verified cards in each
  batch. Three new foundations cover hand exchange, damage history and
  optional untap. The latest compiler run passed 2,367 tests with one
  ignored. All 1,418 focused engine tests, structure, strict Clippy and
  architecture passed.

- Through `20451d3759` and `314bf97955`, 18 more cards moved off matchers.
  Of the original 525, 88 remain on 202 matcher abilities across 140
  syntax families. Fifteen more forms have a witness. Shared coin
  outcomes admitted Goblin Bangchuckers for review without promotion.
- Validation snapshots `df5af8a7bc` and `3e28857072` retain generated packs
  and census. All 5,127 and 5,131 selected cases passed in Native and
  PlayerView, including eight affected verified cards in each batch.
  Seven new foundations cover combat, conditional draws, variable
  characteristics, random outcomes and counter choices. The latest
  compiler run passed 2,408 tests with one ignored. All 1,425 focused
  engine tests, structure, strict Clippy and architecture passed.

- Through `2fca8d3f62` and `e5de9a90ee`, 16 more cards moved off matchers.
  Of the original 525, 72 remain on 174 matcher abilities across 116
  syntax families. Another 32 forms gained a witness. Eleven new cards
  entered review without promotion.
- Validation snapshots `5eddad78c0` and `0b29813daa` retain the generated
  packs and census. All 5,163 and 5,182 selected cases passed in Native
  and PlayerView, covering nine and seven affected verified cards.
  Four new foundation cases cover ownership after sacrifice, a revealed
  nonland, stored mana and a moved Aura. The latest compiler run passed
  2,438 tests with one ignored. All 1,483 focused engine tests, structure,
  strict Clippy and architecture passed.

- Commits `540ac04774`, `30a1329a06` and `417f2440b5` retired 23 matcher
  cards. Of the original 525, 49 remain on 129 abilities across 88
  syntax families. Another 18 forms gained a witness. Twelve new cards
  entered review without promotion.
- Validation snapshots `eaed212e0f`, `e367be7ec2` and `afc1b5017a` retain
  the packs and census. All 5,200, 5,225 and 5,262 selected cases passed
  in both modes. The payment work includes a priority mana checkpoint
  regression and distinguishes paying zero from declining. The latest
  compiler run passed 2,496 tests with one ignored. All 1,494 focused
  engine tests, structure, strict Clippy and architecture passed.

- Commits `bbf70edb0f` and `bca40be773` retired 13 matcher cards.
  Of the original 525, 36 remain on 104 abilities across 65 syntax
  families. Another 18 forms gained a witness. Three new cards entered
  review without promotion.
- Validation snapshots `6ce6d80e42` and `3ed263cd10` retain the packs and
  census. All 5,263 and 5,288 selected cases passed in both modes.
  Regression tests cover prior departures before simultaneous exile
  and independent reconstruction of a pending targeted coin flip.
  The latest compiler run passed 2,531 tests with one ignored. All
  1,496 selected engine tests, structure, strict compiler Clippy and
  architecture passed.

- Commits `d2bc6cfb14` and `e1cb0c491d` retired 14 matcher cards.
  Of the original 525, 22 remain on 73 abilities across 40 syntax
  families. Another 16 forms gained a witness. Eight new cards entered
  review without promotion.
- Validation snapshots `71c2996bb2` and `8eb0c4f76a` retain the packs and
  census. All 5,296 and 5,327 selected cases passed in both modes.
  The new cases check spending restrictions before a spell turns face
  down and sacrifice authority after control changes. The latest compiler
  run passed 2,570 tests with one ignored. All 1,508 selected engine tests,
  structure, strict compiler Clippy and architecture passed.

- Commits `5d0fa5a1a8` and `f32a3cc2d0` retired ten matcher cards.
  Of the original 525, 12 remain on 49 abilities across 23 syntax
  families. Awakening of Vitu-Ghazi and Miraculous Recovery entered
  review without promotion.
- Validation snapshots `aaf3d7029e` and `357aa4c429` retain the packs and
  census. All 5,337 and 5,347 selected cases passed in both modes.
  New cases cover copy provenance, a returned Aura's controller,
  unblocked combat, post-entry counters and late land marking.
  The latest compiler run passed 2,600 tests with one ignored. All 1,517
  selected engine tests, structure, strict compiler Clippy and architecture
  passed.

- Commit `7a3d65e452` retired seven more matcher cards. Five of 525
  remain on 33 abilities across ten syntax families. Ancestor Dragon
  entered review. The unsupported count above now includes all in-scope
  cards outside the admitted set.
- Oracle Grammar 0.22.2 fixed [payment minima](oracle-grammar-cutover.md#minimum-energy-for-reflexive-damage),
  [departure deadlines](oracle-grammar-cutover.md#land-change-before-the-source-departs)
  and [entry display](oracle-grammar-cutover.md#entry-prohibition-display-range).
  Validation snapshot `609f6dcab1` retains regenerated packs and the
  census. All 5,371 selected cases passed in each mode. The compiler
  passed 2,618 tests with one ignored. All 1,527 selected engine tests,
  structure, strict compiler Clippy and architecture passed.

Track the [vocabulary budget](oracle-lowering-reset.md#vocabulary-budget)
with each phase close. At phase 0 close: `EffectSpec` 313, `ActionKind`
270, `QueryKind` 106, `SelectorKind` 64 and 286 legacy modules.

## Tracker

Keep packet decisions and dependencies here. Generate the complete inventory
under `target/oracle-lowering` using the published-archive
[compiler audit](../crates/vizier-content-magic-compiler/src/oracle_audit.rs),
[AST inventory](../scripts/oracle_ast_inventory.py) and
[report writer](../scripts/oracle_lowering_report.py).

- `forms.tsv` lists every enumerated schema variant and named form with its lowering
  status, supported operands and contexts, engine form and evidence. It also
  includes card outcomes, a witness path into the published face archive
  and separate node, matcher and dungeon card counts. A whole-card
  witness alone cannot establish support for every use of a form.
- `admitted-forms.tsv` selects the rows with an admitted witness. It gives
  the card, Oracle ID, face and AST path, preferring exact published text
  from a verified card when available. The evidence column distinguishes a
  compiled catalog occurrence from a scoped review or finding.
- `cards.tsv` has one row per refused Oracle ID or catalog error, including
  the available face, ability ordinal, published AST path and diagnostic.
- `first-ability-shapes.tsv` ranks first blockers by reason and enclosing
  ordered ability shape. Blank shape means the diagnostic did not bind.
- `exact-first-abilities.tsv` ranks identical bound first abilities after
  dropping outer presentation wrappers. It retains all operands, references
  and instruction order. Join its SHA-256 to `cards.tsv` for the complete
  first-blocker cohort.

The [reset report](../scripts/oracle_reset_report.py) reads the same audit,
whose rows carry every node refusal since phase 0. It writes these tables.

- `cards.tsv` has one row per card: its scope, its matcher and node
  results and its refused forms.
- `blockers.tsv` ranks each refusal by the cards for which it is the
  sole blocker and by greedy cover. Use it to estimate the benefit of
  completing a form. A refusal may name a struct or a binding slot.
- `beneath.tsv` counts the variants inside refused nodes. It shows what
  an owner meets once its parent lowers.
- `legacy-hits.tsv` counts the admitted abilities that node lowering does
  not yet admit, per matcher syntax family. A family at zero is deleted.
- `runtime-errors.tsv` lists engine refusals after catalog admission. The
  [runtime audit](../crates/vizier-magic/examples/oracle_runtime_audit.rs)
  loads each catalog with its linked dependencies, ruleset and hash.
  Use `--require-runtime` on the current run. Older control rows may omit
  the check. The compiler-only binary still works for a quick census.
- The gap excludes identities that are not cards, such as art series and
  tokens, and cards with no published printing. It also excludes Planar
  and Scheme cards, which are out of scope until the reset closes.
- The first-ability shape and exact-ability reports are retired with the
  matcher pipeline. They rank whole abilities, which is the unit the reset
  stops implementing.

The inventory expands the six vocabulary enums omitted from the schema 247
descriptor using the [pinned enum variants](../research/oracle-ast-vocabulary-247.json).
It reports any remaining type whose variants are unavailable.

Review the forms one at a time in [oracle-lowering-status.json](oracle-lowering-status.json).
Cite the owner that lowers the form and the test or printed-card compliance
case that proves it.

- **Unreviewed** means the inventory lists the form and it has no explicit
  lowering review.
- **Partial** means the form lowers only inside matchers, or its owner
  accepts it with a recorded operand or slot restriction.
- **Gap** means the owner refuses the form. Record the missing capability
  and the failing witness.
- **Verified** means the owner accepts the whole variant, every operand it
  reads is verified or carries a recorded restriction, and a printed case
  exercises it. This checks off the form.
- **Potentially incorrect** records an exact admitted use with a semantic
  discrepancy or an unresolved interpretation. Record the witness, the
  affected context and the nature of the discrepancy.

A form's status under node lowering holds for every consumer whose slot
admits its typed result. Record a slot restriction against the consuming
form and slot. The 196 partial reviews in this checkpoint describe matcher
scopes. Each becomes a requirement on the owner that replaces it.

The admitted assessment reports a verified form as complete and a reviewed
scope as partial. A catalog witness by itself gets a provisional partial
assessment and keeps its existing lowering review status. A witness can
contain a structural operand or a branch whose runtime behavior still
needs proof. The operation pass compared the pinned AST and typed output
for a printed witness per variant. The correctness findings concern
Runesword's damage window and Oath of Lim-Dûl's payment batching. Chaos Orb's
intentional digital adaptation assumes a successful flip that contacts
exactly the nontoken permanent chosen during resolution. Declining the
choice yields an empty contact set. The tracker records this supported
scope for `PerformPhysicalAction`.

Use the complete card audit to measure progress toward compiling every
card. A card with multiple abilities enters the catalog when every ability
and the catalog checks pass.

Keep the audit inputs together in one run directory. Use the expanded schema
descriptor produced by the pinned `oracle-ir` build and project the pinned
Scryfall source with its `decode_scryfall_json_line` adapter. Preserve the
rejected source rows separately. Exclude the sticker-sheet identities from
the compiler input and pass the original face archive to both tools so its
verified digest remains valid. For a comparison, place the preceding normal
audit in `previous.jsonl` and the frozen `--matchers-only` audit in
`matchers.jsonl`. Omit either flag when establishing that baseline.

```sh
cargo build --locked --profile fast -p vizier-magic --example oracle_runtime_audit
audit_bin=target/fast/examples/oracle_runtime_audit
out=target/oracle-lowering
"$audit_bin" "$out/ordinary-sources.jsonl" \
  --published-faces research/snapshots/oracle-faces.jsonl.gz --jobs 12 \
  > "$out/audit.jsonl"
python3 scripts/oracle_reset_report.py "$out/audit.jsonl" "$out/ordinary-sources.jsonl" \
  "$out/reset" --require-runtime --previous "$out/previous.jsonl" --matchers "$out/matchers.jsonl"
python3 scripts/oracle_ast_inventory.py research/snapshots/oracle-faces.jsonl.gz \
  "$out/schema-243.json" "$out/inventory.json" --compiler-audit "$out/audit.jsonl"
python3 scripts/oracle_lowering_report.py "$out/inventory.json" "$out"
```

A packet starts in **triage**. Record the AST type and variants, the typed
result, the bindings it reads and the engine owner. Move it to **ready**
when its semantics and dependencies are clear. Record the base commit,
assigned owner, owned paths and case IDs at **in progress**. Mark **blocked**
with the specific foundation, source or grammar issue. Mark **verified** when
the claimed forms have lowering, runtime and paired compliance evidence.
Record the verification commit and audit delta. Each record also carries
the four items of the
[work and performance contract](oracle-lowering-reset.md#work-and-performance-contract):
the retired owner, the work bound, the scaling evidence and the reference
check.

Use the matcher queue for phase 3 and the full blocker report for phase 4.
Report newly admitted Oracle IDs, removed blockers, legacy hits and the
vocabulary budget as outcomes. Rerun the whole audit on the combined
base at batch close or when the grammar pin changes. Keep source,
grammar and catalog issues visible.

## Parallelism and integration

### Node lowering and card review

Run the [form inventory](../scripts/oracle_node_coverage.py) and
[card report](../scripts/oracle_reset_report.py) on the same normal
runtime audit. Use the expanded frozen schema for the pinned release.
The previous audit should be the last accepted integration point.

```sh
python3 scripts/oracle_node_coverage.py research/snapshots/oracle-faces.jsonl.gz \
  "$schema" "$audit" "$sources" "$out"
python3 scripts/oracle_reset_report.py "$audit" "$sources" "$out" \
  --require-runtime --previous "$previous" --matchers "$matchers" \
  --verified-sources fixtures/cards/supported-playtest.jsonl
```

**Node work** comes from in-scope refused cards with at least one printed
node refusal. Include both `node` and `unselected` routes. Selecting a route
does not imply admission. All in-scope cards supply evidence of successful
lowering. Keep input errors and whole-card failures with clear printed
checks visible in `cards.tsv` for separate investigation.

- `node-queue.tsv` groups refusals by variant, reported unit and
  capability. A refusal on a dispatcher such as `Ability::Mechanic`
  splits by its typed child when the lookup is unambiguous. Each row
  includes a printed example and all affected Oracle IDs.
- `node-inputs.tsv` lists every unwitnessed form on those cards.
  Use the typed parents and example inputs to trace dependencies.
  A form with zero contracts may be handled by its enclosing owner.
  Check its role before scheduling a separate implementation.
- `work-groups.tsv` groups cards with one refusal signature by form,
  capability and nested variants. Use it to find related printed examples
  within a contract. Join the queue's `ids` to this report's
  `refused_ids` by Oracle ID. A card with only one queue row can still
  have several sets of nested variants. Inspect all its refused nodes
  separately if the ID is missing from this report. Check actual
  operands on the printed faces before sharing a lowering.

The historical `matcher-queue.tsv` and `matcher-forms.tsv` use the same
ranking for admitted matcher cards, including fallback reasons without
printed refusals. Both reports are empty on the current compiler.

Rank by the number of distinct immediate parent variants that use the
node in blocked abilities. General lowering of an unwitnessed form counts
nested uses. Other contracts count only parents observed at that refusal.
Break ties by the fewest unwitnessed immediate inputs on a located
example, then prefer an unwitnessed form, more cards with this sole
contract, more affected cards and fewer remaining contracts for the
owner. A blank input count means the audit could not locate the operands.
These counts estimate reuse and scope. They cannot predict which cards
will move or how much engine work a contract needs.

**Node workers** take the highest ranked ready variant and typed result
or binding contract. Use `owner_rank` to find independent work and check
[shared code](#shared-code) before assigning concurrent changes. When a
contract needs a missing input, take that prerequisite first. Record a
blocked contract and its dependency before moving to the next ready row.
Refresh both lists on the combined audit. Use `node-forms.tsv` to
identify remaining slots. Record the accepted operands, explicit
refusals, IR and evidence. Prove each distinct rules interaction with
a printed foundation or an existing equivalent proof. Hand off the
remaining card-specific work after the shared audit.

Batch several ready contracts against one grammar snapshot. Run focused
tests as the bindings change. Build the audit executable, pack compiler
and adapter together, then compare the combined runtime inventory and
run the union of affected cases in Native and PlayerView. Reuse the pack
and prepared corpus for repairs while their inputs are unchanged. Run
full publication checks at integration boundaries.

| Form state | What the node audit established |
| --- | --- |
| `refused` | The form has a direct refusal and no positive witness. |
| `mixed` | There is both a witness and a direct refusal. Inspect the refused slot. |
| `blocked` | It appears in a refused ability. The refusal names a different node. |
| `no_ability_check` | There is an in-scope occurrence outside checked abilities and no node witness. |
| `unobserved` | No unique in-scope reading supplies an example. |
| `witness` | A printed ability passed node checks or a whole card took the node path, with no direct refusal for the form. |

These states describe available evidence. A witness can leave other
contexts untested. Keep the scoped reviews independent. Consult
`other-node-refusals.tsv` for failures outside the enum inventory.

**Card workers** take one Oracle ID and all its faces from
`card-review.tsv`. The list includes runtime-loaded, unverified node
cards. Sort new admissions first, then migrations, hash changes and the
backlog. This keeps version changes from burying new faces. Within each
group the printing set identifies the source example. Resolve the owning
set through the verified pack process. Check the AST, rulings, rendered text and
card-specific cases
or template instances under the [second-pass contract](oracle-lowering-reset.md#second-pass-card-verification).
Return missing semantics to the node owner as `needs_foundation`.
Keep verified migrations and changed verified catalogs in
`verified-rechecks.tsv` and run their existing cases through both paths.
Neither report promotes cards.

### Open engine dependencies from node review

- **Counters actually removed.** `Expr::CountersRemoved` feeds 19 distinct
  parent forms. The counter-change proposal currently has no result.
  Give // Take and Bounty of the Luxa need the committed count after
  replacements, bound to the corresponding removal. Leeches also needs
  a player as the counter recipient.
- **Die results.** `Expr::DieResult` needs a verified `KeywordAction::RollDie`
  and a binding to that roll. All 51 cards directly refused on the
  expression have another outstanding contract.
- **Turn history.** [Loan Shark and Nightpack Ambusher](../compliance/cases/foundation/history-trigger)
  now check cast counts at observation and resolution. Discard counts,
  subtype-specific death counts and cards leaving the graveyard still
  need separate histories or an exact existing source for each fact.

- **Resolved in `ef9a22f556`.** The basic-land action resumes each repeated
  mode occurrence with its own cursor. The two native registration tests
  require an empty Gravebind draw payload. The earlier regeneration
  restriction consumes the target. The three failures recorded above
  now pass against the regenerated pack.

- **Resolved in `91c51d7b1f`.** Registering hexproof on the Undercity
  reward and first strike on Rapid Fire restored the initiative and
  rampage tests. Both passed alone and in the focused engine suite.

- **Counted mana.** The earlier [payment-order cases](#counted-mana-cast-damage-and-combat-food)
  cover when a source is eligible. Its output also depends on the board
  after payment (rules 602.2b, 605.3b). On Uthros, Titanic Godcore,
  paying the blue cost by sacrificing a blue-producing artifact leaves
  two artifacts. The existing path produces three blue mana. The Island
  control passes. Evaluate production after source moves in
  `plan_mana_ability`, `finish_paid_mana_activation` and the payment
  source preview. Preserve source history for departed objects and
  rollback on failure. Exercise the same choices in both recipient
  roots and measure work with unrelated zones enlarged before admitting
  `ManaProduction::Repeat` with a live object count.
- **Color words in activated abilities.** Keeper of Kookus can name blue
  when activated, then change to green or leave before resolution.
  The protection must still refer to blue (rules 113.7a, 612.2).
  Independent recipients currently have neither an authenticated
  activation receipt nor enough history to reconstruct the ordered
  substitutions at activation. A single valid color in the graph
  cannot distinguish that history from a different one. Bind the
  historical value to the source and the pinned ability, then test
  replacement with another valid color as well as malformed values,
  departure, replay and both recipient roots. The activation stays
  outside the node path until this binding is available.
- **Land entry restrictions.** Worms of the Earth prohibits creating a
  land token, including a token copy of a land (rule 111.5). The normal
  move path checks the prospective permanent. Inspection of
  `token_creation::plan_batch` found a direct creation path that skips
  the check. Keep `Ability::CantEnter` for lands refused until a shared
  check sees the final entry characteristics, including copy choices,
  tapped state, counters and earlier changes in the same resolution.
  Test prohibited and permitted tokens, the absence of dependent events
  when creation fails, and both recipient roots. The first synthetic
  fixture failed to compile before it could exercise the restriction.

- **Earthbend.** The action reads the linked return ability and its
  final ordinal. The node frame must bind that companion while assembling
  the ability group. The old path discovers it from an `EffectSpec`.
- **Variable token characteristics.** A token with X/X fixed on creation
  needs both copiable values retained through creation, replay and both
  recipient roots. A later read of the spell's chosen X cannot recover
  those values on the permanent.
- **Activations during payment.** The nonmana subscription excludes mana
  abilities. Exercise mana activation during a spell payment before
  admitting the unrestricted observer. An opponent-only observer that
  uses the activating player in its body also needs that identity bound
  independently of the trigger controller.

### Shared code

The operand owners and the binding environment are one shared contract with
one owner at a time. Land them before dependent work branches. Instruction
emitters, frames, vocabulary tables and predicate atoms then live in
separate modules and proceed in parallel worktrees from the same accepted
main commit. Dispatch is by enum variant, so no integrator arbitrates
matcher order.

| Shared resource | Integration order |
| --- | --- |
| Operand owners, binding environment and body sequencer | One owner. Dependent emitters and frames rebase on each accepted change. |
| Instruction emitter, frame or vocabulary table over existing engine contracts | Independent workers land from separate modules. No foundation slot is needed. |
| Object predicate, selection, aggregate and subscription index | One owner per engine contract. Land the contract and its scaling evidence before its consumers. |
| Payments, event proposals and committed-event batching | One owner per shared contract. Land the proposal or transaction foundation before its dependent replacement, damage and multi-player clauses. |
| Decisions across suspension, private information and PlayerView roots | One owner for a changing continuation family. Disjoint decisions can be developed separately if they share an accepted action, serialization and admission contract. |
| Public enums, tags, registries, snapshots, replay and cardpack schemas | Allocate tags centrally. Move each version once per integration batch under the [reset rules](oracle-lowering-reset.md#reset-rules). |
| Generated case indexes, support aggregates and published packs | The integrator regenerates them from the combined tree once per batch. Workers own fixture pairs and per-card support records. |

Keep parallel investigations small enough to rebase on each accepted
contract. The [integration latency evidence](integration-latency.md)
documents the cost of combining four concurrent foundations and of
colliding tag and designation assignments. Do this work on main-based
branches. The hosted PlayerView cutover branch keeps its separate frozen
scope.

## Engine and evidence constraints

Use the lowest applicable extension level in [spec §5](spec.md#5-rule-extension-ladder).
Bind Oracle references, numeric expressions, predicates and permissions once
in the compiler, through the owner of their AST type. Reuse verified typed
queries, actions, event proposals and the committed reducer. New runtime
behavior needs a typed capability with declared visibility, continuation
state and work bounds under
[spec §6](spec.md#6-typed-effect-ir-and-rule-programs). Keep the facts in
typed form from source through replay and projection. Check all recipient
enum mappings exhaustively when new variants cross the boundary.

Keep one engine representation per semantic kind under the
[engine vocabulary](oracle-lowering-reset.md#engine-vocabulary). Lower an
effect over a set to one proposal batch. Carry registry IDs in programs.
A packet that adds a representation retires the one it replaces.

Choose the narrowest existing event, zone, source, relation or affected-object
index that supplies all candidates. Record the candidates, maximum visits,
allocations, remaps and dirty dependencies of the new path. Use deterministic
ordered iteration and bound retained receipts and continuations by the actual
selection or rules horizon. Charge skipped candidates and preserve a resumable
cursor whenever a legal operation can exceed one slice. Measure before adding
an index or cache. In checked mode compare against the existing complete scan
or recomputation and assert that unrelated commands do no new work. Show
linear growth at 50, 200 and 800 candidates. Use the
[runtime workload matrix](runtime-performance-optimization.md#workload-matrix)
for affected paths, including U100 for proposal selection, L200 for layers,
T500 for trigger collection, P32 for payments, and O2 and C4 for replay and
integrated regressions. See
[performance ownership](rules-development-process.md#25-performance-ownership)
for counters and required workloads.

Use real-card controls for acceptance, rejection and expiry or loss where
applicable. An illegal case should prove its legal setup reached the intended
rule. Use shared templates when their AST bindings and observations match.
Keep Rust checks for internal invariants, work-budget cursors and independent
recipient roots that the portable case cannot express. New foundations carry
paired Native and PlayerView case evidence and the
[recipient admission proof](agents/card-worker.md#playerview-admission-on-the-unified-base).
Use exact case IDs and an immutable adapter/pack per packet, then run the batch
gates on the combined tree. The
[focused gate](rules-development-process.md#7-run-the-focused-and-batch-gates)
documents the normal entry point.

## Capability records from the matcher pipeline

Every section below records a capability as the matcher pipeline delivered
it: the supported operands, the rulings, the printed foundations and the
audit deltas. Their batching, cohort ranking and matcher guidance are
superseded by the reset. Their semantics and printed cases are the
[acceptance inventory](oracle-lowering-reset.md#acceptance) for
[retiring the matcher pipeline](oracle-lowering-reset.md#3-retire-the-matcher-pipeline).
When node lowering reproduces a record with its foundations, replace the
record with the owner, the retired modules and the verification commit.

### Composable search, movement and shuffle

Use library search as the first composition packet. Lower `Search` to a
bounded typed choice that produces a selection of exact card incarnations.
Give `Move` access to that result through the program's typed bindings and
apply the requested destination, controller and arrival state through the
shared zone-move planner. Lower `Shuffle` as an ordered library operation
that still executes when a legal search returns no card. Apply the same
lowering under any supported ability owner with the necessary bindings.

Handle the choice across suspension and recipient reconstruction with the
existing continuation model. Authenticate the eligible selection against the
pinned program and live revision. Preserve visibility by scoping the private
choice and retaining only values still read by the program. Use printed
foundations for tapped and untapped arrivals, an empty selection, and a
change of ability control. Use a second search destination to prove that
the same selection can drive different moves. Compare the resulting work
and allocations with the existing basic-land-to-battlefield action before
retiring any specialized path.

The first slice uses the existing resolution object choice for a controller
search of up to one basic land. It binds the choice to the shared selected
object movement and lowers shuffle separately. The first slice admits
Prismatic Vista. The movement proposal now accepts tapped battlefield
arrival and passes it to the entry planner. Scalar, simultaneous and
deferred moves retain the same operand through evaluation and checkpoint
round trips. The 39,245-card audit at the same IR version admits 19 additional
catalogs with 10,490 previously admitted hashes intact. Diligent Farmhand's
first refusal advances to its second ability. Searches after preceding
effects still need an in-program choice so their result is available at the
correct instruction.

Whole-library `Shuffle` now lowers independently for the ability controller
and an announced target. The shared action reads the bound player and commits
the shuffle through the existing randomization path. Myr Mindservant and
Boggart Forager exercise those bindings across checkpoint and recipient
reconstruction. The 39,245-card audit admits four more catalogs. Soothsaying
advances to its second ability, which needs a variable library reorder.

The shuffle action accepts an optional set of exact library incarnations.
The permutation covers only the remaining cards and commits one shuffle even
when none can change order. Committed events authenticate the excluded IDs
and random draws. Pending resolution checkpoints retain the exclusion set.
Previously revealed excluded cards retain their known identity, while the
shuffle clears their old position and order grants. Recipient shuffle
observations still disclose only the library owner.

The schema 239 export contains 53 shuffle exclusions, with 38 occurrences
in search, reveal, shuffle and reorder sequences. Optional source-entry
searches now bind one exact card for independent reveal, shuffle and library
placement instructions. Placement reads the order produced by the preceding
shuffle and keeps the other cards in that order. A revealed singleton gets
its new position grant only for viewers who knew the card. The grant uses
the retained resolving source after the stack object retires.

Printed Merrow Harbinger and Giant Harbinger cases cover a successful
selection, an accepted search with no selection and a declined search in
Native and PlayerView. The successful case restores checkpoints before the
permission and card choices. The 39,245-card audit admits eight additional
catalogs with the same compiled hashes for the previously admitted cards at
IR 133.

Spells now bind the singleton result through the same reveal, shuffle and
placement instructions. The chooser sees matching card identities without
their library positions. The recipient root reconstructs the same private
selection, including after a checkpoint restore. A spell search shuffles
after an empty selection or a search with zero eligible cards.

Worldly Tutor proves the single-type filter. Enlightened Tutor selects both
artifact and enchantment alternatives, and Mystical Tutor accepts a sorcery.
Campus Guide requires both the Basic supertype and Land card type. At IR 134
the audit admits 13 additional catalogs and preserves all 10,521 prior
catalog hashes.

Congregation at Dawn and Scouting Trek bind multiple matching cards before
ordering them. The result retains its exact incarnations through the reveal
and exclusion shuffle. Once that prefix commits, the order prompt accepts a
complete permutation of the selected cards. The chooser keeps the selected
positions after placement. Other players keep the revealed identities.
Printed cases exercise a bounded choice, a choice of four cards with
`AnyNumber`, and a checkpoint after the shuffle while ordering is pending.
The audit admits both cards with all 10,534 previous catalog hashes intact.

Goblin Recruiter and Dwarven Recruiter bind the same selection on a mandatory
entry trigger, with a controller capture providing the library owner. The
trigger stays on the stack through the reveal and shuffle, then reads the
ordered receipt to complete placement. The printed cases check both steps
across checkpoints and verify that a mandatory search can select zero cards
and still shuffle. The audit admits both Recruiters and preserves all 10,536
previous catalog hashes. Optional multi-card entry searches and activated
searches that order multiple cards still need the shared ordering decision.

`Move` consumes the exact object set produced by the same search binding.
For movement to hand, the program queries each object's owner and selects
that player's hand. For battlefield movement, it binds the resolving
controller and ordinary or tapped arrival. The bounded simultaneous move
follows any reveal and precedes a whole-library shuffle, which still runs
when the search returns no cards. Spells, source-entry triggers, Saga
chapters and activated abilities use the same movement program. The search
binds its own object choices after casting and activation payments finish.

Explosive Vegetation exercises simultaneous tapped arrival, Harrow an
untapped move after a separately chosen casting cost, and Sylvan Scrying
and Goblin Matron movement to hand. Armillary Sphere exercises movement
of a two-card result on an activation. Into the North and Farseek cover
the supertype requirement and subtype alternatives. Arid Mesa covers a
search that opens after life payment and source sacrifice.
The Birth of Meletis covers a Saga chapter sharing that search and a
filter that requires both a supertype and subtype.

The 39,245-card audit admits 92 additional catalogs and preserves all
10,538 prior catalog hashes. Three modal searches advance to catalog
validation. You Happen On a Glade needs admission for a mode-local
selection. Scour for Scrap and Reap and Sow also need that search body
rendered as part of their modal abilities.

The mode program can bind the selection at its own search instruction. It
resolves the controller's library, selects by card type and applies a
separate supertype filter when needed. The private choice binds an exact
`ObjectSet` for the same reveal, zone movement and shuffle instructions.
Choosing nothing still runs the following shuffle. The engine visits only
the searched library and retains a bounded candidate set. Unordered
choices sort exact object IDs once and validate the sorted domain with a
linear pass. The recipient reconstructs the request from the verified mode
program and the authorized card identities.

[You Happen On a Glade](../compliance/cases/foundation/library-movement/modal-search-two-basic-lands.mtg)
witnesses a multi-card selection with both card type and supertype, and
[Scour for Scrap](../compliance/cases/foundation/library-movement/modal-search-then-return.mtg)
covers a declined search followed by a separate targeted mode.
[Reap and Sow](../compliance/cases/foundation/library-movement/modal-destroy-then-search.mtg)
covers search after an earlier chosen mode has already destroyed its
target. Recipient reconstruction takes the earlier mode's completed
position without reapplying the destruction. A library with only a
nonbasic land has no candidates and still shuffles.

The 39,245-card audit admits these three catalogs and preserves all
10,630 prior catalog hashes. It leaves 28,596 compiler refusals and
16 catalog errors. Mode-local subtype filters and repeated suspensions
across multiple selected modes still need bindings and recipient evidence.

A supertype or card-type selector can now qualify an independently
lowered subtype disjunction. The engine visits each candidate once in
the disjunction and charges the bounded number of comparisons. Each
literal subtype receives the resolving source's applicable land-word
changes. The chosen objects reach the existing movement and shuffle
instructions. The search opens after any separate activation payment.

[Bant Panorama](../compliance/cases/foundation/library-movement/activation-search-subtype-alternatives.mtg)
proves the disjunction and tapped arrival after payment.
[Bountiful Landscape](../compliance/cases/foundation/library-movement/activation-search-conjoined-filters.mtg)
proves both predicates are required and an empty search still shuffles.
[Perilous Forays](../compliance/cases/foundation/library-movement/activation-search-subtypes-after-sacrifice.mtg)
proves a card-type qualifier can accept a nonbasic land and uses a
separately paid creature sacrifice. A basic-land-type category stays
fixed when a text change substitutes a literal land word. The AST's
expanded category is recorded in the
[Oracle Grammar findings](oracle-grammar-cutover.md#perilous-forays-loses-the-basic-land-type-category). A second Panorama case proves
[land-word substitution](../compliance/cases/foundation/library-movement/activation-search-text-changed-subtype.mtg)
survives the source's sacrifice and the pending-choice checkpoint.

[Temur Monument](../compliance/cases/foundation/library-movement/entry-search-subtype-alternatives.mtg)
and [Flower](../compliance/cases/foundation/library-movement/spell-search-subtype-alternatives.mtg)
exercise the same binding on an entry trigger and a split spell face.
Both reveal and move the selected card to hand before shuffling.

The 39,245-card audit admits 20 additional catalogs and preserves all
10,633 prior catalog hashes. It leaves 28,576 compiler refusals and 16
catalog errors. Nine first refusals on activated searches need `Name`.
Five need a card type combined with a property comparison. Multi-choice
and common-property selection constraints still need their own bindings.

### Named library search filters

A literal `Name`, a homogeneous `AnyOf` of names and their
complement feed the same bounded object-set selector. A search can apply
it after a card-type, supertype or subtype filter and before binding an
exact selection. The verified program carries stable card-name identities.
The engine resolves each identity once per selection and compares current
card names on the authorized candidates. Either half name can match a
split card outside the stack.

[Whisper Squad](../compliance/cases/foundation/library-movement/activation-search-named-card.mtg)
selects one of two eligible copies and preserves that choice through a
checkpoint, tapped arrival and shuffle.
[Dragonstorm Forecaster](../compliance/cases/foundation/library-movement/activation-search-named-alternatives.mtg)
reveals and moves a named alternative to hand.
[Bogbrew Witch](../compliance/cases/foundation/library-movement/activation-search-named-alternatives-empty.mtg)
still shuffles when the library contains no named card.
[Boulderborn Dragon](../compliance/cases/foundation/library-movement/source-attacks-surveil.mtg)
also proves the existing surveil operation can run on a source-attack trigger.

The 39,245-card audit admits 10 additional catalogs and preserves all
10,653 prior catalog hashes. It leaves 28,566 compiler refusals and 16
catalog errors.

Tiamat needs a cast-conditioned entry trigger and a different-names
constraint across the choices. Both remain separate from the candidate
name filter. Searches across multiple zones and searches that bind
multiple independent selections also remain open.

### Mana-value library search filters

An in-program search compares each candidate's mana value with a fixed
operand or announced X. A bounded conjunction or disjunction can reuse
that value for several comparisons. Card type, supertype, subtype and name
remain independent qualifications on the selection. The region selector
accepts the permanent types, Instant and Sorcery. A split zone card's
mana value includes both halves.

[Tribute Mage](../compliance/cases/foundation/library-movement/entry-search-mana-value-equal.mtg)
checks equality through the optional decision and the private checkpoint.
[Transit Mage](../compliance/cases/foundation/library-movement/entry-search-mana-value-disjunction.mtg)
checks an alternative value. [Ranger of Eos](../compliance/cases/foundation/library-movement/entry-search-mana-value-multiple.mtg)
selects two creatures at the inclusive ceiling.
[Fierce Empath](../compliance/cases/foundation/library-movement/entry-search-mana-value-declined.mtg)
declines before the search or shuffle. [Spellseeker](../compliance/cases/foundation/library-movement/entry-search-split-mana-value.mtg)
accepts and finds no eligible card when one split half would meet the
ceiling by itself. [Citanul Flute](../compliance/cases/foundation/library-movement/activation-search-announced-mana-value.mtg)
and [Whir of Invention](../compliance/cases/foundation/library-movement/spell-search-announced-mana-value.mtg)
use the resolving activation's or spell's X.

The 39,245-card audit admits 31 additional catalogs and reproduces all
10,663 previous hashes. The optional wrapper also admits named-card
searches such as Squadron Hawk and Legion Conquistador. The audit leaves
28,535 compiler refusals and 16 catalog errors.

Cast X read by a later trigger, a paid object's mana value and arithmetic
on those values remain independent bound-expression work.

### Graveyard and exile consumers of search results

A controller-library search binds its exact selected object set before any
movement. The shared move operation can send those cards to their owner's
graveyard or to face-up exile. An ordered private answer preserves the
owner's chosen order for simultaneous graveyard arrivals. The count policy
requires as many cards as available for an unqualified fixed-count search,
and keeps stated-quality searches eligible to return an empty set.
The search action carries count and order policy as typed operands through
the same private selection and checkpoint.

[Entomb](../compliance/cases/foundation/library-movement/spell-search-required-to-graveyard.mtg)
requires a card when the library has candidates. The choice survives a
checkpoint. [Buried Alive](../compliance/cases/foundation/library-movement/spell-search-orders-graveyard-arrivals.mtg)
moves the chosen creatures together in the owner's order.
[Mana Severance](../compliance/cases/foundation/library-movement/spell-search-moves-to-exile.mtg)
exiles the selected land and shuffles the remaining cards.
[Selective Memory](../compliance/cases/foundation/library-movement/spell-search-excludes-land.mtg)
and [Unmarked Grave](../compliance/cases/foundation/library-movement/spell-search-excludes-legendary.mtg)
reuse the card-type and supertype selectors with their membership test inverted.

The 39,245-card audit admits 13 additional catalogs and reproduces all
10,694 prior hashes. The required-count policy also admits unqualified
searches to hand such as Planar Portal and Rune-Scarred Demon. The audit
leaves 28,522 compiler refusals and 16 catalog errors. Seven other cards
advance to a later ability, including Goblin Engineer, Gravebreaker Lamia
and Hoarding Dragon.

Face-down exile and effects that reference the new zone incarnation
require separate lowering.

### Independent player bindings for library searches

A spell or activation validates its announced player target and binds the
result alongside its controller. The search uses one binding for the chooser
and another for the library owner. The battlefield move uses its own
controller operand, and the shuffle uses the operand specified by the
Oracle AST. The private checkpoint retains the library owner separately
from the player permitted to choose. The recipient root verifies the
inspected candidates against the searched library without granting
knowledge of their positions.

[Bribery](../compliance/cases/foundation/library-movement/spell-search-opponents-library.mtg)
moves an opposing creature under the caster's control after a checkpoint.
[Acquire](../compliance/cases/foundation/library-movement/spell-search-opponents-library-finds-nothing.mtg)
shuffles the searched library after the chooser finds no card.
[Extract](../compliance/cases/foundation/library-movement/spell-search-target-library-exile.mtg)
uses the required count and exiles the chosen card face up.
[Fertilid](../compliance/cases/foundation/library-movement/activation-target-searches-own-library.mtg)
lets the target choose from their own library and control the land that
enters tapped.

The 39,245-card audit admits six additional catalogs and leaves 28,516
compiler refusals and 16 catalog errors. Nine previously compiled catalogs
have new hashes from making the library owner explicit on policy-bearing
search instructions. All 10,707 previously compiled cards still compile.

Qualified searches currently expose matching candidates in the choice.
A full private inspection window, multi-zone searches, and references to
the controller of a targeted object remain open.

### Computed search limits

A search can read its announced X or the cardinality of a bounded
battlefield selection. The search limit is a typed integer operand
separate from the card filter and the static work bound. A cardinality
query uses the usual type, subtype, controller, and tap-state selectors
against the current battlefield. The library action caps the result at
the verified work bound and the number of eligible cards. At zero it
binds an empty selection and continues to the following instruction.

[Diabolic Revelation](../compliance/cases/foundation/library-movement/spell-search-announced-count.mtg)
retains the announced limit through a checkpoint. A
[zero-X cast](../compliance/cases/foundation/library-movement/spell-search-announced-count-zero.mtg)
still shuffles. [Boundless Realms](../compliance/cases/foundation/library-movement/spell-search-controlled-land-count.mtg)
counts lands by controller. [Harvest Season](../compliance/cases/foundation/library-movement/spell-search-tapped-creature-count.mtg)
checks control, tap state, type and phasing together.
[Nightmare Incursion](../compliance/cases/foundation/library-movement/spell-search-controlled-subtype-count.mtg)
counts the caster's Swamps and searches a separately bound target's
library.

The 39,245-card audit admits four additional catalogs, reproduces all
10,713 prior catalog hashes, and leaves 28,512 compiler refusals and 16
catalog errors. Kyoshi Island Plaza's search on entry now lowers. Its
other Shrine entry trigger remains unsupported.

Player counts, distinct properties, and counts of retained event
receipts remain open.

### Keyword filters for simultaneous damage

A damage operation takes its amount and battlefield creature set separately.
The set can require or exclude a registered keyword with or without the
attacking qualifier. The existing selectors read current characteristics and
combat state, then the damage program proposes all qualifying damage together.
The effect can run in a spell, a chosen spell mode, an activation, or a
source-entry or source-death trigger. A separate draw instruction can follow
the damage.

[Windstorm](../compliance/cases/foundation/keyword-damage/announced-and-current-keyword.mtg)
reads the announced X after a checkpoint and tests a keyword granted in
response. [Seismic Shudder](../compliance/cases/foundation/keyword-damage/absent-keyword.mtg)
proves the complement and [Shadowstorm](../compliance/cases/foundation/keyword-damage/shadow-filter.mtg)
uses a different keyword. [Leonin Bladetrap](../compliance/cases/foundation/keyword-damage/attack-and-keyword.mtg)
requires attacking independently of the keyword test.
[Silklash Spider](../compliance/cases/foundation/keyword-damage/activation-x.mtg)
binds the activation's X. [Thunder Dragon](../compliance/cases/foundation/keyword-damage/source-entry.mtg)
and [Ryusei](../compliance/cases/foundation/keyword-damage/source-death.mtg)
exercise source entry and death. [Hurly-Burly](../compliance/cases/foundation/keyword-damage/modal-selected-filter.mtg)
runs only the announced mode. [Shake the Foundations](../compliance/cases/foundation/keyword-damage/draw-after-damage.mtg)
composes the damage with a later draw.

The 39,245-card audit admits 30 additional catalogs, reproduces all 10,717
previously admitted hashes, and leaves 28,482 compiler refusals and 16 catalog
errors. Harbinger of the Hunt, Scourge of Kher Ridges, and Torrent of Lava
advance to later ability refusals.

### Exact source exclusion and departure triggers

Damage recipients can exclude the source by exact object reference. The
existing set selector reads that reference from the invocation and applies
it separately from a positive or negative keyword test. The comparison
distinguishes a second permanent of the same name and a new incarnation
made from the same card after it changes zones.

[Fire Ants](../compliance/cases/foundation/keyword-damage/exact-source-exclusion.mtg)
proves that only the activating copy is excluded.
[Gift of Immortality](../compliance/cases/foundation/keyword-damage/reentered-source.mtg)
returns the activating card before its original ability resolves. The new
permanent is eligible for damage. [Scourge of Kher Ridges](../compliance/cases/foundation/keyword-damage/required-keyword-and-source.mtg)
combines source exclusion with a required keyword.
[Conductor of Cacophony](../compliance/cases/foundation/keyword-damage/separate-player-recipients.mtg)
excludes the source from its creature set and still damages each player.

Entry and departure can point to the same damage instruction without
changing the recipient program. Each arm of the event disjunction becomes
a typed trigger direction associated with the same printed ability.
[Subterranean Shambler](../compliance/cases/foundation/keyword-damage/entry-and-nondeath-departure.mtg)
exercises entry and a departure to hand.

The 39,245-card audit admits five additional catalogs and reproduces all
10,747 previously admitted hashes. The five cards are Conductor of Cacophony,
Fire Ants, Harbinger of the Hunt, Scourge of Kher Ridges, and Subterranean
Shambler.

Open combinations include a union with planeswalkers in Magmaquake, a
control-qualified set followed by tapping in Thundermaw Hellkite, and
multiple keyword constraints in Path of Mettle. Printed examples with and
without a keyword are candidates for a shared damage-selection compliance
template once the follow-up card packets add their instances.

### Disjoint source event alternatives

Lower each arm of a source event alternative through the ordinary event
and body lowering. Battlefield entry, attack, death and unrestricted
battlefield departure can share a printed ability ordinal. Each arm
must compile to exactly one trigger for that source and event. An
unrestricted departure overlaps death, so those two arms require
deduplication beyond the disjoint case. A shared finite trigger limit
also needs its own accounting.

[Wary Thespian](../compliance/cases/foundation/source-trigger-alternatives/entry-and-death-surveil.mtg)
and [Stitcher's Supplier](../compliance/cases/foundation/source-trigger-alternatives/entry-and-death-mill.mtg)
run private library choices and fixed milling on entry and death.
[Brandywine Farmer](../compliance/cases/foundation/source-trigger-alternatives/entry-and-leave-food.mtg)
and [Aven Riftwatcher](../compliance/cases/foundation/source-trigger-alternatives/entry-and-leave-life.mtg)
run their token creation and life gain on entry and a return to hand.
[Ichor Wellspring](../compliance/cases/foundation/source-trigger-alternatives/artifact-entry-and-death-draw.mtg)
proves fixed draws for a noncreature source.
[Keldon Marauders](../compliance/cases/foundation/source-trigger-alternatives/entry-and-leave-target.mtg)
binds a fresh target on each trigger.
[Syr Vondam, the Lucent](../compliance/cases/foundation/source-trigger-alternatives/entry-and-attack-pump.mtg)
uses the same recipient filter for entry and attack.
[Ransom Note](../compliance/cases/foundation/source-trigger-alternatives/entry-surveil-then-cloak-mode.mtg)
also exercises a standalone source-entry surveil and the modal library-top
cloak renderer.

The 39,245-card audit admits 41 additional catalogs, reproduces all 10,752
previously admitted hashes, and leaves 28,436 compiler refusals and 16 catalog
errors. Eleven cards advance to a later ability refusal.

### Public permanent choices and simultaneous movement

An ability can separately lower a fixed-count battlefield choice and a
move that reads its result. The choice evaluates current characteristics
and control, requires as many objects as possible up to the printed count,
and retains exact object references in its public continuation. The move
uses the same simultaneous zone-change builder as a library choice. It
resolves the hand of each selected object's owner.

[Kor Skyfisher](../compliance/cases/foundation/public-object-selection/entry-returns-chosen-to-owner.mtg)
returns a permanent controlled by the chooser to another player's hand.
[Dust Elemental](../compliance/cases/foundation/public-object-selection/entry-uses-available-creatures.mtg)
returns the two eligible creatures when three are required and
[returns three of four](../compliance/cases/foundation/public-object-selection/entry-returns-three.mtg)
when all four are eligible. [Ancestral Statue](../compliance/cases/foundation/public-object-selection/entry-excludes-land.mtg)
excludes lands and [Ambush Krotiq](../compliance/cases/foundation/public-object-selection/entry-excludes-source.mtg)
excludes the exact source. [Cavern Harpy](../compliance/cases/foundation/public-object-selection/entry-selects-either-color.mtg)
tests alternatives in one effective-color read per candidate.
[Eiganjo Free-Riders](../compliance/cases/foundation/public-object-selection/upkeep-selects-colored-creature.mtg)
uses the same choice on its controller's upkeep.
[Havengul Skaab](../compliance/cases/foundation/public-object-selection/attack-excludes-source.mtg)
returns another creature upon attacking.

The 39,245-card audit admits 34 additional catalogs, reproduces all 10,793
previously admitted hashes, and leaves 28,402 compiler refusals and 16 catalog
errors. Nine cards advance to a later ability refusal.

### Optional public choices and tap state

The public choice can use the fixed upper bound of `Count::UpTo` with a
minimum of zero. A controller's `Instruction::Optional` wrapping one
required object choice and its sole consumer can use the same zero-or-one
prompt. The empty selection has no effect in that composition. A declined
optional batch requiring several objects needs a separate acceptance choice.

`Operation::SetTapped` can consume a bound object set. The choice first
applies the AST filters, then offers only permanents that can change to
the requested tap state. A replacement such as a stun counter still
applies when the operation resolves. The engine's existing
`SetObjectTapped` action accepts a bounded set and plans the selected
state changes together.

[Cloud of Faeries](../compliance/cases/foundation/bounded-public-choices/choose-across-controllers.mtg)
chooses across controllers, preserves the choice through a checkpoint
and consumes a stun counter on one selected land. It can also
[choose fewer](../compliance/cases/foundation/bounded-public-choices/untap-one-of-three.mtg)
or [resolve without a prompt](../compliance/cases/foundation/bounded-public-choices/untap-no-eligible-lands.mtg)
when no land is tapped.
[Peregrine Drake](../compliance/cases/foundation/bounded-public-choices/untap-none.mtg)
can choose zero. [Aviary Mechanic](../compliance/cases/foundation/bounded-public-choices/decline-a-return.mtg)
declines the optional return after a checkpoint.
[Tazeem Raptor](../compliance/cases/foundation/bounded-public-choices/return-a-land.mtg)
can return a land to a different owner.

The 39,245-card audit admits 10 additional catalogs and reproduces all
10,827 previous hashes. It leaves 28,392 compiler refusals and 16
catalog errors.

### Countering before a public choice

A spell's ordinary targeted `Counter` can precede a public object choice.
The target is validated at resolution and the counter is committed before
the choice is offered. If the targeted spell is legal but uncounterable,
resolution continues to the choice. If the only target is illegal, neither
instruction resolves. Recipient restoration charges the committed prefix
and rederives the current battlefield choices from the typed suffix.

The Rewind case restores the pending choice after the countered spell
has left the stack, then untaps lands across controllers.
[Rewind compliance case](../compliance/cases/foundation/bounded-public-choices/counter-then-untap.mtg)

The Unwind cases exercise a legal uncounterable spell and an illegal target.
[Uncounterable spell](../compliance/cases/foundation/bounded-public-choices/uncounterable-then-untap.mtg)
[Illegal target](../compliance/cases/foundation/bounded-public-choices/illegal-target-skips-untap.mtg)

The pinned audit admits both cards with all 10,837 earlier catalog hashes
reproduced. It leaves 28,390 compiler refusals and 16 catalog errors.

### Public choices after movement and activation

An ordinary targeted return to hand can commit before a public battlefield
choice. The continuation rebuild recovers the owner and destination from the
departed target's public battlefield snapshot, then evaluates the choice
against current objects. The returned card can be in a hidden hand.

Snap returns Dryad Arbor before offering the remaining tapped lands. The
paired case resumes that choice from a checkpoint. A second case removes the
sole target before resolution and proves that the land choice is skipped.
[Snap after return](../compliance/cases/foundation/bounded-public-choices/return-target-then-untap.mtg)
[Snap with an illegal target](../compliance/cases/foundation/bounded-public-choices/removed-target-skips-untap.mtg)

Living Twister uses the same mandatory public selection from an activated
ability. The tap-state filter works alongside type and controller filters.
An empty eligible set resolves without a prompt.
[Eligible tapped land](../compliance/cases/foundation/bounded-public-choices/activation-returns-tapped-land.mtg)
[Empty selection domain](../compliance/cases/foundation/bounded-public-choices/activation-without-tapped-land.mtg)

The pinned audit admits both cards and reproduces all 10,839 earlier hashes.
It leaves 28,388 compiler refusals and 16 catalog errors.

### Public choices for observed players

Bind the chooser from the trigger occurrence. The active player at upkeep,
spell caster, defender of the source attacker and battlefield-entry actor
all supply the same typed player operand to the choice. A `ControlledBy`
filter can read that operand independently of the operation that consumes
the selected objects. Battlefield entry evaluates permanent characteristics
against the entering incarnation, including the nontoken constraint.

Sunken Hope, Mana Breach, Bane of Bala Ged and Overburden exercise those
bindings in printed-card cases. The planeswalker attack takes its defender
from the actual attacked object. Overburden also exercises the token
exclusion. [Upkeep player](../compliance/cases/foundation/bounded-public-choices/upkeep-player-chooses.mtg)
[Spell caster](../compliance/cases/foundation/bounded-public-choices/caster-chooses-land.mtg)
[Defending player](../compliance/cases/foundation/bounded-public-choices/defending-player-chooses.mtg)
[Battlefield-entry actor](../compliance/cases/foundation/bounded-public-choices/entry-actor-chooses-land.mtg)
[Token exclusion](../compliance/cases/foundation/bounded-public-choices/token-entry-skips-choice.mtg)

The pinned 39,245-card audit admits all four cards and reproduces the
10,841 earlier catalog hashes. It leaves 28,384 compiler refusals and
16 catalog errors.

The two remaining refused witnesses for `PlayerEvent::PutsOntoBattlefield`
exercise different consumers. Nature's Wrath uses a color-or-subtype
entry filter and a required sacrifice by the observed player. Arboria
queries the bound player's nontoken entries on their previous turn.

### Private library inspection and remainder placement

Lower a fixed library prefix, a choice from its observed incarnations, and
the selected card's move to hand through separate operands. An explicit
reveal governs who learns the chosen identity. The remainder subtracts the
selected move's before-incarnation and supplies a separate library-bottom
or graveyard placement. When at least two remaining cards need ordering,
the hand move commits before the ordering prompt.

The printed-card cases cover mandatory selection, hidden library order,
a short and empty library, graveyard order, and a colorless filter.
[Anticipate](../compliance/cases/foundation/library-movement/inspection-hand-then-bottom.mtg)
[Mandatory choice](../compliance/cases/foundation/library-movement/inspection-required-cannot-decline.mtg)
[Sea Gate Oracle](../compliance/cases/foundation/library-movement/inspection-entry-short-library.mtg)
[Organ Hoarder](../compliance/cases/foundation/library-movement/inspection-hand-then-graveyard.mtg)
[Strategic Planning](../compliance/cases/foundation/library-movement/inspection-graveyard-empty.mtg)
[Ancient Stirrings](../compliance/cases/foundation/library-movement/inspection-colorless-filter.mtg)

The pinned audit admits 26 additional cards and reproduces the 10,845
earlier catalog hashes. It leaves 28,358 compiler refusals and 16 catalog
errors.

### Inspected library choices in announced modes

The selected mode owns its typed resolution choice and program. The
standalone and modal paths use the same private inspection and placement
continuation. A recipient root uses the announced ordinal to reconstruct
the choice, including after the selected card moves into hand.

Maestros Charm proves inspection with a graveyard remainder and both
sibling effects. Supreme Will proves bottom placement from its second mode.
The life and damage modes leave the library in place. The current admission
requires exactly one selected mode for an inspected choice. Programs that
select multiple modes still need a continuation between modes.
[Inspection mode](../compliance/cases/foundation/library-movement/modal-inspection-selected.mtg)
[Life mode](../compliance/cases/foundation/library-movement/modal-inspection-sibling-drain.mtg)
[Damage mode](../compliance/cases/foundation/library-movement/modal-inspection-sibling-target.mtg)
[Second-mode inspection](../compliance/cases/foundation/library-movement/modal-inspection-second-mode.mtg)

The pinned catalog audit also admits Confounding Riddle through this
binding. It reproduces the 10,871 previous hashes and records 10,874
compiled cards, 28,355 compiler refusals, and 16 catalog errors.

### Independent private inspection

Lower `LookAt` from its viewer and object-set operands. A fixed top-library
prefix supplies its owner and count to the existing inspection action.
An announced player's hand uses the same viewer and subject binding with
the hand inspection action. An entry trigger validates its target before
the observation. A delayed draw then registers its own program, using
the same inspection lowering as a standalone activation.

Rootwater Mystic, Merfolk Observer, Wanderguard Sentry and Mishra's Bauble
cover an activation, two entry triggers, and a delayed upkeep draw. The
portable cases check zone state and checkpoints. A companion check reads
the same fixtures and verifies exactly which card identities were granted
to the resolving controller.
[Activation](../compliance/cases/foundation/library-movement/private-inspection-activated.mtg)
[Library entry trigger](../compliance/cases/foundation/library-movement/private-inspection-entry-library.mtg)
[Hand entry trigger](../compliance/cases/foundation/library-movement/private-inspection-entry-hand.mtg)
[Delayed draw](../compliance/cases/foundation/library-movement/private-inspection-delayed-draw.mtg)

The pinned audit admits eleven printed cards and reproduces all 10,874
previous hashes. It leaves 28,344 compiler refusals and 16 catalog errors.
Five Deceivers advance to their second ability, which reveals a land and
conditionally modifies the source. Passing observed results into arbitrary
later instructions remains open.

### Inspection of an announced face-down creature

Bind the singleton target separately from the viewer. `InspectObject`
checks the announced target through the ordinary resolution guard and grants
knowledge of that incarnation. It uses the same private knowledge event and
reducer as the library observation. A recipient root reconstructs the grant
from its known face-down battlefield row. Opaque rows keep their
opaque representation.

The compiler uses one inspection effect with a typed subject. The
runtime keeps three actions with distinct operands. Hand inspection
can sample a card, library inspection carries a position bound, and
object inspection reads a validated target. The architecture registry
records those three signatures under the shared inspection family.

Smoke Teller proves an inspection across a checkpoint with a second
face-down creature and a third seat. Aven Soulgazer's target turns face
up before the inspection resolves. The same two printed fixtures also
verify disclosure scope and the absence of a look on the invalidated target.
[Private inspection](../compliance/cases/foundation/02-casting/inspect-face-down-creature.mtg)
[Invalidated target](../compliance/cases/foundation/02-casting/inspect-face-up-before-resolution.mtg)

Both cards compile in the pinned audit, which reproduces all 10,885 prior
catalog hashes and leaves 28,342 compiler refusals and 16 catalog errors.

### Binding a top-library observation

A top-prefix selector produces an ordered object set. The inspection grants
knowledge of those incarnations to the viewer, then the existing library
decision binds its choice from that same set. The ordinary simultaneous
zone move consumes the selected set, including an empty selection when the
player declines. Reconstruction checks the top prefix and the existing
private grant before restoring the pending choice.

Eye Spy, Draugr Thought-Thief, and Lurking Informant cover the spell, entry
trigger, and activated forms. Puresight Merrow also binds its controller's
library and exiles the observed card. The fixtures cover accepting,
declining, and resolving on an empty library. The populated library cases
restore a checkpoint before answering the choice.
[Spell](../compliance/cases/foundation/library-movement/observed-card-spell-moves-top.mtg)
[Entry trigger](../compliance/cases/foundation/library-movement/observed-card-entry-moves-top.mtg)
[Decline](../compliance/cases/foundation/library-movement/observed-card-activation-declines.mtg)
[Empty library](../compliance/cases/foundation/library-movement/observed-card-spell-empty-library.mtg)
[Own-library exile](../compliance/cases/foundation/library-movement/observed-card-activation-exiles-top.mtg)

The pinned audit admits four printed cards, preserves the 10,887 previous
catalog hashes, and leaves 28,338 compiler refusals and 16 catalog errors.

### Filtering an observation after a zone move

A required choice can take several cards from the retained observation.
The first move consumes that choice. The next instruction filters the
original observation by current library membership and keeps input order.
A completed zone change retires its before-incarnation, so that filter
already excludes the actual transitions referenced by Oracle's difference.

Browse uses the filtered set for face-up exile. Drawn from Dreams uses it
for random placement at the library bottom. The placement records bounded
entropy for the exact remaining set, retains the other cards' relative
order, and revokes the randomized positions. Before answering a choice,
the recipient root binds granted positions even when another copy of a
candidate's card definition lies outside the observation. A short library
can satisfy the choice with every available card and leave an empty
remainder.
[Exile](../compliance/cases/foundation/library-movement/observed-window-exile-remainder.mtg)
[Random placement](../compliance/cases/foundation/library-movement/observed-window-random-bottom.mtg)
[Short library](../compliance/cases/foundation/library-movement/observed-window-random-short-library.mtg)

Browse and Drawn from Dreams newly compile in the pinned audit. Shimmer of
Possibility and Interdisciplinary Mascot switch to the shared placement.
The audit leaves 28,336 compiler refusals and 16 catalog errors.

### Ordering the surviving observation

The hand move commits before a second library selection orders the live
observed remainder. Library-edge placement and simultaneous graveyard
movement consume the resulting permutation through their ordinary
operations. Zero or one remaining card needs no ordering decision.

The resolving stack occurrence owns the exact observation grants. A
recipient root uses its granted positions to restore the pending order
and resumes at the ordering instruction. This preserves the observed
identities when there is another copy outside the inspected window.

Stock Up and Scattered Thoughts exercise the two destinations with
checkpoints on both sides of the hand move.
[Library bottom](../compliance/cases/foundation/library-movement/observed-window-chosen-bottom.mtg)
[Graveyard](../compliance/cases/foundation/library-movement/observed-window-split-moves.mtg)
[Library top](../compliance/cases/foundation/05-effects/library-choice-moves-before-order.mtg)

The pinned audit admits five cards and moves Diabolic Vision to the shared
ordering program. It records 10,898 compiled cards, 28,331 compiler
refusals, and 16 catalog errors. The architecture census currently counts
only Diabolic Vision among the verified consumers of the shared selection
and placement operations. The baseline records those existing operations
while the newly compiled cards await set verification.

### Filtering candidates within a library observation

A typed filter takes the retained observation as its operand. Card-type
alternatives use a type mask, and a conjunction of excluded types applies
the complement of that mask. A fixed maximum mana value can further narrow
the resulting set. The choice consumes only the eligible cards. Reveal
and movement read its answer, and the remainder still uses the original
observed set.

Collected Company proves mana value filtering, battlefield movement and
chosen remainder order. Reality Heist proves an optional bounded choice
with public reveal and random placement. Wandering Mind covers a source
entry trigger and the excluded-type mask. Cartographer's Survey covers
the same filter and movement with a tapped arrival.

[Filtered battlefield choice](../compliance/cases/foundation/library-movement/observed-filter-mana-value.mtg)
[Optional reveal](../compliance/cases/foundation/library-movement/observed-filter-optional-reveal.mtg)
[Excluded types](../compliance/cases/foundation/library-movement/observed-filter-excluded-types.mtg)
[Tapped arrivals](../compliance/cases/foundation/library-movement/observed-filter-tapped-lands.mtg)

The pinned audit admits twelve additional cards and preserves the 10,898
previously admitted catalogs. It records 10,910 compiled cards, 28,319
compiler refusals, and 16 catalog errors.

### Checking permission to enter before choosing

Lower an explicit battlefield `CanMoveTo` constraint as a selector before
the object-group choice. The selector and the move planner consult the
same destination rules. The selector checks permission without planning
entry, applying replacements, or committing any effect.

Worms of the Earth leaves Cartographer's Survey with no eligible choice.
In Collected Company, it excludes Dryad Arbor even though Dryad Arbor passes
the creature and mana-value filters. A checkpoint before choosing preserves
the eligible set on an independent recipient root. The prohibited card
remains in the original observation for the separate ordering step.

[All candidates prohibited](../compliance/cases/foundation/library-movement/observed-entry-all-prohibited.mtg)
[Mixed eligibility and remainder order](../compliance/cases/foundation/library-movement/observed-entry-mixed-eligibility.mtg)

### Any-number choices and power filters

A fixed observation bounds `AnyNumber`. The filtered candidate set
determines how many cards can actually be taken. An empty answer proceeds to
remainder placement. Reveal and move still read only the chosen incarnations.

A power comparison consumes the retained candidates through its own selector.
The selector checks the existing set bound, visits each candidate once, reads
current power and keeps the matching cards in order. The only new runtime
allocation is the filtered set. Existing type filtering and battlefield entry
eligibility can narrow the same set independently.

[Lead the Stampede](../compliance/cases/foundation/library-movement/observed-any-number-chosen.mtg)
takes multiple cards while leaving an eligible card in the remainder.
[Forging the Anchor](../compliance/cases/foundation/library-movement/observed-any-number-declined.mtg)
takes an empty subset from a short library.
[Militia Bugler](../compliance/cases/foundation/library-movement/observed-filter-maximum-power.mtg)
and [Mayael the Anima](../compliance/cases/foundation/library-movement/observed-filter-minimum-power.mtg)
exercise the inclusive power ceiling and floor. The negative controls reject a
card on the wrong side of each limit and an exact copy outside the observation
after rebuilding the choice on a recipient root.

[You Meet in a Tavern](../compliance/cases/foundation/library-movement/modal-inspection-any-number.mtg)
renders its inspection body through the same decoder as a standalone effect.
It checks the inspection choice in the first mode and the independent team
modifier in the second mode.

The pinned 39,245-card audit admits seven additional catalogs without changing
an existing catalog. It records 10,917 compiled cards, 28,312 compiler
refusals and 16 catalog errors. Squad Rallier and Water Tribe Rallier share the
power comparison with the printed foundation witnesses.

### Alternatives over an observed set

The preceding audit identified 15 first refusals whose inspection choices
use mixed alternatives. Each branch filters the same original observation.
A conjunction inside a branch passes the result of one selector to the
next. The ordered union walks the bounded observation once and advances a
cursor in each branch that matches. A card that matches several branches
appears once. The verifier limits the number of branches and prices their
candidate comparisons. The evaluator rejects any branch result that is
not an ordered subset of the observation.

[Commune with Dinosaurs](../compliance/cases/foundation/library-movement/observed-alternative-type-subtype.mtg)
keeps its unchosen cards for the independent order decision.
[Board the Weatherlight](../compliance/cases/foundation/library-movement/observed-alternative-historic.mtg)
accepts a Saga in a window with an artifact that is also legendary.
[Frontier Seeker](../compliance/cases/foundation/library-movement/observed-alternative-conjunction.mtg)
accepts a Mount creature and a nonbasic Plains on separate triggers.
The negative controls reject a creature without Mount and a land without
Plains after reconstructing the choice.

The pinned audit admits seven additional catalogs. It records 10,924 compiled
cards, 28,305 compiler refusals and 16 catalog errors. Tazri, Beacon of Unity
also picks up the independent subtype selector. Tezzeret's Gatebreaker
advances from its entry ability to its later activated ability.

### Properties of observed library cards

A bounded card-property selector reads the layout or mana cost of each
observed object. The layout identifies modal cards, transforming cards and
the two physical components of a meld pair. The mana-cost query checks for
the X symbol independently of mana value and includes both halves of a
split card in the library. The selector preserves the order of the observed
members and composes with the existing land filter.

[Overgrown Pest](../compliance/cases/foundation/library-movement/observed-double-faced-card.mtg)
accepts all three kinds of double-faced card. Its rejection control offers
a split card from the same observation.
[Paradox Surveyor](../compliance/cases/foundation/library-movement/observed-mana-cost-contains-x.mtg)
checks an ordinary X cost and a split cost. Its rejection control offers a
zero-cost card with no X. Its published choice has no movement constraint,
so the optional choice binds the cards before the independent move to hand.

The pinned audit admits both cards. It records 10,926 compiled cards, 28,303
compiler refusals and 16 catalog errors. Invasion of Pyrulea still needs
the scry, reveal and conditional draw sequence.

### Card properties on observed casts

Cast triggers reuse the card-property query against the observed stack
spell. The chosen value of X can be zero. The filter and controller scope
are independent of the resolution. Temporary source unblockability shares
its lowering and runtime contribution with activated abilities.

[Matterbending Mage](../compliance/cases/foundation/03-combat/cast-with-x-unblockable.mtg)
uses Walking Ballista with X equal to zero. The
[controls](../compliance/cases/foundation/03-combat/cast-with-x-blocking-controls.mtg)
use Ornithopter and an opponent's Stroke of Genius. The recipient checks
include the original spell and pending trigger, then the active contribution
between trigger and spell resolution.

The pinned audit admits Matterbending Mage and records 10,927 compiled
cards, 28,302 compiler refusals and 16 catalog errors.

### Ordinals within qualifying casts

The tally increments only for a completed casting request, using the
characteristics of the exact public stack object. The
[face-down concession case](../compliance/cases/foundation/02-casting/face-down-announcement-concession.mtg)
checks the tally when an unfinished announcement is disclosed. The trigger
reads the prior qualified count and tests the current spell separately. The count resets
with turn usage and remains available after the spell leaves the stack or
before any permanent with a matching trigger enters. Native state and the
recipient root retain only the public counts.

[Esper Sentinel](../compliance/cases/foundation/06-stack/qualified-cast-ordinal.mtg)
uses the opponent's first noncreature cast after both a creature spell and
another player's noncreature spell. It uses its power as the caster's
optional generic payment. The payment retains the caster after Counterspell
removes the observed spell.
[A second case](../compliance/cases/foundation/06-stack/qualified-cast-before-source.mtg)
casts the first qualifying spell before Sentinel enters and restores the
position between the two casts. A turn-wide ordinal across all players'
spells remains open. Psemilla, Meletian Poet lowers the first
enchantment-cast trigger and still needs the later combat ability.

The pinned audit admits Esper Sentinel and records 10,928 compiled cards,
28,301 compiler refusals and 16 catalog errors. It reproduces all 10,927
prior successful catalog hashes.

### Per-ability cast trigger limits

The compiler applies a once-per-turn limit after lowering the event and its
body. Catalog linking retains the event predicate and the limit separately.
The cast observer consumes the allowance after matching the public spell and
before queuing the trigger. It uses the same turn-limited ability-instance
record as untap observers. The record belongs to the instance that triggered
and expires with turn usage. Recipient replay and payment-query roots bind
the same record. Intrinsic abilities retain their source incarnation, and
attachment grants retain their individual attachment timestamp.

[Whispering Wizard after entry](../compliance/cases/foundation/06-stack/cast-trigger-limit-after-entry.mtg)
distinguishes the limit from the turn's first qualifying spell. A spell cast
before the Wizard enters does not consume it.
[The next-turn case](../compliance/cases/foundation/06-stack/cast-trigger-limit-resets.mtg)
checks that the allowance also applies to the controller's spells during an
opponent's turn and resets between turns.
[Jin-Gitaxias](../compliance/cases/foundation/06-stack/cast-trigger-limits-independent.mtg)
uses the same limit for two separately observed cast abilities on the same
permanent. The copy can bind an artifact creature spell with a recorded X.
The counter action binds the opponent's cast spell directly, without an
announced target. A [countered original](../compliance/cases/foundation/06-stack/counter-observed-spell-departed.mtg)
uses the allowance even when it leaves the stack before the triggered ability
resolves. [Presence of the Master](../compliance/cases/foundation/06-stack/counter-observed-spell-unlimited.mtg)
demonstrates the same counter action independently of that limit.

The pinned audit admits Whispering Wizard, Jin-Gitaxias, Progress Tyrant
and Presence of the Master. Chandra, Hope's Beacon advances to her first
loyalty ability. The audit reports 10,934 compiled cards, 28,295 compiler
refusals and 16 catalog errors, with all 10,931 prior catalog hashes preserved.

### Per-ability battlefield-entry trigger limits

Controlled entries lower the controller and source exclusion separately
from the card type, subtype or numeric predicate. Power and mana value use
the existing numeric permanent query on the incoming battlefield
incarnation. The controller draw shares the fixed draw action used by
cast observers. The optional limit uses the same per-instance allowance
as casts and consumes it after matching the incoming object.

[Welcoming Vampire](../compliance/cases/foundation/06-stack/entry-trigger-same-batch.mtg)
draws only once for two Soldiers that enter in the same token batch and
suppresses later entries after restoration. The [power near miss](../compliance/cases/foundation/06-stack/entry-trigger-power-near-miss.mtg)
checks exact source exclusion and a creature above the power limit.
[Tocasia’s Welcome](../compliance/cases/foundation/06-stack/entry-trigger-mana-value.mtg)
draws for a creature with qualifying mana value and power above two. Its
[near misses](../compliance/cases/foundation/06-stack/entry-trigger-mana-value-near-miss.mtg)
check an expensive entry and entries under the opponent’s control.
[Mary Jane Watson](../compliance/cases/foundation/06-stack/entry-trigger-subtype.mtg)
uses the same observer and allowance with a subtype predicate.

The pinned audit admits nine cards and preserves all 10,934 previously
successful catalog hashes. The resulting totals are 10,943 compiled
cards, 28,286 compiler refusals and 16 catalog errors. Mechan Assembler
reuses the limit with its existing token body. Elvish Warmaster and
Enduring Innocence advance to later abilities.

### Per-ability battlefield-death trigger limits

Battlefield-to-graveyard observations use the source’s abilities and
controller from immediately before the move. Keep each eligible intrinsic
or granted instance and its unspent allowance while staging the batch.
Consume the allowance when the first matching death is observed. Mark
surviving instances with the same turn record as cast and entry observers.
A retired instance retains its last-known source for the pending trigger.
The observation carries the ordinary zone-change capture through
recipient export and restoration.

[Morbid Opportunist](../compliance/cases/foundation/06-stack/death-trigger-simultaneous-sources.mtg)
proves independent draws under both last controllers when both sources
die with the same creature. [A spent instance](../compliance/cases/foundation/06-stack/death-trigger-spent-source.mtg)
cannot draw later in the same turn, even as it dies. [Source exclusion](../compliance/cases/foundation/06-stack/death-trigger-source-excluded.mtg)
compares exact incarnations. [Sengir Connoisseur](../compliance/cases/foundation/06-stack/death-trigger-counters.mtg)
composes the observation and limit with fixed source counter placement.
[Homicide Investigator](../compliance/cases/foundation/06-stack/death-trigger-nontoken.mtg)
uses the same observer with a nontoken filter, the source-controller scope
and the existing Investigate action.

The pinned audit admits four cards, including Homicide Investigator,
and preserves all 10,943 previously successful catalog hashes. It
records 10,947 compiled cards, 28,282 compiler refusals and 16 catalog
errors. Ulvenwald Mysteries and Merchant of Truth advance to later
abilities.

Thopter Shop needs a conjunction of card types in the death filter.
Other destinations, intervening conditions and counts above one remain
open.

### End-of-combat sacrifice and Decayed

A source attack or block can schedule a sacrifice with the same
captured-object program. Capture the source incarnation during initial
resolution. At the end-of-combat boundary, the linked ability sacrifices
that object if it is still controlled by the delayed ability’s controller.
The schedule remains independent of the abilities the source currently
has. This path requires no continuous-effect duration.

Decayed expands to the usual blocking prohibition and the same attack
observer. The token compiler places both on the defined token. The
rules-text renderer groups the two abilities as one keyword. [Falcon
Abomination](../compliance/cases/foundation/03-combat/decayed-sacrifice.mtg)
proves the attack and separate sacrifice. [Utter Insignificance](../compliance/cases/foundation/03-combat/decayed-loses-abilities.mtg)
removes its abilities after the schedule is armed. [Ghoulish Procession](../compliance/cases/foundation/03-combat/decayed-cannot-block.mtg)
produces the same blocking restriction from the nontoken death observer.
[Mardu Blazebringer](../compliance/cases/foundation/03-combat/end-of-combat-sacrifice-blocker.mtg)
uses the same schedule through an explicit block trigger.

The pinned audit admits eight cards and preserves all 10,947 previous
catalog hashes. It records 10,955 compiled cards, 28,274 compiler
refusals and 16 catalog errors. In addition to the printed witnesses,
Crumbling Colossus, Fog Elemental, Hobbling Zombie, Runaway Carriage and
Stoic Ephemera use the same lowering.

Decayed grants, Decayed counters and Decayed keyword predicates remain
open. Rot-Curse Rakshasa still needs Renew and Jadar still needs the
keyword predicate in its intervening condition.

### Turn boundaries and fixed player effects

Lower a turn boundary and its player scope before walking the resolution
instructions. The same boundary binding supplies the existing token and
draw/loss lowerers. Draw, life gain, life loss and unrestricted fixed mana
choose their own player operands. A trigger can use the observed active
player, its retained controller, or a set of players relative to that
controller. A controller gain on an opponent’s upkeep keeps these roles
distinct through a recipient checkpoint.

First-main-phase triggers observe the precombat main phase. Their
resolution uses the ordinary stack and core resource action.
[Font of Mythos](../compliance/cases/foundation/07-turn/turn-effect-active-player-draw.mtg)
proves a bounded draw for the active opponent.
[Celestial Force](../compliance/cases/foundation/07-turn/turn-effect-upkeep-controller-life.mtg)
proves gain for the controller on that opponent’s upkeep.
[Magus of the Vineyard and Hulking Raptor](../compliance/cases/foundation/07-turn/turn-effect-first-main-mana.mtg)
exercise unrestricted and controller-only phase riders.
[Four Knocks](../compliance/cases/foundation/07-turn/turn-effect-first-main-draw.mtg)
draws in the first main phase and reaches the next main phase with an empty
stack. [Dogged Pursuit](../compliance/cases/foundation/07-turn/turn-effect-end-step-drain.mtg)
uses the existing bounded opponent loss followed by a separately lowered
controller gain.

The pinned audit adds 17 compiled cards and preserves all 10,955 prior
catalog hashes. It records 10,972 compiled cards, 28,257 lowering
refusals and 16 catalog errors. Twelve other cards reach a later refusal.

Broader event-player selectors and drawing for player sets still need
lowering in this trigger path. Precise second-main-phase observation
needs the main-phase ordinal when extra phases can occur.

### Mana measured by counters on the source

Lower the fixed mana kind and source-counter measure independently.
Both a direct amount and repetition of one fixed symbol can supply that
measure. Activations use their explicit source operand. A resolving
trigger queries its current or last-known source through the existing
typed query. Issue one resource addition with the measured quantity.
The active player and ability controller remain independent of the
quantity.

[Black Market](../compliance/cases/foundation/07-turn/turn-mana-current-source-counters.mtg)
counts a charge counter added while the mana trigger is on the stack.
[Gardenize](../compliance/cases/foundation/07-turn/turn-mana-departed-source-counters.mtg)
uses its last-known charge counters after a response destroys it. This
matches the [Reality Fracture release notes](https://magic.wizards.com/en/news/feature/reality-fracture-release-notes).
[The zero-count case](../compliance/cases/foundation/07-turn/turn-mana-zero-source-counters.mtg)
leaves the mana pool empty when Gardenize has only unrelated counters.

The pinned audit now compiles Black Market and Gardenize and preserves
all 10,972 previous catalog hashes. It records 10,974 compiled cards,
28,255 refusals, and 16 catalog errors. Altar of Shadows reaches its
activated destruction and counter placement. Counting all counter
kinds, measuring filtered battlefield sets and binding choices of
mana color remain open for these turn triggers.

### Ordered activated object effects

An ordinary fixed-cost activation with one announced battlefield target can
compose targeted destruction and fixed counter placement on its source.
Each instruction uses its own operands and the existing single-effect
lowering. The compiler checks the target once and binds the source
independently. The resolution cursor commits the effects in order.

[Altar of Shadows](../compliance/cases/foundation/ordered-object-effects/altar-of-shadows-destroys-target.mtg)
destroys a creature and gains a charge counter. It still gains the counter
when the [target is indestructible](../compliance/cases/foundation/ordered-object-effects/altar-of-shadows-indestructible-target.mtg).
If the [only target becomes illegal](../compliance/cases/foundation/ordered-object-effects/altar-of-shadows-illegal-target.mtg),
resolution skips both effects. If [the source leaves](../compliance/cases/foundation/ordered-object-effects/altar-of-shadows-departed-source.mtg),
the activation still destroys a legal target after checkpoint replay.
All card inputs have paper printings in the pinned snapshot.

The audit newly compiles Altar of Shadows and preserves all 10,974 prior
catalog hashes. It records 10,975 compiled cards, 28,254 refusals and 16
catalog errors.

### Ordered source tap state and attack effects

An activation or source attack trigger can place counters and change the
source's tap state through independent leaves. A targeted attack can also
bind destruction to the chosen defending player's creature. Saddle
observation, defender capture and activation payment use their existing
typed owners. A defender capture remains available after checkpoint
reconstruction.

The [Axgard Braggart case](../compliance/cases/foundation/05-effects/boast-untap-counter.mtg)
covers the migrated activation.
[Brightfield Mustang](../compliance/cases/foundation/ordered-object-effects/brightfield-mustang-attack.mtg)
untaps and receives a counter after a saddled attack. The
[stun case](../compliance/cases/foundation/ordered-object-effects/brightfield-mustang-stun.mtg)
also receives the counter after the untap is replaced. The
[Grimgrin case](../compliance/cases/foundation/ordered-object-effects/grimgrin-activation-and-attack.mtg)
covers sacrifice payment, the source effects and the attack's separate
defender-bound target.

The pinned audit newly admits Brightfield Mustang and Grimgrin, Corpse-Born.
Axgard Braggart's catalog hash changes with the shared program. All other
prior hashes match, and the audit records 10,977 compiled cards,
28,252 refusals and 16 catalog errors.

### Ordered target tap state and counter placement

A spell, activation or source-entry trigger can lower tap state and fixed
counter placement as independent instructions over a single announced
battlefield target. The sequence checks target legality before its
first effect, then uses the same target register for later effects.
The prior entry tap-and-counter program now uses the shared lowering.

[Tranquilize](../compliance/cases/foundation/ordered-object-effects/tranquilize-tap-and-stun.mtg)
taps its target and places three stun counters.
[Burst of Strength](../compliance/cases/foundation/ordered-object-effects/burst-of-strength-stun-replacement.mtg)
places its +1/+1 counter before an untap attempt that a stun counter replaces.
[Rowdy Snowballers](../compliance/cases/foundation/entry-tap-stun/untapped-target.mtg)
uses the same operations on entry. [Constrictor Sage](../compliance/cases/foundation/ordered-object-effects/constrictor-sage-renew.mtg)
uses its ordinary graveyard exile cost and resolves the effects on a
separately announced creature. [Light the Way](../compliance/cases/foundation/ordered-object-effects/light-the-way-vehicle.mtg)
uses the shared spell body and renderer inside its selected mode, with
a target predicate that accepts an uncrewed Vehicle.

The pinned audit adds nine cards and preserves all prior admissions.
Twelve existing entry-trigger cards change catalog hashes as their
programs move to the shared lowering. The audit records 10,986 compiled
cards, 28,243 refusals and 16 catalog errors.

### Ordered effects on a bounded announced target group

One bounded announced group supplies a shared set of legal targets at the
start of resolution. Fixed tap and untap state use the object set derived
from those targets. Each fixed counter instruction proposes all placements
in that group simultaneously. The resolution cursor settles each instruction
before beginning the next one. An independent controller draw uses its
ordinary player operand and works even when the caster chooses zero targets.

[Involuntary Cooldown](../compliance/cases/foundation/bounded-tap-counters/two_targets.mtg)
taps and stuns an artifact and a creature without affecting an unchosen
permanent. With [one illegal target](../compliance/cases/foundation/bounded-tap-counters/partial_targets.mtg),
both instructions still affect the surviving legal target after resuming
from a checkpoint. [Rime Chill](../compliance/cases/foundation/bounded-tap-counters/zero_targets_draw.mtg)
draws a card with an empty announcement. Subcommander T'Pol exercises
the same lowering as an [entry mode](../compliance/cases/foundation/bounded-tap-counters/entry_mode.mtg).
Its [counter mode](../compliance/cases/foundation/bounded-tap-counters/entry_counter_mode.mtg)
uses the announced stack target, separate from an observed spell operand.

The pinned audit adds ten cards and preserves all prior admissions and
catalog hashes. It records 10,996 compiled cards, 28,233 refusals and
16 catalog errors. The supported card packs retain their existing membership.

### Standalone bounded tap and untap

A single `SetTapped` can lower through the same announced target
operand used by ordered effects. The resolution cursor projects
the initially legal targets to one object set and applies the
ordinary bounded tap-state action. The engine retains the group count
independently of its permanent predicate. Existing ranged tap programs
and tap prefixes of other effects now use that action too.

[Downpour](../compliance/cases/foundation/bounded-tap-state/three_creatures.mtg)
uses a fixed bound larger than two. [Gridlock](../compliance/cases/foundation/bounded-tap-state/announced_x.mtg)
sets the announced group size from X and [rejects a land](../compliance/cases/foundation/bounded-tap-state/reject_land.mtg).
[Intrusive Packbeast](../compliance/cases/foundation/bounded-tap-state/entry_group.mtg)
uses the same operation when its entry trigger receives two opposing targets.

The pinned audit adds 17 cards and preserves all prior admissions.
Seventeen previously compiled cards change catalog hashes as their
ranged tap or untap programs adopt the shared operation. The audit
records 11,013 compiled cards, 28,216 refusals and 16 catalog errors.

### Bounded counter placement and Support

Standalone fixed counter placement uses the same target-set operand as
ordered tap and counter effects. Each placement proposes a simultaneous
counter batch over the targets that remain legal. Support retains its
keyword presentation and uses that operation for spells, activations,
entry triggers, and a spell that draws afterward. Press into Service
supplies the first of its two announced groups to the same operation.

[Gavony Silversmith](../compliance/cases/foundation/bounded-counter-placement/entry_self_and_other.mtg)
can put a counter on itself and on a second creature.
[Predictive Preparations](../compliance/cases/foundation/bounded-counter-placement/one_of_two.mtg)
uses a fixed range of one or two targets and
[requires at least one](../compliance/cases/foundation/bounded-counter-placement/reject_zero.mtg).
The shared fixed-counter renderer checks the permanent target domain
for Eerie and the entry and step triggers that use it.

The pinned audit adds eight compiled cards and preserves all prior
admissions. Thirteen existing programs adopt the shared counter batch.
The audit records 11,021 compiled cards, 28,209 refusals and 15 catalog
errors. Unbounded Potential's counter mode now renders through the
shared decoder.

### Bounded destruction

`Destroy` uses the same selection of initially legal announced targets
as bounded tap and counter placement. The object-set action plans the
destruction together, including checks for indestructible and regeneration.
Fixed controller life changes lower as separate proposals and use the same
instruction cursor as the destruction.

[Violent Ultimatum](../compliance/cases/foundation/bounded-destruction/simultaneous.mtg)
destroys the Aura and the other chosen permanent while the enchanted creature
survives. [Wicked Pact](../compliance/cases/foundation/bounded-destruction/partial_then_life_loss.mtg)
resolves with a single surviving target and still applies the life loss.
[Armaggon, Future Shark](../compliance/cases/foundation/bounded-destruction/entry_targets.mtg)
uses the same action on entry, and
[Curious Farm Animals](../compliance/cases/foundation/bounded-destruction/after_sacrifice_cost.mtg)
uses it after the activation sacrifices the source.

The pinned audit adds 12 compiled cards, with no lost admissions or new
catalog errors. Hope Tender's exert activation adopts the shared target
selection and tap-state action. It keeps its targets and printed text.
The audit records 11,033 compiled cards, 28,197 refusals and 15 catalog errors.

### Announcement-time target counts

The target declaration supplies the cardinality independently of the
operations that consume the target group. A fixed group sets its bounds
directly, an exact X group reads the announced value, and a source-counter
maximum reads the named counter before costs. The catalog uses the same
runtime fields for exact X and the source-counter limit. A spell's X offer
takes both the available legal targets and the verified group bound into
account.

Targets bounded by X or source counters use the same destruction batch as
fixed groups. The batch also handles multiple independent optional groups.
[By Force](../compliance/cases/foundation/dynamic-target-count/announced_x.mtg)
destroys exactly the announced number of artifacts and
[rejects a smaller selection](../compliance/cases/foundation/dynamic-target-count/reject_fewer_than_x.mtg).
[Serra's Liturgy](../compliance/cases/foundation/dynamic-target-count/source_counter_maximum.mtg)
can use fewer than all of its verse counters and
[ignores charge counters in its maximum](../compliance/cases/foundation/dynamic-target-count/reject_above_source_counter_maximum.mtg).
[Vile Requiem](../compliance/cases/foundation/dynamic-target-count/source_counter_regeneration.mtg)
preserves the no-regeneration operand in the batch. Change of Plans gets
its exact X count from the same declaration as the destruction and tap
forms. Both modes of
[Reality Spasm](../compliance/cases/foundation/dynamic-target-count/modal_announced_x.mtg)
use the declaration when the caster selects one mode.

The pinned audit records 11,038 compiled cards, 28,192 refusals and
15 catalog errors. Five additional cards compile. Avalanche and Rumbling
Crescendo adopt the batch action, and Change of Plans adopts the common
exact-count binding. Their refreshed packs preserve membership and rules text.

Other computed counts, differing counts between modes, other player scopes and
destruction result bindings still need lowering and execution coverage.

### One target group per opponent

`Count::PerPlayer` over opponents of the ability controller gives each
opponent a stable, optional group of up to one permanent. Announcement
validates the controller for each group. Resolution revalidates against the
original opponent for that group, then passes the surviving targets to the
ordinary batch action. The same declaration also drives cast triggers
that grant temporary control and abilities.

[Windgrace's Judgment](../compliance/cases/foundation/per-opponent-targets/two_opponents.mtg)
destroys a chosen permanent from each of two opponents. It
[rejects a card controlled by the wrong opponent](../compliance/cases/foundation/per-opponent-targets/reject_wrong_opponent.mtg)
and [keeps the original group when control changes](../compliance/cases/foundation/per-opponent-targets/controller_changes.mtg).
The schema 239 audit adds three cards without changing prior catalog
hashes. It records 11,041 compiled cards, 28,189 refusals and 15 catalog
errors. Dismantling Wave advances to the trigger that fires on cycling.

### Battlefield set cardinality

Lower the set's predicates independently, then pass its result to
`ObjectSetSize`. A private search can consume the count as a selection
limit. A draw can consume it in a spell, activation or source-entry trigger.
The same selector path handles Keruga's source exclusion and mana-value
comparison and Freyalise's color and creature type.

[Collective Unconscious](../compliance/cases/foundation/battlefield-count/draw-after-response.mtg)
demonstrates resolution-time counting after a creature leaves in response.
It draws for the caster's remaining artifact creature.
[Pygmy Kavu](../compliance/cases/foundation/battlefield-count/opponent-creature-color.mtg)
counts opposing black creatures using control at resolution.
[Feed](../compliance/cases/foundation/battlefield-count/power-threshold.mtg)
counts a creature with power exactly at the threshold. The existing
Keruga and Freyalise cases exercise source exclusion and loyalty costs.

The pinned audit admits 13 additional cards and retains every prior
admission. Freyalise is the only published identity whose catalog hash
changes. The architecture census records the shared draw form's one
published consumer while the additional admissions await publication.

### Owned graveyard set cardinality

Bind the graveyard owner independently of the card-type filter. The
battlefield and graveyard share region selection and `ObjectSetSize`.
An alternative of card types lowers to a single mask, so each qualifying
card contributes one to the count. The existing life, damage and entry
counter effects reuse the single-permanent-type projection of the same AST
count.

[Grim Flowering](../compliance/cases/foundation/graveyard-count/after-response.mtg)
counts a land creature that dies in response.
[Cosmic Epiphany](../compliance/cases/foundation/graveyard-count/type-union.mtg)
counts Consign // Oblivion once, alongside a standalone instant and sorcery.
The pinned audit admits those two cards and preserves all previously
admitted catalog hashes.

### Count-scaled damage

Use the same set selection and count for a single announced damage target.
The effect validates the target before querying the count and proposes the
damage once. Spell resolution, the selected mode and source-entry triggers
pass their own target and controller to the same lowering. A later scry
uses the ordinary ordered program binder.

[Spire Barrage](../compliance/cases/foundation/count-scaled-damage/controlled-mountains.mtg)
counts a nonbasic Mountain by control.
[Warfire Javelineer](../compliance/cases/foundation/count-scaled-damage/entry-after-response.mtg)
survives source departure and includes an instant cast in response.
[Spite of Mogis](../compliance/cases/foundation/count-scaled-damage/then-scry.mtg)
counts Consign // Oblivion once before the scry.
[Coordinated Maneuver](../compliance/cases/foundation/count-scaled-damage/modal-creatures.mtg)
uses the same cardinality query in its damage mode.

The pinned audit admits 34 additional cards and preserves every existing
catalog hash. Three other cards advance to a later refusal.

Blitz of the Thunder-Raptor still needs the counted proposal to compose
with the target's death-to-exile replacement. Songs of the Damned still
recognizes the owned graveyard separately for variable mana production.

### Count-scaled life gain

Reuse the object count for a life-change proposal. A fixed multiplier
operates on the count register through `CheckedMultiply`. Validate an
announced player before using that player to filter the set or receive the
gain. The selector and the recipient bind independently.

[Gnaw to the Bone](../compliance/cases/foundation/count-scaled-life/graveyard-response.mtg)
includes a creature that died in response. The
[Filigree Angel](../compliance/cases/foundation/count-scaled-life/entry-artifacts.mtg)
trigger counts itself and a borrowed artifact.
[Congregate](../compliance/cases/foundation/count-scaled-life/target-gains.mtg)
gives its target the life.
[Divine Congregation](../compliance/cases/foundation/count-scaled-life/target-controls-count.mtg)
counts the target's creatures and gives life to the caster.
[Wellwisher](../compliance/cases/foundation/count-scaled-life/activation-elves.mtg)
counts Elves across the shared battlefield.

[Kraul Foragers](../compliance/cases/foundation/undergrowth/life.mtg)
uses the shared lowering and retains the Undergrowth presentation. Its
catalog hash changes and its packs are regenerated. The pinned audit
admits 24 additional cards and retains every prior admission.

### Additive counts

Lower each amount operand before combining its register with
`CheckedAdd`. A constant and an object count can use the same expression
as two independently filtered sets. A hand-size operand uses the public
integer query. An exile operand can filter the shared region by card
type and ownership before counting.

[War Report](../compliance/cases/foundation/additive-object-counts/overlapping-sets.mtg)
counts an artifact creature in both totals.
[Welding Sparks](../compliance/cases/foundation/additive-object-counts/base-plus-live-count.mtg)
adds its base damage to the current artifact count.
[Beacon Bolt](../compliance/cases/foundation/additive-object-counts/owned-exile-and-graveyard.mtg)
adds the graveyard and exile counts, excluding the foretold card and the
opponent's cards.
[Spiraling Embers](../compliance/cases/foundation/additive-object-counts/current-hand-size.mtg)
measures its caster's hand after casting.
[Stadium Headliner](../compliance/cases/foundation/additive-object-counts/activation-after-sacrifice.mtg)
counts creatures after the sacrifice cost has been paid.

The pinned audit admits 13 additional cards with identical hashes for
every previously admitted catalog. Ral, Izzet Viceroy's counted damage
ability lowers and his final loyalty ability remains open. Sea Gate
Restoration also needs the lasting maximum-hand-size rule. Named card
filters and counts across all players' graveyards were separate
selector gaps at this stage.

### Named object counts

Lower exact card names, name alternatives and complements through the same
bounded selector used by library search. Apply the name test to the set
produced by the existing zone, type, ownership or control selectors, then
count the selected objects once. Register referenced names independently of
what card definitions are present in the pack.

[Galvanic Bombardment](../compliance/cases/foundation/named-object-counts/controller-graveyard.mtg)
adds two to the number of matching cards in its caster's graveyard.
[Cleric of the Forward Order](../compliance/cases/foundation/named-object-counts/controlled-permanents.mtg)
counts itself and a borrowed copy. It excludes the opposing copy and an
unrelated creature. The pinned audit admits both cards and preserves the
previously compiled catalog hashes.

### Counts across graveyards

Bind the active match roster through `PlayersInTurnOrder`, then select the
public graveyard members of those players. The bounded selector preserves
player and zone order and refuses unavailable membership. An independent
region-card-type selector applies the same card-type query used for one
region, including both halves of a split card. Name and ownership filters
continue to operate on the resulting object set before counting.

[Kindle](../compliance/cases/foundation/all-graveyard-counts/names-across-players.mtg)
counts same-name cards in three graveyards.
[Invigorating Falls](../compliance/cases/foundation/all-graveyard-counts/creatures-at-resolution.mtg)
counts creature cards from both graveyards, including one that died in
response. Both cases check serialized PlayerView and independent
recipient reconstruction. The pinned audit also admits Flame Burst.
All 11,224 previously compiled catalog hashes match.

Static characteristics, entry replacements, mana and counterspell
payments still have their own count consumers.

### Ordered draws and life changes

Lower fixed `Draw`, `GainLife` and `LoseLife` through their own operands and
pass the resulting effects to one ordered proposal builder. A player-bound
sequence checks the target once, retains the trigger controller where the
program needs it, and allocates each effect's amount register. Spell,
trigger and activation presentation can still describe how the printed
clauses join. The common invocation binder carries the ability parameter
used by a controller life gain, including inside Addendum.

The program binder allocates a fresh continuation range when appended
instructions reuse an occupied slot. This lets independently lowered
decision operations share one verified program. The compile-time verifier
checks two successive scry operations with distinct slots. Runtime support
for a particular sequence must also preserve each choice through suspension
and recipient reconstruction.

The 39,245-card audit matches the preceding report byte for byte. Seven
printed cases pass in Native, PlayerView and independent reconstruction.
They cover target binding, an activation cost, Addendum, a modal spell,
an Adventure and a draw replacement.

#### Counted amounts in ordered effects

Pass each fixed or counted amount to its own proposal. The resolution
cursor commits a proposal and its replacements before evaluating later
operands. The program binds its announced player once and keeps the
recipients and the counted regions independent.

[Accumulated Knowledge](../compliance/cases/foundation/ordered-player-counts/dredge-before-graveyard-count.mtg)
resumes a suspended first draw, includes the copy milled by dredge and
draws for both graveyards.
[Frantic Inventory](../compliance/cases/foundation/ordered-player-counts/controller-graveyard.mtg)
counts its caster’s graveyard.
[Union of the Third Path](../compliance/cases/foundation/ordered-player-counts/draw-before-hand-count.mtg)
counts the hand after the first draw.
[Life Burst](../compliance/cases/foundation/ordered-player-counts/target-life-events.mtg)
produces separate life gains for its target.

The pinned audit also admits Take Inventory and Shamanic Revelation.
All 11,227 previously compiled catalog hashes match.

#### Counted power and toughness amounts

Power and toughness expressions lower independently through shared count
operands. Fixed and counted modifiers use the same capture and expiry
operations. A resolution evaluates equal amounts once and captures the
result for both axes. Negative factors use checked arithmetic. A zero
factor compiles to zero without querying its selection.

The [printed foundations](../compliance/cases/foundation/counted-pump)
cover targeted spells and modes, an activation on its source, entry and
attack triggers, and captured values after a counted zone changes. The
catalog audit gains 36 cards and preserves all earlier catalog hashes.
Counts within other characteristic effects still need their own scope,
recipient, duration and execution review.

#### Counted token creation

Token amounts now lower through the same count operands as draw, life gain,
damage, and temporary modifiers. The token proposal binds the definition,
recipient, and entry state separately, using the same construction as fixed
token quantities.

The [printed foundations](../compliance/cases/foundation/counted-tokens)
cover an additive graveyard name count, a battlefield count that includes
tokens and opponents' creatures, a count after paying a sacrifice cost,
an upkeep count, and a combat-damage trigger that creates tokens for its
controller. They distinguish tapped selection from tapped entry and verify
that a zero count creates nothing. The catalog audit gains
25 cards. The baseline inventory contained 118 first refusals with
`CountObjects` inside a token quantity. Counts over movement or event
receipts, alternate recipients, multiple token batches, and additional
entry-state combinations still need their own lowering and execution proof.

#### Rounded counts and milling

Count expressions with a positive constant divisor lower to `CheckedDivide`
with the rounding direction carried by the AST. Token creation and targeted
milling consume that same integer. An unfiltered library count reads the
resolved region's stored membership count directly. Battlefield counts
measure the rules-visible set after applying the selection predicates. The
target of the mill can differ from the player whose objects determine its amount.

The [printed foundations](../compliance/cases/foundation/rounded-counts)
cover both rounding directions, counting after a response, an attack
trigger's announced target, and a caster's land count. The catalog audit
gains six cards, including Cut Your Losses and Dreadwaters, and preserves
the 11,303 prior catalog hashes. Other division operands and recipients
still need their own lowering and execution evidence.

#### Destruction results and counted effects

An immediate destruction can bind its actual result as an `ObjectSet` of
before-incarnations. The resolution cursor fills the result from the committed
zone changes, after applying destruction prevention and destination replacement.
A later `Transition` read binds by AST result ID. A filter can select the
departed creatures by their controller or token status at destruction, and
`CountObjects` passes the resulting integer to an independent draw, life gain,
or token proposal. Each type union uses a single mask over the object set.

The [printed foundations](../compliance/cases/foundation/movement-results)
exercise redirected destruction, a checkpoint at an Umbra armor choice,
last-known control, nontoken filtering, and shared draw and life amounts.
The 39,245-card audit gains 12 complete cards and preserves the 11,309
previous catalog hashes. Decree of Pain's main spell now lowers. Its cycling
trigger still blocks the full card.

Death Begets Life can resolve a dredge replacement in the native engine.
An independent recipient root at that decision currently refuses the
continuation. Its proof needs the committed result that determined the draw
count.

The largest remaining direct uses in the same program body are 294 refused
cards feeding `Move`'s before-incarnations to `ReorderLibrary`, 149 feeding
its after-incarnations to another `Move`, and 136 feeding its after-incarnations
to `CreateContinuousEffect`. A card can appear in more than one group or have
an earlier refusal. The library case should reuse the retained observation,
set difference, and independent reorder already used for library choices.

#### Move departures and arrivals

An ordinary `Move` binds both its departures and its arrivals from the same
committed zone-change batch. `Before` reads the departed incarnations.
`After` reads the actual arrivals, including each card from a melded permanent.
`InZone` independently restricts those results to objects still in the named
region. Announced targets are collected once, and each later move resolves
its own destination, arrival controller, and tapped state. The return uses the
same movement planner as other zone changes, including the rule that a token
cannot move a second time after leaving the battlefield.

The [printed foundations](../compliance/cases/foundation/move-successors)
cover caster and owner control, an illegal target in a group, simultaneous
arrivals, a departed token, and a melded permanent. The catalog gains nine
complete cards, including Cloudshift, Displace, Blur, and Ephemerate.
`After` can now supply another `Move`. Blur can resolve dredge after the move
in the native engine. PlayerView still refuses that decision after a card
returns, and it also refuses the transient exile zone when a token leaves
during the same spell.

#### Keyword grants to arrivals

A snapshot keyword grant can consume `After` directly or restrict it to
arrivals still on the battlefield. The bounded loop binds each actual
arrival to the existing captured-keyword contribution. A graveyard
selection resolves the controller's region independently of the move and
the grant. This admits Wake the Past and Justiciar's Portal.

[Wake the Past](../compliance/cases/sets/C21/wake-the-past.mtg) proves that an
artifact creature returned this turn can attack. The
[matching foundation](../compliance/cases/foundation/move-successors/arrival-keyword-excludes-other.mtg)
rejects an attack by a creature already on the battlefield under the same
setup. [Justiciar's Portal](../compliance/cases/sets/RNA/justiciars-portal.mtg)
uses the same grant after an exile and return. Its returned blocker kills
a matching attacker before taking damage. Other continuous-effect consumers
and library ordering still need their own lowering.

#### Catalog admission

The 16 failures from the 0.20.1 audit were in Vizier. The rules-text renderers
now recognize the compiler's existing typed bindings, including reuse of a
register for equal combat modifiers, targeted prevention, modal pumps and
untaps, and mana payments with the encoded color. Modal Earthbend also
needed its hidden return ability bound in the selected mode. The
[Sandbenders' Storm case](../compliance/cases/sets/TLA/sandbenders-storm.mtg)
casts both modes separately and proves the earthbent land returns tapped
after exile.

## First packets

These starting points have current first-refusal evidence. Engine routes are
provisional until the worker verifies the exact operands and execution path.
After removing presentation wrappers, Steppe Lynx and Akoum Hellhound have
the same full land-entry pump AST. That exact ability appears on 18 refused
Oracle IDs, including Plated Geopede and Territorial Baloth. It is the first
bound refusal for 17. Use all 18 as the first cohort to re-audit and track
complete-card unlocks after lowering.

| Packet | Printed witnesses and compliance evidence | Likely owners and dependency |
| --- | --- | --- |
| Land entry and source pump | Steppe Lynx and Akoum Hellhound. Compare each controller's land entry, repeated entries, cleanup and the source leaving before the trigger resolves. Adventuring Gear adds a separate attached-source follow-up. | [Pump trigger lowering](../crates/vizier-content-magic-compiler/src/oracle_node/operation.rs) and [zone trigger lowering](../crates/vizier-content-magic-compiler/src/oracle_node/trigger.rs). First probe existing trigger and temporary modifier contracts. Share this owner with other entry-trigger work. |
| Top-card inspection and conditional movement | Lantern of Revealing. Cover land, nonland, decline and empty library, and compare what each player learns before and after the choice. | [Library inspection lowering](../crates/vizier-content-magic-compiler/src/oracle_node/inspection.rs), [library receipts](../crates/vizier-content-magic-compiler/src/oracle_node/inspection_receipts.rs) and [top-card resolution](../crates/vizier-magic/src/game/resolution_evaluation_library_top.rs). Verify the same inspected card is moved. A new private continuation needs its own foundation. |
| Named and chosen counter movement | Nesting Grounds, then Goldberry, River-Daughter. Cover the selected counter kind, insufficient or missing counters, replacement, and source or destination reincarnation. | [Counter move contract](../crates/vizier-rules/src/counter_move_action_contract.rs) and [Magic counter-move planning](../crates/vizier-magic/src/game/counter_move.rs) already handle a bound kind and quantity. Test reuse before widening choices or introducing a typed counter inventory. Keep doubling and all-kinds movement with this owner where they share that inventory. |
| Opponent elections and atomic payments | Start with the retained Worms of the Earth lookback proof and Desecration Demon. Check APNAP, no available sacrifice, decline, repeated elections and the state observed by a sacrifice trigger after a mixed payment. | [Election lowering](../crates/vizier-content-magic-compiler/src/oracle_node/payment.rs) and [engine election stage](../crates/vizier-magic/src/game/batch_optional_payments.rs). Own the shared transaction and continuation first. Clackbridge Troll currently fails earlier on token creation and Rottenmouth Viper on casting. Re-audit their later election shapes after those blockers. |

### Counter placement and adjustment

The first-refusal inventory contains 16 cards across these four forms.
Canopy Gargantuan uses each controlled recipient's current toughness in one
bounded placement batch. Quarry Hauler and Dramatist's Puppet share a
mandatory signed adjustment for each existing kind on the same announced
permanent. Their fixtures can share the target, per-kind answers and expected
counter-change bindings. Keep the suspended and departed-target checks
explicit.

| Form | Remaining operand families |
| --- | --- |
| `PutCountersEach` | Sovereign Okinec Ahau needs the positive difference between current and base power. Jared Carthalion needs each announced target's color count and the remaining planeswalker abilities. The Parting of the Ways also needs the identified exile result set and suspend. |
| `EachCounterKind` | Bribe Taker uses the union of kinds across controlled permanents, with an optional choice between placing that kind and placing a +1/+1 counter on the source. |
| `DistributeCounters` | The five witnesses need a resolution-time allocation among untargeted recipients. Invoke Justice has a fixed four and chooses among the targeted player's eligible permanents after reanimation. Blessing of Frost, Feast of the Victorious Dead, Vastwood Hydra and Stumpsquall Hydra each have a distinct quantity source. |
| `PutChosenCounters` | Invoke the Ancients chooses independently for each actual token created. Crystalline Giant chooses randomly from a whitelist absent from the source. Kathril, Aspect Warper and Call the Spirit Dragons tie the choices to further conditions and effects. |

### Land-entry source pump

Verified on main in `d57f4a729c` with Steppe Lynx and Akoum Hellhound in the
published pack. The lowering uses the existing land-entry trigger and
captured stat modifier.
It binds the entering land's controller, the source recipient and the
end-of-turn duration in the compiler. It uses the shared zone-change source
enumeration and applies the modifier to one captured object. The packet adds
no new scan, event, runtime operation or serialized variant. The shared
source enumeration already visits battlefield objects, so measure it with
many unrelated permanents before proposing an index for that path.

Sixteen of the 18 exact witnesses now admit. Boughside Wanderers still has
an earlier top-four library selection refusal. Saurian Explorer now reaches
an independent activated Planet token creation refusal. The full 39,245-card
re-audit found 24 new admissions. All 9,246 previously admitted catalogs
reproduced their original hashes.

The paired proof covers [Steppe Lynx](../compliance/cases/sets/ZEN/steppe-lynx.mtg),
[Akoum Hellhound](../compliance/cases/sets/ZNR/akoum-hellhound.mtg),
[a departed source](../compliance/cases/foundation/05-effects/land-entry-pump-source-departs.mtg),
and [an opponent's land](../compliance/cases/foundation/05-effects/land-entry-pump-ignores-opponents-land.mtg).
The candidate pack passed the card-scale architecture gate and all
17,977 cases in each of Native and PlayerView. The attached
recipient in Adventuring Gear needs a separate probe of resolution-time
attachment and last-known information. Its current live attachment query
walks the game relation set, so measure that path before extending use.

### Source enters, then draw and discard

The exact source-entry draw-one/discard-one ability is the first refusal
for 18 cards, including Bellowing Crier. The ordered draw-then-discard
shape has 56 first refusals across all trigger and operand variations.
Reuse the existing controller draw-and-chosen-discard compound action used
by activated abilities, spells and Saga chapters. The packet tests the
newly drawn card as an eligible discard and the required discard after
a draw replacement. Its worktree is based on `dc77d1ad09`.
The 56-card probe admitted 17 cards, including 14 of the 18 exact witnesses.
Evangel of Synthesis, Overwhelmed Archivist, Shipwreck Sifters and Teferi's
Tutelage progressed to later abilities. The full audit confirmed 17 new
admissions and unchanged hashes for all 9,246 previously admitted catalogs.
The isolated change `a4d0c846a3` passed both printed cases in Native and
PlayerView.

### Entry replacements and casting presentation

The fixed entry-damage path admits Debris Field Crusher with the typed
source binding. Its renderer uses “this artifact” where the pinned text
uses “this Spacecraft.” The existing Station renderer also compacts the
reminder and threshold text. Track the source noun in the shared typed
subject renderer and audit the Station wording across its own cohort.

The exact cohorts for Deathcap Glade, Blackcleave Cliffs, Bountiful
Promenade, Canopy Vista and Dedicated Commons contain 56 first refusals.
They share the entering-source replacement with a count predicate on lands,
basic lands, opponents or planeswalkers. Reuse the entry-tap boundary and
its selected-face and prospective-ability queries. Bind the entering
controller from the move request. Count active opponents through the player
ring and stop once the threshold is proved. For permanents, count distinct
current objects and exclude the incoming identity when the predicate
requires it. The current `ControlledPermanentCount` implementation counts
creatures or matches a catalog subtype. Land and planeswalker card types
need a different contract.
Blood Crypt has a separate optional life payment and entry proposal
continuation.

The four permanent-count forms share a single inclusive threshold over a
controller's current battlefield permanents. Deathcap Glade and Blackcleave
Cliffs count other lands at opposite bounds. Canopy Vista additionally
requires the Basic supertype. Dedicated Commons counts planeswalkers, with
the controller in the zone scope instead of the filter. Retain these
differences when normalizing the selector. Reuse the prospective controller
and incoming identity at the entry boundary. Derive only the current type
and control layers, skip phased-out objects, and stop when the bound is
decided. The printed foundation cases should straddle each inclusive bound
and cover a qualifying permanent controlled by the opponent.

The opponent-count packet at `e5f9a49ea7` admits all ten exact first-ability
witnesses. The full isolated audit preserved all 9,291 prior catalog hashes.
Bountiful Promenade passed both printed cases in Native and PlayerView
with the full roster and after an opponent conceded. The existing
life-threshold controls also passed. The entry query uses the prospective
controller and stops at the required number of participating opponents.
Complete combined validation and the next IR migration before promotion.

The first-ability group for Flying includes 30 failures to bind its printed
clause. Sample the diagnosed card before assigning an engine packet. For
Abhorrent Oculus, the Vizier presentation pass joins the previous
additional-cost line to Flying. The pinned AST has separate cost,
Flying and upkeep nodes. Other failed clauses in the group contain mixed
keyword qualifications. Track them as distinct compiler blockers.

A separate standalone-sacrifice packet reuses the existing additional-cost
contract for a permanent spell with no resolution text of its own. It
separates the printed cost from the next ability when the AST has no spell
body to attach it to. A 44-card probe admitted Demon of Catastrophes and
Grafted Identity. Arbiter of Woe progressed to its later entry trigger.
The isolated change `e6824c0b06` passed the printed cases in both Native and
PlayerView.

The queued presentation-boundary packet at `d0f562a609` separates an
independent typed casting cost from its following keyword. Fear of
Isolation and Dusk Rose Reliquary admit in a 368-card probe. The 79 earlier
catalog hashes match. Abhorrent Oculus reaches opponent-upkeep Manifest
Dread and Vile Mutilator reaches its sequential entry sacrifices.

### Packet ownership

Batch work by the AST forms, the engine code that applies them and the
information a recipient must reconstruct. Identify distinctions in event,
binding, selector, operation and choice or replacement timing. Use printed
examples from the pinned corpus to exercise those distinctions. Keep
compatible lowerings and their shared proofs together through the combined
audit. The report's `first-ability-amount-cohorts.tsv` groups exact ASTs
that vary in nonzero effect amounts, fixed stats or repeat counts. It
preserves sign, zero, costs, conditions, selectors, target counts and
instruction order.
Treat the members as probe candidates and measure complete card admissions.
Cohort sizes below come from
the public-pile census and overlap across capabilities.

| Capability cohort | Distinct first refusals containing the forms | Shared work and initial boundaries |
| --- | ---: | --- |
| Multi-source damage | 26 | Build simultaneous assignments before applying damage. Reuse prevention and ordering for bounded source targets and for creatures that damage themselves. Check source-to-recipient restrictions, intervening power changes and earlier tap effects before admitting those variants. |
| Counter placement and distribution | 16 across four operation variants | Reuse counter placement for fixed per-object counts, distributions and chosen kinds. Verify the total, distinct objects and kind bindings before staging placements. Keep quantity allocation, random kinds and repeated existing kinds as separately proved operands. |
| Attach a chosen object | 14 | Reuse attachment validation and distinguish one existing Equipment, a set of attachments and an object that enters attached. Start with fixed choices from the battlefield. Separate intervening control, movement and attachment legality. |
| Draw up to a bound | 8 | Reuse the draw planner with each affected player's chosen count. Start with the fixed bounded opponent draws. Before layering in Truce, prove that the life rider uses the exact draw receipt and define the choice and draw order for multiple players. |

The continuous-effect operation appears in 4,244 first refused abilities,
including 3,497 that contain an end-of-turn duration. Audit those next by
the exact effect, subject and binding. Prioritize combinations that can
share an existing characteristic or rules layer. An end-of-turn duration
alone does not identify a single engine capability.

The first fixed source-entry screen has 25 stat changes to a battlefield
set, 10 such changes with a keyword rider, 22 keyword grants to a single
target and 18 single-target stat changes with a keyword rider. Start with
the controlled-creature subset and preserve whether the entering source
belongs to the set. The existing snapshot characteristic contribution can
apply both modifiers and expire at cleanup. Probe the target families
separately for announcement and revalidation.

Each worker verifies its full exact cohort and its printed foundations in
Native and PlayerView. Batch the independent changes and run the complete
paired corpus once on the composed versions and regenerated pack. Reserve
numeric tags and checkpoint owners before parallel changes. Extend the
foundation only when a new branch has a distinct rule, observer, replacement
or ordering assertion. Reuse the shared assertions in follow-up card
packets through the template gates.

### Larger capability batches

Start each batch with the missing AST forms and the typed dependencies
that let them compose. Lower each form once, then compose its verified
behavior under spell, trigger, activation and modal owners whose binding
rules permit it. Keep separate acceptance checks for target revalidation,
private choices, replacements, event receipts and changed instruction order.
A printed foundation covers each distinct interaction. Equivalent printed
cards can share a template in follow-up card work.

Rank batches by the forms they implement and the other forms this support
unblocks. Count first blockers removed and complete catalogs admitted as
secondary results. An earlier layout, keyword or presentation refusal can
hide a later operation. Include those later occurrences in the form
inventory and track their prerequisites.

These candidates come from the 39,245-card audit that admits 9,845 cards.
Counts are distinct Oracle IDs whose first bound refusal contains at least
one listed operation. The printed rows are candidates for shared capability
work and still require exact operand checks.

| Batch | First blockers | Shared implementation or prerequisite |
| --- | ---: | --- |
| Ordered draw and life change | 10 spells and 31 triggered abilities by ordered body shape | Reuse the fixed draw and life-change proposals across proven owners. Keep target choice, X, half-life amounts, all-player loss and draw-result dependencies distinct. |
| Counter placement and chosen kinds | 4 with `PutChosenCounters` | Build on checked counter placement and share the seven missing keyword counter kinds across direct placements. The four witnesses use per-color, random-missing, one-of for each created token, and per-ability graveyard choices. |
| Repeated coin flips | 9 with `FlipCoins` or `FlipCoinSeries` | Reuse the single flip and chance ownership. Bound repetitions and define the ordered results, stop-on-loss behavior and outcome-to-object bindings. |
| Stop a library walk on a condition | 3 with `MillUntil` or `RevealUntilGroup` | Probe a shared cursor and stop condition. Public reveal, cumulative mana value, graveyard moves and result capture have distinct consequences. |
| Digital creation and persistent effects | 2 for conjure, definition selection or copying, spellbook or seek, and 161 for perpetual effects and related digital forms | Admit virtual card creation and bounded selection, then prove identity and visibility through zone changes before applying persistent changes. There are 238 and 271 refused cards containing the forms in these groups, respectively. Those witness counts include cards with other first blockers. |

The chosen-counter investigation found that keyword counters require their
placement timestamp to participate in layer 6. Current counter bags retain
counts. Prove ordering against ability removal on both boundaries before
admitting mechanics that depend on the new keyword counter kinds.

Helm of Obedience counts only cards that arrive in the targeted opponent's
graveyard. With Rest in Peace, the opponent's entire library goes to exile
even when X is one, and Helm neither sacrifices itself nor puts a creature
onto the battlefield. The printed global graveyard replacement still needs
its own foundation. Bruvac the Grandiloquent and The Water Crystal also
need a mill replacement that can produce multiple arrivals in one event.
Tasha's Hideous Laughter and Dream Harvest wait for the
[corrected Oracle Grammar exile-arrival binding](oracle-grammar-cutover.md#tashas-hideous-laughter-and-dream-harvest-exile-arrivals).

Run the exact cohort audit and focused Native and PlayerView cases per packet.
Compose several packets that reuse existing contracts with the current limit
of two new typed foundations per integration batch. Regenerate candidates
from the combined compiler and run the whole audit and paired corpus once at
batch close. Rebase dependent work promptly after its engine contract lands.

#### Next shared-engine batches

The IR 126 audit admits 9,876 of 39,245 cards. It has 29,343
compiler refusals, 26 catalog errors and 57 operation variants with refused
witnesses and no admitted witness. The census below counts distinct Oracle
IDs with a matching first refused ability. Each cohort still needs a
whole-card probe to measure the admissions a shared implementation produces.

| Batch | First-blocker evidence | First implementation slice |
| --- | --- | --- |
| Temporary targeted changes | 125 activated abilities with one end-of-turn effect on an announced target. They include 53 keyword grants, 50 pumps and 22 ordered pump-plus-grant effects. | Bind the recipient, fixed stats and supported keywords once using the existing snapshot contribution. Start where activation costs and target predicates already lower. Probe attack triggers separately using the same effect. Keep the attack trigger's event binding and each target's eligibility checks. |
| Fixed artifact token production | Eight Blood and five Clue source-entry witnesses. Six source-entry Powerstone witnesses use an existing recipe. Other triggers add eight Blood witnesses and overlap the wider token queue. | Check single tapped Powerstone creation against the existing token entry program. Then bind any new token definition once and exercise its own activation. Reuse the verified definition across entry, death and other proven owners. Include the different payment and timing constraints in the printed foundations. |
| Additional casting costs | 62 sacrifice, 27 discard and 19 move-cost witnesses with a required once-per-cast AST. A mixed cost can appear in more than one group. | Start with one fixed chosen discard or sacrifice and an independently supported spell body. Separate announced-X amounts, simultaneous mixed costs and effects that read the paid object. Prove source exclusion, cost selection and commitment through the existing casting transaction. |
| Source-entry replacements | 101 first refusals with one entry counter change, divided into 54 power/toughness and 47 named-counter placements. Another 14 offer a fixed life payment and enter tapped on decline. | Group fixed counter placements under the prospective entry owner. Partition quantity sources and counter kinds so applicable replacement rules still run. Keep the life-payment choice on its own continuation and share pay, decline and insufficient-life cases across eligible lands. |

The exact one-creature sacrifice cohort contains 25 cards. It uses the
existing caster-controlled cost. Life's Legacy and Tormented Thoughts read the
single paid creature's power at sacrifice, then perform one draw or chosen
discard instruction. The pinned comparison admits those two cards and leaves
23 refusals unchanged. Three new [printed cases](../compliance/cases/foundation/sacrificed-power-card-flow)
cover a returned foreign-owned creature, the target's private discard and
negative power in Native and PlayerView. Momentous Fall and Pyrrhic Blast share
the first power read and have additional ordered effects. Keep their life and
damage sequences separate until those continuations have printed proof.

Eight cards require exiling exactly one creature card from the caster's
graveyard. Cobbled Lancer, Headless Skaab, Makeshift Mauler, Relentless Skaabs,
Stitched Drake and Weigh Down are the first candidates. Combine the existing
own-graveyard location and card-type checks in a typed cost. Search only the
caster's graveyard and revalidate the chosen incarnation before payment.
The qualified cost needs catalog encoding. Reuse the ordinary public payment
choice and prior-incarnation receipt. Corpse Lunge and Corpse Explosion also
read `CostObjects(Performed, After)` power. These two need a separate receipt
for the result of payment. The sacrifice path reads `CostObjects(Inputs,
Before)` from the object at payment.

Use one worker per shared runtime owner. Have each worker submit the forms
implemented, the typed operands and continuations they use, the printed
foundation evidence and the audit outcomes before composing. A large family
can ship in several slices of one contract as soon as each slice has proof.
Share the adapter, candidate pack refresh and full paired corpus across
all slices on the combined revision. Apply the two-foundation cap to new
typed runtime or serialized contracts. Compiler-only siblings can share
their validation batch when matcher ordering and printed evidence are covered.

The Lantern of Revealing and Nesting Grounds packets owned separate
compiler, engine and case paths for private inspection and counter
transfer. Coordinate shared continuation changes and serialized tag
assignments at integration.

The library packet at `f34741a96f21` passed six new cases and seven regressions
in Native and PlayerView. Its 39,245-card re-audit admitted only Lantern and
preserved all previous admitted catalog hashes. The choice reads one library
card and retains that candidate with at most one public decline marker. A warm
legality check reuses the live restriction cache. A cold check can enumerate
the battlefield. Accepted bottom placement reuses the existing library reorder
event and can traverse the library.

The Nesting Grounds packet uses the donor's own counter inventory, with
distinct targets and revalidation of their incarnations. Track receiver
prohibitions under the replacement and restriction foundation. Solemnity
still refuses in the pinned corpus, and rule 122.5 needs a placement
preflight before either side of a move changes counters in that interaction.

The IR 116 publication commit `0dff8e10bd` combines the library and counter
foundations with the entry draw-and-discard and standalone sacrifice
lowerings. The batch and the RustGM-style size audit are on local main
through `212a4da223`. The combined audit admits 9,291 of 39,245 Oracle IDs, an increase
of 45 since the baseline. It leaves 29,867 compiler refusals and 87 catalog
errors. `MoveCounters` and `MoveTopCard` now have admitted witnesses, leaving
71 operation variants observed only on refused cards. The pack includes
8,566 verified cards. The exact build after the size refactors reproduced
every audit row and passed all 17,994 cases in Native and PlayerView.
Publication changed the stored event-chain hashes while preserving all 24
retained command traces and case identities. The characterization refresh
passed its 13 coverage and behavior checks.

The source combat participation packet at `114e6955da` admits six cards
that require a companion attacker or blocker, plus four attack-only
cards. It reuses the existing restrictions and adds no runtime path.
Six paired cases passed, including a printed control already in the
corpus. Militia Rallier still needs its attack-triggered untap, and
Sightless Brawler needs the restriction to follow the enchanted creature.

The inspected-land offer packet at `d037890031` admits Raiders' Karve
through the same one-card receipt used for Lantern. Four foundation cases
cover accepting, declining after a checkpoint, a nonland top card and an
unrelated attacker. All four passed in Native and PlayerView alongside
six Lantern regressions. Its bounded 36-card audit found no additional
admissions. Mobile Homestead's separate Mount-dependent haste still
blocks the full card.

The fixed creature damage and life-gain packet at `3109f9749e` admits all
six exact witnesses. It uses the existing ordered damage and life proposals
and preserves the printed sentence forms. Douse in Gloom and Winter's
Intervention prove the rule in foundation. Both engines passed the two new
cases and three existing controls.

The Big Score census group has 17 exact first refusals on a mandatory
one-card discard additional cost. Apply the existing chosen-discard
payment contract and render the cost prefix before the spell body. Seven
cards have downstream forms already represented in compiled cards,
including Thrill of Possibility and Tormenting Voice. Big Score,
Unexpected Windfall and Pirate's Pillage separately need the draw-and-create
body to carry two Treasure tokens. Verify the first cohort on complete
cards once the shared cost lowers.
The payment offer must exclude the prospective spell while it is still in
hand. Check the same exclusion when the payment is validated and committed.
Use Seize the Spoils for a paid discard with exact draws and a Treasure.
Use Thrill of Possibility alone in hand, with sufficient mana, to prove the
spell cannot fund its own cost.
The discard packet at `04981bcb4c` admits seven of the 17 exact witnesses
and integrates the paid spell cost with the existing recipient disclosure
proof. Seize the Spoils checkpoints during the private choice. Both printed
foundation cases pass with the standard pack. The following packet admits
Big Score, Unexpected Windfall and Pirate's Pillage. One foundation case
checks the paid cards, exact draws and all six untapped Treasure tokens.
The three single-Treasure siblings retain their catalog hashes.

The IR 117 foundation batch on local main at `c8411da58e` combines the
opponent entry count, companion combat, inspected-land offer, and fixed
damage and life gain. Its full audit
admitted 29 new catalogs and reproduced the hashes of all 9,291 prior
admissions. Essence Extraction and Craven Hulk also compiled through the
shared routes. A candidate pack passed all 13 new foundation cases and
seven existing controls in each engine. All 13 also passed in each
engine using the standard published pack and the seven real witness
definitions in the foundation candidate catalog. The final paired run
passed 18,007 cases in each engine.

The IR 117 audit admits 9,320 of 39,245 Oracle IDs. It reports 29,837
compiler refusals and 88 catalog errors. There are 71 operation variants
with refused witnesses and no admitted witness.

The next combined audit admits 9,344 catalogs. It reports 29,820 refusals
and 81 catalog errors. All 9,320 earlier catalog hashes match. The 24 new
admissions come from the mandatory discard cost, the mandatory sacrifice of
an artifact or creature, and modal rendering for fixed damage followed by
life gain or for an immediate tap. The full audit also admitted cards outside
the exact cohorts, including Heartfire, Merciless Resolve and Dream's Grip.
Both engines passed all 18,014 compliance cases within their CPU budgets.
The seven new foundation cases and 16 controls also passed after the standard
adapter switched to the refreshed set candidate lists for the five new
witness definitions. The supported pack and verification evidence are
unchanged. The import refresh updates only compilation status for 62 support
records.

Fling, Thud, Kazuul's Fury and Final Strike reuse the retained casting-cost
object and the existing nonnegative damage expression. The AST identifies
the first object input of the casting payment before it moves. The foundation
cases cover a temporary power change on a creature that returns before Fling
resolves, negative power, the departed sole target of a modal face, and
Final Strike targeting a planeswalker controlled by the caster.

Sign in Blood, Blood Pact, Harrowing Journey and Painful Lesson already
compiled to the ordered draw and life-loss proposals for a target player.
The renderer now reads an activation prefix only when the ability has one.
Sign in Blood verifies that both draws and the life loss go to the chosen
player. Greed retains the catalog hash for its activated form.

The combined paid-outcomes audit admits 9,355 of 39,245 catalogs. It
finds 29,813 compiler refusals and 77 catalog errors. All 9,344 earlier
catalog hashes match. The four power-based damage cards, three two-Treasure
spells and four targeted draw-and-life-loss spells make up the 11 additions.
The six new foundation cases use eight definitions from the refreshed
candidate lists. Forty support records update compilation status only.
Both engines passed all 18,020 cases. The two existing cases that exceeded
their CPU budgets in the full run passed the one-worker remeasurement.

### Permanent-entry thresholds and related rendering

The inclusive count query admits 40 of the 46 exact entry-threshold
witnesses. Five lands progress to a separate untapped-entry modal trigger,
and Thran Portal progresses to the extra life cost for its mana abilities.
The query reads current control and type layers once per visited permanent.
It ignores phased-out objects and stops when the inclusive bound is decided.
The printed foundations check the boundaries, Basic versus nonbasic Forest,
and the current control and type of a planeswalker.

Dedicated Commons is absent from the August identity archive. The corpus
can validate explicit UUIDs using 802 additional identities derived from
the checksum-pinned November Oracle Grammar source. The primary release
and name index still govern name materialization. The supplement supplies
identity evidence for fixtures and carries no verification or publication
status.

The fixed loss rider after destruction admits eight of the 11 pinned spell
bodies using the existing target-controller capture. The foundation cases
include changed control, regeneration, indestructibility and an illegal
target after paying the sacrifice. Blood for Bones still needs its two
ordered graveyard selections at resolution. Flesh Allergy needs a
death-history amount after the destruction and can reuse the fixed target
controller binding.

The entry target renderers admit six pump cards and five damage cards with
the existing typed target restrictions. The modal renderer admits Urza's
Rebuff, You Find the Villains' Lair, Divining Duelist and Artistic Refusal.
Standalone draw and draw-and-token effects render their casting costs once.

The combined IR 118 audit admits 9,424 of 39,245 catalogs, with 29,759
compiler refusals and 62 catalog errors. All 9,355 earlier admissions
still compile. The full corpus included Agna Qel'a and Enduring Bondwarden
outside the exact threshold and counter-copy cohorts. The inventory now
shows 70 of 162 operation variants with refused witnesses and no admitted
witness. Five cards admit `DuplicateCounters`, and 34 still refuse.

The regenerated pack retains all 8,566 verified source rows. Twenty printed
foundation cases run with that pack. The refreshed candidate lists supply 16
new card definitions, and the foundation candidate list supplies Dedicated
Commons. Both engines passed all 18,040 cases. An existing mana case passed
its one-worker CPU remeasurement. All 13 required analysis tests and the
counter-copy bound test passed.

### Retained counter guards and shared rendering

Iron Apprentice tests its exact departed object's counter bag at trigger
placement and resolution. Host of the Hereafter and Scolding Administrator
reuse the same counter-copy action with the announced optional target set.
An empty selection completes without a placement. The shared selector
revalidates the single selected target when the trigger resolves.

The entry modal renderer uses the existing fixed counter, pump and keyword,
and proliferate bodies. The recipient graph and visible proliferate offer
present the same set in recipient-handle order. This lets a recipient root
reconstruct the offer when its native object allocation differs. The
Pollenbright Druid foundation case exercises that suspension after the
entry choice.

Verdant Confluence chooses its counter mode twice and its basic-land search
once. The validated modal prefix now accepts the earlier counter proposals
as output-free and reconstructs the search without committing either proposal
again. The printed case checkpoints at the search and checks two counters on
each announced creature, the selected tapped Forest and the remaining library.
Its earlier PlayerView export failed at that same decision.

Fiery Confluence and Wretched Confluence admit through shared mode renderers.
Fiery's printed case binds two occurrences of its artifact mode to distinct
targets. Mystic Confluence's counter-payment mode still needs the evaluated
modal path to route into the existing payment owner and retain the current
occurrence for recipient-root reconstruction.

The Morbid renderer uses the existing current-turn creature death guard
for either the controller's end step or each end step. The printed case
checks both scopes on the death turn and verifies the next turn contributes
no extra counters.

The IR 119 compiler audit admits 9,460 of 39,245 catalogs. It retains all
9,424 earlier admissions and reports 29,754 compiler refusals and 31 catalog
errors. The inventory still has 70 of 162 operation variants with refused
witnesses and no admitted witness. The refreshed candidate lists supply all
13 added definitions. All 8,566 published definitions remain verified and
48 set support rows update import status.

Both engines pass all 18,061 compliance cases, including 21 new printed
foundations. The Increment case now checks that raising the creature from
negative power to zero cancels both opposing counters. The Jetmir case
plays Dryad Arbor as the ninth creature and checks the three cumulative
bonuses in combat. Its final batch measures 2.25 seconds in Native and
5.25 seconds in PlayerView. The overlay compiler reuses the already
validated catalog for its parent and validates each appended child. All
eight timing outliers pass their one-worker remeasurements.

The compiled Rust selection contains 4,884 tests. All 13 required analysis
tests and the five newly listed Rust tests passed. Strict workspace Clippy
and the publication membership check passed.

### Ordered draw and loss, untap costs and modal payments

A shared fixed draw and life-loss body covers entry, death, attack and upkeep
triggers. Bind both proposals to the locked trigger controller. The upkeep
foundation runs Baleful Force alongside a Phyrexian Arena on each side and
checks which player receives each draw and life loss. The full audit adds
14 catalogs through these trigger shapes.

Ordinary untap-symbol costs reuse creature readiness and the replacement
planner. They distinguish ready, untapped and recently controlled sources.
A printed haste-and-stun case verifies that the activation is paid and the
removal of a stun counter replaces untapping. Leech Bonder uses the same
typed transfer as Nesting Grounds with creature filters on both targets.
Availability and command validation require two distinct creatures.

Mystic Confluence retains the active occurrence of its fixed counter
payment. The payer can fund the first occurrence, then decline the next
against the same spell. The root derives each offer from the pinned program
and revalidates the announced target. The Ancient Tomb case also checks
the damage committed by a mana source before resolution continues. Nested
damage-prevention ordering during a payment remains a separate recipient
foundation.

The composed audit admits 9,488 of 39,245 catalogs, with 29,730 compiler
refusals and 27 catalog errors. It keeps all 9,460 earlier admissions. All
14 new printed foundation cases passed against the refreshed pack in both
engines. The refreshed candidates supply nine witness definitions, and the
verified source list retains all 8,566 rows. The complete corpus passes
all 18,075 cases in each engine within the CPU budgets. The inventory
still identifies 70 operation variants with refused witnesses and no
admitted witness. The compiled Rust selection contains 4,888 tests.
All 13 required Rust analysis tests and seven targeted codec, root and
payment tests passed. Formatting, strict workspace Clippy and publication
membership checks passed.

### Public piles and mana-producing untap costs

Fact or Fiction, Sphinx of Uthuun and Steam Augury share the public
library-pile continuation. It bounds the window to five cards and retains
the partition while the chooser acts. Each recipient rederives the next
offer from the pinned program, public window and completed answers. The
unchosen pile uses ordinary graveyard placement and ordering.

Pili-Pala uses the ordinary untap-symbol cost in a mana ability. The
payment cases check the readiness guard, a replacement by a stun counter,
and AutoPay funding the activation from two Islands before spending the
result on a white spell.

The composed audit admits 9,492 of 39,245 catalogs and retains the earlier
9,488. It has 29,726 compiler refusals and 27 catalog errors. The four
printed witnesses now come from refreshed candidates. The verified source
membership still has 8,566 cards and 25 support records change import
status only.

| Coverage census | Baseline | Wire batch | Public piles |
| --- | ---: | ---: | ---: |
| Operation variants with an admitted card | 85 | 88 | 89 |
| Operation variants found only on refused cards | 73 | 70 | 69 |
| Operation variants without an admitted or refused witness | 4 | 4 | 4 |
| All inventoried forms with an admitted card | 1,451 | 1,460 | 1,461 |
| All inventoried forms found only on refused cards | 2,038 | 2,029 | 2,028 |

The four operation variants that gained an admitted card are
`DuplicateCounters`, `MoveCounters`, `MoveTopCard` and `SeparatePiles`.
The broader count includes nested selectors, operands and named subtype
variants. A refused card can contribute several forms, including ones
that lower in isolation.

All six printed foundations passed both engine runs. The three pile
scenarios also passed a direct Native run, in addition to the tagged
independent-recipient assertions. Native and PlayerView each passed the
complete 18,081-case corpus. Six timing measurements across five cases
passed the single-worker remeasurement. The action tag, evaluation wire
matrix and canonical/incremental state hash checks passed. Formatting,
strict workspace Clippy and publication membership checks passed.

### Emblem creation, counted untaps and subtype exclusions

Ob Nixilis Reignited creates a command-zone marker for the announced
opponent. Its creator ability links a verified emblem template. Each
instance keeps its own owner and identity and can trigger after its creator
leaves. Native and PlayerView reconstruct two markers from one template.
Set candidate admission now links derived definitions through the same
compiler path as cardpack compilation. Battle for Zendikar admits Ob
Nixilis Reignited through that path.

Crackleburr's counted cost shares the ordinary untap and payment planner.
The selected blue creatures can tap for mana first and then untap to
complete the cost. The foundations cover explicit and automatic payment,
duplicate helpers and the separate red tap ability. Fiery Cannonade and
Breath Weapon share the same subtype-exclusion filter over current creature
characteristics before applying simultaneous damage.

The composed audit admits 9,496 of 39,245 catalogs, retains the previous
9,492 and records 29,722 compiler refusals and 27 catalog errors.
`CreateEmblem` gains its first admitted card. The inventory now has 90
operation variants with an admitted witness, 68 with refused witnesses
only and four without either witness. Across all inventoried forms, 1,462
have an admitted witness and 2,027 appear only on refused cards.

All nine printed foundation cases passed both engines on the final set
candidate inputs. The published source list retains all 8,566 cards, and
nine support records change import status. Native and PlayerView each
pass the complete 18,090-case corpus. Both timing outliers pass the
single-worker remeasurement. All 21 selected Rust boundary checks,
strict workspace Clippy, formatting and publication membership checks
passed.

### Source-attributed damage, entry effects, land mana and counter adjustment

Rules IR 122 combines two new runtime paths with lowerings that reuse verified
programs. Source-attributed damage builds simultaneous assignments before
damage processing. Its source inputs include separately announced creatures,
an announced source group or a filtered battlefield set. The damage rules
then own prevention, interaction order and the resulting receipts. Entry
effects reuse the same snapshot contributions for fixed stats and keywords,
and the existing triggers for returning a source after a controlled subtype
enters or dealing fixed damage when the source enters.

Land mana qualification evaluates current enabled mana programs without
paying costs. It reuses the six-kind worklist for opponent, controlled-land
and controlled-basic-land scopes. A cyclic dependency contributes mana only
when seeded by an independent producer. Counter adjustment derives the
ordered kinds from the locked permanent and retains one answer per kind.
The independent recipient root rebuilds the chooser and answers against the
pinned ability. All changes are applied together after the last answer.

The pinned audit admits 9,551 of 39,245 cards, up 55 from IR 121. It retains
all prior admissions, leaves 29,667 compiler refusals and has 27 catalog
errors. `DealDamageFromEach`, `EachCounterKind` and `PutCountersEach` have their
first admitted witnesses. Of the 162 operation variants, 93 occur on an
admitted card and 65 occur only on refused cards. Of 3,950 inventoried forms,
1,468 occur on an admitted card and 2,021 occur only on refused cards. A
refused witness can have another unresolved clause in the same ability.

The packet adds 29 printed foundation cases. The counters and damage cases
include layer and scope interactions, selection revalidation, replacement
and recovery from a checkpoint. Set candidate data supplies 22 newly
referenced cards and Common Goal comes from the foundation candidates.
Eighty existing support records change import status. The source list of
8,566 verified members is unchanged.

The final candidate inputs pass all 29 focused cases in Native and
PlayerView. Both boundaries pass all 18,119 cases in the paired corpus.
Three initial timing outliers across two cases pass on single-worker
remeasurement. All 25 selected analysis and boundary checks pass. The Rust
test selection adds one independent root test for a forged counter kind
or adjusted progress. It reads Quarry Hauler from its refreshed set
candidate source. Workspace Clippy, formatting, publication membership and
the protocol transcript checks pass.

Batch the next fixed targeted entry effects by target qualification and
contribution. The audited first-refusal cohort has 45 simple source-entry
shapes with a single affected target. Start with one keyword and a fixed
stat change with one keyword. Both use the existing target and
characteristic contracts. Keep multiple keywords, dynamic counts, granted
abilities and power/toughness switching as follow-up proofs.

### Untargeted counter division, bounded draws and targeted entry effects

The composed IR 123 audit admits 9,588 of 39,245 cards, up 37 from IR 122.
It retains every prior admission and leaves 29,630 compiler refusals and
27 catalog errors. `AttachChosen`, `DistributeCounters` and `DrawUpTo` have
their first admitted witnesses. Of 162 operation variants, 96 occur on an
admitted card and 62 occur only on refused cards. Of 3,950 inventoried
forms, 1,474 occur on admitted cards and 2,015 occur only on refused cards.

Thirty-one complete admissions share one source-entry target pattern. The
existing targeted contribution programs apply one keyword or a fixed stat
change with a keyword. Looming Spires needs both parts to win the printed
combat. Toxic Scorpion checks the restricted choice and lethal damage.
The full audit includes six variants whose presentation wraps the same
typed trigger.

Feast of the Victorious Dead and Vastwood Hydra reuse the counter placement
proposal with a public eligible set and positive shares. Feast's life gain
and distribution use the same frozen death count. Vastwood reads the
departed source's retained counters. The printed cases check an empty
selection, a vanished eligible object, and a wrong total. The chooser's
answers apply together and the graph rebuilds the same division without
creating targets.

Indentured Djinn, Truce and Temporary Truce share a bounded draw procedure.
It collects every player's count in APNAP order before the first draw.
Each replacement follows the normal draw planner. Truce grants life using
actual draws, then any life gain that becomes a separate draw follows its
own progress. The printed Lich and Grave-Shell Scarab case checkpoints that
second draw and the Rust root check rejects a forged replacement count.

Resolute Strike offers one controlled Equipment after the fixed pump when
the chosen creature is a Warrior. The recipient root verifies the prior
pump and existing attachment restrictions before offering the same choice.
See the [Vow to Erebor binding finding](oracle-grammar-cutover.md#vow-to-erebors-pump-recipient)
for the additional printed candidate.

The refreshed publication passed all 18,134 cases in Native and independent
PlayerView, including the 15 new printed foundation cases. It retains 8,566
verified set members. The refreshed candidate packs supply all eight new
foundation cards, and 44 support records change only their import status.
The combined Rust inventory adds one independent-root forgery check and
removes no checks. All 27 selected Rust boundary and analysis tests passed,
with the whole-workspace strict Clippy and architecture checks. The CPU
gate measured 36,268 case runs. Four existing set cases exceeded their
budget during the loaded run and passed at one job. The largest repeat
measurement was 5.310 seconds against the six-second limit.

### Simultaneous sacrifices, sampled attacks and more entry effects

The composed IR 124 audit admits 9,621 of 39,245 cards, up 33 from IR 123.
It retains every prior admission and leaves 29,597 compiler refusals and
27 catalog errors. `ChooseAtRandom`, `Repeat` and `Together` have their first
admitted witnesses. Of 162 operation variants, 99 occur on an admitted
card and 59 occur only on refused cards. Of 3,950 inventoried forms, 1,477
occur on admitted cards and 2,012 occur only on refused cards.

Structural Collapse and Perilous Predicament share a bounded battlefield
enumeration, two ordered roles per chooser and one simultaneous move batch.
Structural Collapse also runs its damage after the moves. Nine printed
foundations exercise APNAP, overlapping domains, departure and retained
choices. If a departing Aura changes another permanent's characteristics,
completed roles use historical eligibility for that exact incarnation.
An unfilled completed role stays empty, with bounded public evidence of
any newly eligible permanent. The current chooser still uses the current
board. The independent-root test rejects forged eligibility, incarnation
and chooser evidence.

To the Slaughter needs a caster-graveyard delirium condition and the
fallback creature-or-planeswalker choice. Goblin Welder needs linked
cross-zone targets, and Sands of Time needs a tap/untap snapshot.

Ruhan of the Fomori and Raving Dead sample an opponent through the existing
random outcome. The directed requirement scores legal defender kinds and
respects payments a controller may decline. Fealty to the Realm and
Reclamation provide the two printed declaration controls. Radioactive Man
shares the post-damage life calculation and covers rounding up.

Glistening Dawn reads the land count once for both Incubate instructions.
Furnace Gremlin reads its last-known power. Both reuse the ordinary
Incubator token action and prove the relevant amount in printed cases.

The source-entry restriction against blocking admits all ten exact
creature-target witnesses plus War Squeak. It uses the existing captured
rule and expires at cleanup. Three printed foundations cover a blocked
declaration, distinct Aura and trigger targets, and a new incarnation.
These cases can seed templates for the remaining complete cards with
the same target and rule window.

Frost Lynx, Stensia Innkeeper, Skyline Cascade and Fogwalker are printed
witnesses for another 11-card entry cohort. The existing restriction
follows the selected incarnation to its controller's next actual untap.
The cases distinguish the target's controller changing, one restriction
being consumed, an untap restriction that does not tap its target and a
permanent leaving and returning.

Sparktongue Dragon and Thousand Moons Crackshot reuse paid reflexive
triggers. Pay the parent instruction, announce the companion with its
target separately and capture the exact source for damage. The paired
cases cover making and declining the payment and damage after the
original Dragon has been returned to hand.

Twincast and Reverberate reuse the typed copy and retargeting procedure.
The printed Twincast case checks the opposing spell, the optional new
target decision and the copy's ordinary stack disposition.

The refreshed publication passed all 18,163 cases in Native and independent
PlayerView, including 29 new printed foundation cases. All 36,326 CPU
measurements passed the six-second limit. The slowest took 5.652 seconds.
The published set membership stays at 8,566. The refreshed candidate packs
supply all 17 new witness cards and update 57 import statuses. All 30
selected Rust analysis and boundary checks passed, together with strict
workspace Clippy, the architecture gate and both protocol transcript tests.
The Rust inventory adds three boundary checks and removes none.

The workspace primary run passed 4,680 tests and ignored three. Its one
failure was an outdated assertion that every action had positive
per-item interpreter work. Bounded draws charge actual draws through the
command work budget. The corrected contract also checks the sampled
attack action's implicit trigger source. All 104 rules-crate tests passed
on rerun.

### Fixed life gain after targeted destruction

Appetite for the Unnatural, Invoke the Divine, Natural End, Sanctify,
Solemn Offering and Springsage Ritual compile through one ordered
`Destroy` and `GainLife` shape. The announced target is an artifact or
enchantment and the fixed life amount is two, three or four.

The verified destruction program checks the locked target before either
effect. The ordinary resolution cursor stages destruction and then evaluates
the life proposal against the updated battlefield. The printed cases check
[a departed target](../compliance/cases/foundation/destroy-gain-life/natural-end-departed-target.mtg),
[a legal indestructible target](../compliance/cases/foundation/destroy-gain-life/invoke-indestructible.mtg),
and [removing a life replacement](../compliance/cases/foundation/destroy-gain-life/appetite-removes-life-replacement.mtg).
The target predicate and printed life amount are common template parameters.

### Reusing zone movement, entry effects, counters and spell copy

The packet groups the first refusal candidates by the resolver and state
boundary they share. Its 40 printed foundations use the candidate packs.
Each tested family has a full-card witness audit and paired Native and
PlayerView scenarios.

- Fixed owner-hand returns on entry reuse announcement-time target
  validation and owner-aware relocation. Graveyard exile uses the same
  relocation action with an any-graveyard card domain.
- Targeted entry mill reuses the bounded library move. The printed cases
  distinguish any player, an opponent and a short library.
- Entry effects reuse targeted and group life proposals, ordered life and
  draw, and fixed placement on a controlled creature. Their proofs include
  two opponents, a self-target, an Aura with separate targets, and an
  incarnation that still exists after its controller changes.
- Fixed counters support a single existing kind and a prior placement
  followed by the live counter count. Both rely on existing proposals.
- Fixed private reorder uses the current bounded inspection window.
  Announced player targets remain unresolved until the player choice;
  the later private order decision reconstructs through the existing root.
- Targeted copy uses ordinary resolved spell disposition, entry-triggered
  targets and the one-shot typed delayed registration. The next-cast
  observer checks the producer's own face ability slice.
- Fixed targeted destruction with life gain uses the ordinary ordered
  resolution cursor. The real-card cases cover target departure, a legal
  indestructible target and removal of a life replacement before gain.

The shared modal owner still needs proof for particular partial type
unions and compound moves or destruction before it can reuse the
standalone sequences. Keep the ordinary permanent-card return mode
and the existing Repartee, Eerie and Rally renderer behavior.

The composed audit admits 9,754 of 39,245 ordinary Oracle IDs, up 133 from
IR 124. All 9,621 earlier catalogs retain their hashes. The audit records
29,464 compiler refusals and 27 catalog errors. Of 162 operation variants,
99 have admitted witnesses and 59 occur only on refused cards. The
Lanthanite subtype receives its first admitted witness.

The refreshed corpus passed all 18,203 cases in Native and independent
PlayerView. The 40 new printed foundations use 38 added witness identities.
The refreshed set candidates supply 34, with four in the foundation
candidate file. The verified set pack covers 8,566 cards, and 230 support
records update their import status. Formatting, strict workspace Clippy,
architecture and both protocol transcript checks passed. Of 36,406
process-CPU samples, one existing PlayerView case exceeded six seconds
in the initial run. It passed the single-job repeat at 5.431 seconds.

### Private inspected selection, life exchange, and damage before scry

- Private library selection uses one typed action for both bottom orders.
  Accepting moves and reveals the chosen object before ordering the
  remainder. Declining leaves the full inspected window available to order.
  The targeted cases exercise an empty eligible set, rejection of an
  ineligible card, and a checkpoint in each choice stage. The recipient
  tests check that an opponent sees neither the choice nor hidden positions.
- Life exchange uses both players' original totals to compute the two
  adjustments. A prohibition cancels both. Ordinary life replacements
  operate on the two adjustments, as in the Mirror Universe and Lich case.
  The target selection and minimum difference remain part of the verified
  program. Soul Conduit exercises losing one announced participant.
- Damage followed by scry uses existing proposals and the existing private
  library decision. Recipient reconstruction executes the validated pure
  target and amount instructions to reach the damage order choice. Magma
  Jet checks both checkpoints and Lightning Javelin checks target departure.
- The exact audit found that Lupinflower Village's unrestricted colorless
  ability and restricted white ability reached the same text grouping.
  The renderer gives restricted abilities their own line with the spending
  condition. The printed case exercises paying for a creature and using a
  second Village's inspected selection from a checkpoint.

The pinned ordinary audit admits 9,794 of 39,245 Oracle IDs, 40 more than
the preceding shared batch. All 9,754 earlier admissions remain. It
records 29,424 compiler refusals and 27 catalog errors. Of 162 operation
variants, 100 have admitted witnesses and 58 occur only on refused cards.
Paired life exchange adds the first admitted `TowardPlayer` witness.
The two new action tags share rules IR 125.

All 18,220 cases passed in Native and independent PlayerView. The 36,440
process-CPU measurements were within six seconds, with a maximum of 5.303
seconds. The refreshed set candidates supply all 14 added witness identities
used by the 17 printed foundations. The verified set pack still covers 8,566
cards, and 57 support records update their import status.

### Reusing library effects across trigger and activation owners

The same private inspection action now runs under Heroic, Magecraft,
Constellation, source death, a day-to-night transition and fixed loyalty
activation. Subtype eligibility uses the existing any-subtype predicate,
including the Lesson subtype. The cases exercise self versus opponent entry,
the former controller of a dead permanent, copies of spells and a checkpoint
after day changes to night.

The same bounded mill and scry effects now run during the controller's
upkeep or after an untargeted mill activation. The printed cases cover
Tolarian Serpent with a short library, Skull Prophet tapping to mill its
controller, Hag of Twisted Visions ordering the top after a checkpoint,
and Lifecrafter's Bestiary paying to draw after a creature cast. Lunar
Mystic uses the same controller-cast payment and draw renderer with an
instant filter.

The combined pinned audit admits 9,811 ordinary Oracle IDs, up 17 from
the preceding IR 125 packet, and preserves every prior catalog hash.
There are 29,408 compiler refusals and 26 catalog errors. Ten printed
foundations passed in both Native and independent PlayerView during packet
verification. The remaining whole-card refusals for Tezzeret, Vivien,
Calix and Guru Pathik reach a separate later ability.

The inspected day-change proof starts day by casting Gavony Dawnguard.
The existing preplaced-Daybound setup from `day-night-zero-spells.mtg`
reports an initial recipient root difference when the order-boundary check
is enabled. That reproduction occurs before any inspected choice.

### Modifiers followed by tap changes

Targeted P/T and keyword modifiers can share the current continuous-effect
contribution with a later tap or untap. One target validation supplies the
object for both effects. The controlled-creature form holds one bounded
selection across both passes so the modifiers apply before untapping that
same set. Printed foundations cover reach in combat, a departed target,
a negative modifier followed by a tap, and a group boost with lifelink.

Untapping before a modifier uses the same actions in printed order. The
[Moment of Valor case](../compliance/cases/foundation/modifier-and-tap/modal.mtg)
covers the composed sequence in the first mode, legal destruction prevented
by indestructible, and the second mode destroying an unprotected target.

Together with the library owner changes, the pinned audit admits 9,845
ordinary Oracle IDs, 51 more than the preceding publication. All 9,794
earlier catalog hashes are identical. The audit records 29,374 refusals
and 26 catalog errors. The count of operation variants seen only on refused
cards stays at 58, while two additional schema forms have admitted witnesses.
All 17 new printed foundations passed in both Native and PlayerView. The
refresh changes 59 of 211 sets and 72 support records' import statuses.
All 212 verified playtest packs and their evidence regenerate byte for byte.

### Controlled fights and fixed draw followed by life loss

Plain fights and modifiers before a fight reuse two announced creature
slots and the existing simultaneous damage planner. The second slot binds
its printed controller relation, with separate matching for another
controller and an opponent. A leading modifier applies before both powers
are read. The printed cases cover
[negative power](../compliance/cases/foundation/controlled-fight/negative-power.mtg),
[a departed second target](../compliance/cases/foundation/controlled-fight/other-target-leaves.mtg),
and a [prevention checkpoint](../compliance/cases/foundation/controlled-fight/prevention-order.mtg).
Temur Charm still needs modal source-assignment support. Mage Duel now
reaches its separate cost reduction blocker.

Fixed draw and life loss share ordinary proposals across controller spells,
player-targeted entry and upkeep triggers, and a spell mode. The printed
cases prove that a [replaced draw](../compliance/cases/foundation/fixed-draw-loss/dredge.mtg)
leaves the fixed loss unchanged, that an [Adventure](../compliance/cases/foundation/fixed-draw-loss/adventure.mtg)
uses its separate spell face, and that the [other mode](../compliance/cases/foundation/fixed-draw-loss/modal.mtg)
of Gruesome Realization applies its own effect independently.

The pinned 39,245-card audit admits 9,863 catalogs, including 18 additional
cards, and preserves all 9,845 earlier catalog hashes. It records 29,356
compiler refusals and 26 catalog errors. There are 58 operation variants seen
only on refused cards. All ten printed foundations passed at both boundaries
after the candidate refresh. The refresh changes 46 set audits and candidate
files and 60 import statuses. All 212 verified packs and their evidence
regenerate byte for byte.

### Announced X and ordered group draws

The draw amount can use the announced X for the controller, one required
player target, or every player. Damnable Pact uses the same amount for the
target's draw and life loss. Its printed cases cover zero and a replacement
of the first draw. Prosperity keeps the amount and turn order when two
players replace draws across independent checkpoints. Invoke the Firemind
checks the same announcement binding in both its draw and damage modes.

Fixed group draws reuse the same turn-order program in ordinary activations,
Forecast, entry, death and controller upkeep. Temple Bell, Skyscribing,
Soaring Show-Off and Runed Servitor exercise the distinct printed owners.
Scrawling Crawler and Winter, Misanthropic Guide advance to later abilities.
Howling Golem still needs the combined attack-or-block trigger binding.

The same-IR 39,245-card audit admits 12 additional catalogs and retains
all 9,863 previous catalog hashes. The nine printed cases passed on both
boundaries in focused verification.

### IR 126 fixed coin and draw publication

Two-Headed Giant samples its two uncalled flips as one bounded batch.
The existing chance owner obtains both committed results, and the linked
stat program applies the resulting modifier once. The printed
[heads](../compliance/cases/foundation/fixed-coin-batch/heads.mtg),
[mixed](../compliance/cases/foundation/fixed-coin-batch/mixed.mtg) and
[tails](../compliance/cases/foundation/fixed-coin-batch/tails.mtg) cases
check the outcomes for the same printed attacker.

The combined pinned audit admits 9,876 of 39,245 Oracle IDs. All 9,863
prior admissions remain accepted, with 1,086 unchanged catalog hashes
across the IR version migration. The 13 new admissions include twelve draw
cards and Two-Headed Giant, the first admitted `FlipCoins` witness.
There are 29,343 compiler refusals, 26 catalog errors and 57 operation
variants observed only on refused cards.

The candidate refresh changes 34 set audit and candidate pairs and 37
import statuses. All 212 verified playtest packs rebuild and pass complete
rules-text checks. The analysis packs and vertical slice also verify.
All 12 new printed foundations and all 18,259 corpus cases pass separately
in Native and PlayerView. The largest measured process CPU time is 5.188
seconds against the six-second case limit.

### Temporary activations and fixed artifact token recipes

Fixed targeted pump and keyword activations share the existing snapshot
contribution. The exact 125-card probe moved 29 first blockers and admitted
25 cards. Printed foundation cases cover
[expiry](../compliance/cases/foundation/05-effects/invoker-target-pump-and-trample-expires.mtg),
[a departed target after the source was paid](../compliance/cases/foundation/05-effects/ixalli-paid-target-pump-fizzles.mtg),
[one chosen discard](../compliance/cases/foundation/05-effects/flowstone-discard-target-pump-and-haste.mtg)
and [coven at activation](../compliance/cases/foundation/05-effects/dawnhart-paid-coven-target-pump.mtg).
The Paragons' other controlled creature and color constraints and the
Kamigawa legendary creature constraints can seed templates. The whole audit
also admits seven cards outside the probe through the shared modifier.

Single Powerstones use the existing tapped-entry program. The compiler
matches Clue and Blood by the definition and exact payment and effect,
then reuses the linked token activation. Blood binds the chosen discard
in the same activation as its tap and sacrifice. The three printed
foundations cover [tapped Powerstones](../compliance/cases/foundation/05-effects/entry-creates-tapped-powerstone.mtg),
[paid Clue draws](../compliance/cases/foundation/05-effects/entry-clue-pays-to-draw.mtg)
and [paid Blood draws](../compliance/cases/foundation/05-effects/entry-blood-discards-to-draw.mtg).

The pinned audit admits 9,920 of 39,245 cards, up 44. All 9,876 prior
catalog hashes match. There are 29,299 refusals, 26 catalog errors and
57 operation variants observed only on refused cards. All ten printed
foundations passed in Native and PlayerView. The candidate refresh
changes 30 set audit and candidate pairs and 55 import statuses.
The 212 verified packs and their evidence reproduce exactly. The full
paired corpus passed 18,269 cases per boundary. One Cipher case passed
its CPU limit on the second single-worker remeasurement. The maximum
accepted case time was 5.628 seconds, and all bench board keys match.

### Regeneration receipts and named keyword counters

Regeneration can apply an exact selected shield and record whether it was
used or expired. The same receipt supports the printed Matopi Golem and
Skeleton Scavengers riders. The Native and PlayerView cases cover competing
protections, the affected permanent's controller, and decisions that outlive
a combat or state-based action. Four existing scenarios with simultaneous
shields now include that controller's choice.

Named keyword counters retain placement order through continuous-effect
evaluation, serialization and PlayerView reconstruction. The graveyard
activation cohort admits Daring Fiendbonder, Qarsi Revenant and Scavenged
Brawler. Its cases distinguish refreshing a keyword after ability removal
from preserving the earlier grant.

The pinned 39,245-card audit admits 9,925 catalogs and reproduces all 9,920
prior catalog hashes. The five new candidates leave 29,294 refusals and 26
catalog errors. `WithReflexive` has its first two admitted witnesses, leaving
56 operation variants with refused witnesses only. The 212 verified packs
reproduce. The full corpus passes all 18,286 cases on each boundary. The
three cases over their CPU budgets passed on the first remeasurement.

### Shared targeting, triggers and payment bindings

Mandatory and optional owner-library-top moves share the existing relocation
program. The optional route offers zero or one target and moves only a legal
selection. Fixed attack, entry and death group modifiers share a battlefield
snapshot selector. The observed event fixes when the ability triggers.
The selector preserves source exclusion and controller predicates.

Prospective entry counters use the same compiler effect for fixed and
computed quantities. The program reads the appropriate snapshot for
controller, subtype, existing counters or turn deaths. The counted and fixed
programs retain their existing encodings. Paid-creature spells share the
casting component's pre-payment power for draw or discard.

The pinned audit admits 10,013 of 39,245 Oracle IDs, up 88. It preserves all
9,925 prior hashes and leaves 29,206 refusals, 26 catalog errors and 56
refusal-only operation variants. Native and PlayerView pass all 29 focused
foundations and all 18,315 corpus cases on each boundary. The refresh changes
122 import statuses, and all 212 verified packs and manifests reproduce.
The architecture census retains 355 compiler effect variants.

### Relocation, counter placement and token creation

The next grouped packet reuses fixed owner-aware relocation for graveyard
returns and face-up battlefield exile. The activated and triggered paths
share fixed counter proposals, selected payments and fixed token recipes.
Attack triggers bind their target once and use the existing temporary stat
and keyword effects. The same printer handles fixed targeted life loss in
ordinary and modal programs.

The pinned audit admits 10,155 of 39,245 Oracle IDs, up 142. It preserves
all 10,013 prior hashes and leaves 29,064 refusals, 26 catalog errors and
56 refusal-only operation variants. All 41 focused printed cases pass in
Native and PlayerView. The refresh changes 231 import statuses and all
212 verified packs and manifests reproduce. Both boundaries pass the
full 18,356-case corpus. Four cases pass their CPU budgets on the first
remeasurement.

### Cast, combat and controlled-entry triggers

Fixed cast modifiers share the typed cast observer for source and group
effects. The group can observe a spell that targets its source. Blocking
and becoming blocked use the same temporary stat program with their
own trigger event. Counter placement reuses one proposal for qualified
entry targets, a set with a named keyword and controlled zone arrivals.
Controlled arrivals keep their controller and match overlapping subtypes
once per entrant.

The pinned audit admits 10,215 of 39,245 Oracle IDs, up 60. It advances
24 other cards to later blockers and preserves all 10,155 prior catalog
hashes. All 14 printed cases pass Native and PlayerView. The refresh
changes 78 import statuses and all 212 verified packs reproduce. The full
18,370-case corpus passes in Native and PlayerView.

### Object coin series and named Conjure

Uncalled coin batches bind results to the sampled permanent incarnations.
The shared object-set destruction program uses the tails subset and retains
ordinary destruction protection. A coin redraw keeps the pending object,
previous outcomes and replacement decisions through independent PlayerView
reconstruction.

Named Conjure resolves definitions from the catalog dependency closure and
creates distinct virtual cards with committed creation provenance. A player
can observe exact identities in their own hand. An opponent sees anonymous
counts for matching concealed conjured cards. The compiler reports an
unsupported linked definition as a refusal on the card that needs it.

The pinned IR 127 audit admits 10,219 of 39,245 Oracle IDs. Compared with the
old lowering at the same IR version, all 10,215 prior catalog hashes match.
Rakdos, the Showstopper, Wingsteed Trainer, Emporium Thopterist and Swarm
Saboteur admit. `FlipCoinSeries` and `Conjure` have their first admitted
witnesses. There are 29,000 refusals, 26 catalog errors and 54 refusal-only
operation variants. All six printed cases pass in Native and PlayerView.
All 212 verified packs reproduce and two existing printings change import
status. The full 18,376-case corpus passes on each boundary. Four cases pass
their CPU budgets on the first remeasurement.

### Departure counters, discard modifiers and owner-hand moves

Fixed source counter gains share the existing counter placement proposal.
Death triggers test the departing object's last controller. Sacrifice
triggers use the committed sacrifice, including when a replacement sends the
permanent elsewhere. A controller-discard observer shares the temporary stat
effect for ordinary discards and cycling.

Mandatory battlefield targets share one relocation to the card's owner.
The same lowering serves spells, activations, triggered abilities, modes
and Adventures. The target is checked again at resolution and arrives in
its owner's hand even when a different player controlled it.

The pinned IR 127 audit admits 10,267 of 39,245 Oracle IDs, up 48. It
advances 19 other cards and preserves all 10,219 prior catalog hashes.
The three groups add 15 departure-counter cards, six discard-modifier cards
and 27 owner-hand cards. There are 28,952 refusals, 26 catalog errors and 54
refusal-only operation variants. All nine printed cases pass in Native and
PlayerView after the refresh. All 212 verified packs reproduce and 65
existing printings change import status. The full 18,385-case corpus passes
on both boundaries within its CPU budgets.

### Library-bottom placement and step counters

Announced targets move to the bottom of the owner's library through the
ordinary zone-change planner. Spell, activated, triggered and modal paths
share the checked placement. The printed cases cover an incorrect graveyard
target, a borrowed permanent, replacement of the proposed move, and a
pending mode reconstructed through PlayerView.

Fixed step counters share checked target, battlefield set and player
placements. An untargeted set applies its counter changes simultaneously.
Crystalline Giant supplies the first `PutChosenCounters` witness. Its
placement samples the ordered kinds missing on the bound live incarnation
and produces an ordinary counter change. An empty list of eligible kinds
uses no random draw.

The pinned audit admits 10,301 of 39,245 Oracle IDs, up 34, with 28,918
refusals and 26 catalog errors. The IR 127 comparison preserves all 10,267
prior catalog hashes. All admission and refusal outcomes carry through the
IR 128 change, and 53 operation variants have only refused witnesses.
All 12 printed cases pass in Native and PlayerView. All 212 verified packs
reproduce and 49 existing printings change import status. Both boundaries
pass the full 18,397-case corpus. One case passes its CPU budget on the
first remeasurement on both boundaries.

### Bounded returns, called coins, counted activations and tokens

One bounded target-group relocation returns graveyard cards and battlefield
permanents to their owners' hands. Spell, activated, triggered and modal
owners share the program. The printed cases cover an empty choice, a
sacrificed activation source and a foreign-owned target.

Crazed Firecat reuses the scalar coin call and records the settled outcome
before asking for another call. The printed cases distinguish a losing first
call from a winning prefix and check that the same settled win survives a
checkpoint. The accepted batch also binds fixed permanent counts for ordinary
activations and extends existing fixed token recipes across source entry,
departure, attack, cast and upkeep events. Mistveil Plains combines a
controller count with the existing library placement action.

The pinned IR 129 audit admits 10,375 of 39,245 Oracle IDs, up 74. Bounded
returns add 30, Firecat adds one, counted activations add 14 plus Mistveil
Plains, and fixed token triggers add 28. The comparison keeps all 10,301 prior
admissions. It finds 28,844 refusals, 26 catalog errors and 53 refusal-only
operation variants. All 20 focused cases pass in Native and PlayerView. All
212 verified packs reproduce and 130 earlier printings change import status.
The full 18,417-case corpus passes in both boundaries. The PlayerView run of
one existing case passes its CPU budget on the first remeasurement.

### Optional token triggers and prospective entry

Fixed tokens share the same recipe and entry program across controlled
entry, second draws, source departure and tap events, and counted
activations. Optional creation uses the ordinary resolving controller's
choice. Food creation on departure uses the departing source's last
controller and the existing typed Food definition.

Prospective copy entry retains the prior ordered choices through checkpoints.
The planner applies copied entry choices before later tap and Devour
instructions. A chosen copy source can itself pay the Devour sacrifice,
with the copied values retained from that exact incarnation. General
direct-copy admission still depends on the double-faced token foundation.

The combined IR 129 audit admits 10,435 of 39,245 Oracle IDs. Optional token
triggers add seven, fixed token owners add 46 and the Food departure renderer
adds two. Five more cards share the recovered renderers for compound modal
and blocking-restriction spell bodies. The audit preserves all 10,375 prior
catalog hashes and finds 28,789 refusals, 21 catalog errors and 53
refusal-only operation variants.

All 33 focused cases pass in Native and PlayerView and in the separate
recipient-root audit. The full corpus passes all 18,441 cases on each
boundary. Two existing cases pass their CPU budgets on the first isolated
remeasurement. The publication run supplies all 13 new witnesses from
normalized set rows. The 131 existing printings changed by that refresh
update import status while preserving their card data.

### Larger paper-card cohorts

Eager Trufflesnout and Scream Puff share the same combat-damage trigger
and typed Food creation. The renderer uses the existing combat prefix and
Food definition. The printed case verifies that Food creation requires
combat damage to a player and uses the borrowed attacker's controller.
The pinned audit admits both cards and preserves all earlier catalog rows.

Use one lowering and one verified engine program per shared behavior. Start
with the existing typed operations and widen their exact operands or ability
owners together. Screen the whole card before committing to a cohort so
later unsupported abilities remain visible in the expected admission count.

The pinned regeneration audit identified the following first-refusal
groups. Each count covers a distinct paper Oracle ID with the specified
single instruction. Exact target, cost, event and recipe checks determine
which members can share an implementation.

| Shared engine behavior | Screened first refusals | First slice |
| --- | ---: | --- |
| Fixed target relocation | 239 spells, 160 activations and 147 ordinary source-entry triggers with a single move | Start with the 75 exact mandatory graveyard-to-owner-hand witnesses. Reuse the same move across eligible owners and preserve ownership and target revalidation. |
| Fixed counter placement | 110 activations and 63 ordinary source-entry triggers with one fixed object placement | Share the placement proposal for supported counter kinds and recipients. Keep prospective entry replacements on their own path. |
| Fixed token creation | 103 activations, 65 ordinary source-entry triggers and 21 source-death triggers with one fixed recipe for the controller | Match existing recipes and entry options across proven trigger and activation owners. Check control at the trigger and at resolution where relevant. |
| Temporary modifiers | 24 ordinary source-attack triggers grant a single keyword to one object. Another 19 apply a fixed power and toughness change to a group. | Reuse the snapshot modification and its duration with a checked source or announced target binding. |
| Activation count restrictions | 16 activations count all cards in the activator's graveyard. Five count artifacts the activator controls. | Bind the region, eligible cards or permanents, comparison and threshold in the activation condition. Check eligibility before paying costs and reuse the same predicate for offered actions. Keep mana abilities in the proof so the restriction applies during payment as well as ordinary priority. |

The fixed player-damage screen includes 29 spell-cast first refusals. Fourteen
deal damage to each opponent, and 15 deal it to the original caster. The
first group can share its damage proposal with controlled permanent entry.
The caster group needs a player binding from the cast event that survives
any later change to the spell or its controller. Keep that recipient binding
separate from the first group's existing opponent predicate.

The first damage batch uses the existing opponent proposal for cast and
controlled-entry triggers. The same instant-or-sorcery filter admits the
printed creature modifiers on Balmor and Adeliz. The IR 129 audit admits
17 additional Oracle IDs and preserves all 10,435 prior catalog hashes.
Six printed cases pass in Native, PlayerView and independent root
reconstruction. They exercise a competing opponent cast, noncreature
filtering, entry control, Landfall, a permanent matching both entry types,
and different recipient groups for simultaneous cast triggers.

The nonhand cast observer moves the first refusal on Nico Minoru, Runaway
and Unstable Amulet to their subsequent activated abilities. A printed
nonhand damage case can follow the corresponding library-exile permissions.

The next cast batch records the original caster as one typed player and
uses the existing damage proposal at resolution. It checks spell filters
at observation. The mana-value bound uses announced X, and graveyard cast
triggers use the observed origin. The printed cases include Ruric Thar's
trigger after Counterspell has removed the first spell and Ash Zealot after
Think Twice is cast from hand and then from the graveyard.

The pinned audit admits nine additional Oracle IDs and preserves all 10,452
prior catalog hashes on the standalone cast and entry damage base. All four
printed cases pass on Native, PlayerView and independent reconstruction.
The cardpack version stamp covers the new tagged catalog operands.

The pinned archive has three `UntilAnotherExiled` grants. Furious Rise
and Unstable Amulet share the same mandatory one-card exile and exact
play permission. Furious Rise's trigger reuses the controlled-creature
power query at observation and at resolution. A successful face-up exile
commits one grant for the actor and source incarnation. The grant survives
the source leaving and expires when its card leaves exile or that actor
successfully exiles another top card with the same source. A failed or
redirected attempt preserves the previous grant. The resolver reads one
top position and searches active effects once after a successful arrival.
It retains the public exile incarnation and source incarnation.

Unstable Amulet still needs a tap activation with a player-energy cost.
Superior Foes of Spider-Man has the same duration but also needs an
optional top exile and a mana-value-filtered cast observer. Use a shared
printed compliance template for the first and second arrival once their
hosts can admit. Bind the source, actor and two distinct exile cards.
Keep effective-power rechecks and source departure in their own cases.

Nico Minoru's activated ability needs a sequential exile walk followed by
optional free casting of its exact matching arrival. Keep its authoritative
export gate until the
[sequential exile finding](oracle-grammar-cutover.md#nico-minoru-runaway-exiles-each-card-separately)
is corrected. Amped Raptor and cascade share an existing cast decision.
The eager cascade loop needs bounded work slices before it can serve as
the exile walk.

The relocation and token audit also exposes 271 first refusals with one
fixed power and toughness change until end of turn. Of these, 20 spell-cast
triggers modify their source and seven modify a set of controlled creatures.
Start with cast filters already understood by the engine and use the same
modifier program for each matching trigger. The remaining cast filters
include spells that target the source, which need their own trigger-binding
checks. Other fixed-modifier families include nine source-block triggers
and seven discard triggers. Verify the event operands, controller and
recipient before counting a complete card.

Another 511 paper first refusals have one payment followed by a branch
on that exact payment result. Start with already supported payment kinds
and outcomes. Ten source-attack triggers offer a sacrifice followed by a
temporary modifier. Seven damage triggers offer draw followed by
discard. Six spell-cast triggers offer a mana payment followed by token
creation. Check the announced bindings, accepted and declined branches,
and any replacement effects before widening a payment family.

The compiler-only packets can run in parallel by engine owner. Each packet
checks its exact cohort and representative printed cases in Native and
PlayerView. The combined revision gets one candidate refresh, one full
Oracle audit and one full paired corpus run. Keep the two-foundation cap
for changes to typed runtime or serialized contracts. Record first blockers
removed, complete cards admitted, and previously refusal-only operations
with their first admitted witness as separate results.

#### Batch candidates from IR 129

The combined IR 129 audit finds 53 operation variants with refused witnesses
and no admitted witness. Start new work with one foundation per shared
runtime contract and probe adjacent forms against it. The counts below give
distinct cards with a listed form in the first refused ability. A later
blocker may still prevent full-card admission.

| Foundation | First blockers | Initial scope |
| --- | ---: | --- |
| Sticker placement | 31 across `PutSticker` and `PutStickers` | Compare Aerialephant and Baaallerina for shared placement validation, ticket payment and visible sheet state. Include the single and repeated choices in the first probe. |
| Committed choice results | 21 across `RevealChoices`, `JoinResults`, `Guess` and `Bid` | Start with the hidden choices in Wheel of Misfortune and Menacing Ogre. Examine the existing voting choice owner and the disclosure each card requires. Probe which result consumers can share the checked bindings. Give bidding its own proof of turn order and termination. |
| Bounded iteration and collected results | 9 across `RevealUntilGroup`, `MillUntil`, `EachObject` and `EachPlayer` | Compare Tasha's Hideous Laughter and Helm of Obedience against the existing library cursor. Preserve the rules for each set, stopping condition, zone move and choice owner. |
| Digital card identity and persistent changes | 195 for `CreatePerpetualEffect` alone | Audit existing `Conjure` support first. Probe which perpetual changes can share a stored typed modifier and its identity across zone changes. Extend creation, selection and copying with separate proofs where the identity or visibility changes. |

Prioritize the compiler batches for existing typed relocation, counter,
token and temporary-effect behavior while the first new foundation is in
progress. Probe the full printed cards and rank batches by complete
admissions and by first witnesses for refusal-only operations. Normalize
candidate inputs before building the shared compliance adapter, which
embeds the candidates at compile time. Use one refreshed pack and one full
paired run for the combined batch.

Hull Breach, Spiteful Blow and Stomp and Howl share one destruction
instruction over the union of their announced targets. The published AST
preserves that group. Vizier lowers it to sequential destroy actions. Use one
destruction proposal over the revalidated legal objects, deduplicated by
incarnation. Prove simultaneous observation and the surviving-target case
before admitting the cards through a shared renderer.

The shared lowering reads only the announced target groups and bounds each
selection by the number of groups. It preserves the first occurrence of each
legal object and passes the distinct set to the existing destruction planner.
The printed cases cover a surviving enchantment protected before the move,
a departed target, a creature land announced twice and four independent
target groups. Fumarole and Urgent Necropsy exercise the paid and optional
paths with the refreshed pack.

The same-version comparison admits six additional cards and changes the
previously admitted Fumarole and Urgent Necropsy to one destruction program.
The other 39,237 audit rows are identical. All six focused cases pass in
Native, PlayerView and the separate recipient-root audit. Rules IR 130
allocates the typed target-to-object-set selector.

The combined IR 130 audit admits 10,454 of 39,245 Oracle IDs, up 19 from
the preceding token and entry batch. It retains all earlier admissions,
with 28,773 refusals and 18 catalog errors. Twelve cards share the nontoken
death observer in isolation. Siege Veteran also admits when that observer
is combined with the earlier upkeep counter lowering for its first ability.
Graveborn gains its first admitted subtype witness. The inventory still
has 53 operation variants with only refused witnesses.

The integration batch also includes the shared cast and entry damage
compiler changes. It admits 10,471 of 39,245 Oracle IDs, 36 more than
the preceding published baseline, with 28,756 refusals and 18 catalog
errors. Grouped destruction uses the existing destruction effect with
announced targets as its recipient. All prior IR 130 catalog hashes match
after this change.

The batch passed all 16 focused printed-card cases on both execution paths
and rebuilt all 16 independent recipient roots. The published corpus passed
all 18,455 cases in Native and again in PlayerView. Fourteen temporary
foundation source rows were removed after the normalized set sources supplied
the same printings. The architecture check and strict Clippy passed, and
benchmark board keys stayed unchanged.

### Ordered mana and cast recipients

Counted mana sources are checked in payment order. The recorded assistant
window is applied before accepting retained caster selections. The two
Assist windows settle before the players spend, and residual mana keeps
its exact source. The printed cases cover sacrifices, newly eligible land
counts, and independent restoration across both participants' windows.

The combined IR 130 audit admits 10,484 of 39,245 Oracle IDs. The payer
changes add Spire of Industry, Temple of the False God, Mox Opal and its
digital dependent Quicksilver Lapidary. The caster changes add nine cards.
All 10,471 earlier catalog hashes match. The stamped scratch pack passes
all 21 cases in Native, PlayerView and independent reconstruction.

Scytheclaw Raptor and Adrenaline Jockey share the requirement to test the
captured caster against the active player at observation and resolution.
Roiling Vortex and Tokka & Rahzar, Terrible Twos need the observed spell's
actual mana spent. Scab-Clan Berserker needs the source's renowned state.

Eidolon of the Great Revel and Pyrostatic Pillar have identical typed cast
triggers in the pinned export. Substituting Pyrostatic Pillar in the printed
announced-X case passes on Native, PlayerView and independent reconstruction.
Both cards can use one template for the inclusive mana-value threshold.

### Counted mana, cast damage and combat Food

The composed audit admits 10,486 of 39,245 Oracle IDs, 15 more than the
atomic destruction batch. It preserves all 10,471 prior catalog hashes.
There are 28,743 compiler refusals and 16 catalog errors. Cindervines moves
from its cast trigger to its separate activated body. The existing Food
recipe and source-combat-damage trigger admit Eager Trufflesnout and Scream
Puff through one rules-text renderer.

All 22 selected cases pass in Native, PlayerView and independent recipient
reconstruction with the normalized published inputs. Nine temporary
foundation candidates were removed when the set sources supplied matching
printings. The full corpus passed all 18,470 cases on each path with
16 workers. The two existing cases over their CPU budgets passed on the
first isolated remeasurement. The architecture check and strict Clippy
passed, as did all 72 client-core tests and the two protocol transcript
tests. Benchmark board keys stayed unchanged. Eager Trufflesnout and
Scream Puff share an exact combat damage ability and can reuse its check
in follow-up packets.

The updated audit has 38 first refusals with exactly one announced
graveyard card and one mandatory owner-hand move. Group those by target
predicate and event instead of widening every relocation together. Five
share a type and source restriction on their target. Six other triggers
have a union of target card types. Compare their trigger forms and probe
complete cards before scheduling them together.

### Bounded library, Forecast and repeat top exile

The combined IR 131 audit admits 10,489 of 39,245 Oracle IDs. Helm of
Obedience, Piercing Rays and Furious Rise are the only new admissions.
Rebuilding the preceding compiler at IR 131 preserves every earlier
catalog hash and diagnostic. The inventory grows from 1,515 to 1,517
forms with admitted witnesses. Helm is the first witness for
`Operation::MillUntil`, so 52 operations have only refused witnesses.
Furious Rise is the first witness for `Duration::UntilAnotherExiled`.

All 32 focused cases pass on both execution paths and through independent
recipient reconstruction with the combined candidate pack. The proof also
reuses existing prospective token-entry and counted mana cases. The
Forecast payment proof checks the disclosed hand source, the actual
residual mana provenance and the normal ordered tap payment.

The normalized publication uses the archive printings of Helm of
Obedience from Alliances and Furious Rise from Commander Masters. Its
full Native and PlayerView runs each pass all 18,482 compliance cases.
The published audit matches the candidate audit byte for byte. Protocol
transcripts pass at schema 151 and the board benchmark keys are unchanged.

### Additional turn parts

Eight refused cards contain `AddPhases`, and six reach it in the first
refused ability. The turn snapshot already has phase grants. Its boundary
advance never consumes them, and a grant carries a phase kind without an
anchor or added step. Build the insertion and consumption path in the
existing turn machine and commit it through its normal transition event.
Key grants to the exact turn and phase or step occurrence. Select the
normal successor after the inserted sequence finishes. Keep sequences
internally ordered and take the newest sequence first at a shared anchor.

Start with the anchored extra upkeep cases after the pinned grammar carries
the placement. Prove that the upkeep records and triggers advance on each
actual upkeep, with one draw afterward. Exercise two grants at one anchor
and rebuild the recipient root while the added step is still queued. The
combat cases also need fresh combat state and an untap tied to the
specified combat occurrence. Maintain the first, second and later phase
distinctions through extra parts and skips.
[Oracle Grammar placement findings](oracle-grammar-cutover.md#full-throttle-and-world-at-war-placement).

### Follow-up compliance templates

Use the existing [template admission and mutation gates](rules-development-process.md#61-cards-whose-cases-are-generated).
Bind the printed Oracle ID and the operands read by the checks. A matching
AST is a candidate for substitution, subject to the rest of the card's
abilities preserving the setup and observations.
Use the typed effect and its bindings to select a template and fill its
parameters. Require each instantiated case to pass against its complete
printed card in Native and PlayerView.

| Template candidate | Bindings and observations |
| --- | --- |
| Land entry pumps its source until end of turn | Steppe Lynx, Plated Geopede and Territorial Baloth can share printed base power and toughness plus the fixed modifier. Put one land directly into play under the controller, check the two stat increases, then check expiry. A nonland entry or the opponent's land makes a separate negative control. Keep the pending-trigger source departure as a foundation case. |
| Source entry draws, then discards | Bellowing Crier, Elite Instructor and Icewind Elemental can share a fixed one-card draw and discard setup. Supply cast mana for the printed source and choose the just-drawn card for discard. Verify that the other hand card stays. Both the draw and discard must contribute to the result. Keep the replacement and checkpoint case in the foundation. |
| Optional placement of an inspected land | Raiders' Karve and Mobile Homestead share an attack trigger with identical inspection and placement operands. Bind the printed source and the land's entry status. Check that the inspected land enters and a second library card stays. Lantern of Revealing and Explorer's Scope can reuse the acceptance assertions with their own activation or trigger setup. Keep Lantern's two-stage decline and privacy proof separate. |
| Reveal one card from a private inspected window | Bind the printed source, inspection count, eligibility and bottom order. Commune with Spirits and Adventurous Impulse can reuse selection and deck observations with separate eligible types. Seek the Wilds and Augur of Bolas add an ordered remainder. Keep opponent privacy, declined selection and checkpoint reconstruction in foundation. |
| Fixed damage followed by scry | Magma Jet, Fateful End and Spark Jolt can bind the printed cost, damage, target domain and scry count. Assert the damage once and the final library order. Keep the competing prevention effects and departed target in foundation. |
| Exchange two players’ life totals | Mirror Universe and Magus of the Mirror can share two unequal totals, the sacrifice and the after-state while binding the printed activation timing. Psychic Transfer adds an absolute difference bound. Keep life-change prohibitions, replacements and missing participants in foundation. |
| Move one selected counter | Nesting Grounds and Leech Bonder share a source and a different destination. Put two kinds on the donor and check that the chosen kind moves while the other stays. Bind each ability's activation and target domain. Check Tidus and Rikku against their own targeting and trigger restrictions before adding them. |
| Combat participation with a companion | Bind the printed source and the attack or block declaration. Leave a legal companion unselected to prove the restriction, then select a companion to prove legal participation. Check Flying, Vigilance and Mentor against each card's setup. Keep blockers assigned to different attackers and the attack-only solo-block control in foundation. |
| Creature damage followed by fixed life gain | Bind the printed source, payable cost, damage amount and life gained. Use a printed creature with toughness equal to the damage. Check that it dies and the caster gains the stated amount. Keep the prevention interaction, which leaves the creature alive and still grants the full life gain, in foundation. |
| Sacrifice one artifact or creature to cast | Improvised Club and Artillerize share the sacrifice and damage sequence. Bind mana, damage and target scope, then assert that the selected object left and the chosen damage target was affected. Costly Plunder and Deadly Dispute can share the draw assertions with a separate Treasure expectation. Keep the cross-owner control check in foundation. |
| Discard one chosen card to cast and draw | Bind the printed mana cost, draw count and any added Treasure. Verify the paid card, exact draws and the remaining hand. Keep source exclusion and the private payment checkpoint in foundation. |
| Damage from a creature sacrificed to cast | Fling, Thud and Kazuul's Fury share the amount and target domain. Bind the printed mana, the spell face and the creature's power at payment. Keep the returned incarnation, negative power and target departure cases in foundation. |
| Card flow from a creature sacrificed to cast | Life's Legacy and Tormented Thoughts share the paid creature's power. Bind the casting cost, the creature's power at payment, and either the controller's draw or the target's own discard. Keep the returned foreign-owned creature and independent private-choice checkpoint in foundation. |
| Move one announced card to its owner | Bind the printed spell or trigger, target filter, origin and destination. Use a different controller or graveyard owner where the printed rule permits. Observe arrival under the ownership rule and retain the other candidate. Owner-hand and owner-library-top can share the target setup. Keep target departure after announcement in foundation. |
| Modify a creature after its controller discards | Grisly Survivor, Flameblade Adept and Hekma Sentinels can share one chosen discard and a printed modifier. Bind the source's initial stats, the duration and the exact stat changes. Keep the interaction between cycling and ordinary discards in foundation. |
| Put counters on the source after another permanent dies | Bind the recipient, counter kind and quantity, the departing permanent's type and its last controller. Rising Populace and Malakir Cullblade can share the death setup with different controller predicates. Keep the borrowed permanent and redirected sacrifice in foundation. |
| Modify one creature when the source attacks | Bind the target conditions, fixed stat changes if present and one keyword. The same attack setup covers Pegasus Courser, Aerial Guide and Helitrooper. Trusted Pegasus adds the otherwise eligible attacker that already has flying. Keep the open-target checkpoint and the nonattacking Eel-Hounds recipient in foundation. |
| Create a fixed token with a selected payment | Bind the activation, required payment filter, paid and retained cards, recipe, count and entry state. Icatian Crier and Thraben Standard Bearer can share chosen-discard assertions. Graveyard Marshal and Null Caller can share the exile and tapped-entry assertions. Keep the created Mercenary's activation in foundation. |
| Target player draws and loses life | Sign in Blood, Blood Pact, Harrowing Journey and Painful Lesson can share the target, exact hand changes and life assertions. Bind each printed mana cost, draw quantity and life loss. |
| Land enters tapped at a permanent threshold | Bind the counted type, optional Basic requirement, inclusive bound and printed land. Prepare legal permanents immediately on either side of the threshold and check the entry state. Keep the control, conversion and phasing cases in foundation. |
| Destruction followed by fixed life loss | Despoil and Spreading Rot share land targets and a fixed loss to the controller. Bind the printed spell cost, target type, regeneration policy and loss. Keep the changed controller and prevented destruction in foundation. |
| Copy counters when their holder dies | Dockworker Drone, Parish-Blade Trainee, Spiteful Squad and Star Pupil share a required controlled creature target. Bind the source and its printed starting counters. Check each added quantity alongside counters already on the recipient. Keep the returned donor and illegal target in foundation. |
| Repeat an announced modal effect | Bind each occurrence's ordinal and target group independently. Fiery and Verdant prove that the same mode can affect two distinct objects. Check the resulting mutations for each occurrence and the outcome of the remaining mode. |
| Fixed draw and life loss on entry | Bind the printed cost, draw count and life loss. Phyrexian Rager, Dusk Legion Zealot and Phyrexian Gargantua can share exact hand and life checks. Keep departure and upkeep scope as separate foundation assertions. |
| Fight between two announced creatures | Bind the printed spell and both control relations. Check simultaneous damage and which creatures survive. Keep negative power, prevention ordering and target departure in foundation. |
| An announced player draws and loses life on entry or upkeep | Vault Plunderer and Bloodgift Demon can share the target and the exact draw and life assertions. Bind announcement on the stack and supply the printed event in each setup. |
| Pay an untap-symbol cost | Farmstead Gleaner, Safehold Sentry and Merrow Wavebreakers can share a ready, tapped source and an assertion on its printed effect. Bind the cost, target and effect separately. Keep the readiness, stun and payment checkpoint cases in foundation. |
| Choose a pile from a public library window | Bind the spell or entry trigger and the roles of the spell controller and opponent. Use the same partition, selected pile, hand delta and graveyard checks for Fact or Fiction, Sphinx of Uthuun and Steam Augury. Keep chooser departure and recipient-root reconstruction in foundation. |
| Deal damage to creatures outside a subtype | Bind the shared damage amount and the excluded subtype on Fiery Cannonade and Breath Weapon. Check an affected creature and one from the excluded subtype. Keep the Changeling and source-attribution assertions in foundation. |
| Fixed entry damage to an announced target | Trial of Zeal, Meteorite and Galvanic Arc can share the chosen target, amount and surviving second object. Bind the source's entry method and type. Keep the preventing effect that names the original source in foundation. |
| Source returns when a controlled subtype enters | Trial of Knowledge and Trial of Strength share a Cartouche predicate. Teeming Dragonstorm and Roiling Dragonstorm share a Dragon predicate. Bind the printed source, triggering subtype and owner. Keep the borrowed source and simultaneous entry checkpoints in foundation. |
| Land mana follows current abilities | Reflecting Pool and Harvester Druid can share a controlled producer and a refused color. Bind each printed activation cost. Star Compass and Naga Vitalist can share controls for the qualifying land scope. Keep mana replacements and cycles in foundation. |
| Choose an adjustment for each current counter kind | Quarry Hauler and Dramatist's Puppet can share one target with two different counter kinds. Bind the source and the choices. Check the resulting counts and keep the empty inventory and departed target in foundation. |

Add further instances to the card packets after the relevant foundation
lands. Qualify cases with extra triggers, choices or replacement effects
against the same setup before claiming them.

Raiders' Karve and Mobile Homestead need an optional battlefield offer
with no second placement option. Reuse the one-card receipt and the
source-attack trigger. The open offer retains one candidate and completes
on either answer. Mobile Homestead also needs its independent Mount-based
haste predicate. Explorer's Scope and Into the Wilds are alternate
witnesses for the same inspection and offer with their own trigger or entry
tap policy.

Leech Bonder needs the existing distinct-target relation combined with
creature predicates. Its untap-symbol cost has 18 pinned witnesses, including
Farmstead Gleaner. Extend source-symbol payment once and cover the tapped
source, creature readiness and payment being committed before resolution.
The counter choice itself uses the Nesting Grounds continuation. Goldberry
needs simultaneous multi-kind transfer and a paid-result receipt for the
separate conditional draw ability.

`DuplicateCounters` appeared on 39 refused cards and in 28 first refused
abilities. Dockworker Drone and the three other exact witnesses now copy
all counters from the departed source to one validated target under rule
122.8. The action bounds the existing retained bag, visits each kind in
order and stages the placements together. It reads no other permanents and
stores no new snapshot. The foundation cases cover two kinds on a donor that
returns, an invalidated target and a target with the wrong controller.

The retained counter guard covers Iron Apprentice and the fixed copy to a
selected creature on Host of the Hereafter and Scolding Administrator.
Variants that store the bag for a later activation or do not use this target
selection still need their own bindings. Counter placement replacement and
prohibition need a shared owner. Aven Courier's missing-kind choice uses a
separate selection over current permanents.

Rules 122.3 and 704.5q counter cancellation now reuse the existing
state-based battlefield scan. Survivors lose the equal counts and triggers
observe the staged subtraction. A departing permanent retains its pre-action
counters under rule 704.8. The printed cases cover equal and unequal counts,
the later death of a survivor, simultaneous Young Wolf and counter-bearing
deaths, regeneration and replacement exile. The Summon: Choco/Mog overlap
also preserves sacrifice when lethal damage offers a competing destruction.
The checkpoint proof covers a live regeneration shield and the exact
pre-action damage and counter bag.

Keep the following foundation dependencies visible while the first packets
are staffed. `ModifyEvent` replacements such as Doubling Season need a
shared proposal and replacement owner. Multi-source `DealDamageFromEach`
needs a replacement-aware damage batch and must agree with the mixed payment
transaction's lookback rules. [Public library piles](#public-library-piles)
start with Fact or Fiction.

The IR 119 inventory finds `CreateEmblem` on 92 refused cards. Chandra,
Awakened Inferno's loyalty ability iterates over opponents and assigns one
emblem to each bound opponent. Its nested damage ability already has an
[opening emblem proof](../crates/vizier-compliance/src/variant_emblem_tests.rs). Generalize
that definition binding so the catalog compiles the nested AST and the engine
can create the marker through its ordinary object-created event. Rebuild the
command zone from public handles and verified emblem definitions. Check that
each opponent owns and controls their emblem, that the marker survives
Chandra leaving, and that its source deals damage only at its controller's
upkeep. Give static emblem abilities a separate follow-up for command-zone
contributions.

### Named virtual cards and perpetual modifications

The pinned audit contains 32 triggered occurrences of a named card being
conjured into hand and seven activated occurrences. Fourteen triggered
bodies consist of that instruction alone. Five use an ordinary
source-entry event. Dragonfly Pilot names Dragonfly Suit, whose printed
definition is already in the verified pack. Wingsteed Trainer adds a
second event owner to the same creation and names Stormfront Pegasus.

Named Conjure already uses a bound printed definition, virtual identity
and creation provenance. Its independent root proof covers public creation
sources and matching concealed cards. Spellbooks can reuse the creation
after proving their selection and linked-definition receipts.

The IR 131 audit still finds `CreatePerpetualEffect` in 195 first
refusals. Nineteen triggered abilities have one instruction with a pump
as their only perpetual change. They include source, event object,
announced target and zone-set bindings. Start with fixed source-directed
changes such as Perennial Gravewarden's entry trigger and Accident-Prone
Apprentice's cast observer. Use the same stored effect with verified
existing observers when the entire printed card admits.

Bind the stat change to the card's durable identity. Prove that it
carries through a zone change and that the recipient derives it for
eligible visible cards. Test the separate effect on a copied card and
the public result after an intervening hidden zone. Tomakul Phoenix
additionally needs the exact graveyard arrival from its own death event.
Keep that binding and Dina's conjured-result binding as subsequent
witnesses for the same lifetime after their exact object receipts can be
verified. Treat a grant of an ability or a change of base stats as a
separate layer interaction.

### Public library piles

The IR 118 inventory has 17 `SeparatePiles` faces. Nine reveal a public
library window. The first three reveal the top five cards, or the whole
library when it is shorter. Put the chosen pile into hand and the other
into the graveyard.

| Card | Separator | Pile chooser | Entry point |
| --- | --- | --- | --- |
| Fact or Fiction | Chosen opponent | Spell controller | Spell resolution |
| Sphinx of Uthuun | Chosen opponent | Ability controller | Source enters |
| Steam Augury | Spell controller | Chosen opponent | Spell resolution |

Reuse the bounded top-region selector and public reveal proposal. Snapshot
the live library window once. Piles contain the same objects in the same
zone until the choices finish. An unanswered partition uses a grouped
selection of zero through the window length. Retain the selected subset and
derive its complement in original window order. The second answer selects
one of two labels through the existing scalar decision interface, including
an empty pile. Ordinary object selection requires a fixed count and holds
one answer. The inspected library placement route offers or moves individual
cards. The combat partition route applies combat restrictions. The shared
pile action therefore needs a typed continuation and two typed result sets.
Bind both moves to the original reveal and partition results. Check the
unchosen movement's exact reference to the first move before normalizing
it to the retained complement.
[Rule 700.3](../research/snapshots/magic-comprehensive-rules-2026-08-07.txt#L3227)
· [Rule 701.20](../research/snapshots/magic-comprehensive-rules-2026-08-07.txt#L3440).

In the first packet the reveal holds at most five live references, the
partition needs at most five membership bits, and the chooser has two
answers. A real command validates the submitted subset without enumerating
all partitions. Fact or Fiction and Sphinx of Uthuun nominate an opponent
before the partition. Steam Augury partitions before nominating an opponent
to choose. Derive eligible opponents from the current game. If the nominated
opponent leaves before answering, reassign that choice and keep any completed
partition.
[Rule 117.2e](../research/snapshots/magic-comprehensive-rules-2026-08-07.txt#L946)
· [Rule 608.2c–d](../research/snapshots/magic-comprehensive-rules-2026-08-07.txt#L2791)
· [Steam Augury ruling](https://mtg.wtf/card/pio/244/Steam-Augury#rulings)
· [Rule 800.4g](../research/snapshots/magic-comprehensive-rules-2026-08-07.txt#L6443).

A recipient root binds the resolving source and the publicly revealed
window by owner, depth, definition and recipient handle. The library owner
can differ from the current chooser. Rebuild the reveal and the opponent
nomination from the pinned program. Validate the disclosed partition against
the original separator and derive both piles from its retained membership
before accepting the current chooser's answer. Verify stage authority
separately from library ownership. Keep the sixth card concealed. Reject
forged windows, roles, membership and prior answers.

Submit the chosen and unchosen references through the ordinary zone-change
planner. Future riders must read the committed destination-qualified
receipts. The owner orders cards entering their graveyard together. The
printed foundation cases cover both role orders, a short library, an empty
pile, an opponent's departure after partition, the source-entry trigger, and
graveyard order. The PlayerView run rebuilds its executable recipient roots
at each boundary. Graveyard redirection still needs a linked printed witness
such as Rest in Peace.
[Rule 404.3](../research/snapshots/magic-comprehensive-rules-2026-08-07.txt#L2038).

The other six public faces build on the same partition:

- Sphinx of Clear Skies uses a Domain count of up to five on combat damage.
- Unesh, Criosphinx Sovereign reveals four and first needs its independent
  Sphinx cost reduction.
- Epiphany at the Drownyard reveals X plus one. Its arbitrary legal window
  needs bounded validation without enumerating a powerset.
- Truth or Tale chooses one card from the chosen pile and orders all
  remaining revealed cards at the bottom.
- Jace, Architect of Thought chooses a hand pile from three and orders the
  other pile at the bottom as a loyalty ability.
- Intrude on the Mind creates a token and counts actual graveyard arrivals.
  [Oracle Grammar receipt finding](oracle-grammar-cutover.md#graveyard-arrivals-after-separating-piles).

Riddles in the Dark has a controller-only look followed by face-up and
face-down piles. The other seven faces use a different input zone. Boneyard
Parley, Split the Spoils and Brilliant Ultimatum partition exact exile
arrivals for reanimation, hand and graveyard movement, or immediate play.
Death or Glory partitions current graveyard creatures for exile and return.
Liliana of the Veil, Do or Die and Fight or Flight partition battlefield
objects for sacrifice, destruction or an attack restriction.

### Choosing existing attachments

The pinned audit found 14 faces with `AttachChosen` in a refused ability.
Resolute Strike now admits. The other 13 audit rows remain unchanged. It uses one
optional controlled Equipment and the same announced target for its pump,
subtype gate and attachment. Vow to Erebor has the same shape with an untap
prefix after the [pump target is corrected](oracle-grammar-cutover.md#vow-to-erebors-pump-recipient).
The resolving program uses an existing bounded object selection. The chooser
sees controlled Equipment that can legally attach to the host. A fresh
recipient root verifies the existing pump's source, controller, locked target,
values and duration, then runs the instruction prefix without applying it
again. The selected Equipment uses the ordinary attachment relation owner.
Both printed foundations pass Native and independent PlayerView verification.
They cover the post-pump checkpoint, reattachment, the non-Warrior gate, and
the absence of a choice when only an opponent controls Equipment.

Beatrix, Loyal General and Battlefield Improvisation choose any number of
controlled Equipment for one announced target. Armed and Armored also chooses
its host during resolution. Heavenly Blademaster includes controlled Auras.
These require a simultaneous attachment batch and the choosing controller's
timestamp order under CR 608.2f and 613.7m. Nahiri, Heir of the Ancients and
Nahiri, the Lithomancer use a created host. Yuffie first changes control, and
Unexpected Request follows the attachment with a delayed detach. Gilgamesh
uses the Equipment that actually entered from the inspection. Zack Fair and
Cass use the retained pre-departure attachments. Bruna combines existing
Auras with Aura cards entering from hand and graveyard.

## Random choice

The schema 239 audit reports 18 refused cards containing
`Operation::ChooseAtRandom`. The form is in the first refused ability of
13 cards, with ten player domains, two fixed number domains and one color
domain.

Ruhan of the Fomori and Raving Dead share the same combat-opening AST.
Resolution samples the trigger controller's participating opponents in the
game's player-ring order. A bounded selection commits the ordinary random
event and installs the existing directed attack requirement in the same
transaction. The public effect retains its exact source incarnation and
chosen player through independent recipient reconstruction. The combat-end
transition removes the requirement. The sampler adds no prompt or retained
random state beyond the existing event and effect. Raving Dead additionally
reuses the source combat damage player capture and fractional life-loss
arithmetic, measured against that player's current life at resolution.

The [printed Ruhan case](../compliance/cases/foundation/random-combat-attacker/ruhan-sampled-defender.mtg)
checkpoints after the sample. Its
[other-defender control](../compliance/cases/foundation/random-combat-attacker/ruhan-other-defender.mtg)
rejects a different player. The
[Raving Dead case](../compliance/cases/foundation/random-combat-attacker/raving-dead-postdamage-life.mtg)
selects the other opponent and distinguishes rounding down after damage.
Use this setup to template later printed cases with the same trigger and
directed output.

| Remaining first-refusal forms | Distinct requirements |
| --- | --- |
| Territorial Hellkite | Exclude a player this incarnation was declared attacking during the controller's last combat, then tap on an empty domain. Existing combat state retains only the current combat's controller–defender aggregate. The permanent record retains only its last declared attacker turn. Support needs a bounded public last-combat receipt that survives empty combats, control changes and recipient reconstruction. |
| Ursine Monstrosity | Mill first, then sample and direct the attack. Its graveyard distinct-card-type pump and indestructible use their own subsequent duration effects. |
| Zaffai, Thunder Conductor and Indoraptor, the Perfect Hybrid | Sample an opponent for damage with separate earlier conditions or player-specific sacrifice. |
| The Ruinous Powers and Wildfire Devils | Route the sampled player through the correct library or graveyard and preserve the subsequent exile/play or copy permissions. Wildfire Devils samples all participating players. |
| Maddening Hex | Retain the die roll and damage before choosing another opponent for the Aura attachment. |
| Scrambleverse | Sample independently for each permanent over all participating players and settle the control changes together. |
| Haktos the Unscarred and Tibalt's Trickery | Sample a fixed number. The former needs a durable entry receipt used by protection. The latter uses the number for mill before its reveal and cast sequence. |
| Opulent Clomper | Sample a missing color and add it indefinitely to this permanent. |

Knight Rampager's opening trigger shares the random directed attack shape
under a presentation wrapper. Its earlier keyword refusal and its separate
death trigger's announcement-time random target need independent admission.

## Copying the next spell cast this turn

The pinned `CopyOnStack` inventory has 24 cards with a nested cast-trigger
registration. Thirteen share a controller-scoped, end-of-turn registration
for the next instant or sorcery with a direct copy payload. The exact
re-audit compiles Doublecast, Teach by Example, Galvanic Iteration and
Pigment Wrangler // Striking Palette. The other 20 rows are unchanged.
Pigment Wrangler needs prepared-spell evidence before any promotion.

The existing delayed registration retains the resolved producer and its
controller. The qualifying cast supplies the trigger cause and the exact
observed spell. The checked producer and companion consume the registration
on that cast and use the existing copy and new-target choice.
[Doublecast](../compliance/cases/foundation/next-spell-copy/doublecast-first-matching.mtg)
covers the owner and spell-type filters, the checkpointed target choice,
and a later matching cast. The
[Mountain Titan control](../compliance/cases/foundation/next-spell-copy/mountain-titan-repeats.mtg)
keeps its registration for two qualifying casts.

Mode, chapter, activation and effect-prefix owners are separate follow-ups
among the nine remaining direct forms. The two variable counts bind
announced X or commander cast history. The other eleven registrations include
mana-value limits, other spell types, different payloads, or recurring and
indefinite lifetimes.

## Copying a spell captured by a cast trigger

A cast observer binds the exact public stack incarnation through its event
capture. `CopyOnStack` uses that captured reference and the existing typed
stack-copy action. Its controller can keep the original targets or select new
ones with the copied X, modes and target-group structure. The optional
instruction uses a separate public resolution prompt ahead of the copy
program. Declining bypasses it, while acceptance can lead to the same
target continuation as the mandatory copy.

[Double Vision](../compliance/cases/foundation/06-stack/observed-spell-copy-after-counter.mtg)
copies Lightning Bolt after Counterspell removes the original. The
[Wizards ruling](https://magic.wizards.com/en/news/feature/core-set-2021-and-jumpstart-release-notes-2020-06-20)
confirms the copy uses the last-known stack incarnation. Owlin
Spiralmancer exercises both the
[permanent spell copy](../compliance/cases/foundation/06-stack/optional-copy-permanent-spell.mtg)
and the
[two sequential decisions](../compliance/cases/foundation/06-stack/optional-copy-retarget.mtg).
[Swarm Intelligence](../compliance/cases/foundation/06-stack/optional-copy-declined.mtg)
can decline without using a cast ordinal. All three cards compile with the
shared operation. The pinned audit reports 10,931 compiled cards, 28,298
compiler refusals and 16 catalog errors. All 10,928 previous catalog hashes
match.

The audit finds `CopyOnStack` in 221 refused cards, including 157
whose first refusal contains the form. Remaining cast triggers using one
copy with optional new targets include conjunctions over cast origins, a
per-turn trigger limit, an intervening condition, and subject filters for
card properties and announced targets. The runtime already records a
per-ability once-per-turn limit, now shared with cast observers. The
audit before that change found 97 single-reading cards whose first refused
ability had `TriggerLimits { per_turn: Some(1), total: None }`, including
11 direct spell observers. Other trigger events and unsupported operands
still need individual review.
Count expressions and copy exceptions belong to the copy instruction. The current target prompt
accepts either keeping a whole target group or supplying a legal selection
of the same size. The separate case of retaining an illegal original
target while changing another target in that group remains open.

## Targeted stack copies

The IR123 inventory has 167 first refusals containing
`Operation::CopyOnStack`, out of 233 refused cards containing the form.
The largest direct bodies are 26 triggered, 19 activated and six spell
abilities. Another 19 are triggered payment branches. The binding of the
object to copy separates these groups as much as the copy count or the choice
of new targets.

Twincast and Reverberate choose one announced instant or sorcery spell,
copy it once and allow new targets. The
[Twincast Foundation case](../compliance/cases/foundation/targeted-spell-copy/twincast-opponents-spell.mtg)
checks copying an opponent's spell and choosing new targets after a
checkpoint. Both spells reuse the existing `CopyTargetSpell` resolution
action and its current continuation.

Reiterate shares this target and copy shape. The copy action uses ordinary
spell disposition with the source spell's recorded buyback election. The
[paid](../compliance/cases/foundation/targeted-spell-copy/reiterate-paid-buyback.mtg)
and [declined](../compliance/cases/foundation/targeted-spell-copy/reiterate-unpaid-buyback.mtg)
cases prove each destination while the original and copied spells still
resolve.

Dualcaster Mage and Naru Meha use the same verified copy action on an
unconditional source-entry trigger. The
[Dualcaster case](../compliance/cases/foundation/targeted-spell-copy/dualcaster-entry-copies-opponents-spell.mtg)
retargets an opponent's spell copy and retires its completed trigger. The
[Naru Meha case](../compliance/cases/foundation/targeted-spell-copy/naru-meha-excludes-opponents-spell.mtg)
checks that a spell with another controller is excluded before target selection.

| Remaining operand or event | Distinct requirements |
| --- | --- |
| Another spell controller copies | Meletis Charlatan must give the copy and its new-target choice to the target spell's controller. |
| Additional activation gates | League Guildmage and Izzet Guildmage bind mana value. Kitsa binds a source power floor. Sigil Tracer and Rootha bind activated costs. |
| Cast event instead of announced target | Chandra, Hope's Beacon needs the once-per-turn trigger gate. Other captured spell copies need subtype, Adventure, and cast-origin filters. |
| Copies of abilities | Lithoform Engine, Abstruse Archaic and others need ability targets or the exact activated or triggered object. |
| Quantity, exceptions and follow-through | Radiate needs one copy per different legal target. Double Major removes legendary from the copy. Narset's Reversal also moves the original. |

## Double-faced token copies

The printed Dance of Many and Kessig Prowler probe exposes a shared engine
gap. The original Prowler transforms into Sinuous Predator. The token pays
and resolves the same ability but keeps its front face in Native and
PlayerView. The current token substrate retains only the active copiable
values of the source.

Seven direct token-copy cards pass the initial single-face cases. Hold their
admission while extending the shared copy substrate to preserve the physical
double-faced identity and the copiable values for both faces. Reuse verified
face pairs when the source has no copiable overlays. Preserve the relevant
values through checkpoints and other copy effects. Start the printed proof
with Dance of Many and Cackling Counterpart. Include a modal pair and a later
copy overlay before declaring the shared boundary complete.

The manifested Prowler control exposes another engine gap. Its copied
face-down values produce the expected 2/2, but a sentinel name resolves to
a real catalog name in both Native and PlayerView. The copy must retain the
absence of a name through matching, rules text and recipient projection.
Track this alongside double-faced copying before admitting the general
direct-copy cohort.

## Regeneration riders

Matopi Golem and Skeleton Scavengers share the `WithReflexive` rider for a
successful self-regeneration. The counter instruction uses the original source
incarnation, and the ability controller comes from the activation that created
the consumed shield. Skeleton Scavengers pays one generic mana for each current
+1/+1 counter. The printed foundation cases check the paid and rejected amounts,
lethal destruction, a competing Death Ward shield and cleanup expiry.

Soldevi Sentry also announces one opponent. Its linked draw offers that player
the decision, even when the activation belongs to a different seat. The native
shield-use event identifies the consumed effect and its original activated
stack occurrence. Independent roots can already retain such an occurrence in
`SemanticAbilitySnapshot`. The queued and stacked trigger also needs checked
public evidence linking this exact occurrence to shield use. An editable graph
could substitute a different shield from the same Sentry with a different legal
opponent. The optional decision and draw must both derive from the checked
activation. Keep this card refused until paired coverage proves the authorized
three-player result and rejects the substitution.
