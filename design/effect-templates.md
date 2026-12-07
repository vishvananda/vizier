# Effect templates export

Status: active

The editor's ability builder offers menus of triggers, actions, costs and
continuous effects. Its prototype kept a hand-written template list that drifted
from what the compilers accept. `vizier-effect-templates` measures the template
list against the pinned compilers, so the editor can offer only wording that
compiles on the card being edited.

## Placement

The crate is a cold consumer of public compiler entry points, like
`vizier-card-authoring`. Runtime crates must not depend on it. It owns the
document format, rendering and measurement, plus Magic's compiler adapter behind
its default `magic` feature. Another game's exporter can depend on this crate
without that feature, so it links no Magic compiler. It changes no
recognizer, syntax registry, lowering, runtime, artifact, PlayerView or wire
format, and it is not part of the card gate. Template documents live in
`content/effect-templates/`; exports are build outputs and are not committed.

Magic probes run `compile_inputs` and `compile_catalog` on one local card, then
render canonical text with `RulesTextRenderer`. The accepting syntax form comes
from `CompiledCatalog.ability_syntax`.

## Documents and measurement

A document lists probe contexts (card fields, the self-reference noun, the
damage subject inside and outside triggers and admitted shapes). It also lists
slot domains, triggers, actions, continuous effects, costs, restrictions and
keywords. Template text uses `{slot}`,
`{slot:lower}`, `{self}`, `{source}` and `{name}`; mana symbols pass through
unchanged. The editor renders with the same rules.

Activation costs are composed from parts: generic amounts, mana symbols
(repeatable), tap, life payment and other costs. A cost prints
the mana group first (`{2}{R}{R}`), then tap, life and other parts separated by
commas. The exporter measures each part's values alone and one combined cost
using an accepted value of every part; schema 2 replaced the flat cost list.

The exporter measures each template on each context in every frame the
context admits, keyed `context/shape`. The same action can compile after a
cost but not after a trigger: Magic accepts "{T}: Draw two cards." but refuses
"When this creature enters, draw two cards." Each slot's values are measured
with the other slots at their defaults, and the result records the default
sentence, acceptance, canonical text, accepting form and accepted values. The
compiler identity (Magic compiler and ruleset hashes) is stamped on the export.

```sh
cargo run -q -p vizier-effect-templates -- content/effect-templates/mtg.json OUT.json
```

Each exporter refuses a document whose `game` is not its own. The editor stages
an export with `scripts/stage-effect-templates.mjs` and hides refused entries
and values.

## Limits and next steps

Slots are measured one at a time; combinations remain checked per sentence in
the editor before Add. When the shared rules-text grammar gives clause shapes
selector slots, an exporter can read shapes and dialect selection rows instead
of probing hand-listed values. The document and export formats stay the same.
