# Fixture templates

A `compliance = 4` case is a template: a foundation case whose generic subject
can be replaced by a printed card. Add a `template` block after the header.
Placeholders can appear anywhere a value does, in the input or the check:

```text
compliance = 4;
...
template {
  subject @pumper;
  parameters { bonus = 1; cost = 2; color = green; pool = { green: 1 }; supertypes = ["Legendary"]; }
}
...
  mana A = %{pool};
  card @consumer { mana_cost = [colored %{color} 1]; ... }
...
$pumper.power = %{2 + bonus};
$pumper.supertypes = %{supertypes?};
```

## Choose the subject

`subject @pumper` names the one local definition an instance replaces. Define
it once and place it (`card @pumper as $...`) exactly once.

`subject @pumper from "Card Name"` selects a card from the catalog for the
standalone case. Place the alias exactly once and omit its local definition.

## Parameters and placeholders

Each parameter declares the generic subject's value, and that default's kind is the
parameter's type:

| Type | Default | Renders as |
| --- | --- | --- |
| integer | `bonus = 1;` | `1`; a placeholder may also be a sum or difference of integers and integer parameters, `%{2 + bonus}` |
| word | `color = green;` | the identifier, `green` |
| string | `resulting_face = "Back Face";` | a quoted string, `"Back Face"` |
| list | `colors = [white, blue];`, `supertypes = ["Legendary"];`, `subtypes = [];` | `[white, blue]`, `["Legendary"]`, `[]`; each item is a word or a string |
| map | `pool = { white: 1, colorless: 2 };`, `pool = {};` | `{ white: 1, colorless: 2 }`, `{}`; an ordered kind-to-count map of words to integers |

A placeholder `%{name}` renders the parameter's value. Arithmetic is only over
integers. A word, string, list or map in a sum, any other expression, and a name no
parameter declares are invalid. A default is never `none`.

A card may lack a fact the generic subject has (a land prints no power; most
cards print no supertype). Its instance binds that parameter to `none`, and the
one line that carries a placeholder written `%{name?}` is omitted from the
expansion; `none` reaching a placeholder without the `?` is invalid, and the
`?` marks only a bare parameter name. Nothing else is conditional.

## Instantiate a template

Run alone, a template expands to version 3 with its defaults. An instance
expands it with a printed card and bindings. The runner sends the expanded
case, not the template, to the adapter. It can also materialize the result
as [version 5](runner.md#oracle-identifiers).

In Vizier's source checkout, a card's instances live in the `instances`
field of its support record under `fixtures/card-support/<SET>/cards/`.
Each entry names the case ID, template, and bindings. A binding is written as its value's spelling: an
integer stays an integer (`"power": 2`) and every other value is the string of
its spelling (`"color": "white"`, `"supertypes": "[\"Legendary\"]"`,
`"pool": "{ red: 1, colorless: 1 }"`, `"power": "none"`), so a record or manifest
never carries a second encoding of the grammar's values. A binding must have
its parameter's type. Preparation derives each set's `instances/sets/<SET>.toml`
from those records into the prepared corpus, as it derives the coverage
ledgers; the manifests are never committed:

```toml
[[instance]]
id = "set.ALA.court-archers.exalted"
card = "Court Archers"
template = "foundation.combat.exalted_strengthens_other_attacker"

[[instance]]
id = "set.CHK.kodama-of-the-north-tree"
card = "Kodama of the North Tree"
template = "foundation.characteristics.printed_face"
bindings = { card_types = "[\"Creature\"]", colors = "[green]", power = 6, subtypes = "[\"Spirit\"]", supertypes = "[\"Legendary\"]", toughness = 4 }
```

The runner expands each instance into a set case with that id, the template's
`covers` and the tags `set:<SET>` and `class:instance`, at the path a set case
of that id would have. Set suites select it and set-case rules apply to it;
an id that matches a case file, a template that is not version 4, or an
ill-formed entry is refused. The [template vectors](vectors/templates) pin the
expansion for the runner (`mtg_compliance.template`) and the Rust base crate
(`vizier_compliance_core::template`): `subject-only`, `parameters` (integers)
and `typed`, `catalog-subject` (a catalog default and a string binding), and `invalid` with the
refused templates and instances.

## Version compatibility

Typed parameters extended `compliance = 4` in place rather than adding a
version 5: every version 4 case and instance written before them keeps its
exact meaning, since an integer default and its placeholders parse and expand
as before; the version's contract, a template that expands to version 3 before
any adapter sees it, is unchanged; and a parser without the extension refuses
a typed default as invalid input instead of reading it another way, which is
what this suite requires of unknown syntax.
