# Compliance templates

Status: active

Owner decision, 2026-10-14: a class template is part of the compliance test
interface. A foundation case declares itself a template, a card cites the
template with its bindings, and the runner executes that instance from the
template directly. No per-card case file is written. This replaces the class
generator's materialized cases (`card_class_cases.py` writing
`class:generated` set cases) and is the mechanism the
[migration lane](migration-lane.md)'s template stage converts hand-written
cases to.

## Why

Today a template is shared and its instances are not. The generator
substitutes each real card for the foundation's generic subject, derives that
card's numbers in Python (`instantiate`, `derived`, the per-shape
`SHAPE_CASES` rewrites), and commits the result: 3,025 generated set cases. A
template change rewrites all of its instances (`card_class_cases.py
refresh`), and `check` fails when one drifted. The only recorded reason is a
pilot shortcut ("generate ordinary set cases and use the existing
execution/publication lane",
[expansion consolidation, C7](expansion-consolidation.md#c7-run-the-foundation-to-cohort-pilot)).
Converting the 303 hand-cased cards a template already covers that way would
replace 163 hand cases with 629 generated files.

## The interface

### A template is a runnable foundation case

Grammar `compliance = 4` adds one header block. A template stays a complete
case: run alone, it runs with its generic subject and default values, exactly
as it does today.

```text
compliance = 4;
id = "foundation.effects.self_pump_activation_changes_printed_stats";
...
template {
  subject @pumper;
  parameters {
    power = 2; toughness = 2; power_change = 1; toughness_change = 1;
    pool = { green: 1 };  # the activation cost, paid once
    position = 1;         # the ability's place on the face
  }
}
...
  mana A = %{pool};
...
  A activate $pumper ability printed %{position};
...
$pumper.power = %{power + power_change};
```

- `subject @name` names the one local definition an instance replaces with a
  real card. The template must place it exactly once; the check refuses
  otherwise (today's `instantiate` rule, now a grammar rule).
- `subject @name from "Card Name"` uses a catalog card as the standalone
  default. An instance uses its own card at the same placement. Place the alias
  exactly once and omit its local definition. This allows a template to use a
  complete printing with multiple faces.
- `parameters` declares each value an instance may bind, with the generic
  subject's value as its default. The default's kind is the parameter's type:
  an integer, a word (`color = green`), a string (`resulting_face = "Back Face"`),
  a list of words or strings
  (`colors = [green]`, `supertypes = ["Legendary"]`, `subtypes = []`) or an
  ordered kind-to-count map (`pool = { white: 1, colorless: 2 }`, `pool = {}`).
  A default is never `none`.
- Values in `state`, `actions` and the `.check` may be placeholders. `%{name}`
  renders the parameter's value as the grammar spells it; an integer
  placeholder may also be a sum or difference of integers and integer
  parameters (`%{2 + bonus}`, `%{cost - cost}`); anything else is invalid. A
  printed fact the template derives from (power, a cost, an ability's position,
  the color a mana ability adds, the printed type line) is a parameter too,
  with the generic subject's value as its default. Without an instance,
  placeholders evaluate from the defaults.
- A card may lack a fact the generic subject has: a land prints no power, most
  cards print no supertype. Its instance binds that parameter to `none`, and
  the one line carrying a placeholder written `%{name?}` is omitted from the
  expansion (`$card.power = %{power?};`). `none` reaching a placeholder without
  the `?`, and `?` on anything but a bare parameter name, are invalid. This is
  the only conditional form; nothing else in a template varies by card.

Typed parameters extended `compliance = 4` in place (decision taken under the
owner's go of 2026-10-16): every version 4 template and instance written
before them keeps its exact meaning, the version's contract of expanding to
version 3 before any adapter sees it is unchanged, and a parser without the
extension refuses a typed default as invalid input, which is the suite's rule
for unknown syntax. The grammar README records the decision beside the grammar.

The base compliance grammar (`vizier-compliance-core`, the runner's
`syntax.py`) owns the block, the placeholders and their evaluation, with no
game word; which facts a subject has is the game's vocabulary (the
[placement rubric](shared-backend-transition.md#placement-rubric) puts the
compliance syntax, framing and fact grammar in base and parsing, fixtures,
execution and observation in each game).

### An instance is a citation with bindings

A set's instances are listed in `compliance/instances/sets/<SET>.toml`:

```toml
[[instance]]
card = "Akrasan Squire"
template = "foundation.combat.exalted_strengthens_other_attacker"
bindings = { bonus = 1 }
```

The instance's case id is the set-case id the generator already gave it
(`set.<SET>.<card-slug>.<template-suffix>`), so support records cite it in
`set_cases` unchanged and promotion, publication evidence and coverage keep one
citation currency. The instance covers the template's `covers`.

Bindings are explicit data because a card's printed numbers must come from its
Oracle text, never from the engine under test. A binding is written as its
value's spelling: an integer stays an integer and every other value is the
string of its spelling (`"color": "white"`, `"supertypes": "[\"Legendary\"]"`,
`"pool": "{ red: 1, colorless: 1 }"`, `"power": "none"`), so records and
manifests carry no second encoding of the grammar's values, and a binding's
type is checked against the template's default when it expands. An instance's
source of truth is the card's support record (`instances`: case id, template,
bindings), which already lists its `set_cases` and is the one file per card
the pipeline writes. The index generator derives each set's manifest from the
set's own records into the prepared corpus, as it derives the coverage ledgers
(`scripts/card_template_instances.py`); the manifests are never committed,
because a shared per-set file written by parallel class packets would conflict
at every merge. The game's binder (Magic: `card_class_cases.bind` over the
class matcher in `card_class_shapes`) reads each declared parameter by name
from the card's printed face when it admits a card: `power` and `toughness`
(`none` without printed stats), `rampage`, `colors`, `supertypes` (`none` when
the card prints none), `card_types` and `subtypes` (Changeling lists every
creature type), `pool` (the convoke template's missing-symbol pool, a cast
shape's printed cost, or an activated shape's cost paid once per activation
the template makes), `position` (the unit's place on the face), `color` (the
mana a tap-mana unit adds) and the unit's `power_change`, `toughness_change`
and `amount`. A parameter it cannot read, or whose fact has another type than
the default, refuses the card, and so does an instance that does not expand to
exactly the case the derivation (`SHAPE_CASES`, `characteristics`, the numeric
checks) renders, apart from its tag: the derivation stays as the independent
second reading of what the template must say. `card_class_cases.py check`
recomputes every listed instance and refuses drift; `refresh` rewrites it.

### The runner executes instances

The runner loads each set's manifest beside its case files. For an instance it
takes the template's parsed document, places the real card for the subject,
evaluates the placeholders with the bindings, and builds an in-memory case with
the instance id, the template's `covers`, the set's tag and `class:instance`. The adapter receives that concrete case; adapters and the adapter
protocol do not change. `select`, `test --case` and suite selection (`set:<CODE>`
includes the set's instances) treat instances as cases.

The printed-characteristics case of each card (`set.<SET>.<slug>`) is an
instance of two more templates under
`compliance/cases/foundation/00-characteristics`:
`foundation.characteristics.printed_face` asserts a permanent's printed facts
on the battlefield and `foundation.characteristics.printed_spell_face` an
instant's or sorcery's in its owner's hand (the check spells a scoped zone,
`A.hand`, which no word parameter can). Their generic subjects are a legendary
bear and a legendary sorcery, so the standalone cases assert every line; a
card without a supertype or without stats binds `none` and its instance omits
those lines. A record lists the characteristics instance like any other.

## What changes where

| Owner | Change |
| --- | --- |
| Base compliance grammar (`vizier-compliance-core`, runner `syntax.py`, `check_format.py`) | `compliance = 4`, local or catalog defaults, typed parameters and placeholders, and valid and invalid vectors in both languages |
| Runner (`compliance/runner`) | Instance manifests, expansion into `Case`, selection, `check` validation of bindings through the game binder |
| Magic binder (`scripts/card_class_*`) | Writes and verifies instance manifests instead of case files; its numeric rewrites become placeholders in the templates |
| Foundation templates | Gain `template` blocks and placeholders saying what the rewrites `SHAPE_CASES`, `rampage_check`, `convoke_case`, `player_damage_check` and `life_gain_check` derive; two printed-face templates replace `characteristics()`'s generated text |
| Evidence and indexes | Accept instance ids; card coverage counts instances by their template's `covers` |

Grammar changes follow the suite's rule: grammar, README, vectors, Python
tests and adapter tests together. Version 3 keeps its meaning; every existing
case stays valid.

## Migration

1. The grammar and runner support, with one template migrated end to end
   (exalted) and its existing generated cases replaced by manifest lines.
   Built: `vizier_compliance_core::template` and the runner's
   `mtg_compliance.template` against `spec/vectors/templates`, expansion before
   lexing in both parsers, instance loading in the runner, and the eight
   exalted instances, which expand to the deleted files apart from their
   `class:instance` tag and pass on the Magic adapter. The class generator
   reads templates through their standalone expansion, so it keeps working
   while it still writes files for new exalted cards.
2. Each remaining template gains its block and placeholders; the binder writes
   manifests; the 3,025 generated case files are deleted in the same changes,
   set by set, with each set's focused gate proving the instances.
   Built: support records carry instances and preparation derives the
   manifests; the binder and drift check; class packets carry instances
   (`card-class-assignment-v2`, listed in the record before promotion and
   checked by the native review); 33 templates gained their block, four with
   placeholders (trample, lifelink, prowess, rampage); 1,077 generated cases
   in 147 sets became instances, each checked to expand to the deleted file
   apart from its tag.

   Typed bindings (2026-10-16): the grammar above; the binder reads the
   printed face; records, manifests, the runner, class generation and the
   migration lane's `template` packets carry typed bindings. Fifteen shape
   templates (activated pump and its once-each-turn form, regenerate, tap
   target, tap mana, spell pump and damage, equip, the five entry triggers,
   convoke) say their pool, position, color word and numbers with
   placeholders, each standalone expansion byte-identical to its version 3
   text; the two printed-face templates were written. The generated files
   became instances set by set: 368 shape and convoke cases and 1,557
   printed-characteristics cases (3,850 files deleted, 1,925 instances
   listed), each proven to expand to the deleted file apart from its tag
   (the characteristics case also takes the instance title, which the
   derivation now words the same way), so the class generator writes a file
   only for a template without placeholders. The derivations spell an empty
   pool `{}`, as the grammar does. Three pipeline readers of a card's own
   case learned that it may be a listed instance rather than a file: the
   assigned-case evidence check (`card_agent_case_evidence`), the class
   packet's path grant and its validation (`card_agent_class_assignment`;
   every class packet is now `card-class-assignment-v2`) and the baseline
   retirement's published-file digest (`card_agent_baseline`).

   Still generated, 17 files, left deliberately: five trample, four lifelink
   and two reach cases whose checks keep assertions the combat templates
   dropped on 2026-09-24 ("assert only the keyword's outcome", so a
   lifelinker with deathtouch or a reacher that kills the flyer still
   passes), and six activated-pump cases whose checks keep the subject's
   zone, the prop assertion the shape templates dropped the same day.
   Re-adding those lines to the templates would undo those decisions, and
   rewriting the files first would not be a conversion of the committed
   case. They stay ordinary generated cases under `check` and `refresh`. The
   `activated-tap-mana-choice` template has no instances or generated cases
   and keeps its version 3 text. The card dashboard's generated-card
   inventory still reads `class:generated` files, so instance-only cards do
   not appear in it; it needs to read the records.
3. Hand-case conversion: the [migration report](migration-lane.md) plans which
   hand-written cases a template's instances cover by rule
   (`scripts/migration-template-convert.py plan`); a conversion adds manifest
   lines, repoints the support records and deletes the hand cases.
   Built as the migration lane's deterministic `template` packet
   ([conversions](migration-lane.md#conversions)): instance-only cards first.

Each step is a normal landing. Coverage cannot drop: an instance covers its
template's rules, and a conversion is refused when the hand case covers a rule
no instance does.
