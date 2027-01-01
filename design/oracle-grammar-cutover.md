# Oracle Grammar integration

Status: active

Oracle Grammar supplies the canonical Magic source AST. The Magic content
compiler lowers validated `oracle_ir` into Vizier's typed effect IR and linked
definition tables. Official cards, local Oracle authoring and compilation of
Oracle source in compliance all use this boundary. The runtime executes
verified programs from the catalog. The game-independent boundary is
`ProgramIr`, whose queries, actions and contributions are supplied by each
game. [Architecture](spec.md#6-typed-effect-ir-and-rule-programs) ·
[Compiler contract](oracle-compiler.md).

## Oracle Grammar 0.36.1

The [pinned release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s248-g0.36.1-r4)
keeps AST schema 248, Oracle IR 0.25.0, Oracle IR Contract 0.28.0 and
the December 19 [source snapshot](../research/snapshot-manifest.json).

Retribution identifies the other creature from the opponent’s choice.
Planetarium of Wan Shi Tong requires the look and limits the optional
cast to once each turn.

[Rift Elemental](https://github.com/vishvananda/oracle-grammar/issues/186)
remains unsupported. The second counter payment selects suspended cards
in shared exile and omits the owner restriction. Keep that payment closed
until the exported filter checks the activating player’s ownership and
both execution paths verify the choice. Test an opponent’s suspended
card separately from a permanent that player owns and the activator
controls.

[Anowon, the Ruin Thief](https://github.com/vishvananda/oracle-grammar/issues/187)
counts damage sources in the exported mill amount. Keep it unsupported
until the reading sums qualifying combat damage to each player. A single
Rogue dealing two damage must mill two cards. If only the second is a
creature card, the controller must draw once.

[Quintorius, Loremaster](https://github.com/vishvananda/oracle-grammar/issues/188)
has an immediate casting choice in the export. The printed ability grants
permission through end of turn. Keep that ability unsupported until the
permission survives resolution and expires at the right time. Check the
free cost and the replacement for a spell going to a graveyard.

## Oracle Grammar 0.36.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s248-g0.36.0-r4)
uses AST schema 248, Oracle IR 0.25.0 and Oracle IR Contract 0.28.0.
The December 19 [source snapshot](../research/snapshot-manifest.json)
is unchanged. The new grammar changes the readings of 41 of the
34,896 faces in the snapshot.

Explicit doubling has a separate change that preserves signed power
and toughness. An ordinary calculated bonus still uses a pump.
Kindle the Carnage requires the first discard. Chapter III of The Eleventh
Hour replaces the copied creature's creature types with Alien.

## Oracle Grammar 0.35.2

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s247-g0.35.2-r4)
keeps AST schema 247, Oracle IR 0.24.0, Oracle IR Contract 0.27.0 and
the December 19 [source snapshot](../research/snapshot-manifest.json).
Four of the 34,896 face readings changed since 0.35.1.

- Coin of Mastery reads the counter amount from the event subject.
- Eye of Duskmantle includes the life payment in the casting permission.
- Bre of Clan Stoutarm and Solstice Revelations refer to the cards
  exiled by their own instructions.

## Oracle Grammar 0.35.1

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s247-g0.35.1-r4)
keeps AST schema 247, Oracle IR 0.24.0 and Oracle IR Contract 0.27.0. The
[snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.35.0, 14 of 34,896 faces have a changed
reading. The release closes the issues
[160](https://github.com/vishvananda/oracle-grammar/issues/160) to
[172](https://github.com/vishvananda/oracle-grammar/issues/172).

- Arthur, Marigold Knight and Shredder, Shadow Master return or sacrifice
  at the end of combat without a second duration.
- Dog Umbra gives umbra armor to the Aura and not to its host.
- Trove of Temptation keeps the number of creatures that must attack.
- Vindictive Triumph exiles the permanent that came back.

## Oracle Grammar 0.35.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s247-g0.35.0-r4)
uses AST schema 247, Oracle IR 0.24.0 and Oracle IR Contract 0.27.0. The
[snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.34.1, 5 of 34,896 faces have a changed
reading; the other faces change only in the schema number and in an empty
field of each triggered ability. The release closes the issues
[156](https://github.com/vishvananda/oracle-grammar/issues/156) to
[159](https://github.com/vishvananda/oracle-grammar/issues/159).

- `PlayersAttackedAlone` tests a player that exactly one creature attacks
  (Jiang Yanggu, Alone and Yuriko, Blade of the Mighty).
- A triggered ability states an exception to its check on resolution. The
  ability of Gilded Drake resolves although its target became illegal.
- Tiana, Ship's Caretaker asks at the beginning of the next end step.
- The card that Vraska, the Silencer returns keeps its abilities.

## Oracle Grammar 0.34.1

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s246-g0.34.1-r4)
keeps AST schema 246 and uses Oracle IR 0.23.1 and Oracle IR Contract 0.26.1.
The [snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.34.0, 10 of 34,896 faces have a changed
reading. The release closes the issues
[152](https://github.com/vishvananda/oracle-grammar/issues/152) to
[155](https://github.com/vishvananda/oracle-grammar/issues/155).

- "During your first, second, or third turns" also tests that it is the turn
  of that player (Serra Avenger, Jace Reawakened, Spider-Man 2099, Starting
  Town, Captivating Crossroads).
- "Its owner may play it" with an added cost permits a land play too (Elite
  Spellbinder, Zero, Invasion of Gobakhan).
- Cover of Winter prevents damage one time for each source.
- Anya, Merciless Angel reads the starting life total of the counted player.

## Oracle Grammar 0.34.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s246-g0.34.0-r4)
uses AST schema 246, Oracle IR 0.23.0 and Oracle IR Contract 0.26.0. The
[snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.33.0, 8 of 34,896 faces have a changed
reading; the other faces change only in the schema number. The release closes
the issues [146](https://github.com/vishvananda/oracle-grammar/issues/146) to
[151](https://github.com/vishvananda/oracle-grammar/issues/151).

- `GraveyardDirectlyAbove` tests the card directly above another one (Death
  Spark, Krovikan Horror). `GraveyardPosition` counts cards anywhere above it.
- "A creature dealt damage this way" is each creature that the result damaged
  (Jaya Ballard, Ballista Wielder).
- Debt of Loyalty changes the control only when the creature regenerates.
- Tectonic Giant chooses one of the exiled cards without a payment.
- Selective Adaptation takes as many of its choices as it can.
- Each player for whom a target was chosen sacrifices it (Vaevictis Asmadi).

## Oracle Grammar 0.33.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s245-g0.33.0-r4)
uses AST schema 245, Oracle IR 0.22.0 and Oracle IR Contract 0.25.0. The
[snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.32.1, 39 of 34,896 faces have a changed
reading; the other faces change only in the schema number. The release closes
the issues [122](https://github.com/vishvananda/oracle-grammar/issues/122) to
[145](https://github.com/vishvananda/oracle-grammar/issues/145).

- "If that creature dies this way" counts the moved cards that are in a
  graveyard (Kalitas, Kaervek's Purge). A creature that a rule exiles did not
  die.
- "That card" of a mill is played or returned from the public zone that it
  went to (Tablet of Discovery, Ark of Hunger, Locke, Sivriss).
- `AtAnnouncement` holds a condition of a target that counts only while the
  ability is activated (the five Keepers).
- `DistributionUpTo` lets a player distribute fewer than the number
  (Lathiel).
- `SameCard` names the card of the event in an event history, whoever cast it
  (Study Hall, Opal Palace, Myth Unbound).
- `ShuffleExcluding` keeps the named cards out of the shuffle.
- "It becomes an enchantment" sets the card types (Opal Acrolith).
- "The rest" leaves out the card that the search stopped at (Jodah).
- An amount "for each {R}{R}" repeats the effect (Bladecoil Serpent).

## Oracle Grammar 0.32.1

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s244-g0.32.1-r4)
uses AST schema 244, Oracle IR 0.21.0 and Oracle IR Contract 0.24.0. The
[snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.32.0, five of 34,896 faces have a changed
reading. The release closes the issues
[118](https://github.com/vishvananda/oracle-grammar/issues/118),
[119](https://github.com/vishvananda/oracle-grammar/issues/119),
[120](https://github.com/vishvananda/oracle-grammar/issues/120) and
[121](https://github.com/vishvananda/oracle-grammar/issues/121).

- "That blocked this turn" is the state of the blocker (Sizzling Barrage,
  Demonic Stench).
- One player mills the creature cards of one event (Zellix, Sanity Flayer).
- `NewTargets::To` holds the test of the new target (Silver Wyvern).
- A discarded card is exiled from its owner's graveyard only (Conspiracy
  Theorist).

## Oracle Grammar 0.32.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s244-g0.32.0-r4)
uses AST schema 244, Oracle IR 0.21.0 and Oracle IR Contract 0.24.0. The
[snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.31.0, 30 of 34,896 faces have a changed
reading. The release closes the issues
[101](https://github.com/vishvananda/oracle-grammar/issues/101),
[102](https://github.com/vishvananda/oracle-grammar/issues/102),
[103](https://github.com/vishvananda/oracle-grammar/issues/103),
[104](https://github.com/vishvananda/oracle-grammar/issues/104),
[106](https://github.com/vishvananda/oracle-grammar/issues/106),
[107](https://github.com/vishvananda/oracle-grammar/issues/107),
[108](https://github.com/vishvananda/oracle-grammar/issues/108),
[109](https://github.com/vishvananda/oracle-grammar/issues/109),
[110](https://github.com/vishvananda/oracle-grammar/issues/110),
[111](https://github.com/vishvananda/oracle-grammar/issues/111),
[112](https://github.com/vishvananda/oracle-grammar/issues/112),
[113](https://github.com/vishvananda/oracle-grammar/issues/113),
[114](https://github.com/vishvananda/oracle-grammar/issues/114),
[115](https://github.com/vishvananda/oracle-grammar/issues/115),
[116](https://github.com/vishvananda/oracle-grammar/issues/116)
and [117](https://github.com/vishvananda/oracle-grammar/issues/117).

- A required target for each opponent is a group per player with the count
  one. Every group is bound, and a player without a legal target states no
  requirement.
- "Was blocked" and "blocked" this turn are separate facts (Fyndhorn Druid,
  Defiant Vanguard). The test is of one object.
- "When you play or cast a card this way" is the event of the permission,
  read with the event nodes.
- "That opponent" after a control change names the controller at the start
  of the resolution (`AsOf`).
- A tap of any number with no "may" is done also with none, so "when you do"
  triggers (Yotia Declares War).
- "Up to" a number is `UpTo`, not `AsManyAsCan`, so the player can take
  fewer.
- One choice takes a creature card and a land card (Sludge Titan).
- The cases `grammar-032/*` prove the new readings.

## Oracle Grammar 0.31.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s244-g0.31.0-r4)
uses AST schema 244, Oracle IR 0.21.0 and Oracle IR Contract 0.23.0. The
[snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.29.0, 10 of 34,896 faces have a changed
reading. The releases 0.30.0 and 0.31.0 close issues
[95](https://github.com/vishvananda/oracle-grammar/issues/95) to
[100](https://github.com/vishvananda/oracle-grammar/issues/100).

- `MovementOrder::By` names the player who orders the cards that a move puts
  on a library (Misinformation, Drafna's Restoration, Lodestone Bauble). The
  controller arranges the cards of every owner with one answer,
  `ChoosingPlayers::Arranger`. Another player is a named engine gap.
- Brave the Wilds has a bargained and an ordinary body, because only the
  bargained spell has a target. The caster elects the cost with the form,
  before the targets (`CastingBranch::Bargain`).
- "It" in the unattach cost of Razor Boomerang names the Equipment, which
  deals the damage.
- The cases `grammar-031/*` prove all three.

## Oracle Grammar 0.29.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s243-g0.29.0-r4)
uses AST schema 243, Oracle IR 0.20.0 and Oracle IR Contract 0.22.1. It
has the same December 19 source. Compared with 0.27.0, 39 of 34,896 faces
have a changed reading. The releases 0.28.0 and 0.29.0 close issues
[93](https://github.com/vishvananda/oracle-grammar/issues/93) and
[94](https://github.com/vishvananda/oracle-grammar/issues/94).

- "Any player may [pay a cost]. If a player does, ..." is
  `Operation::BatchOptionalPayments` on 31 more faces. Each player of the set
  gets the offer once in turn order, also after another player paid. What
  several players sacrifice or discard leaves in one event after the last
  offer. The consequence reads then whether a player paid. The cases
  `grammar-029/*` prove it for damage, sacrifices and the denied draw of
  Zur's Weirding.
- `PlayerRef::FirstWilling` stays on Sin Prodder, whose ruling ends the
  offers at the first player who accepts, and on Breathstealer's Crypt.
- "All other cards revealed this way" excludes what the move before took
  (Demonic Consultation, Divining Witch, Will Riker).

## Oracle Grammar 0.27.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s243-g0.27.0-r4)
uses AST schema 243, Oracle IR 0.20.0 and Oracle IR Contract 0.22.0. It
has the same December 19 source. About 575 of 34,896 faces have a changed
reading. The release closes issues 83 to 92.

- A replacement of "damage would be dealt to" a recipient has one event for
  all sources (`DamageGrouping::Recipient`); a rule that names a source has
  one for each. Both forms use the same damage rule. The cases
  `grammar-027/two-blockers-*` prove one counter for Phantom Tiger and two
  for Ironscale Hydra.
- `EventSpec::NthEachTurn` states who counts. "The fourth spell of a turn"
  counts the casts of all players: `TriggerObservationCondition::TurnSpellOrdinal`
  sums the turn counts of the players for each cast.
- `Count::All` is "search for all cards". In a library it is a free choice
  (rule 701.23b). Every card of a public zone beside that choice is a named
  engine gap. "Any number" is now free in a public zone too.
- "That many" beside a prevention is `EventAmount`, the damage, and "for
  each damage prevented this way" is `Performed` (rule 615.12). The body of
  the rule follows the text. A prevention that a spell or an ability
  creates has no record of unpreventable damage yet (Gatta and Luzzu).
- `ObjectFilter::SharesWithEach` (Cryptic Gateway) and
  `NewTargets::AnyNumber` for several targets (Sideswipe) are named gaps.

## Oracle Grammar 0.25.4

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s241-g0.25.4-r4)
uses AST schema 241, Oracle IR 0.18.0 and Oracle IR Contract 0.20.1. The
[snapshot manifest](../research/snapshot-manifest.json) pins the same
December 19 source. Compared with 0.25.3, the readings of 23 cards are
corrected. They close issues
[75](https://github.com/vishvananda/oracle-grammar/issues/75) and
[77](https://github.com/vishvananda/oracle-grammar/issues/77) to
[82](https://github.com/vishvananda/oracle-grammar/issues/82).

- Sudden Reclamation makes one move of two chosen cards. Vizier refuses it
  until one move can take two separate choices.
- Cryptic Gateway names the wrong object until 0.27.0
  ([issue 83](https://github.com/vishvananda/oracle-grammar/issues/83)).

## Oracle Grammar 0.25.3

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s241-g0.25.3-r4)
uses AST schema 241, Oracle IR 0.18.0 and Oracle IR Contract 0.20.0. The
[snapshot manifest](../research/snapshot-manifest.json) pins the December
19 source and its face export. The source archive did not change.
Compared with 0.25.0, 50 of 34,896 faces have different readings:

- 46 name exile when they
  [refer to cards exiled this way](#count-cards-exiled-this-way).
- Vision, Access Maze, Head of the Class and Advancing the Spirit keep
  the limit to their controller's own turn
  ([issue 76](https://github.com/vishvananda/oracle-grammar/issues/76)).
  All four stay refused for other reasons.

Only [Martyr's Cry](https://scryfall.com/search?q=%21%22Martyr%27s+Cry%22)
was admitted before the change. Its compiled program is the same.

## Oracle Grammar 0.25.0

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261219100206-s241-g0.25.0-r4)
uses the same schema and Oracle IR. All 34,896 faces retain a unique
reading. Excluding the schema number, 33 readings changed since 0.23.2,
including the [training counter correction](#training-counter-identity).
The new Scryfall `game_changer_category` field describes a Commander
classification. The source adapter handles it alongside `game_changer`.

## Oracle Grammar 0.23.2

The [previous release](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s240-g0.23.2-r4)
uses AST schema 240, Oracle IR 0.17.2 and Oracle IR Contract 0.19.0.
Compared with 0.22.3, 31 of 34,896 faces have different readings.
All remain unique. The source archive is unchanged. The fixes include
replacing the creature types of the Intimidators' targets, counting cards
after exile and distinguishing mana of any type from mana of any color.

The release retains the earlier fixes for the
[departure deadline](#land-change-before-the-source-departs) and
[energy minimum](#minimum-energy-for-reflexive-damage) and supplies the
[full entry prohibition](#entry-prohibition-display-range).
The source templates introduced in 0.21.0 still supply rules text for
node-lowered abilities. See the [lowering tracker](oracle-lowering-backlog.md)
for the current audit and known scope limitations.

## Lowering contract

1. Supply normalized identity, layout, face links and characteristics along
   with the original Oracle text. Reuse exported ASTs only after checking the
   format, schema, provenance, exact face text and context. Cache keys bind
   the face and source identity, context and grammar pin.
2. Require one complete semantic reading. A refusal, ambiguity, unknown
   schema, unbound reference or unsupported operand combination prevents
   admission and yields a diagnostic. Preserve Oracle text and source
   positions alongside the emitted definitions.
3. Lower each AST node type through its one owner, using typed operands
   and explicit bindings, and emit effect IR directly under the
   [lowering reset](oracle-lowering-reset.md). Preserve announcement
   timing, controller and owner, active zones, result identities,
   replacement windows, ordering, duration and visibility. Name every
   refusing node. Cards using the same lowered form inherit the shared
   implementation.
4. Verify the linked catalog before admitting it to a pack. Official card
   display can use the exact source. Oracle Grammar owns source
   print/reparse checks for drafts, while runtime rendering presents
   catalog and applied rules.

## Oracle Grammar reference findings

### Report a reference bug

1. Compare the printed text and rulings with the pinned face and the latest
   Oracle Grammar release. Record the Oracle ID, face, ability, exact AST
   path, schema and release for each observation. Reduce the input to one
   failing example and one control. Show an outcome that distinguishes them.
   A refused but correct operand belongs in the
   [lowering tracker](oracle-lowering-backlog.md).
2. Search [open and closed issues](https://github.com/vishvananda/oracle-grammar/issues?q=is%3Aissue)
   by card, operand and behavior. The coordinator reports each confirmed
   defect once with the `bug` label. Add other witnesses of the same defect
   to that issue. If a newer release fixed it, link the fix and record which
   Vizier pin still needs it. Keep unresolved rules questions separate.
3. Use Simplified Technical English (STE). Name the affected action in the
   title. Start the report with the exact change. Give numbered steps with
   copyable input and the command to run. Show the actual and required
   operands, the observable difference and a negative control. Specify what
   must pass after parsing, printing, reparsing and exporting. Link the card,
   rules or ruling, pinned export and source lines at a commit. Use public
   references that a maintainer can open.
4. Verify the issue URL, body and label. Record the link here with the local
   disposition and the condition for removing any temporary work. Workers
   return evidence to the coordinator. The coordinator owns external reports
   and checks for duplicates before posting.

### While a fix is pending

- Preserve the pinned source and exported AST. If two different meanings
  share one operand, keep that ambiguous node refused. Do not infer meaning
  from a card name, Oracle ID, wording or surrounding ability shape. Block
  promotion on that reading.
- Implement and test the intended typed operand in its normal owner. If a
  rule determines the meaning from existing typed facts, lower those facts
  directly and add positive and negative cases. For a producer defect, test
  a temporary grammar module in isolation with `inspect --module=name=path`.
  Keep the candidate separate from the published export, admission totals
  and verified pack. Record what changes and which controls stay equal.
- When the pin moves, rerun the reproducer and controls against both the
  parser and the published faces. Remove the temporary correction only
  after checking the affected paths. Rerun node, catalog, Native and
  PlayerView cases and compare the full admission audit. Keep the regression
  tests. Record the fixed release here.

### Count cards exiled this way

[Oracle Grammar issue 75](https://github.com/vishvananda/oracle-grammar/issues/75)
affected Crypt Incursion, Honor the Fallen and Necromancer's Covenant.
In 0.25.0 the count had the operand `Transition(result=0, phase=After)`,
which does not say where the cards arrived. A replacement can send a card
elsewhere under CR 614.6.

Versions from 0.25.2 name exile in counts, conditions and loops with
these words. The filter has `InZone(Shared(Exile))`, or the set is
`TransitionWhere` from the battlefield to exile. The node reads the zone
as an ordinary part of the filter and selects the arrivals in exile. It
has no rule of its own for these words, and it refuses a read of moved
cards without a zone.

Permissions to cast "from among cards exiled this way" still have no zone
on Crabomination, Etali, Hellcarver Demon, Kefka and When Will You Learn?.
[A comment on issue 75](https://github.com/vishvananda/oracle-grammar/issues/75#issuecomment-7946648233)
lists them. These cards are still refused.

### Cards put into a graveyard this way

[Oracle Grammar issue 77](https://github.com/vishvananda/oracle-grammar/issues/77)
affected ten cards until 0.25.4. "Milled this way" and "put into a
graveyard this way" had the same operand. A milled card is found in the
public zone it moved to under CR 701.17c. A card that a replacement moved
elsewhere was not put into a graveyard. The two readings now differ, and
the node counts the arrivals in the graveyard for Coerced Confession,
Patient Rebuilding and Liliana's Indignation. Add a printed case when Rest
in Peace or Darksteel Colossus lowers; no admitted card replaces the move
of a milled creature or land card.

### Cast from your hand

[Oracle Grammar issue 78](https://github.com/vishvananda/oracle-grammar/issues/78)
affected Phage, Epochrasite, Chainer, Spider-Man 2099 and Shadow of the
Goblin until 0.25.4. "You didn't cast it from your hand" now names the
caster's own hand. Phage is admitted. The others stay refused for other
reasons.

### Two cards returned by one sentence

[Oracle Grammar issue 79](https://github.com/vishvananda/oracle-grammar/issues/79)
affected Sudden Reclamation and Druidic Ritual until 0.25.4. "Return a
creature card and a land card from your graveyard to your hand" is now one
move of two chosen cards, as rule 608.2f requires. The node refuses the
union of two choices until one move can read it.

### Up to a number of the cards you looked at

[Oracle Grammar issue 80](https://github.com/vishvananda/oracle-grammar/issues/80)
affected The Mana Rig and Thassa's Intervention until 0.25.4. The count of
"Put up to two of them into your hand" is now `UpTo`. The cases
`library-looks/announced-x-takes-one` and `announced-x-takes-two` prove
both choices.

### Keep up to a number of permanents

[Oracle Grammar issue 81](https://github.com/vishvananda/oracle-grammar/issues/81)
affected Archfiend of Depravity and Covetous Elegy until 0.25.4. "Chooses
up to two creatures they control, then sacrifices the rest" is now a choice
and a sacrifice of the others. Covetous Elegy is admitted. Archfiend of
Depravity needs a choice by another player. The node still refuses
`SacrificeAllBut` with a constant.

### Training counter identity

[Oracle Grammar issue 74](https://github.com/vishvananda/oracle-grammar/issues/74)
affects [Sensei Golden-Tail](https://scryfall.com/card/chk/44/sensei-golden-tail),
Oracle ID `63305fd4-068f-498b-a01e-0b375c592797`. On face 0 the
0.22.3 export and 0.23.2 parser (schema 240) both give
`abilities[1].body.instructions[0].operation.placements[0].kind` the
value `Named(SamuraiCounter)`. An ordinary Samurai counter has the same
value. The printed training counter only marks the creature. Removing it
leaves the Bushido ability and the Samurai subtype in place.

The [upstream fix](https://github.com/vishvananda/oracle-grammar/commit/4141a953e814d1b4f212a6748661fab44bc3a5aa)
in 0.25.0 gives the placement its own `Named(TrainingCounter)` operand.
The live parser and published reading agree on the entire activated
ability. In the standalone controls the live parser gives training the
same operand and keeps `Named(SamuraiCounter)` for Samurai. Vizier assigns
the training marker counter tag 221. Admission of the whole card still
requires applying Bushido and the subtype change to the same target
indefinitely, independently of the marker.

### Duplicate color words in static modifiers

[Oracle Grammar issue 64](https://github.com/vishvananda/oracle-grammar/issues/64)
affects the 0.22.2 display exporter. Two identical lines of
`Green creatures get +1/+1.` produce one selector with two changes.
Both changes survive parsing. Display attribution fails for the second
occurrence of the color word. The single line and a pair with different
colors are controls.

Version 0.22.3 attributes the two color words at bytes 0..5 and 27..32.
The single line retains one span. The different-color control retains both
spans. Vizier uses the published display directly. Keep the paired Alter
Reality case that changes both words and exercises both modifiers.

### Land change before the source departs

[Oracle Grammar issue 63](https://github.com/vishvananda/oracle-grammar/issues/63)
affected [Gaea's Liege](https://scryfall.com/card/tsb/78/gaeas-liege), Oracle ID
`8d134a60-e1e5-4163-8bdc-36af91567185`, face 0, ability index 2.
The 0.22.1 export and parser use `WhileOnBattlefield(Source)` both for
a deadline at the next departure and for a condition that requires the
source to remain present. The minimal activations yield identical IR.
See [CR 611.2a–b](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.pdf#page=110).

Version 0.22.2 emits `UntilEvent` for the next departure. The node
lowers it to `DurationKind::WhileSource` without requiring the source to
be present when the ability resolves. The conditional reading retains the
initial presence test. The compiler tests distinguish the two operands.
The paired case
`foundation.effects.source_bounded_basic_land_type_source_departs`
checks departure before resolution.

### Entry prohibition display range

[Oracle Grammar bug 62](https://github.com/vishvananda/oracle-grammar/issues/62)
affected 0.22.1. The second ability on face 0 of
[Worms of the Earth](https://scryfall.com/card/drk/56/worms-of-the-earth)
(`9638ec0c-c8bf-4aa5-a7ca-8677e4b9f241`) is correctly typed as
`CantEnter` with a land filter and no zone of origin. Its outer display
range covers only “Lands”. The isolated line has the same defect.

Version 0.22.2 supplies the full range. Vizier removed the local prefix
recovery. The isolated prohibition and multi-line face tests check display
attribution directly.

### Minimum energy for reflexive damage

[Oracle Grammar bug 61](https://github.com/vishvananda/oracle-grammar/issues/61)
affected Territorial Aetherkite, Oracle ID
`4f63d306-cc14-405c-8424-d8990c670c74`, face 0. The 0.22.1 parser and
schema 240 export give `PayAnyAmount` at
`readings[0].card.abilities[2].args.ability.args.body.instructions[1].args.operation`.
That operand also represents the unrestricted payment on Galvanic
Discharge. Rampaging Aetherhood already uses the optional
`EnergyOneOrMore` cost.

Version 0.22.2 emits `EnergyOneOrMore` for Territorial Aetherkite.
The node binds the amount paid to the reflexive trigger and its damage.
The regression cases cover decline, refusal of an accepted zero and a
positive payment through a checkpoint. Galvanic Discharge keeps
`PayAnyAmount` and permits zero.

### Different colors in unrestricted mana production

[Oracle Grammar bug 60](https://github.com/vishvananda/oracle-grammar/issues/60)
affected 0.21.0 and 0.22.0, schema 240. On face 0 the affected operand is
`readings[0].card.abilities[i].args.body.instructions[0].args.operation.args.mana`.

| Card | Oracle ID | i |
|---|---|---|
| Firemind Vessel | `d8afd7b0-7cd0-4caf-ac43-a0e24a93ca09` | 1 |
| Guild Globe | `a7e7cacf-cc2f-45ce-abb1-7b66d1e2fabc` | 1 |
| Component Pouch | `4bb1863e-50f3-4e08-884e-1f58ee55817f` | 0 |

Both old inputs yielded `Repeat(EachUnit)`. Only the any-combination input
may produce two white mana. The old matcher allowed repeats for Firemind
Vessel. The node owner refused the ambiguous five-color repeat until the
pin moved.

An isolated 0.22.0 parser check reused `mana_two_different_colors` for the
two-unit unrestricted activation. Only the mana operand changed on all
three cards and the reduced failing input. The control input, Interplanar
Beacon and Leyline Immersion kept identical readings.
[The upstream fix](https://github.com/vishvananda/oracle-grammar/commit/a8f8eb7ec42378fec9d45e769a9c2511e8f67ab5)
matched all seven readings without an override. Across 34,896 records in the
[0.22.1 export](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s240-g0.22.1-r4),
only the three listed readings changed from 0.21.0. Each now uses
`DifferentColors(2)`. The source archive is byte-identical.

The [mana owner](../crates/vizier-content-magic-compiler/src/oracle_node/mana_choice.rs)
now emits ten distinct pairs for `DifferentColors(2)` and all fifteen
pairs for unrestricted two-unit `EachUnit`. Firemind Vessel and Guild
Globe compile through nodes. The [Firemind Vessel case](../compliance/cases/foundation/04-mana/distinct-color-pair.mtg)
checks the first legal pair and the amount of each color. Component Pouch
still needs separate lowering for the die roll and counter operations.
No local override is in use.

### Checked attachment wording

In 0.21.0 and 0.22.0, Aether Meltdown (face 0, ability 3) and Mists of
Littjara (face 0, ability 2) use `AttachedTo(Source)`. Changing the latter
subject from “enchanted creature” to “enchanted permanent” preserves that
reference under [rules 303.4m and 208.3a](https://magic.wizards.com/en/rules).
A Vehicle can stay enchanted while it has no power or toughness. The
[uncrew case](../compliance/cases/foundation/02-casting/enchant-creature-or-vehicle-uncrew.mtg)
checks this locally. No reference change is required.

### Flunk's minimum magnitude

Flunk (`5cd99378-e8e2-43fe-80fc-13d680746a4a`, face 0, ability 0)
already floors both snapshot modifiers on
[0.21.0](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s240-g0.21.0-r4),
0.22.0 and 0.22.1. The expression is `-1 * Maximum(0, 7 - hand size)`.
At eight cards both modifiers give zero, consistent with the
[Strixhaven release notes](https://magic.wizards.com/en/news/feature/strixhaven-school-mages-and-commander-2021-edition-release-notes-2021-04-16).
No upstream change is needed.

### Perilous Forays loses the basic-land-type category

Perilous Forays (`d552f5cb-19b6-4def-90d5-6d2d9570f93d`, face 0,
ability 0) searches for a land card with a basic land type. Schema 239
expands the category at
`readings[0].card.abilities[0].args.body.instructions[0].args.operation.args.choices[0].filter`
into `AllOf(CardType(Land), AnyOf(Subtype(Forest), Subtype(Island),
Subtype(Mountain), Subtype(Plains), Subtype(Swamp)))`. The expansion
carries the same subtype operands as a printed enumeration.

The phrase refers to the fixed rules category. A Magical Hack that
replaces Forest with Swamp leaves this search unchanged. Preserve the
category as a distinct predicate or carry explicit word provenance for
the expanded alternatives. The pinned export's complete land-subtype
disjunction is lowered to the category in Vizier.

### Nico Minoru, Runaway exiles each card separately

Nico Minoru, Runaway (`5303b3f6-970c-47d8-977e-2d6679206ba5`,
face 0, ability 1) uses the following normalized sequence at
`readings[0].card.abilities[1].args.body.instructions` in the pinned export:

```text
r0 = RevealUntil(library: AbilityController, filter: Not(Land), count: 1)
r1 = Move(Observed(r0), Exile(FaceUp))
Optional(AbilityController, Free Cast(First(Matching(Transition(After, r1), Not(Land)))))
```

The printed ability exiles each top card as a separate event and stops on
an actual nonland arrival in exile. The export observes a complete prefix
before attempting a grouped move. With Laelia, the Blade Reforged
(`a0be9bb2-3234-4c6c-b8ce-0879b1f43003`) under the same player’s control
and two lands followed by a nonland card, Nico’s one activation gives
Laelia three triggers even if the player declines to cast the last card.
The grouped move describes one trigger. If a replacement redirects an
attempted move, that card cannot satisfy the stop condition.

The pinned schema already expresses the observed exile operation and its
matching result, as in Amped Raptor’s corresponding entry ability. Bind
the free cast to the exact matching arrival and leave every other exile
arrival where it is:

```text
r0 = ExileLibraryUntil(
    actor: AbilityController,
    library: AbilityController,
    stop: Matching(Not(Land), Constant(1)),
)
Optional(AbilityController, Free Cast(ExileUntilMatches(r0)))
```

Keep production admission gated on a corrected authoritative export and
a bounded sequential exile owner with an exact cast continuation.
The [0.19.2 export](#oracle-grammar-0210) has both `ExileLibraryUntil`
and the `ExileUntilMatches` consumer for Nico. Runtime lowering remains open.
[Pinned face export](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s239-g0.18.0-r4)
· [Modern Horizons 3 release notes for Laelia](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes#:~:text=that%20player%20exiles%20those%20cards%20one%20at%20a%20time).

### Other sequential exile instructions export a reveal and a grouped move

The screen found 48 instruction sequences on 46 pinned faces, including
Nico. Each printed clause exiles cards from the top of a
library until an exile condition holds. Each exported pair reveals a
prefix and then moves the observed objects to exile together. The
[Laelia ruling](https://magic.wizards.com/en/news/feature/modern-horizons-3-release-notes#:~:text=that%20player%20exiles%20those%20cards%20one%20at%20a%20time)
applies to each sequence. Preserve the actor, library, matching predicate
and count in `ExileLibraryUntil`. Bind each later instruction to the
committed matching or total exile arrivals according to its printed text.
Casting, placement and cleanup need separate operand checks.

Each path below starts after `readings[0].card` on face 0 and points to
the reveal instruction. Its immediately following instruction moves
`Observed` of that exact result to exile.

| Printed face | Oracle ID | Reveal instruction path |
| --- | --- | --- |
| Territorial Bruntar | `03f04c2c-1036-497e-8b13-06c61b0b0ba6` | `abilities[1].args.ability.args.body.instructions[0]` |
| Illuna, Apex of Wishes | `08daa30f-7ce0-4a72-b539-fbb0c585fd73` | `abilities[3].args.body.instructions[0]` |
| Wanda's Vision | `1448eadb-e8b1-4e8f-9697-3bb919085dab` | `abilities[0].args.body.instructions[0]` |
| No Secret Is Hidden from Me | `1cb62ecf-91af-4663-b93a-3c3bed17ea74` | `abilities[0].args.body.instructions[0].args.body.instructions[0]` |
| The Tenth Doctor | `23af0a0a-1d12-47c7-b191-2bd3f84eea93` | `abilities[0].args.ability.args.body.instructions[0]` |
| Venture Forth | `261f371f-bcda-4761-810f-3216608b31d8` | `abilities[0].args.body.instructions[0]` |
| Solstice Revelations | `310c1280-dee8-426f-8440-6132a634a1e0` | `abilities[0].args.body.instructions[0]` |
| Exploratory Mission | `3fdba8ee-6dfe-480d-b84a-43922229d9b4` | `abilities[0].args.ability.args.body.instructions[1]` |
| Jodah, the Unifier | `490a8045-e160-4ccf-a05e-658ad2b7ac2d` | `abilities[1].args.body.instructions[0]` |
| Breaching Dragonstorm | `5370ee80-0354-454f-a16e-ec133e432ecb` | `abilities[0].args.body.instructions[0]` |
| Bre of Clan Stoutarm | `59384481-3ca0-49dd-b94f-d3680b336f1e` | `abilities[1].args.body.instructions[0]` |
| Unpredictable Cyclone | `5b67a944-ab0b-4155-8bc0-becb1b38b3bb` | `abilities[0].args.body.instructions[0]` |
| Undying Flames | `5db128ed-69c0-41f3-b8b4-fb7cefdb236c` | `abilities[0].args.ability.args.body.instructions[0]` |
| Demonlord Belzenlok | `667ece0e-a474-4e11-8ac4-6c8fc354457c` | `abilities[2].args.body.instructions[0].args.instructions[0]` |
| Codie, Vociferous Codex | `67a9357c-4713-4e01-a60d-532bf0dd80b6` | `abilities[1].args.body.instructions[1].args.operation.args.body.instructions[0]` |
| Q, Stacking the Deck | `6866f0a4-5fe6-40d9-bbfc-6f116f4e415d` | `abilities[0].args.body.instructions[1]` |
| Ryan Sinclair | `6c06e2d5-1473-4ce6-bcf6-10dfbbe5f801` | `abilities[0].args.body.instructions[0]` |
| Sarevok's Tome | `6ec54d84-7026-45a3-a7d7-37cd5c9a8463` | `abilities[2].args.body.instructions[0]` |
| Lady Loki, Agent of Chaos | `6efae65b-5ae5-4f62-97e7-cd4d1249fa9e` | `abilities[0].args.body.instructions[1]` |
| Auspicious Starrix | `8432df19-dbf4-457b-8c0b-1f4b3a0a37d2` | `abilities[1].args.body.instructions[0]` |
| Invasion of Alara | `8faa4330-07bb-4b65-810a-bbce29d3cd42` | `abilities[0].args.body.instructions[0]` |
| The Day of the Doctor | `c2ee17b2-6119-4ade-b806-1add64513c3a` | `abilities[0].args.ability.args.chapters[0–2].args.body.instructions[0]` |
| Kang Prime | `c8e0b90c-edfb-4024-9ed5-398966f4ac72` | `abilities[1].args.ability.args.body.instructions[0]` |
| The Infamous Cruelclaw | `e229d55c-9513-437d-bd67-015ac46aaa18` | `abilities[1].args.body.instructions[0]` |
| Q, Your Illustrious Host | `e4e96682-1130-49cc-b1e5-04a774024f7a` | `abilities[0].args.body.instructions[0]` |
| Ketria | `f3b27908-ca10-4793-ab8e-6639c73cfadd` | `abilities[1].args.body.instructions[0]` |

The same pattern also affects instructions in which a target or bound
player exiles from their own library. Preserve that player's actor and
library operands, including a separate stop test for each player where
the surrounding effect iterates players.

| Printed face | Oracle ID | Reveal instruction path |
| --- | --- | --- |
| Dazzling Sphinx | `00e8b4c9-3a79-4864-a730-c0081d397c5b` | `abilities[1].args.body.instructions[0]` |
| Chaos Wand | `0b95c115-6745-4ce1-896b-9021e93c161e` | `abilities[0].args.body.instructions[0]` |
| Bismuth Mindrender | `12b859f8-36f3-43cd-b537-6e07857b247e` | `abilities[2].args.body.instructions[0]` |
| Krang & Shredder | `2385c8fb-9c38-4ff3-8f61-4e25a8c7d46b` | `abilities[0].args.body.instructions[0].args.body.instructions[0]` |
| Strago and Relm | `316e7c28-2b7a-40ae-961b-909644109fe4` | `abilities[0].args.ability.args.body.instructions[0]` |
| Fevered Suspicion | `51545f6e-d0e3-4b4c-bc73-c731f85e26b0` | `abilities[0].args.body.instructions[0].args.body.instructions[0]` |
| Tibalt's Trickery | `6623cb85-fb1e-4561-8b21-0977c25096c2` | `abilities[0].args.body.instructions[3]` |
| Etali, Primal Conqueror | `7514e401-7aa1-405d-9f7a-312b4e630cc2` | `abilities[1].args.body.instructions[0].args.body.instructions[0]` |
| Guff Rewrites History | `7ff7af5f-e4e3-40af-8882-756564bfa479` | `abilities[0].args.body.instructions[1].args.body.instructions[0]` |
| Possibility Storm | `8586169f-cb8c-4424-ba64-a7c1cc00680e` | `abilities[0].args.body.instructions[1]` |
| Wand of Wonder | `8f1123dd-19b7-402b-8ecd-ab62494c9fd5` | `abilities[0].args.body.instructions[1].args.body.instructions[0]` |
| Stolen Goods | `9294d4d3-0df0-4070-9261-06f15b758a0d` | `abilities[0].args.body.instructions[0]` |
| Gríma, Saruman's Footman | `9df60bb7-2dd4-4d22-b814-f52145356424` | `abilities[1].args.body.instructions[0]` |
| Plargg and Nassari | `9e769a65-7aa5-484d-9493-badb485b5964` | `abilities[0].args.body.instructions[0].args.body.instructions[0]` |
| Transforming Flourish | `9fb7e7ca-ad2f-4677-859c-7a9adf8fb5fd` | `abilities[1].args.body.instructions[1].args.then.instructions[0]` |
| Umbris, Fear Manifest | `af31febb-af53-4b48-b930-9e1f9e5d8f26` | `abilities[1].args.body.instructions[0]` |
| The Borg Queen | `b03d6bc2-d9f1-4d03-b1b3-77993bec6547` | `abilities[1].args.ability.args.body.instructions[0]` |
| Nicol Bolas, God-Pharaoh | `cb33e07b-9599-4979-991f-df0c43ddac31` | `abilities[0].args.body.instructions[0]` |
| The Caretaker | `f77ea393-4142-4c06-8bb3-589ca74a7338` | `abilities[2].args.ability.args.body.instructions[0]` |

### Tasha’s Hideous Laughter and Dream Harvest exile arrivals

Tasha’s Hideous Laughter (`e352f5b9-6406-4914-bc79-f24608be6bc9`,
face 0, ability 0) and Dream Harvest
(`70b9497f-0dd6-4b66-9675-57c7041fe3c0`, face 0, ability 0) use the
same subtree at
`readings[0].card.abilities[0].args.body.instructions[0].args.body.instructions`.
The pinned schema 239 export uses this normalized sequence for the
bound opponent `p`, with `n = 20` for Tasha and `n = 5` for Dream:

```text
r0 = RevealUntilGroup(library: Bound(p), TotalProperty(ManaValue, >= n))
r1 = Move(Observed(r0), Exile(FaceUp))
```

This describes a reveal in the library and tests the observed cards before
the move. The printed instruction exiles cards from the top and tests
the total mana value of the cards that actually reach exile. A redirected
move contributes no mana value, and the procedure examines the next card
if the current total still falls short. Use the existing schema 239
operation as the sole instruction in the opponent loop:

```text
r1 = ExileLibraryUntil(
    actor: Bound(p),
    library: Bound(p),
    stop: CumulativeAtLeast(ManaValue, Constant(n)),
)
```

The surrounding `ForEachPlayer(OpponentsOf(AbilityController))` keeps
each opponent’s threshold separate. Dream Harvest’s permission at
`readings[0].card.abilities[0].args.body.instructions[1].args.operation.args.changes[0].args.PlayPermission.cards`
currently reads `Transition(After, r1)` from the inner `Move` across
the loop. Preserve that binding to the corrected producer. It should
union each opponent’s actual exile-arrival incarnations. Keep the
ability controller’s free cast from exile through end of turn and apply
ordinary spell timing and additional costs.

This is an upstream semantic form issue in both faces. Vizier keeps
production admission gated on an authoritative corrected export and
bounded runtime support for the actual exile walk.
[Pinned face export](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s239-g0.18.0-r4)
· [Lorwyn Eclipsed release notes](https://magic.wizards.com/en/news/feature/lorwyn-eclipsed-release-notes#:~:text=Dream%20Harvest)
· [Pinned Comprehensive Rules 608.2c, 701.13a, and 701.20a–b](../research/snapshot-manifest.json).

### Ancient Imperiosaur convoke count

Ancient Imperiosaur (`3fe95820-cd7f-4f28-82bf-eb4350ea4179`, face 0,
ability 3) reads a battlefield query as the right operand of the entry
counter multiplication at
`readings[0].card.abilities[3].args.body.instructions[0].args.operation.args.change.AddCounters.amount.args[1]`.
The pinned export counts current battlefield permanents whose this-game
history matches `Convoked(EventSubject)`. A creature can convoke this spell
and leave before it resolves. Rule 702.51c binds the creature to the spell
when it pays the cost, so its departure does not remove it from the count.
Use the locked convoke participant count on the exact spell and keep the
multiplier of two. A reduced witness casts the Imperiosaur with two
convokers, removes one in response, then checks for four entry counters.
[Pinned face export](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s239-g0.18.0-r4)
· [Pinned Comprehensive Rule 702.51c](../research/snapshot-manifest.json).

### Full Throttle and World at War placement

Full Throttle (`3c2f87eb-b0f4-4578-b143-6fba313a82ec`, face 0, ability 0)
uses
`readings[0].card.abilities[0].args.body.instructions[0].args.operation.args`
for `AddPhases` with `actor = One(AbilityController)`, `phases = Combat`,
`count = Constant(2)`, and `at_start = null`. The two combats belong to
the active player's turn. If A resolves it during B's main phase, B gets
the two combats immediately after that phase. Use the existing
`One(Active)` player binding and retain placement after the current phase
only if it is a main phase. Resolving during another step or phase grants
no combats. The separate `CreateTrigger` at instruction `[1]` still
applies to each later combat that turn, including a regular combat.
[Aetherdrift release notes](https://magic.wizards.com/en/news/feature/aetherdrift-release-notes#:~:text=Full%20Throttle).

World at War (`02a8a5cc-62ce-4ae5-aa7d-760124af7d7b`, face 0, ability 0)
uses the same operation path with `phases = CombatAndMain`,
`count = Constant(1)`, and an `at_start` untap program. The placement is
after the turn's second main phase, which can still be in the future when
the spell resolves during upkeep through rebound. A World at War that
resolves during a third main phase adds no phases, even though the third
main phase is also a postcombat main phase. Preserve that second-main
anchor and keep the untap bound to the start of the specific combat
created by this instruction.
[World at War's June 15, 2010 rulings](https://www.mtg.wtf/card/trc/296/World-at-War)
· [Pinned Comprehensive Rules 500.8 and 505.1a–b](../research/snapshot-manifest.json).

Schema 239's `AddPhases` has operands for the player, sequence, count,
and start program. It needs an explicit placement operand to distinguish
these two anchors. The pinned export omits both anchors.
[Pinned face export](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s239-g0.18.0-r4).

### Paradox Haze and The Ninth Doctor upkeep placement

Paradox Haze (`daff0e7b-08f2-435f-97b9-9b000e94ffa8`, face 0, ability 1)
uses
`readings[0].card.abilities[1].args.body.instructions[0].args.operation.args`
for `AddPhases(One(EventSubject), Upkeep, Constant(1), at_start: null)`.
The trigger already identifies the enchanted player's first upkeep of
the turn, and the action already uses that captured player. The added
upkeep is a step in the same beginning phase, immediately after the
current step. Two Hazes on one player give that player two additional
upkeep steps before the draw step.
[Edge of Eternities release notes](https://magic.wizards.com/en/news/feature/edge-of-eternities-release-notes#:~:text=Paradox%20Haze).

The Ninth Doctor (`c99f59c0-5cce-41a4-908f-d34e2c697419`, face 0,
ability 1) uses
`readings[0].card.abilities[1].args.ability.args.body.instructions[0].args.operation.args`
for `AddPhases(One(AbilityController), Upkeep, Constant(1), at_start: null)`.
The enclosing trigger correctly observes the source becoming untapped
during its controller's untap step. That trigger waits for the next
step to go on the stack. The ruling places the additional upkeep after
the step in which that trigger goes on the stack, usually the upkeep.
The untap observation identifies the trigger and the current step
identifies where to insert the added upkeep.
[Doctor Who release notes](https://magic.wizards.com/en/news/feature/magic-the-gathering-doctor-who-release-notes#:~:text=The%20Ninth%20Doctor%27s%20ability%20triggers).

Both operations need a placement operand for a step immediately after
the current step. The pinned AST preserves the observations, players,
and step counts. Its `AddPhases` form omits the placement. Vizier also
refuses the Doctor's `Into the TARDIS` presentation metadata during
source-keyword admission. That separate compiler gap leaves the
Oracle Grammar presentation wrapper intact.
[Pinned face export](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s239-g0.18.0-r4)
· [Pinned Comprehensive Rules 500.9, 502.4, and 503.1a](../research/snapshot-manifest.json).

### Additional combat, upkeep, and end-step anchors

Four further schema 239 witnesses lose the placement in `AddPhases`.
Retain the following anchors along with the operation's existing actor,
count and start program.

| Oracle face | Operation path under `readings[0].card` | Required placement |
| --- | --- | --- |
| Obeka, Splitter of Seconds (`1d15a06f-5471-48f2-8c4a-9b0886bef5af`, face 0) | `abilities[1].args.body.instructions[0].args.operation` | Put the upkeep steps after the current phase. Keep the damage amount and the captured ability controller. |
| Swinging Ship (`65215f0d-d664-44ac-8c27-c4b5a1a01c11`, face 0) | `abilities[0].args.body.args.body.instructions[0].args.then.instructions[0].args.operation` | Put the combat after the turn's first combat and run the untap at the start of the added combat. |
| Y'shtola Rhul (`a6a7bf77-0560-4572-a826-3bc9df1f78d1`, face 0) | `abilities[0].args.body.instructions[2].args.then.instructions[0].args.operation` | Add an end step directly after the current end step. Keep the first-end-step guard and the preceding exile and return. |
| Moraug, Fury of Akoum (`6288c0cb-cf32-4ae9-abf0-104ec71654fa`, face 0) | `abilities[1].args.ability.args.body.instructions[0].args.operation` | Put the combat directly after the current main phase. Retain the intervening main-phase check and untap the controller's creatures at the start of the added combat. |

[Pinned face export](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s239-g0.18.0-r4)
· [Pinned Comprehensive Rules 500.8–9](../research/snapshot-manifest.json).

### Vow to Erebor’s pump recipient

Rechecked on 0.21.0 and 0.22.0. The pump now reads target slot 0,
index 0. Vizier admits the card through nodes.

Vow to Erebor (`f8961618-ae68-4d13-84eb-8b5464ce4971`, face 0, ability 0)
untaps a target creature and then says “It gets +2/+2 until end of turn.”
The pinned schema 239 face export puts `Objects(One(Source))` at
`readings[0].card.abilities[0].args.body.instructions[1].args.operation.args.affected`.
Use `Objects(One(Target { slot: 0, index: 0 }))` to bind the pump to the
announced creature. The preceding untap, the Dwarf test, and the attachment
host already bind that target. Vizier refused this face on the 0.18.0 pin.
[Pinned face export](https://github.com/vishvananda/oracle-grammar/releases/tag/faces-oracle-20261126100203-s239-g0.18.0-r4).

### Covetous Urge and Psychic Intrusion use one cross-zone choice

Covetous Urge (`6f52008f-3365-4cf9-9cae-8e761d657902`) and Psychic
Intrusion (`fdb10291-b5e0-4da8-a103-8e7ac7f8177b`) require one nonland
card from the opponent’s revealed hand or graveyard when any qualifying
card exists. On face 0, ability 0 for both cards, the pinned export uses
`readings[0].card.abilities[0].args.body.instructions[1]` for an
unconditional `ChooseOne` with separate hand and graveyard options.
Each option independently chooses `AsManyAsCan(Constant(1))`. This
permits choosing the hand and exiling zero cards when the hand has only
lands and the graveyard contains a nonland card. Use one selection over
the union of the two nonland domains. Bind the exile move to the
selected card and the subsequent cast permission to that move’s result.
[Throne of Eldraine release notes](https://magic.wizards.com/en/news/feature/throne-eldraine-release-notes-2019-09-20#:~:text=Covetous%20Urge)
· [Psychic Intrusion Oracle text](https://www.mtg.wtf/card/ths/200/Psychic-Intrusion).

### Stumpsquall Hydra's required recipient

Stumpsquall Hydra (Oracle ID `9b157b9a-92da-4054-8441-04fb4e415d77`,
face 0, ability 0) distributes counters among itself and any number of
commanders. The pinned export's
`readings[0].card.abilities[0].args.body.instructions[0].args.operation.args`
sets `any_number: true` and uses
`objects.args.filter = AnyOf(State(Commander), SameObject(Source))`.
The flat optional set loses the requirement to include the live source.
With X equal to three and the Hydra and another commander still on the
battlefield, the export allows all three counters to go to that other
commander. The Hydra must receive at least one under rule 608.2d.
If the Hydra has left the battlefield, its ruling allows any number of
commanders, including zero. Represent the required recipient when present
and the optional commanders separately.
[Commander Legends release notes](https://magic.wizards.com/en/news/feature/commander-legends-release-notes-2020-11-06#:~:text=If%20Stumpsquall%20Hydra%20leaves%20the%20battlefield)

### Alpha Brawl’s original damage recipients

Alpha Brawl (`cfc023e0-9e9d-48ac-bfb5-74bfd5977dee`, face 0, ability 0)
uses the first damage instruction’s recipient group again when it says
“each of those creatures.” The pinned schema 239 export puts the same live
battlefield query at
`readings[0].card.abilities[0].args.body.instructions[0].args.operation.args.recipients.args`
and
`readings[0].card.abilities[0].args.body.instructions[1].args.operation.args.sources`.
Slot 0, index 0 identifies the announced creature. In the first instruction,
that creature is the damage source and the queried other creatures controlled
by its controller are the recipients. In the second instruction, those
original recipients become the sources, `Affected` supplies each source’s
power, and the announced creature becomes the recipient.

For a printed reproducer, give B Colossal Dreadmaw
(`08c7db90-c0cf-4482-b7ee-bb033e5996d2`) and Swans of Bryn Argoll
(`b187aeeb-5cf5-4b73-a3ef-f39188d2ba33`), with Words of Wilding
(`888582df-4fe2-4d05-9b62-10c90aaa76f2`) on the battlefield, its ability
already resolved this turn, and at least five cards in B’s library. A
resolves Alpha Brawl targeting Dreadmaw. Swans prevents
all six damage and makes B draw six. Words replaces the first draw with a
new 2/2 Bear. Swans was the only original recipient and deals four damage
back. A fresh query also selects the new Bear, which would bring Dreadmaw
to six marked damage. Retain the identities selected for the first damage
proposal, including original recipients that received zero damage after
prevention. If a selected object changed zones, keep that incarnation for
any applicable last-known information and exclude its replacement incarnation.
[Pinned Comprehensive Rules 400.7, 608.2c, and 615.5](../research/snapshot-manifest.json).

Schema 239 exposes a preparation-local snapshot through
`Operation::WithSelections`. Give its `SelectionStep` the original battlefield
query and `Count::Exactly(Expr::CountObjects(query))`. The full set is the only
possible selection. Inside the same operation, use `Operation::InOrder` for
the two damage instructions. Read `ObjectSet::Prepared(binding)` in the first
operation’s object recipients and the second operation’s sources. This keeps
the original group available before prevention or draw replacement changes the
battlefield.

### Graveyard arrivals after separating piles

Intrude on the Mind (Oracle ID `eedb1527-548a-435a-a3e1-8ad7d9d6d8a9`,
face 0, ability 0) counts cards put into your graveyard by its unchosen
pile move. The pinned schema 239 export counts
`Transition { result: 3, phase: Before }` in the final `PutCounters`.
That receipt includes cards whose move was redirected to exile by Rest in
Peace. Use `TransitionWhere` on result 3 with first arrival in the
graveyard. The `Before` phase can still identify the original cards.
[Public library pile follow-ups](oracle-lowering-backlog.md#public-library-piles).

### Squandered Resources’ sacrificed-land reference

Rechecked on 0.21.0 and 0.22.0. The query now uses the activation
cost input before payment. The remaining `producible land mana` refusal
belongs to Vizier.

Squandered Resources (`620d0572-6d22-43e2-83a9-000e605c8a2b`, face 0,
ability 0) says “Add one mana of any type the sacrificed land could
produce.” In the pinned schema 239 export,
`readings[0].card.abilities[0].args.body.instructions[0].args.operation.args.mana.CouldProduce.objects`
is `Earlier { what: Sacrificed, by: None }`. The body has no preceding
sacrifice instruction. The only sacrifice is activation cost component
`[0]`, which selects exactly one land.

Bind the mana query to that component’s original land using
`One(Query { index: 0, objects: CostObjects { payment: Activation,
component: [0], phase: Before, view: Inputs } })`. This follows the
selected-object binding already used by Benthic Explorers. It preserves
the specific land’s prepayment characteristics for CR 106.7, including
applicable mana replacements. A land with no possible output can still
pay the sacrifice cost. The activation then produces no mana.
[Pinned Comprehensive Rules 106.7](../research/snapshot-manifest.json).

### Vikya’s excess-damage recipient

Vikya, Scorching Stalwart (`ad43ccce-3052-4817-8c46-f5c23cb49300`,
face 0, ability 1) can deal damage to any target. The draw instruction
requires that excess damage was dealt “to a creature this way.”

In the pinned schema 239 face export, the `ExcessDamage` expression at
`readings[0].card.abilities[1].args.ability.args.body.instructions[1].args.condition.args.left`
uses `result: 0, to: Any`. Result 0 correctly identifies the preceding
damage instruction. Set `to` to `CardType(Creature)` and retain the
damage instruction’s any-target scope. CR 120.10 also defines excess
damage for planeswalkers and battles. Excess damage to either as a
noncreature must leave the draw instruction unexecuted.
[Pinned Comprehensive Rules 120.10](../research/snapshot-manifest.json).

### Collecting decisions before applying repeated effects

Oracle Grammar 0.17.0, schema 238, exports Rottenmouth Viper
(`2c75623c-59f4-4449-ab43-9d1225185ad9`, face 0, ability 1) as
`RepeatableWithLimit`, with `PayCost` and the resulting `If` inside the
loop. The official ruling has each opponent make every choice before
the next opponent, in turn order. Each chosen card or permanent is
unavailable for later choices. The actions occur together, with the
prescribed number of four-life losses. Torment of Hailfire
(`30a0a6c2-1fbb-4784-ab96-22611d57e62c`,
face 0, ability 0) has the same executing body shape, and its ruling
requires applying each iteration before the next. The two instructions
need distinct sequencing in the export.
[Rottenmouth Viper ruling](https://magic.wizards.com/en/news/feature/bloomburrow-release-notes)
· [Torment of Hailfire ruling](https://magic.wizards.com/en/news/feature/hour-devastation-release-notes-2017-06-30).

Oath of Lim-Dûl (`64e163c2-2378-4e4c-aefe-5e0d2fd19988`, face 0,
ability 0) also exports `RepeatableWithLimit`, with one immediate
sacrifice for each declined discard. Cantrip sacrifices the selected
permanents together. Rottenmouth Viper and the ordered groups in the
Read the Runes ruling support revisiting the Oath lowering. The earlier
Dingus Egg fixture demonstrates the observable difference between the
two executions. A card-specific ruling for Oath remains open. Keep the
current Oath export and Vizier lowering while the timing is unsettled.
[Read the Runes ruling](https://mtg.wtf/card/c16/95/Read-the-Runes#rulings)
· [Oath replay](https://github.com/vishvananda/cantrip-rs/blob/bf480c7c269f840d7e98f2c9ee647dfc342c0f83/scenarios/oath-of-lim-dul-exactly-enough-permanents.cantrip)
· [Comprehensive Rules 118.12a and 608.2f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

### Mana produced by a granted special action

Channel (`d1b815d1-2848-40d4-a555-66822d1becbc`, face 0, ability 0)
exports `CreateContinuousEffect`, with source `Source` and a
`LifeForManaAbility` player rule. The Oracle wording gives permission to
take an action at the usual mana-ability times. CR 116.2c supports
modeling this permission as a special action. Vizier retains the granting
Channel spell as the mana's source. Cantrip grants a player mana ability
and reports no source object. Both engines agree on timing, repeated use,
life payment, nested cast payment, and continued access after the spell
or copy has gone. CR 106.3 supports attributing mana from the spell's
effect to the spell, and its source sentence leaves the later action
implicit. A 1999 ruling in the D'Angelo archive describes the payment as
a mana ability. The 2026 notes for Yavimaya Bloomsage's Channel repeat the
life-cost ruling. In a diagnostic using Yasharn, Cantrip blocks Channel's
payment because it treats the action as an activation. Yasharn is outside
the admitted Vizier replay pack.

For the next export, use the special action at mana-ability times. Yasharn
allows the life payment because its restriction applies to casting spells
and activating abilities. Preserve the granting spell as the AST source
while the attribution question remains open. XMage uses a special mana
payment action and assigns it the granting source. The Cantrip correction
needs to preserve the timing of the action during nested mana payments.
[Cantrip source attribution replay](https://github.com/vishvananda/cantrip-rs/blob/bf480c7c269f840d7e98f2c9ee647dfc342c0f83/scenarios/mana-keeps-its-source-a-resolving-spells-and-none-for-a-players-own-mana-ability.cantrip)
· [Historical Channel ruling](https://www.mtgbans.info/publications/71/archive#:~:text=The%20ability%20is%20a%20mana%20ability.%20%5BBarclay)
· [Yavimaya Bloomsage release notes](https://magic.wizards.com/en/news/feature/secrets-of-strixhaven-release-notes#:~:text=Yavimaya%20Bloomsage)
· [Yasharn release notes](https://magic.wizards.com/en/news/feature/zendikar-rising-release-notes-2020-09-10#:~:text=Yasharn%2C%20Implacable%20Earth)
· [XMage Channel](https://github.com/magefree/mage/blob/master/Mage.Sets/src/mage/cards/c/Channel.java#L58-L73)
· [XMage special-action source assignment](https://github.com/magefree/mage/blob/master/Mage/src/main/java/mage/abilities/effects/common/CreateSpecialActionEffect.java#L37-L42)
· [Comprehensive Rules 106.3, 116.2c, and 605.3a](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

### Player scope in optional damage elections

Oracle Grammar 0.17.0, schema 238, uses `FirstWilling` for the optional
payer, acting player and damage recipient in both Vexing Devil
(`b582e485-c024-47f0-ad6f-b918d32288ba`, face 0, ability 0) and Worms of the
Earth (`9638ec0c-c8bf-4aa5-a7ca-8677e4b9f241`, face 0, ability 2). The
official Vexing Devil ruling offers the decision to every opponent in turn
order. The export needs a separate election for each opponent, damage tied
to the accepting players, and one sacrifice when any opponent accepts.

Worms of the Earth uses the same construction with all players and two
payment branches. Cantrip collects every player's choice and applies the
damage and sacrifices together. Vizier follows the exported first-willing
scope and finishes after the first accepted choice. Removing the later
decline from the prevention replay lets Vizier pass the original life and
graveyard assertions. The draft grammar uses `BatchOptionalPayments`
to collect each player's choice in turn order before paying. The same
shape gives Vexing Devil one choice per opponent. Vizier needs to retain
the accepted branch and any reserved lands through the batch and its
checkpoint. Accepting damage must count as payment even if all damage is
prevented.
[Vexing Devil release notes](https://magic.wizards.com/en/news/feature/innistrad-remastered-release-notes)
· [Worms of the Earth Cantrip replay](https://github.com/vishvananda/cantrip-rs/blob/bf480c7c269f840d7e98f2c9ee647dfc342c0f83/scenarios/worms-of-the-earth-is-destroyed-though-the-damage-is-prevented.cantrip)
· [Comprehensive Rules 101.4 and 608.2e–f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

### Damage timing after destroyed-land payments

Schema 238 binds each Stench of Evil payer to the controller recorded
before that land was destroyed. Its `ForEachObject` body places damage
inside each declined payment. An interpreter that processes those bodies
in order will deal multiple damage instances to the same player. The
shared resolution needs one payment decision per qualifying land followed
by simultaneous damage, with one total per recipient. Vizier recognizes
the full destruction and payment shape and groups the damage accordingly.
The grammar can express the shared damage phase explicitly for other IR
consumers.
[Vizier lowering](../crates/vizier-content-magic-compiler/src/oracle_node/operation/destruction.rs)
· [Oracle Grammar instruction model](https://github.com/vishvananda/oracle-grammar/blob/8d02373e58f4d8cc07d9a002a1bc5b997354d06e/crates/oracle-ir/src/ir/program.rs#L77)
· [Comprehensive Rules 608.2e–f and 615.8](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

### Card and controller predicates in graveyard replacements

Oracle Grammar 0.18.0, schema 239, exports Leyline of the Void
(`f4e32fc1-1b8d-441e-8e76-71f19f98e925`, face 0, ability 1) with
`AllOf(OwnedBy(OpponentsOf(AbilityController)), Not(Token))` for the
objects moving to a graveyard. The printed word “card” calls for
`IsCard`. Under CR 108.2 and 707.10, `Not(Token)` admits cardless spell
copies. CR 608.2n sends a resolving instant or sorcery spell to its
owner's graveyard, and CR 701.6a does the same for a countered spell.
CR 704.5e then makes a copy cease to exist outside the stack. Replace the card predicate in Leyline and in the corresponding
replacement clauses of Dauthi Voidwalker, Dryad Militant, Forbidden
Crypt, Valgavoth, Terror Eater, Wheel of Sun and Moon, and Yawgmoth's
Agenda.
[Pinned card and spell-copy rules](../research/snapshot-manifest.json)
· [Pinned zone-change and state-based rules](../research/snapshot-manifest.json).

The same copy distinction applies to “a card or token” in Rest in Peace
(`087f9ad7-e74f-40e2-8102-1ed2925d0418`, face 0, ability 1),
Festival of Embers (`2de138b0-3159-4a0c-a474-a4e5600b2e51`, face 0,
ability 1), and Necrodominance (`a10b3e35-8cc4-450e-9e30-0fce8df0fea4`,
face 0, ability 3). Within each published `Replacement.event.ZoneChange`,
`objects` carries only the respective `OwnedBy` scope. Retain that scope
and intersect it with `AnyOf([IsCard, Token])` to enforce the printed
object kinds.
[Pinned spell-copy rule](../research/snapshot-manifest.json)
· [Pinned card and token definitions](../research/snapshot-manifest.json).

A trace of the printed Cipher spell-copy foundation showed the current
Vizier shortcut. Fork's cardless copy retired directly from the stack
with zero zone successors. The same production exit helper retires a
countered copy. That shortcut bypasses graveyard arrival in Vizier.
The reference mismatch follows from the rules governing the proposed
move.
[Printed reproduction](../compliance/cases/foundation/02-casting/cipher-spell-copy.mtg)
· [Vizier spell exit](../crates/vizier-magic/src/game/zone_move.rs#L288).

Valgavoth, Terror Eater (`cae3ec72-436d-4086-9dcb-17b3d92ad5c4`,
face 0, ability 3) also exports “you didn't control” as
`ControlledBy(OthersThan(AbilityController))`. A card in an opponent's
library has no controller under CR 109.4 and must qualify if it would
move to that opponent's graveyard. Use the negation of the controller's
own control predicate so that controllerless cards qualify.
[Printed wording](https://magic.wizards.com/en/news/feature/duskmourn-house-of-horror-release-notes#:~:text=Valgavoth%2C%20Terror%20Eater)
· [Pinned control rule](../research/snapshot-manifest.json).

### Drawn-card reference in Krovikan Sorcerer

Rechecked on 0.21.0 and 0.22.0. The choice reads the draw result
through `Transition(After)` in hand. Vizier admits the card through nodes.

The 0.15.0 published face for `00e6808c-1f9e-4b6a-807c-83f433b81a41`
exports the black-discard activation as `DrawThenDiscard` with draw count
2 and discard count 1. Its printed "one of them" limits the discard to
cards drawn by this instruction. The export carries no reference to those
drawn objects. The earlier path exposed the whole hand, including a Plains that was
already there. Bind the discard candidates to this draw's results.
[Cantrip reproduction](https://github.com/vishvananda/cantrip-rs/blob/bf480c7c269f840d7e98f2c9ee647dfc342c0f83/scenarios/krovikan-sorcerer-black-ability-discards-only-one-of-the-drawn-cards.cantrip)
· [Vizier set case](../compliance/cases/sets/ICE/krovikan-sorcerer.mtg).

### Payment and fallback timing in Tidal Flats

The 0.15.0 published face `bf39d0f7-f689-45fd-b37b-12d1618fd6e7`
exports the activation as `ForEachObject` with `Effect/Pay` and the
conditional first-strike grant in the loop body. A sequential evaluator
therefore grants first strike before offering payment for the next
attacker. The printed instruction and CR 608.2e–f call for gathering the
payment decisions and then applying the grants for unpaid attackers. The
export should preserve that ordering and the association between each
attacker and its payment decision.
[Cantrip reproduction](https://github.com/vishvananda/cantrip-rs/blob/bf480c7c269f840d7e98f2c9ee647dfc342c0f83/scenarios/tidal-flats-combat-payments.cantrip)
· [Comprehensive Rules 608.2e–f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt).

### Player choices before land destruction in Cleansing

The 0.15.0 face `46b83657-1699-4162-a4bb-b792da396fe6` nests
`FirstWillingPayment(All)` inside `ForEachObject` over lands. Vizier follows
that loop and advances to the next player while asking about the current
land. Under CR 101.4, 118.12a and 608.2e–f, the active player chooses all
lands they will pay for before the next player chooses among the remainder.
The actions follow those choices, and the unpaid lands are destroyed
together. The export needs to preserve the per-player choices, their land
bindings and the final unpaid set. Five Cantrip scenarios diverge at the
payment prompt.
[Comprehensive Rules 101.4, 118.12a and 608.2e–f](https://media.wizards.com/2026/downloads/MagicCompRules%2020261106.txt)
· [Cleansing rules discussion](https://www.mtgsalvation.com/forums/magic-fundamentals/magic-rulings/magic-rulings-archives/588525-cleansing-what-order-are-the-lands-chosen-and-who)
· [Players saving different lands](https://github.com/vishvananda/cantrip-rs/blob/bf480c7c269f840d7e98f2c9ee647dfc342c0f83/scenarios/cleansing-players-save-different-lands.cantrip).

### Standalone keywords in rendered lists

The 0.14.3 live reader accepts The Wandering Rescuer's separate `Flash`,
`Convoke`, and `Double strike` lines, with or without the Convoke reminder.
It refuses Vizier's display form `Flash, Convoke, Double strike` at token 3.
It also accepts separate `Menace` and `Daybound` lines and refuses
`Menace, Daybound` at token 3. Published source and AST admission are sound.
These probes describe optional grammar input forms.

### Aura attachment conjunctions

The 0.14.3 reader returns
`Enchant { hosts: Permanents(AnyOf([CardType(Creature), Subtype(Vehicle)])) }`
for both `Enchant creature and Vehicle` and `Enchant creature or Vehicle`.
`Enchant artifact and creature` and `Enchant artifact or creature` likewise
share an `AnyOf` of the two card types. The `and` readings need an
intersection or an explicit refusal. The printed `or` wording and the
paired compliance cases for its target union are valid.
[Vehicle Aura cases](../compliance/cases/foundation/02-casting).

### Singular source reference in a Battalion trigger

With `Battalion — Whenever this creature and at least two other creatures
attack, put two +1/+1 counters on it.`, the 0.14.3 binder refuses the
counter recipient with `no recent counter recipient`. The singular
`it` refers to the source creature. Using `on this creature` binds the
source explicitly. The finding comes from a synthetic fixture.
[Battalion fixture](../crates/vizier-content-magic-compiler/src/compiler_triggers/battalion/tests.rs).

### Exile the discarded card for Leonardo da Vinci

[Oracle Grammar issue 182](https://github.com/vishvananda/oracle-grammar/issues/182)
tracks the missing graveyard condition in the second activated ability.
The 0.36.0 reading identifies the card after the discard. If a replacement
sends it to exile, the controller cannot pay the cost from the graveyard.

Keep this reading refused. An isolated grammar check restricted the
payment to one discarded card in the controller's graveyard. Only the
move selection changed in the ability and the full card. A simple draw
and discard and Conspiracy Theorist had the same readings. Check the
published fix with both controls and prove that a replaced discard
cannot produce the copy before admitting the card.

## Cross-engine integration preflight

Use the pinned catalog to compare case verdicts and distinguish missing
cards, adapter failures, engine behavior, fixture errors and rules
interpretation. Reproduce changed verdicts before updating expectations.
Keep the current timings for Runesword and Oath of Lim-Dûl. The exact
Cantrip scenarios and their unresolved differences are recorded in the
[comparison registry](../tools/cross-engine-compliance/cantrip-expected-differences.json).
Channel's special action attributes mana to the granting spell or copy.

## Chaos Orb

If Chaos Orb is on the battlefield at resolution, Vizier models the flip as a
success and offers an optional choice of one nontoken permanent. The flip
contacts exactly the chosen permanent, if any. The ability destroys the Orb
through its separate destruction instruction. The
[form tracker](oracle-lowering-status.json) links printed-card compliance
evidence for the choice, the decline path, source departure and the exclusion
of token permanents.

## Release gates

- Verify the pinned Oracle and grammar inputs, recompile verified cards and
  compare catalog admissions, source mappings and rendering.
- Cover new engine semantics with printed-card foundation cases. Run native
  and serialized PlayerView compliance and independently reconstruct recipient
  roots for new decisions, payments or state shapes.
- Publish matching pack, runtime, wire and client artifacts. Use the
  [boundary admission policy](serialized-boundary-admission.md) for version
  and evidence obligations. Start games and replay roots on the matching
  generation.
- For template expansion, bind card, ability and operand data from a
  reviewed AST shape. Keep expected outcomes authored independently of the
  compiler. See [printed-card compliance](real-card-compliance.md) and
  [template structure](compliance-templates.md).
