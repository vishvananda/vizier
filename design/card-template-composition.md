# Card template composition

Status: active

Class templates verify a card with no model turn: the class generator
(`scripts/card_class_cases.py`) substitutes the real card for a foundation
case's generic subject, derives the numbers the card changes, and the
ordinary runner executes the result. Today a template covers a creature whose
whole text is templated keywords (`keyword_class`), Rampage alone
(`rampage_class`), or a card whose whole text is one shape (`shape_class`,
`card_class_shapes`, `card_class_triggers`). On September 25 the owner decided
to extend templates past keywords and single shapes. This page is the plan.
The shape design it extends is
[expansion consolidation, "Shape templates"](expansion-consolidation.md#shape-templates);
the foundation exit check is `card_agent_foundation_template`.

## What is at stake

Measured on September 25 against the live planner's pool of 2,047 compiled
cards waiting for consumer packets (1,267 creatures, 509 other permanents,
271 instants and sorceries). A card counts when its whole text falls inside
the templated categories, so each row after the first assumes the
composition this page specifies. The matching was approximate whole-text
matching, not class admission.

| Templated shapes | Cards fully covered |
|---|---:|
| keywords only (today's keyword templates) | 261 |
| plus the five trigger shapes | 284 |
| plus activated and mana-ability shapes | 380 |
| plus pump and damage spell shapes | 499 |
| plus taplands and Aura statics | 559 |
| plus simple removal, draw and life-gain spells | 569 |

About 1,400 of the 2,047 cards stay outside whole-card templating even with
all of this. They keep the consumer-review path.

The commonest uncovered compiled texts are built from pieces that are
already templated or nearly so (counts are cards):

- lands: `This land enters tapped.` + `{T}: Add {M} or {M}.` 40; the same
  plus `When this land enters, you gain N life.` 30;
- a keyword beside a shape: Flying + `{M}: ~ gets +N/+N until end of turn.`
  18 (6 more with a generic cost); Flying + `When ~ enters, you gain N
  life.` 8;
- Aura statics after `Enchant creature`: `Enchanted creature gets +N/+N` 13,
  `gets -N/-N` 12, `gets +N/+N and has flying` 8, `When this Aura enters,
  tap enchanted creature` 10, `Enchanted creature doesn't untap during its
  controller's untap step` 10;
- riders: `Activate only once each turn.` 27, `Activate only as a sorcery.`
  15, `Any player may activate this ability.` 13, `This spell can't be
  countered.` 11;
- candidate shapes: `{T}: Add one mana of any color.` 16 (10 more with a
  cost), `~ enters tapped.` 12, `{T}: Prevent the next N damage that would
  be dealt to any target this turn.` 11, `{M}: ~ gains flying until end of
  turn.` 9, `Whenever ~ attacks, it gets +N/+N until end of turn.` 8, `~
  deals N damage to each creature and each player.` 7, `{M}: ~ gets +N/-N
  until end of turn.` 7.

`Flash` + `Flying` (10) is keyword composition, which `keyword_class`
already performs, and both registry rows claim the other compatible. Those
ten need a reason found (a cost the fixture pool cannot pay, a stat bound, or
admission not yet reached), not a design. Likewise `activated-pump` already
reads a signed change, and `PumpParameters` refuses one that leaves the
creature's toughness below 1; measure why the seven `+N/-N` cards are out
before writing anything for them.

## Where templates stop today

- **The registry.** `policy/proven-features.json` holds twelve
  `"template": "shape"` families. Eight are proven and substitutable:
  activated-pump, activated-regenerate, activated-tap-target,
  activated-tap-mana, spell-pump-target, spell-damage-any-target,
  land-enters-tapped and enters-gain-life. Four are registered with no proof:
  enters-draw, dies-draw, enters-pump-target and enters-damage.
- **One shape, whole text.** `card_class_shapes.match` requires one shape's
  pattern to `fullmatch` the card's normalized text, and `shape_class`
  requires the source keyword list to name nothing beyond the shape's
  `source_keywords`. A shape row's `compatible_keywords` is `[]` and is never
  read: `shape_class` calls `accepts(frozenset(), ...)`, and
  `card_class_mutation.compatibilities` says "a shape template claims
  nothing".
- **One compiled ability.** The class compiler (`cardpack class-coverage`,
  `crates/vizier-content-magic-compiler/src/bin/cardpack/class_coverage.rs`,
  report schema 5) accepts a creature face with no printed ability or one, a
  spell with one, and a land with one after its intrinsic basic-type mana
  abilities are set aside. It reports one nullable field per shape. Keyword
  abilities are reported separately in `keywords` and take no place in the
  face's printed abilities. Rampage is the exception: it is decoded from a
  printed ability, and the compiler refuses Rampage beside any other keyword.
- **Three kinds.** `card_class_shapes.kind_of` and the compiler's `Kind`
  admit a creature (or artifact creature), a land (or artifact land), and an
  instant or sorcery alone. The triggered shapes take creature subjects only.
  Their registry entries already prove other permanent types, for example
  `foundation.effects.source_entry_gains_life_land`, but only the creature
  case is a template. `normalized` reads the card's name and "this creature"
  as `~` and nothing else.
- **One derivation per card.** `card_class_cases.derived` applies the card's
  shape derivation (`SHAPE_CASES`) whenever the card has a shape, and a
  numeric keyword derivation otherwise. Each `card_class_numeric` derivation
  reads "the subject's one ability statement" of the template's generic
  subject (`_only_ability`) and rewrites the stated pool, stat assertions or
  life totals. A template's actions address the ability by its one-based
  face position, `A activate $x ability printed 1` (see
  `compliance/spec/fixtures.md`).

## 1. Composition

A card is *composed* when its text reads as a sequence of independent
abilities, called *units* here, each of which is a templated keyword or a
templated shape with any riders (section 3), and every template it needs
accepts the card's other units. Such a card is verified by running each
unit's templates with the real card in the subject's place, so the card's
other units are present in every run. This is what keyword cards already
get: a creature with Flying and Vigilance runs the flying template and the
vigilance template, each on the real card, which prints both. What is new is
that a unit may be a shape, and that compatibility is established by
executed pair runs instead of lists.

### Reading the card into units

A new matcher, `composed_class`, joins `card_class_cases.CLASSES` after
`shape_class`, so a card that one existing class covers keeps its cases
unchanged. It reads `card_class_shapes.normalized` text, whose line breaks
separate ability paragraphs:

1. A paragraph of comma-separated words that are all registered keywords
   with templates is a set of keyword units, read as `printed_keywords` reads
   them today.
2. Any other paragraph must `fullmatch` exactly one shape's pattern for the
   card's kind, with the rider suffixes that shape admits (section 3). The
   shape binds its parameters as `Shape.parameters` does now.
3. A kind may require a leading unit: an Aura's `Enchant creature` (section
   2).
4. Every paragraph must be a unit, or the card is outside the class. A
   second sentence, a condition or an unknown keyword still refuses the card.

The two readings rule stays. The source keyword list must equal the keyword
units plus the keyword actions the shape units' `source_keywords` allow.
The compiled report is the third reading (below). The first version refuses:

- two units of one shape, or of one keyword;
- two triggered units on one event, whose order on the stack no template
  scripts;
- Rampage beside anything (the compiler's existing refusal);
- the supertypes every class refuses (World, Snow, Basic).

### One subject, several abilities

The generator does not build a multi-ability generic subject for the
generated cases. Each generated case is its host template with the real card
substituted (`instantiate`), and the real card prints all of its units
because the adapter loads its compiled definition. A composed card therefore
gets its characteristics case plus one case per selected template of every
unit, named as today: `set.<SET>.<slug>.flying`,
`set.<SET>.<slug>.activated-pump`,
`set.<SET>.<slug>.activated-pump-once-each-turn`. Units never collide in a
suffix because duplicate units are refused.

A generic subject with several abilities is built in one place only: the
pair runs of `card_class_mutation` (below). There the host template's
generic subject gains the guest unit's statement:

- a keyword guest, through the existing `with_keyword`;
- a shape guest, through a new `with_ability`, which copies the statement
  from the guest shape's own effect template (its first row with no
  `mutation`, of the card's `variant`). It finds the statement the way
  `_without_ability` does, by `ABILITY_KINDS` and `Shape.ability`, with the
  numbers, cost and options that template states. The spelling added is the
  one the guest's foundation proves, so there is no second spelling to
  maintain.

The guest statement is appended after the host's own statements, so the
host's `ability printed N` keeps addressing the host's ability. Nothing pays
for or triggers the guest in a pair run except what the host's scenario
does. That is deliberate. When the host casts its subject (flash, an
enters template) or destroys it (dies-draw), a guest trigger fires in the
pair run exactly as it would on the real card. If the scripted passes no
longer match the game, the run ends with the adapter rejecting play; if the
trigger changes an asserted number, the check fails. Either way the pair is
refused.

### Which template supplies each assertion

Each generated case's check is its host template's check, derived for the
real card by the host unit's derivation. No case merges two units'
assertions. The existing rule carries the weight: a template asserts the
outcome its unit produces and what distinguishes it from its mutant, and
nothing else. Under composition, an incidental assertion becomes a hazard
that the pair run exposes:

- `stack.objects = []` in a template whose subject is cast breaks when a
  guest's enters trigger is still on the stack. The host template should pass
  priority until the stack is empty or drop the assertion.
- A host that asserts stats (activated-pump, Rampage) or a life total derived
  from power (trample's defender, lifelink's controller) breaks under a guest
  that changes the subject's stats. An attack trigger that pumps is one such
  guest. The pair fails, so that pairing stays out until a derivation that
  adds the guest's change is written. The first version writes none.

### Mutants per unit

Each template keeps its own mutant, unchanged: its generic subject without
its keyword, its shape's ability or the row's option
(`card_class_mutation.mutant`). The mutant must fail. A template's mutant
does not depend on which cards use it.

Composition adds a *composed mutant* for each pair: the host's generic
subject without its own unit and with the guest. It must fail. It shows that
the guest alone cannot produce the outcome the host case asserts. Today that
reasoning is written by hand as an exclusion. The reach row excludes flying
because "a flying subject blocks the flyer without reach". The composed
mutant of the reach template with a flying guest would pass instead of
failing, so the pair run would refuse that pairing by itself. A composed
mutant's identity follows the existing scheme:
`foundation.class_mutation.<case>_without_<own>_with_<guest>`, beside
`foundation.class_compatibility.<case>_with_<guest>` for the pair's passing
run.

A pair is therefore two runs: host with guest (must pass) and host without
its own unit, with guest (must fail). The existing keyword-to-keyword claims
run only the first. Running composed mutants over the existing
`compatible_keywords` lists can only remove claims. Run it once, review
every removal, then enable it for keyword pairs too.

### Numeric derivation per unit

Each template's derivation reads the template's generic numbers as it does
now, and the real card's numbers from the host unit's bound parameters, not
from the card as a whole. `derived` dispatches on the template's unit rather
than on whether the card has a shape. Today a card with a shape applies the
shape's derivation to every template it has, which would misapply it to a
composed card's keyword templates. The bindings:

| Binding | Source in a composed card |
|---|---|
| Stated pool for an activation (`_paid`) | the host unit's cost, times its activations |
| Stated pool for a cast subject | the card's printed cost, where the template states the pool it casts from (the enters templates); flash's fixture pool is unchanged |
| Stat assertions | the printed stats and the host unit's change |
| Life and damage assertions | the host unit's amount, or the printed power for a keyword derivation |
| `ability printed N` in the actions | the host unit's face position, from the compiled report |
| Trigger choice (`choose for $subject choice 0`) | unchanged: at most one trigger per event |

The ability position is the one new rewrite. The host template's generic
subject prints its ability at position 1. The real card's unit may sit at
position 2 or later: keyword abilities take no face position, shape units
do. The derivation rewrites the template's `ability printed K` to the unit's
compiled face position, and admission requires the text's paragraph order
and the compiled order to agree.

Pair runs keep their template's check unchanged, as `with_keyword` does,
since the generic numbers are the template's own.

### What "compatible" means

For a host template row T of unit U and a guest unit G on the same card:

- **G is compatible with T** when T's case passes with G on T's generic
  subject, T's composed mutant with G fails, and T's row does not exclude G.
- **A keyword guest on a shape host, a shape guest on a keyword host, and a
  shape guest on a shape host** all use this definition. The only
  difference is how the guest statement is added (`with_keyword` or
  `with_ability`).
- **A card is composed** when, for every unit and every template row
  selected for it, every other unit on the card is compatible with that row,
  and the class compiler reports the same units.
- **Kinds must agree.** A pair runs only on a row written for the card's
  kind (section 2). The tap-mana template's generic subject is a creature,
  so a land's units pair against a land row, not against it.

### How the registry declares it

Compatibility between a keyword and a shape, or between two shapes, is an
executed claim computed from demand, not a list. September 23's design
proposed `compatible_shapes` on keyword rows and `compatible_keywords` on
shape rows. Those lists grow as templates times units, with every new shape
adding a column to every row. Each listed claim is executed anyway, so the
list adds maintenance and no proof. Instead:

- A template row's `subject_contract` gains `"composition": "executed"`: the
  row may host other units, each pair admitted by execution. A row without it
  stays whole-text only, as every shape row is today, so a template's author
  opts in after checking that it asserts only its unit's outcome.
- `excluded_keywords` stays, and `excluded_shapes` joins it: a pair its
  author knows decides the case, with the reason in the entry's `comment`.
  An excluded pair needs no run and admits nothing.
- `compatible_keywords` stays on keyword rows for keyword guests. It is the
  existing executed list and covers today's 261 cards. Moving keyword pairs
  onto the demand-executed mechanism can follow once the composed-mutant
  review above is done.
- `card_agent_proven_features` validates the new fields.
  `card_agent_foundation_template.required` keeps refusing a template whose
  contract does not say what it was checked against. For a row with
  `"composition": "executed"`, the pair runs are that statement.

Pairs are executed in three places, each against the exact tree:

1. **A shape family's foundation check** (`exit_check`) runs its templates'
   pairs for the composed cards among its family's pending cards. It also
   runs the pairs in which an opted-in template of another family hosts the
   new shape for those cards. The pending pool is read once before the
   runner, as `card_agent_foundation_opt_out` already reads it (about
   fifteen seconds).
2. **Class admission** (`card_class_cases.admission`, driven by
   `card_class_admission`'s session and the driver's `on-change` sweep) adds
   each candidate's pairs to the same prepared corpus and runner invocation
   as the foundation proofs, deduplicated across candidates. A per-request
   clone costs minutes, and a pair run costs seconds. A failed pair refuses
   that card alone, as `refuse_invalid` already does, and the sweep's
   retained decisions name the pair and its failing assertion.
3. **The template packet's execution** proves its pairs again at its base,
   with the cards' generated cases, because admission grants no reusable
   proof.

`card_agent_foundation_opt_out` counts composed matches beside keyword-only
creatures and whole-text shapes, so a family declared `none` is weighed
against the cards composition would take.

### The compiled report

Report schema 6 replaces the per-shape nullable fields with `abilities`: the
face's printed abilities in face order, each `{index, shape, parameters}`,
where `parameters` is what `compiled()` returns today. `shapes()` stops
requiring one printed ability. Every printed ability must decode into a unit
its kind admits, or the card reports no shape and its `reason` names the
first ability that did not decode. The per-kind rules stay: a land's
intrinsic mana abilities are set aside first, and Rampage stays alone.
`compiled_coverage` requires the list to equal the text's shape units in
order, and `keywords` to equal the source's. Older readers reject schema 6,
as they rejected each earlier bump. The foundation check's `compiled_shapes`
requires each exemplar's list.

### Composition multiplies every shape

A shape added after composition covers the cards that print it alone, plus
every card that prints it beside keywords and other shapes whose pairs pass.
The unit costs one template and its foundation; the pairs cost runs, not
authoring. The same holds for keywords: each proven keyword widens every
opted-in shape row. That multiplication is why composition comes first, and
why pair runs have to stay demand-driven and batched into runs that already
happen.

## 2. Subjects other than creatures

A kind decides four things: which shapes may be its units
(`Shape.kinds`), how `normalized` reads its self-reference, how the
characteristics case places it, and how the class compiler recognizes it
(`Kind` in `class_coverage.rs`, `kind_of` in `card_class_shapes`). Template
rows gain `kinds`, the card kinds the row's case is written for, defaulting
to the shape's kinds. A unit selects a row of the card's kind, and a
triggered shape gets one row per kind it serves.

- **Lands** (a kind today). The 40 dual taplands need three things:
  composition of `land-enters-tapped` with a mana unit; a new
  `activated-tap-mana-choice` shape, `{T}: Add {M} or {M}`, whose template
  asks for one mana of each color through the case language's `producing`
  choice, with a derivation that rewrites both colors; and `land_shapes`
  accepting an ordered list of non-intrinsic abilities. The 30 gain lands
  add an `enters-gain-life` row for lands. Its foundation case already
  exists (`foundation.effects.source_entry_gains_life_land`) and would be
  rewritten for substitution: the land is played from hand, so there is no
  pool to derive, and A's life is the one moved assertion. `normalized`
  reads "this land" as `~` on a land.
- **Artifacts.** A new kind, types exactly `Artifact`, with no stats. The
  characteristics case already works as written: battlefield, no power or
  toughness. The first units are `{T}: Add one mana of any color`, with and
  without a generic cost, and activated abilities whose templates don't read
  the source's stats. Such a template can carry `kinds: [creature,
  artifact]` only after a foundation runs it with an artifact subject.
  `normalized` reads "this artifact" as `~`.
- **Auras.** A new kind: types exactly `Enchantment` with subtype Aura, and
  `Enchant creature` as the leading unit (source keyword `Enchant`). Its
  behavior, targeting on cast and attachment, is exercised by every Aura
  template's cast, so it has no template of its own. Its generic subject
  prints the case language's enchant spell ability, as
  `aura-enchant-enchantment-attaches` does with
  `spell aura_enchant_enchantment`. An Aura template needs a host: the case
  states a generic 20/20 creature and casts the Aura from a stated pool
  targeting it (`A cast @aura as $aura targeting $host`), and the derivation
  rewrites the pool to the card's cost. Then:
  - `enchanted-creature-pump`, `Enchanted creature gets ±N/±N`, moves the
    host's two stat assertions by the change. Its bound matches
    spell-pump-target's: a toughness change below -19 stays out. The mutant
    loses the static.
  - `+N/+N and has flying` needs a check that the host has flying. If the
    case language has no fact for a granted keyword, the template shows it
    as the flying template does, by a ground blocker the host's attack
    rejects. That is the family foundation's question.
  - `When this Aura enters, tap enchanted creature`: B's untapped host is
    asserted tapped.
  - `Enchanted creature doesn't untap during its controller's untap step`:
    the case crosses the host controller's untap step, as
    `foundation.turn.static_untap_restriction` does, and asserts the host still
    tapped.

  The ten Claustrophobia-style cards print both of the last two, so they are
  compositions of the Aura kind. The characteristics case cannot place an
  unattached Aura on the battlefield, where the state-based check puts it
  into the graveyard. It asserts an Aura in its owner's hand, as it does a
  spell. `normalized` reads "this Aura" as `~` and leaves "enchanted
  creature" literal: it names the host, not the subject.
- **Instants and sorceries** (a kind today, as `spell`). They are cast from
  hand from a pool of their printed cost, and their characteristics case
  asserts them in hand. Spell shape rows use the `source` role while flash
  uses `spell`. Spell shape rows should move to `spell`, whose `accepts`
  already refuses a cost the fixture pool cannot pay, so the pool rule sits
  in the contract rather than only in each shape's parameters. A spell's
  mutant keeps an inert effect (`INERT_SPELL`), which serves the new spell
  shapes as well. A spell's one resolution is one ability, so two effect
  sentences on a spell are a new shape, not a composition. Composition on a
  spell is its effect plus riders.

The compiler's `Kind` gains `Artifact` and `Aura`. Each kind lists the
decoders its units may use, as `shapes()` does per kind today.

## 3. Modifiers

A rider is an option of its base unit, not a unit. It is parsed as a suffix
of the base shape's paragraph, as activated-pump's pattern already reads
` Activate only once each turn.` into `once_each_turn`. Each base shape's
row set gains one restriction row per rider it admits, with `mutation`
naming the option, as `self_pump_once_each_turn_rejects_second_activation`
does today. A rider template must be written per base shape: substitution
puts the real card in the case, so the case must activate the real card's
own ability with its cost and targets. The base's derivation serves the
rider row unchanged.

- `Activate only once each turn` (27): generalize the existing pattern
  suffix and `mutation: once_each_turn` from activated-pump to every
  activated shape. `plain_activation` in `vizier-content-magic`'s
  `activated_shape.rs` already carries `tracking` for it.
- `Activate only as a sorcery` (15): the template activates when sorcery
  timing forbids it and expects `illegal;`. The mutant without the rider
  activates legally and fails. The decoder reports the activation's
  `timing`, which `plain_activation` requires to be `ActivationTiming::Any`
  today.
- `Any player may activate this ability` (13): player B activates the
  ability of A's permanent from B's stated pool, and the check asserts the
  effect. The mutant without the rider rejects B's activation and fails. The
  decoder reports `authority`, which is required to be
  `ActivationAuthority::Controller` today.
- `This spell can't be countered` (11): a rider on a spell shape. A casts
  the subject, B casts a generic spell printing
  `spell counter_target_spell` at it, and the check asserts the subject's
  effect. The mutant without the rider is countered, loses its effect and
  fails. `decode_spell_*` report the rider.

Rider spellings the case language lacks today (no foundation case states
sorcery timing, any-player authority or an uncounterable spell) are added by
the foundation that builds the rider, as `card_class_triggers` requires of
the trigger spellings. The compiled report carries each activated unit's
`restrictions` and each spell unit's rider flag in `parameters`, and
admission compares them as it compares `once_each_turn` now.

The base unit's effect template must also pass with the rider present: the
activation it scripts has to be one the rider allows. That is a pair run
like any other, with the rider as the guest option (`with_option`, the
inverse of the rider mutant), and the effect row must pass it. It has no
composed mutant, since a rider without its base ability is nothing.
`shape_class` refuses any `mutation` other than `once_each_turn`. That
becomes a lookup: a card with rider R selects the base row with
`mutation == R`, or is outside the class when there is none. A rider row per base shape multiplies with
the shapes, like pairs, so each rider is written first on the base shapes
that carry it most in the pending pool. Measure that per-base split before
writing rows; the counts above are across all bases.

## 4. New shapes by count

Each is a `Shape` with a pattern, parameters, the generic subject's
statement, a `compiled()` report and a derivation, plus a foundation with a
substitutable template and a content-owned decoder, as
`card_class_triggers` describes for the triggered shapes.

| Shape | Cards | Kinds | Template and derivation |
|---|---:|---|---|
| `activated-tap-mana-choice`, `{T}: Add {M} or {M}` | 40 with enters tapped | land, creature | consumer asks for each color; rewrite both colors |
| `activated-tap-mana-any`, `{T}: Add one mana of any color` | 16, +10 with `{N}, {T}` | creature, land, artifact | consumer costs one colored mana the subject must `produce`; the costed form also rewrites the pool |
| Aura statics (section 2) | 13 + 12 + 8 + 10 + 10 | Aura | host stats, tapped, still tapped |
| `enters-tapped` on a creature, `~ enters tapped` | 12 | creature | cast from the printed-cost pool, asserted tapped; no numbers |
| `activated-prevent-damage`, `{T}: Prevent the next N damage ... any target this turn` | 11 | creature | a damage source deals more than N to the target; assert the reduced damage or life; derive N |
| `activated-gain-flying`, `{M}: ~ gains flying until end of turn` | 9 | creature | activate, attack, ground blocker rejected (flying's case); derive the pool |
| `attacks-pump`, `Whenever ~ attacks, it gets +N/+N until end of turn` | 8 | creature | attack, trigger resolves, assert stats; stat-changing, so pairs with stat-reading hosts fail |
| `spell-damage-each`, `~ deals N damage to each creature and each player` | 7 | spell | a 20/20 per player and both life totals; N below 20 |
| `+N/-N` activated pump | 7 | creature | activated-pump's pattern already reads it; find the refusal first ([What is at stake](#what-is-at-stake)) |

The trigger shapes that are registered and unproven (enters-draw, dies-draw,
enters-pump-target, enters-damage) need their family foundations, which the
planner already schedules. Their rows take `"composition": "executed"` from
the start.

## 5. Order, unlocks and exit checks

Stages, in order. Each unlock is a row of the table above. The table's rows
assume composition, so none of the rows past the first is reached without
stage A.

- **A. Composition machinery, no new shape.** `composed_class`,
  per-unit derivation with the ability-position rewrite, `with_ability` and
  composed mutants in `card_class_mutation`, pair runs in
  `card_class_cases.admission` and `exit_check`, `"composition"` and
  `excluded_shapes` in `card_agent_proven_features`, and report schema 6.
  Opt in the proven shape rows that pass their pair runs. Unlocks the
  keyword-beside-shape cards among proven shapes: Flying with activated-pump
  (18 + 6) and Flying with enters-gain-life (8) are the first exemplars.
- **B. Trigger shapes** proven by their foundations, composed from the
  start: to 284.
- **C. Activated and mana-ability shapes and the activation riders.** The
  tap-mana-any, prevent-damage, gain-flying, attacks-pump and creature
  enters-tapped shapes, and once-each-turn, sorcery and any-player on the
  bases that carry them: to 380.
- **D. Pump and damage spells**, with the uncounterable rider and the
  wordings today's two spell patterns do not bind: to 499. The measurement's
  categories are wider than those two patterns. First count, per wording at
  the base, which recipients and granted keywords the 119 cards print, as the
  September 24 survey did for the triggers.
- **E. Taplands and Aura statics.** Land composition, the choice-mana shape,
  the land enters-gain-life row, and the Aura kind with its host template
  and four statics: to 559.
- **F. Simple removal, draw and life-gain spells**: to 569.

Every stage passes the checks `card_agent_foundation_template` describes for
keywords, extended to units and pairs, on the exact tree:

1. every new or changed template passes as written;
2. it fails without its unit (the keyword, the shape's ability, or a rider
   row's option);
3. every pair its family's pending composed cards need passes with the
   guest, and its composed mutant fails;
4. every existing template that hosts the new unit for such a card passes
   with it and fails in its composed mutant;
5. each exemplar's generated cases pass: at least one composed exemplar per
   new unit where the pool has one, and a near miss (a card with one extra
   sentence) that the class refuses;
6. the class compiler reports each exemplar's units, in order, with the
   text's parameters (`compiled_shapes` on schema 6).

Stage A also passes:

7. `card_class_cases.py check` reports no stale generated case, since the
   generator change leaves every existing whole-text and keyword card's
   cases unchanged;
8. the composed mutant of the reach template with a flying guest passes, so
   the pair is refused, reproducing the hand-written exclusion;
9. the one-time run of composed mutants over the existing
   `compatible_keywords` claims is reviewed before keyword pairs use them.

A new kind (stage E, and artifacts wherever they first appear) also passes
each exemplar's characteristics case in its new placement: an Aura in hand,
and an artifact on the battlefield without stats.

### Stage A as built (2026-09-25)

Stage A follows the plan above. Where the plan left something open, it took
the smallest consistent choice:

- **Creatures only.** `composed_class` composes creature cards. Template rows
  do not name card kinds yet (section 2), and every keyword template's
  subject is a creature, so a land or a spell with several units stays
  outside the class until its rows can say which kind they serve.
- **Positions.** A unit's position is its one-based paragraph number among
  the nonempty lines of the normalized text (`card_class_shapes.paragraphs`).
  These are the compiler's source clauses, so a keyword paragraph takes a
  position: Flying followed by a pump puts the pump at `ability printed 2`.
  Schema 6's `index` is the compiled ability's display ordinal plus one,
  which is the same number, and `shape` is the generator's shape name
  (`land-enters-tapped` for the tapped-entry replacement). Schema 6 still
  refuses a spell with more than one printed ability. A land lists every
  non-intrinsic ability in face order.
- **Keyword rows keep their lists.** `"composition": "executed"` on a
  keyword row admits shape guests by execution. Keyword guests on that row
  are still decided by its `compatible_keywords`, and
  `card_agent_foundation_template.required` still requires that list on a
  keyword row. A shape row that composes needs no list: its pairs are the
  statement. `excluded_shapes` is accepted only on a row that composes.
- **Pair identities.** A shape guest's token is its name with `-` read as
  `_`, followed by its variant when the guest row has one
  (`..._with_activated_pump`, `..._with_enters_damage_each_opponent`). A
  restriction row's composed mutant removes the row's option, as its own
  mutant does. When the host's subject already prints a keyword guest (the
  flying defender), the passing run is the template as written and the
  composed mutant is its own mutant, which keeps the guest.
- **Appending.** `with_keyword` now appends the keyword after the subject's
  own statements for every claim, as `with_ability` does, so a host's
  `ability printed 1` never moves.
- **Bounds.** A composed card may select at most seven template cases, so
  its inventory stays within `card_class_generation.MAX_CASES` with the
  characteristics case.
- **Where pairs run.** Class admission adds the pairs to the proof run of
  the cited foundations (`card_agent_foundation_proof.execute(...,
  pairs=...)`). Class packet generation goes through the same admission, so
  a template packet proves its pairs again at its base. The foundation exit
  check reads the pending pool only when some template composes, and runs
  the pairs that the pool's composed cards need and that touch the
  families.
- **The entry life template.** `foundation.effects.source_entry_gains_life_creature`
  cast its subject straight from its definition, so neither the derivation
  nor substitution could put a card in its place, and admission refused
  every gain-life card. It now places the subject in hand and casts it by
  alias. What it proves is unchanged.

Measured from the stage A branch on Ralph on September 25, against the live
planner's pool, which held 2,007 compiled pending cards that day. The keyword
and shape classes match 357 of them (199 keyword-only, 158 whole-text
shapes). The composed class matches 94 more, most often Flying with
activated-pump (19), Flying with enters-gain-life (8) and Flying with
activated-regenerate (5). Class admission ran the 73 pairs those cards need
beside the cited foundations and admitted 93. Every pair held. Flowstone
Hellion is refused because the compiler does not read its `{0}` cost as the
pump shape, so the two readings disagree.

The other stage A checks:

- `card_class_cases.py refresh` changes no committed generated case (check
  7).
- The reach template's composed mutant with a flying guest passes, so
  execution refuses that pair, as the hand-written exclusion does (check 8).
- All 367 `compatible_keywords` claims were run once as pairs (`mutations
  --composed`). Every composed mutant fails, so no claim is removed and
  keyword pairs can move onto the executed mechanism when wanted (check 9).
- The fixed entry life template passes, its mutant fails, and the composed
  exemplars Dawning Angel and Jedit's Dragoons pass their generated cases.

### Stage B as built (2026-09-25)

The composition machinery of stage A already served triggered units: a
trigger's statement is found by `ABILITY_KINDS` like any other, so
`with_ability` appends it and a trigger host's composed mutant loses it.
Stage B opted the proven trigger rows in and made the rest compose from
their registration. Where the plan left something open:

- **Which rows opt in.** Both proven trigger families that landed on main
  that day, enters-draw and enters-damage, beside enters-gain-life from
  stage A. Each enters-damage recipient row composes on its own: a card's
  unit selects the row of its recipient, and as a guest its statement is
  copied from that row, so a pair names the variant
  (`..._with_enters_damage_any_target`). Main's double strike and
  indestructible keyword rows, proven after stage A, opt in too.
- **Composed from the start.** `card_agent_foundation_template.required`
  refuses a proven template row of a shape a creature prints unless it
  declares `"composition": "executed"`. That is every shape the composed
  class reads; spell and land shapes stay whole-text until their kinds
  compose. dies-draw and enters-pump-target have no rows yet, so their
  foundations register composing rows or their review fails, and their
  check runs the pairs the pending composed cards need. The shape template
  contract (`SHAPE_TEMPLATE_SPEC`) and the family foundation prompt tell
  the editor to opt in, that check runs the pairs, and that a failed pair
  becomes a reasoned exclusion on the failing row.
- **No position rewrite for triggers.** A trigger template never addresses
  `ability printed N`: it casts or destroys its subject, and its target is
  its event's one choice (`choice 0`). The derivation is the trigger's own,
  reading the real card's cost; `printed_position` changes nothing in it.
- **Two triggers on one event.** The composed class already refused them.
  A pair of them is now refused wherever it is built
  (`card_class_mutation.one_event`), including a review run
  (`mutations --pair`), since its outcome would depend on an unscripted
  stack order. An enters trigger beside a dies trigger composes.
- **Host templates.** Every pair the pool needed held, so no row gained an
  exclusion. A host whose scenario fires a guest trigger it does not script
  (a cast subject with an any-target entry trigger) would fail its pair and
  refuse the card; its foundation's check then asks for the exclusion.

Measured from the stage B branch on Ralph on September 25 against the
planner's pool at the branch's base, which held 2,114 compiled pending
cards. Before stage B (the landing branch, which already had the entry
draw and damage foundations as whole-text shapes) the classes matched 474
of them and admission admitted 452, 94 of the 95 composed. After it they
match 487 and admit 465: the composed class matches 108 and admits 107.
The 13 new admissions are all composed trigger cards: nine Flying or
Defender creatures with an entry draw (Muse Drake, Wall of Omens, Baleful
Strix with deathtouch too), Llanowar Visionary (entry draw and tap mana),
Nebula Dragon (Flying and entry damage) and Tyrant of Kher Ridges (Flying,
entry damage and a pump). Flowstone Hellion stays refused, as in stage A.
The plan's table counted 284 with the five trigger shapes by approximate
whole-text matching over 2,047 cards; class admission counts differently,
and dies-draw and enters-pump-target have no compiled pending cards until
their foundations build them. Over the whole pending pool, including
uncompiled cards, those two families will add 13 and 8 whole-text cards and
20 composed ones the moment their composing rows land.

The exit checks, run as `card_class_cases.py mutations enters-draw
enters-damage` with the 13 cards:

1. the enters-draw template and the three enters-damage templates pass as
   written;
2. each fails without its trigger;
3. and 4. the 12 new pairs hold, in both directions: each trigger template
   with Flying, Defender, deathtouch, the pump or tap mana on its subject
   passes and fails without its trigger, and the flying, defender,
   deathtouch, pump and tap-mana templates each pass with the trigger and
   fail without their own unit;
5. the 13 exemplars' 28 generated cases pass, and near misses stay outside
   the class (Arctic Wolves, whose cumulative upkeep has no template;
   Messenger Falcons, whose hybrid cost a cast template cannot state);
6. admission compared the class compiler's schema 6 units with the text for
   each of the 13 and admitted them.

### Equipment kind and the equip-pump shape (2026-09-27)

The equip family landed on September 27 with 597 pending cards, none a
keyword-only creature, so its entry declared `template: none`. Measured that
day against the planner's pool, 116 of those cards were unlocked by the
registration alone, and 22 of them print the same two paragraphs:
`Equipped creature gets +N/+N.` over `Equip {N}`. About twenty more add one
or two granted keywords ("and has flying"). Section 2 planned the artifact
kind for mana abilities; Equipment came first because it has a template
ready to write. Where the plan left something open:

- **The kind.** `equipment` is a card whose types are exactly Artifact with
  the Equipment subtype and no stats (`kind_of`; `Kind::Equipment` in
  `class_coverage.rs`). Its characteristics case asserts it on the
  battlefield without power or toughness, as written for any permanent.
- **One shape, two paragraphs.** The shape's pattern
  (`card_class_equipment.EQUIP_PUMP`) reads both paragraphs as one unit at
  position 1, so an Equipment is a whole-text shape, not a composition of a
  static and a keyword. The compiler reports its two compiled abilities, the
  static bonus and then the Equip, as that one unit (`decode_equip_pump`),
  so the two readings agree by construction; a card printing them in the
  other order, a granted keyword or another sentence is outside. The pattern
  reads only a generic Equip cost, since `compiler_equip` builds Equip from
  that cost alone.
- **A generic Equipment with two abilities.** The template
  (`foundation.effects.equip_pump_attaches_generic_bonus`) prints the static
  bonus and the Equip on its generic subject, equips a generic 2/2 as its one
  action (`ability printed 2 targeting`) and asserts the creature's stats
  plus the bonus. The mutant loses the static (`Shape.ability`); the Equip
  itself is the family's own foundation cases' proof, which the entry cites.
  The derivation rewrites the pool to the real card's equip cost and moves
  the equipped creature's two stat assertions, as spell-pump-target does for
  its target. The template's generic bonus is nonzero in both stats so each
  assertion is unambiguous; a real card's bonus must keep the 2/2 alive.
- **Two registry entries.** A shape entry is named by its shape and carries
  no keywords, so the template lives on a new `equip-pump` entry beside the
  `equip` family entry, which keeps its keyword matcher and its `none`
  classification with a reason that names the shape entry. Its row composes
  nothing: composition reads creature units only.
- **The absorbed keyword.** The compiler compiles Equip as an activated
  ability and lists no `Equip` keyword, while the source does.
  `Shape.absorbed_keywords` names it, and `compiled_coverage` compares the
  compiled keywords with the source's list less the absorbed ones.

Next for Equipment, by count: the granted-keyword variants (`+N/+N and has
flying`, `has double strike`), which need a check that the equipped creature
has the keyword, shown the way the flying template shows it, by a ground
blocker the attack rejects.
