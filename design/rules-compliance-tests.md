# Canonical Magic Rules Compliance Tests

Status: implemented

## Purpose

Build an engine-neutral corpus that tests Magic rules through short, plain-text
cases. Each case describes an initial state, one or more player actions, and the
facts that must hold afterward. The same case must run against Vizier or another
engine through a small command-line adapter.

The format favors focused rules examples. Authors may omit unrelated state from
the input and expected output. A versioned elaborator fills input defaults before
execution. The output matcher constrains only the facts written in the expected
fixture.

This plan covers the language, its internal representation, the shipped runner,
the suite taxonomy, and the implementation sequence. The language becomes
normative when Phase 1 freezes its first descriptor and grammar vectors. This
work item builds and proves the framework, seeds each suite family, and records
the process that later work will use to expand rules and card coverage.

## 1. Design constraints

The compliance suite must satisfy these rules:

- Cases refer to official cards by exact canonical Oracle name, not an engine
  ID, set code, collector number, localized name, or printing. Generic cases
  use typed fixture-local definitions with `@` aliases.
- The header pins a Comprehensive Rules release, Oracle catalog release,
  default profile, and compliance-language version.
- The source language has a specified grammar. An implementation cannot infer
  meaning from prose, diagnostic text, or a card's rendered rules text.
- The fixture elaborator resolves names, fills defaults, and produces a complete
  typed setup before the engine runs.
- Actions cross the production command and decision APIs. The runner cannot
  patch state to perform an action or invoke a card-specific test callback.
- Expected output contains typed assertions. Omitted output facts remain
  unconstrained.
- An illegal action and a malformed fixture are different outcomes.
- The corpus carries no Vizier object IDs, revisions, hashes, event sequences,
  or Protobuf field names.
- New state and action forms extend versioned typed unions. The grammar has no
  generic string command or opaque payload escape hatch.
- A defect discovered after implementation receives a minimal case in the
  foundation, Comprehensive Rules, or set suite that should have exposed it.
  The corpus does not collect defects in a generic regression suite.

The paired input and expected-output convention follows the useful part of the
`cppgm-extended` test layout: source lives in one file, expected behavior lives
beside it, and negative cases compare a process result without freezing
diagnostic wording.

## 2. Relationship to existing scenarios

Vizier's current `fixtures/mtg/*.textproto` scenarios test protocol framing,
checkpoint recovery, exact events, production replay, audit replay, and viewer
projection. They remain integration evidence.

The compliance language adds a portable authoring layer:

```text
case.mtg
  -> lexer and parser
  -> source AST with spans
  -> default elaboration
  -> canonical test Protobuf
  -> validated fixture domain types
  -> production commands and decisions
  -> complete portable state observation

case.check
  -> bounded fact-line parser
  -> typed expectation objects
  -> typed queries over the observation
```

The first implementation should adapt the existing scenario runner instead of
building a second executor. Protobuf remains an engine-internal typed state
binding. Portable expectations and legal observations use the same versioned
fact grammar, so the shipped Python runner and third-party adapters need no
Protobuf runtime. Each boundary parser produces typed enum tags, identities,
predicates, and values.

Test defaults belong to the elaborator and fixture builder. They must not enter
`MagicEngine`, the server, card definitions, or normal game setup.

## 3. Fixture layout

One case uses two UTF-8 files with the same basename:

```text
compliance/cases/foundation/04-casting/bolt-damages-player.mtg
compliance/cases/foundation/04-casting/bolt-damages-player.check
```

The `.mtg` file contains the header, optional fixture-local definitions, initial
state, and actions. The `.check` file contains the expected result plus typed
partial predicates for a legal case. Directory names and filenames are
descriptive; they carry no semantics.

An initial small case should read:

```text
compliance = 3;
id = "foundation.casting.bolt_damages_player";
case = "Lightning Bolt damages a player";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["120", "damage", "spell"];

state {
  player A { life = 20; }
}

actions {
  B cast "Lightning Bolt" as $bolt targeting A;
}
```

Its expected fixture is:

```text
legal;
A.life = 17;
```

The release labels in this example are illustrative. Phase 0 selects the first
real rules and Oracle catalog identifiers and records their hashes.

The example omits player B's life, turn, priority, Bolt's starting zone, mana,
payment, priority passes, and the empty stack after resolution. The default
profile supplies those input facts. The assertion does not constrain player B's
life or any other final fact.

Authors can request the fully elaborated case while debugging:

```text
python3 compliance/run.py expand \
  compliance/cases/foundation/04-casting/bolt-damages-player.mtg \
  --adapter target/release/vizier-compliance-adapter
```

The command prints every default, its source rule, and the complete internal
setup without running the game.

## 4. Lexical rules

Version 2 uses these lexical rules:

- Files contain UTF-8. Canonical output uses Unicode NFC and LF line endings.
- Keywords and bare identifiers are ASCII and case-sensitive. Keywords use
  `lower_snake_case`.
- Player labels use an ASCII identifier. Examples use `A`, `B`, and `C`.
- Fixture-local definition aliases start with `@`, as in `@one_one_flyer`.
  Runtime object aliases start with `$`, as in `$bolt` and `$attacker`.
- Strings use double quotes and JSON string escapes.
- Integers use base-ten notation with an optional leading `-`. The typed field
  supplies the range; the language has no floating-point values.
- Whitespace separates tokens. A semicolon terminates each statement.
- `#` starts a comment that ends at the newline.
- Unknown keywords, duplicate scalar fields, unresolved references, and
  trailing input are syntax or fixture errors.

Names in quoted card positions must match the canonical combined Oracle name
from the pinned catalog after NFC normalization. Matching remains case-sensitive.
For a multi-face card, the combined name identifies the card definition and an
explicit `face` field selects a current face when the default front face is not
correct.

## 5. Source grammar

The grammar uses this EBNF notation: `{x}` means repetition, `[x]` means
optional, and `|` separates alternatives. Later sections define the typed
statement families represented by the nonterminals.

```ebnf
input_case       = header, ["definitions", block(definition_stmt)],
                   "state", block(state_stmt),
                   "actions", block(action_stmt) ;

header           = "compliance", "=", uint, ";",
                   "id", "=", string, ";",
                   "case", "=", string, ";",
                   "rules", "=", string, ";",
                   "oracle", "=", string, ";",
                   "defaults", "=", identifier, ";",
                   { header_field } ;
header_field     = ("format" | "seed"), "=", value, ";"
                 | "tags", "=", list(string), ";"
                 | "covers", "=", list(rule_reference), ";" ;

state_stmt       = player_decl | team_decl | turn_decl | priority_decl
                 | zone_decl | object_decl | mana_decl | stack_decl
                 | combat_decl | effect_decl | relation_decl
                 | knowledge_decl | decision_decl | result_decl
                 | extension_decl ;

definition_stmt  = card_definition | token_definition | emblem_definition
                 | effect_definition | extension_definition ;

action_stmt      = [identifier, ":"], player_ref, action, ";"
                 | runner_directive, ";" ;

block(item)      = "{", { item }, "}" ;
list(item)       = "[", [item, {",", item}], "]" ;
player_ref       = identifier ;
object_ref       = alias | "card", (string | definition_ref) ;
alias            = "$", identifier ;
definition_ref   = "@", identifier ;
rule_reference   = string ;
```

The source parser retains spans for every declaration, default, action, and
reference. Diagnostics report the file, line, column, statement, and typed
reason.

## 6. Initial-state grammar

The language exposes rules-relevant state. It excludes allocator layout,
transport identity, canonical hashes, cache contents, transaction journals,
and other engine bookkeeping. The elaborated Protobuf may carry generated IDs,
but source cases cannot depend on them.

### 6.1 Match topology and players

```text
players = [A, B, C];
turn_order = [A, B, C];

team attackers { members = [A, C]; shared_life = 30; }

player A {
  life = 20;
  participation = playing;
  counters = { poison: 0, energy: 2 };
  lands_played = 0;
  cards_drawn = 1;
  spells_cast = 0;
  attacks_declared = 0;
  decision_authority = A;
}
```

The typed model covers seats, player and team membership, turn order, player
participation, life, player/team counters, designations, decision authority,
outside-the-game cards, and per-turn usage. A format profile supplies starting
life and team rules; a case can override them.

### 6.2 Zones and ordered contents

Zone references use `A.library`, `A.hand`, `A.graveyard`, `battlefield`,
`stack`, `exile`, `command`, and `ante`. A format extension may add a typed
container such as a planar deck, scheme deck, attraction deck, face-down group,
or sprocket.

```text
zone A.library bottom_to_top {
  card "Mountain";
  card "Lightning Bolt" as $drawn_next;
}

zone A.hand {
  card "Lightning Bolt" as $bolt;
}
```

Ordered-zone declarations state their orientation. Unordered zones reject an
orientation. The complete form can set visibility, container identity, known
positions, and an identity epoch without exposing a runtime `RegionId`.

### 6.3 Fixture-local card definitions

Generic rules tests should define the smallest card that exhibits the mechanic
under test. Specific-card tests continue to use the exact canonical Oracle name.
The grammar keeps these identities separate:

Type, supertype, and subtype lists accept bare identifiers or quoted names.
Quote names containing punctuation, for example
`subtypes = ["Urza's", Mine, "Power-Plant"]`. Both forms produce the same typed
name fields; quoting does not introduce an effect operation or Oracle parser.

```text
definitions {
  card @one_one_flyer {
    name = "Compliance 1/1 Flyer";
    mana_cost = [colored blue 1];
    colors = [blue];
    supertypes = [];
    types = [creature];
    subtypes = [];
    power = 1;
    toughness = 1;
    abilities {
      keyword flying;
    }
  }
}

state {
  card @one_one_flyer as $flyer {
    owner = A;
    controller = A;
    zone = battlefield;
  }
}
```

`@one_one_flyer` identifies a card definition scoped to the case. `$flyer`
identifies one runtime object created from it. A local definition contains typed
characteristics, costs, keywords, and effect operations. Oracle text may appear
as a comment or diagnostic field, but the compiler cannot derive behavior from
it.

The first executable operation vocabulary is intentionally small:

```text
abilities {
  mana add green;
  spell pump_until_end_of_turn 3 3;
  spell pump_until_end_of_turn 7 7 target blocking_creature;
  spell set_color blue;
  spell counter_target_spell;
}
```

`mana add <color>` is a tap mana ability that produces one mana of the typed
color. `spell pump_until_end_of_turn <power> <toughness>` targets one creature
and contributes signed power and toughness deltas through cleanup. The optional
`target blocking_creature` qualifier restricts that target using current combat
state and is rechecked on resolution. These forms lower directly to typed
ability AST and verified IR.
`spell set_all_room_doors unlocked` and `spell set_all_room_doors locked`
target one Room and set both doors to the specified state. Use these typed
setup spells to test Room state changes and the resulting trigger events.
`spell set_color <color>` targets a spell or permanent and replaces its colors
through a permanent color-layer continuous effect.
`spell counter_target_spell` targets a spell on the stack and counters it.
Adapters must reject unknown operations instead of interpreting their text.

The fixture compiler sends local definitions through the same source adapter,
linker, IR verifier, capability checks, and immutable cardpack construction as
official cards. It builds a content-addressed overlay before game setup and
includes the overlay hash in the elaborated case. A local card cannot register a
test callback, native card handler, or reducer bypass.

Version 2 should support:

- name, mana cost, colors, color identity, supertypes, card types, subtypes,
  power, toughness, loyalty, and defense;
- static keyword abilities with typed parameters;
- activated and triggered abilities built from the portable selector, cost,
  event, and effect vocabulary; and
- locally labeled choices, targets, modes, variables, and linked abilities.

The corpus manifest versions that portable vocabulary. An engine maps the
vocabulary to its own typed content model and rejects an unsupported operation
as a capability failure. It cannot treat a local definition as a request to
interpret arbitrary rules prose.

A specific-card case uses a canonical name and the pinned Oracle catalog:

```text
card "Flying Men" as $flyer {
  owner = A;
  controller = A;
  zone = battlefield;
}
```

Such a case cannot replace the card's base definition. A fixture may describe
changed current characteristics when it models an existing continuous effect,
copy effect, face, or counter state, but that state must remain separate from
the Oracle definition. This keeps a generic flying test from becoming a test of
`Flying Men`, and keeps a `Flying Men` test from passing against a synthetic
substitute.

Token, emblem, and reusable effect definitions follow the same rule. They use
fixture-local aliases or portable catalog keys and enter the frozen overlay
before state construction.

### 6.4 Cards and other objects

```text
card "Grizzly Bears" as $bear {
  owner = A;
  controller = A;
  zone = battlefield;
  face = front;
  role = permanent;
  tapped = false;
  phased_out = false;
  controlled_since = before_current_turn;
  damage = 0;
  counters = { plus_one_plus_one: 1 };
}
```

An object declaration can express every current card substrate and object role:

- physical card components, multi-face components, meld and merged component
  arrangements, tokens, copies, and virtual rules objects;
- current face, face-up or face-down state, transformed/flipped orientation,
  owner binding, controller, zone, container, and ordered position;
- zone card, permanent, spell, stack ability, or emblem role;
- tapped, phased-out, controlled-since, battlefield timestamp, marked damage,
  deathtouch damage provenance, and counters;
- copy source and copiable values;
- locked modes, variables, targets, divisions, object order, costs, payment
  provenance, and cast method for a stack object; and
- base or effective name, colors, supertypes, card types, subtypes, abilities,
  power, toughness, loyalty, and defense when a test needs an explicit override.

Official cards use canonical Oracle names. Fixture-local cards use `@` aliases.
Token and emblem definitions use local aliases or portable keys from the pinned
corpus catalog because their display names are not unique. The catalog maps
those keys to each engine's typed token or emblem definition.

Every repeated object that an action or assertion names needs an alias. A bare
canonical card name may resolve only when exactly one eligible object exists.
Ambiguity is a fixture error.

### 6.5 Mana

The short form adds ordinary unrestricted mana that expires at the end of the
current step:

```text
mana A = { white: 0, blue: 0, black: 0, red: 1, green: 0,
           colorless: 0 };
```

The complete form describes individual units or groups:

```text
mana A += red 1 {
  source = $mountain;
  snow = false;
  restrictions = [cast_creature_spells];
  riders = [uncounterable_if_spent];
  expires = phase;
}
```

Restrictions and riders use versioned keys from the compliance vocabulary. The
internal representation maps them to typed semantic IDs before execution.

### 6.6 Turn, priority, stack, and decisions

```text
turn {
  number = 3;
  active = A;
  phase = combat;
  step = declare_attackers;
  cleanup_iteration = 0;
  upcoming = [B, A];
  skipped = [];
}

priority {
  holder = A;
  started_with = A;
  passed = [];
}
```

The complete forms cover extra turns, extra or skipped phases and steps,
priority unavailable, stack order, the resolving object, pending triggers,
open typed decisions, decision authority, and resumable boundary work. A normal
case should describe a stable priority boundary. Cases about decisions or
boundary processing may opt into the corresponding fixture capability.

### 6.7 Combat

```text
combat {
  stage = blockers_declared;
  attacking_players = [A];
  defending_players = [B];
  attacker $bear -> B { blocked = true; blockers = [$wolf]; }
  blocker $wolf -> [$bear];
  damage_step = regular;
}
```

The complete form covers player, planeswalker, and battle defenders; attack and
block origins; bands; the authoritative blocker graph; the event at which an
attacker became blocked; first-strike state; and pending combat damage
divisions. It does not model blocker order: current rule 510.1c lets an attacker
divide its damage among its blockers as its controller chooses.

### 6.8 Effects, relations, knowledge, and result

The state language also needs typed declarations for:

- continuous effects with affected sets, layer parts, dependencies, timestamps,
  and duration;
- replacement, prevention, permission, restriction, delayed-trigger, and
  scheduled effects;
- attachment, pair, protector, goad, and creator relations;
- last-known information and public, player-scoped, or private visibility;
- controlled-player, object, component, and region knowledge grants;
- typed extension records owned by a game, player, team, object, effect, region,
  or rule source; and
- in-progress or ended games with per-player win, loss, or draw outcomes and a
  typed end reason.

These forms use corpus vocabulary keys for selectors, effects, rules, counters,
and extension schemas. Each key has a versioned signature in the corpus
manifest. An adapter rejects an unknown key as unsupported; it cannot interpret
the key as display text.

## 7. Default elaboration

Input omission means “use the selected default.” Output omission means “do not
assert this fact.” Keeping these meanings separate prevents short cases from
turning into incomplete engine states or oversized expected snapshots.

`isolated_action_v3` uses these defaults:

| Family | Default |
|---|---|
| Topology | Two players, `A` and `B`, in separate teams and turn order `[A, B]` |
| Life | 20 for each player |
| Participation | Every declared player is playing and controls themself |
| Turn | Turn 1, precombat main phase, no step |
| Active player | Actor of the first game action |
| Priority | Actor of the first game action; nobody has passed |
| Zones | Empty unless declared or populated by source completion |
| Stack/combat | Empty stack, no resolving object, no combat |
| Objects | Front face, face up, untapped, no counters or damage |
| Battlefield source | Owned and controlled by its actor |
| Attacker | Controlled since before the current turn |
| Mana | Exact ordinary mana needed by an otherwise unqualified action |
| Choices | Fill only a choice with one legal value |
| Resolution | Settle the spell or ability named by a high-level action |
| Randomness | Seed derived from the case name and pinned default profile |

Source completion applies these rules:

- `play` or `cast` by canonical name or local definition creates one source card
  in the actor's hand if the case did not declare that object.
- `activate` creates an undeclared source on the battlefield in a ready state.
- `attack` and `block` create undeclared source creatures on the battlefield;
  the attacker receives the controlled-since default above.
- An object used as a target must already exist or be declared inline. The
  elaborator does not guess its controller, zone, or target-relevant state.
- An `as $alias` clause binds an object created by source completion so later
  actions and assertions can name it.

Mana completion runs only when the case declares no mana for that actor and the
action has no payment clause. It supplies the exact colored and colorless mana
for one unique normal cost. Authors must state choices for hybrid, Phyrexian,
snow, variable, alternative, or additional costs when those choices affect the
case. Mentioning any mana or payment for an actor disables mana completion for
that action; the elaborator never tops up a partial pool.

Settlement passes priority in rules order until the spell or ability created by
the high-level action leaves the stack and mandatory state-based work and
triggers finish. It stops at the next priority grant without passing on an empty
stack. `hold` on `cast` or `activate` disables settlement so a case can test
responses and stack order.

The elaborator may select a choice only when exactly one legal value exists. It
rejects ambiguous targets, modes, costs, divisions, orderings, replacement
choices, and optional actions. Defaults cannot depend on the expected `.check`
file or the engine's observed result.

Each elaborated field records whether it came from source, a profile rule, or
an action-completion rule. A profile change requires a new profile name. The
corpus never changes the meaning of `isolated_action_v3` in place.

## 8. Action grammar

The portable language has high-level actions for focused cases and primitive
actions for turn, priority, payment, and interaction tests.

### 8.1 High-level actions

```text
A play $land;
B cast "Lightning Bolt" as $bolt targeting A;
A cast $spell choosing modes [1, 3] with x = 4 targeting [$bear, B] hold;
A cast $choice_spell choosing {
  choice 1 = color red;
  choice 2 = player B;
  mode_group 1 = [mode 1, mode 2];
};
A activate $forest ability intrinsic basic_land_mana green;
A activate $walker ability printed 2 targeting $creature hold;
A attack [$bear, $wolf] at B;
B block $bear with [$guard_one, $guard_two];
```

`cast` compiles to the production begin-cast command followed by the typed
target and payment decisions named on the line. `activate` follows the same
pattern for an activated ability. Neither construct directly creates stack
objects, spends mana, taps a permanent, or applies an effect.

Inline choice clauses cover modes, variables, optional or alternative costs,
targets grouped by occurrence, divided values, object order, and payment. The
grammar assigns a typed clause to each choice family. It does not use a generic
`choices = { string: value }` map.

### 8.2 Primitive actions

Use primitive actions for the current player-command vocabulary:

```text
A keep opening_hand;
A mulligan;
A concede;
A play $land;
A begin_cast $spell;
A choose targets group 1 = [B];
A cancel decision;
A payment activate $mountain ability intrinsic basic_land_mana red;
A payment auto;
A payment commit;
A payment cancel;
A attack [$bear] at B hold;
B block [$guard -> $bear];
A assign combat_damage from $bear = [$guard_one: 2, B: 1];
A pass priority;
```

The runner assigns command IDs, base revisions, actors, decision IDs, and other
transport metadata. Suite execution policy owns routine checkpoint and replay
verification, materializing these directives only in the execution copy:

```text
checkpoint;
assert_replay;
```

Reconnect and idempotent-resend behavior belongs to the versioned network
scenario boundary, where connection state and command identity exist. The
source grammar does not accept transport-shaped directives.

Mulligan and concede are operand-free additions to version 3. They lower to
the production commands, with private interchange action tags 22 and 23.
They do not change existing source meanings, defaults or observation facts.
Keep, mulligan and a completed group answer capture any following opening-hand
choice. Concession clears obsolete adapter choice state after the engine
commits it; rejected commands retain the pending choice.

Future grammar versions should add typed productions for face-up actions,
voting, piles, simultaneous choices,
replacement ordering, trigger ordering, commander replacement choices, and
format-specific actions as the engine gains those capabilities.

### 8.3 Player choices

The language distinguishes targeting from choosing. A choice of a creature or
player does not become a target unless the card or rule uses the target grammar.
Hexproof, shroud, protection, and targeting restrictions apply to
`target_group`; they do not apply to a non-targeting `choice`.

Each choice has a structured occurrence within its spell, ability, trigger, or
rule instruction. Oracle cards use one-based occurrence numbers from the pinned
structured catalog. Fixture-local definitions may assign `@` labels. Cases
never identify a choice by its prompt or rendered rules text.

```text
A cast $spell choosing {
  choice 1 = color red;
  choice 2 = player B;
  choice 3 = object $bear;
  mode_group 1 = [mode 1, mode 2];
  target_group 1 = [B];
  variable x = 3;
};
```

The typed choice value union must cover the domains needed by the current state
and rules model:

- boolean and integer;
- color and mana kind;
- player and team;
- live object, last-known object, and card component;
- card definition, card name, face, card type, subtype, and counter kind;
- zone, mode, rule, and effect vocabulary key; and
- ordered lists, unordered selections, orderings, and numeric divisions of
  those scalar domains.

The choice descriptor states its value domain, eligible set, minimum, maximum,
whether order matters, and whether repeated values are allowed. The runner
preserves order and multiplicity. It does not convert a selection to a set.

Mode selection uses a mode group and structured mode references:

```text
# Choose one mode.
mode_group 1 = [mode 1];

# Choose modes one and two.
mode_group 1 = [mode 1, mode 2];

# Choose the first mode three times when the ability permits repetition.
mode_group 1 = [mode 1, mode 1, mode 1];
```

For a fixture-local card, authors may label modes and choose them without
numeric coupling:

```text
abilities {
  spell @modal_spell {
    modes 1 {
      mode @damage { effect damage 1 to chosen_target 1; }
      mode @draw { effect draw 1 for controller; }
    }
  }
}

A cast $spell choosing {
  mode_group 1 = [@damage, @draw];
};
```

The content verifier checks the allowed mode count and repetition policy. A
fixture that repeats a non-repeatable mode describes a legal or illegal game
action, depending on where validation occurs; it is not a parser error.

Inline `choosing` clauses answer casting-time and activation-time choices.
Resolution, trigger placement, replacement, state-based, and other later
decisions use a primitive action tied to the source and occurrence:

```text
A choose for $spell choice 1 = color red;
A choose for $spell choice 2 = player B;
A choose for $spell choice 3 = object $bear;
A choose for $spell order 4 = [$first, $second, $third];
A choose for $spell division 5 = [$bear: 2, B: 1];
```

The player before `choose` is the decision authority. The stored decision also
names the rules subject whose choice the authority controls. The chosen value
does not determine either identity.

Vizier already stores modes, variables, targets, divisions, and object order in
`StackChoices`, and `TypedValue` stores several scalar choice domains. The
implementation still needs to extend the typed domains, add a general player
choice command and protocol message, and execute verified IR `Choose`
operations. Target and mana-payment commands remain specialized forms of the
same resumable decision boundary.

Default elaboration answers only a choice with one legal completion. It never
chooses among colors, players, objects, modes, optional effects, legal orders,
or divisions. Output assertions can inspect a retained choice while its spell
or ability is on the stack:

```text
choices($spell).choice[1] == color red;
choices($spell).modes[1] == [mode 1, mode 1, mode 1];
choices($spell).targets[1] == [B];
```

### 8.4 Activated ability references

An activated ability cannot rely on a display name. Version 2 uses a structured
reference relative to its source:

```text
ability printed 2
ability printed face "Nicol Bolas, the Arisen" 1
ability intrinsic basic_land_mana green
ability granted by $continuous_effect slot 1
```

- `printed N` is the one-based ability-definition order on the selected face in
  the pinned Oracle catalog. The order follows the catalog's structured ability
  list, not line wrapping or localized display.
- `intrinsic` uses a stable corpus vocabulary key plus typed parameters. It
  covers abilities supplied by rules, such as a Forest's green mana ability.
- `granted` names the aliased effect that supplied the ability and its one-based
  slot in that effect's declared ability list.

The corpus catalog publishes the external ability references for each card and
maps them to the structured Oracle source. Vizier resolves them to
`AbilityDefId` during elaboration. Other engines map the same reference to their
own identity. No adapter may locate an ability by comparing Oracle text or a
rendered cost. An authoring command should list valid references:

```text
mtg-compliance abilities "Forest"
```

Oracle errata can change printed ability order. The pinned Oracle catalog keeps
old cases reproducible; moving a case to a new catalog requires an explicit
review of its ability references.

## 9. Output and assertion schema

A successful adapter writes a complete version-1 observation fact stream. The
adapter walks typed state directly and maps each registered path, enum, literal,
presence rule, and collection semantic into the bounded grammar. It does not
construct or transcode a JSON observation.

The observation uses deterministic semantic ordering for unordered
collections, preserves ordered zones and stack order, emits normalized names,
and assigns deterministic aliases to otherwise unnamed objects. It is a
round-trippable boundary message, not an authoritative private snapshot. It
omits engine IDs, hashes, caches, and hidden transaction data.

The expected `.check` file contains predicates rather than a reference copy of
stdout. The parser resolves each dotted path through a typed fact registry and
lowers values into the runner's predicate classes. Version 1 supports equality
and exact lists, including an empty collection check. For example:

```text
legal;
$bolt.zone = B.graveyard;
stack.objects = [];
```

Input aliases remain in scope. Selectors by canonical name must be qualified by
zone, controller, owner, position, or count when more than one object could
match. A selector that matches zero or several objects fails the assertion
instead of choosing one.

Assertions can query all portable state families listed in Section 6, including
derived current characteristics and viewer-visible facts. They form a
conjunction and have no loops, mutation, user functions, filesystem access, or
arbitrary expression evaluation.

Legal cases require at least one behavior assertion. Exact event and replay
checks remain available in Vizier's internal scenarios; a later corpus version
may add portable event predicates after the event vocabulary proves
engine-neutral.

## 10. Illegal actions and process results

The adapter process uses these exit codes:

| Code | Meaning | Standard output |
|---:|---|---|
| 0 | Every action was legal and execution completed | Complete canonical state |
| 1 | The attempted game action was illegal | Human-readable explanation |
| 2 | Syntax, fixture, or default input was invalid | Unspecified |
| 3 | The adapter lacks a required version or capability | Unspecified |
| 4 | Engine fault, panic, timeout, or adapter failure | Unspecified |

An illegal expected fixture contains only:

```text
illegal;
```

The corpus runner compares exit code 1 and ignores stdout bytes. Adapters should
print the rejected action and their typed reason to stdout for humans, but
diagnostic wording, capitalization, and internal rejection categories do not
affect compliance.

Version 2 illegal cases contain exactly one game action. Authors arrange all
prerequisites in the initial state. This prevents an unexpected rejection of an
earlier setup action from satisfying the case. A malformed initial state,
unresolved name, ambiguous default, unsupported feature, panic, or timeout must
not produce exit code 1.

Vizier maps only `MagicOutcome::Rejected(CommandRejection)` to code 1.
`ScenarioError`, setup validation, unsupported semantic IDs, and `EngineFault`
map to their distinct process categories by typed variant. The runner never
matches `Display` text.

## 11. Internal serialization

The implementation should replace the unpublished test-only scenario shape with
a package dedicated to the portable language, provisionally
`vizier.test.compliance.v1`. It contains three top-level messages:

```text
ComplianceInput
  header
  fixture-local typed definitions and frozen overlay hash
  explicit initial-state descriptor
  ordered typed actions, choice responses, and runner directives
  default provenance

ComplianceExpectation
  legal or illegal result
  typed state predicates

ComplianceObservation
  schema version
  complete portable state
  action outcomes needed for diagnostics
```

Each grammar production maps to a message, enum, wrapper ID, or `oneof`. The
messages use canonical names and portable vocabulary keys at the source
boundary. Domain conversion resolves those names and keys once into cardpack and
ruleset IDs. The engine never executes a name or key.

The source AST is not the serialization contract. It retains comments and spans
for authoring, then elaborates into the complete `ComplianceInput`. Binary
Protobuf may round-trip elaborated input and remains Vizier's in-memory
observation binding. The adapter serializes observation facts directly from
that binding. The `.check` and observation parsers lower fact paths and literals
into the same typed values used by the matcher.

Required tests prove:

- source parse and elaboration preserve typed meaning through binary Protobuf;
- `.check` parse and canonical rendering preserve expectation meaning and
  reject unknown paths or mismatched value types;
- observation fact serialization and parsing preserve registered meaning and
  reject unknown, duplicate, incomplete, or mismatched facts;
- explicit long form and defaulted short form elaborate to equal messages;
- every default records stable provenance and expansion is idempotent;
- parser or setup failures cannot become illegal-action results; and
- an internal scenario compiled from the new format reaches the same events,
  state hash, checkpoints, and replay result as its retained integration case.

## 12. Corpus and adapter contract

The repository keeps portable material in a top-level, non-Rust tree:

```text
compliance/
├── README.md
├── LICENSE
├── corpus.conf
├── run.py
├── runner/
│   ├── mtg_compliance/
│   └── tests/
│       ├── fixtures/
│       └── fake_adapter.py
├── spec/
│   ├── grammar.ebnf
│   ├── defaults.conf
│   ├── adapter-protocol.md
│   ├── result-schema.conf
│   └── vectors/
│       ├── valid/
│       └── invalid/
├── catalog/
│   ├── oracle.conf
│   ├── abilities.conf
│   └── vocabulary.conf
├── examples/
├── cases/
│   ├── foundation/
│   ├── rules/
│   └── sets/
├── coverage/
│   ├── comprehensive.conf
│   └── sets.conf
└── suites/
    ├── foundation.conf
    ├── comprehensive.conf
    └── sets/
        ├── index.conf
        └── 2ED.conf
```

The `compliance/` tree contains the portable corpus, its specification, and its
Python runner. It contains no Rust source, Cargo manifest, generated Rust code,
Vizier object IDs, or paths into `crates/`. All links and includes resolve within
the tree. A future repository can receive the directory through a subtree split
without rewriting fixtures or runner imports.

The runner ships with the suite. Vizier's engine adapter remains outside this
tree and treats `compliance/` as external read-only input. Runner consistency
tests and Vizier integration tests must pass when given an absolute path to a
copied corpus directory outside the Vizier checkout.

The corpus root manifest contains:

- compliance grammar and default-profile versions;
- supported Comprehensive Rules releases;
- Oracle catalog identity and content hash;
- portable card, token, emblem, counter, effect, selector, intrinsic ability,
  mana restriction, rider, format, and extension vocabulary;
- required adapter capabilities; and
- license and provenance metadata.

Each case has one stable ID and one physical fixture pair. Suite manifests
select case IDs by paths, tags, and coverage metadata, pin catalog and default
profiles, and state required capabilities. A case may belong to several suites
without copying its files. Paths use `/` separators and remain relative to the
corpus root. A directory without a suite manifest is not an implicit suite.

The shipped runner exposes `check`, `test`, and `self-test`. With an adapter it
also exposes `expand` and `abilities`. An engine adapter exposes `capabilities`,
`expand`, `abilities`, single-case `run`, and persistent `batch` commands. The
runner validates source syntax before forwarding exact case bytes. The corpus
does not require an engine adapter to use Rust or Protobuf, but every adapter
must implement the versioned typed-fact observation boundary.

Each reviewed case should name the Comprehensive Rules paragraphs it covers and
state one behavior. The same rules point may need legal, illegal, interaction,
multiplayer, and state-based variants. Generated matrix cases may supplement
hand-written cases, but the checked-in source and expected files remain readable.

### 12.1 Suite taxonomy

The corpus defines three suite families:

- `foundation` orders small capabilities by implementation dependency. Its
  levels cover harness and state construction; players, zones, drawing, life,
  and loss; mana and payment; turns, priority, and the stack; casting,
  resolution, and targets; combat; abilities and choices; state-based actions,
  replacement and prevention; and continuous effects, layers, and copying.
  Passing a level is an implementation milestone, not a full-compliance claim.
- `comprehensive` accounts for every numbered rule and subrule in one pinned
  Comprehensive Rules release. The order follows the rulebook so maintainers
  can audit coverage. Foundation cases may also count toward this suite.
- `sets/<CODE>` covers the mechanics, unique Oracle behavior, and card-specific
  interactions associated with one canonical uppercase set code of three to
  five characters. The suite manifest may select shared foundation or rules
  cases and add set-owned cases.

The Comprehensive Rules ledger assigns each numbered entry one disposition:

- `tested`, with one or more case IDs;
- `cross_reference`, with the exact tested rule and case IDs;
- `non_executable`, with a reason for definitional or organizational text;
- `out_of_scope`, with the excluded variant or profile; or
- `pending`, while corpus work remains unfinished.

A release cannot claim complete Comprehensive Rules coverage while it contains
`pending` entries. An unqualified compliance claim also cannot hide
`out_of_scope` entries. One case may cover several rules, and one rule may need
separate legal, illegal, boundary, multiplayer, and interaction cases.

The set index gives every set in the pinned catalog a disposition. A
functionally distinct set points to its suite manifest. A set with no functional
difference uses `equivalent_to` with a canonical suite code, normalized Oracle
catalog hashes, and a reviewed rationale. Maintainers must add an exception case
or a distinct suite when even one printing has different game behavior.

### 12.2 Defect placement

When a defect escapes, the maintainer first identifies the earliest public
capability, numbered rule, or set behavior that should have caught it. The
maintainer adds a reduced case there and adds any other applicable suite
memberships through manifests. A defect caused by a missing language construct
also updates the grammar vectors and runner consistency tests. The corpus does
not have a catch-all regression directory or suite.

Export must not ship Oracle or rules text without the attribution and
distribution review already required by repository policy.

## 13. High-performance suite runner

`compliance/run.py` is the canonical runner. It supports Python 3.11 and newer,
uses only the Python standard library, and requires no package installation.
The corpus tests every non-end-of-life Python version supported by its release
CI. The runner owns manifest loading, source-syntax validation, suite selection,
expected and observed document parsing, comparison, adapter supervision, and
reporting. Engine adapters own default elaboration, conversion into their
internal types, and game execution. Shared vectors hold both implementations to
the same surface grammar and protocol.

The normal command runs every case in a named suite, keeps going after failures,
and names each failing case:

```text
python3 compliance/run.py test foundation \
  --adapter target/release/vizier-compliance-adapter

python3 compliance/run.py test comprehensive \
  --adapter target/release/vizier-compliance-adapter

python3 compliance/run.py test set:2ED \
  --adapter target/release/vizier-compliance-adapter
```

The driver discovers all `.mtg` files selected by the suite manifest, requires
one same-basename `.check` file for each, sorts normalized relative paths,
validates the suite, and executes the cases. `.check` is the only expectation
format, and the corpus checker rejects legacy `.out` files. The default report
remains compact:

```text
FAIL cases/rules/508-attacking/flying-blocked-by-ground.mtg
     expected legal; assertion failed: combat.blockers contains $ground
FAIL cases/rules/601-casting/sorcery-without-priority.mtg
     expected illegal; adapter returned legal

998 passed; 2 failed; 0 unsupported; 0 invalid; 0 engine faults
```

The driver exits 0 when all selected cases pass, 1 when any case fails, 2 when
the suite or runner configuration is invalid, and 3 when it cannot start or
communicate with the adapter. Unsupported cases count as failures when an
engine claims compliance with the suite. Development runs may request a report
that separates unsupported cases, but they cannot call that report a passing
conformance run.

Useful controls include `--jobs N`, `--filter`, `--tag`, `--list`,
`--fail-fast`, `--transport single|batch|auto`, `--repeat N`, and stable
`--shard I/N`. The default job count uses available CPU parallelism subject to a
configured memory cap. Human output and an optional machine-readable report are
sorted by case path, independent of completion order.

### 13.1 Single-case transport

Single mode provides the smallest adapter contract:

```text
vizier-compliance-adapter run
```

The adapter reads one complete `.mtg` document from stdin until EOF, executes
it, writes the Section 9 observation or Section 10 diagnostic to stdout, and
returns the Section 10 process code. The suite driver may run several
single-case adapter processes concurrently, bounded by `--jobs`.

Single mode supplies the isolation reference and makes adapter development
simple. It also verifies that batch-only caching cannot change semantics.

### 13.2 Persistent batch transport

Batch mode amortizes process startup, ruleset loading, base-cardpack loading,
catalog parsing, and immutable registry construction:

```text
vizier-compliance-adapter batch
```

The suite driver starts a pool of `--jobs` adapter processes. Each process reads
several cases from stdin and writes one response per case to stdout. A worker
executes one request at a time; concurrency comes from independent worker
processes. This keeps failure attribution and resource accounting simple.

The transport uses an ASCII header and byte-counted UTF-8 payloads. It does not
use blank-line delimiters, shell quoting, temporary filenames, or JSON escaping:

```text
driver  -> MTCB 2
adapter -> READY 2 <metadata-byte-count>
adapter -> <exact metadata bytes>
driver  -> CASE <request-id> <input-byte-count>
driver  -> <exact .mtg bytes>
adapter -> RESULT <request-id> <result-code> <output-byte-count>
adapter -> <exact observation or diagnostic bytes>
```

The byte count excludes the required trailing LF after each payload. Request
IDs are unsigned decimal integers unique within one worker. The result code is
the same 0 through 4 category used by single mode. The batch process itself
exits 0 after a clean stdin EOF; a nonzero worker exit means a protocol or
process failure rather than a case result.

After reading the `MTCB` hello, the adapter writes a bounded `READY` frame. Its
metadata contains the protocol version, supported language/default versions,
capability-set hash, rules release, Oracle catalog hash, and engine build
identity. The driver rejects a mismatch before scheduling work. All header and
payload sizes have fixed limits, and the parser must read exact lengths without
unbounded line or buffer growth.

The driver dispatches the next sorted unclaimed case whenever a worker becomes
idle. It parses expected files once, sends raw `.mtg` bytes, parses each returned
observation, evaluates assertions, and discards passing observations after
updating aggregate counters. It retains bounded diagnostics for failures.
Worker stdout carries protocol frames only. The driver drains stdout and bounded
stderr while a request runs so logs or large observations cannot deadlock the
pool.

Each case has a two-second budget that the verification gate enforces from the
driver's timing record. The budget is CPU time, not wall time: the gate's hosts
are shared, and on 2026-09-26 three passing cases lost a gate at 2.05 to 2.27 s
of wall time under a load average of 13. In batch mode the driver reads the
worker process's CPU clock before and after each request, which is that case's
cost because a worker serves one request at a time; in single mode it takes the
reaped child's rusage. The record's `elapsed_seconds` is that reading, `clock`
names its source (`process-cpu`, or `wall` where the platform exposes no
per-process clock), and `wall_seconds` keeps the wall time for telemetry. The
request timeout stays on the wall clock.

### 13.3 Isolation, recovery, and determinism

Each request receives fresh match state, fixture IDs, RNG state, command
identity, viewer state, and extension storage. Workers may retain only immutable
registries and bounded caches keyed by complete content hashes. A case cannot
read a prior case's aliases, local definitions, cardpack overlay, decisions, or
diagnostics.

The driver assigns a timeout and output limit to each in-flight request. If a
worker hangs, exits, violates framing, or exceeds a limit, the driver marks that
case as an engine fault, terminates the worker process group, starts a clean
replacement, and continues the remaining suite. It may recycle workers after a
configured request or byte count to bound long-run memory growth.

Parity tests send the same cases through fresh single processes and through a
warm batch worker before and after unrelated cases. Result categories and legal
observations must match byte for byte. Sharding, job count, dispatch order, and
worker recycling cannot change a case seed or result.

### 13.4 Performance contract

The fast path must meet these structural requirements:

- one base ruleset/cardpack/catalog load per warm worker, not per case;
- no more than `--jobs` live engine workers plus a replacement being started;
- one source parse of each `.mtg`, one typed parse of each `.check`, and one
  typed fact-stream parse per legal case outside adapter-specific parsing;
- bounded request, observation, diagnostic, result, and work-queue memory;
- incremental result collection without retaining successful full states; and
- no filesystem round trip between the driver and a batch worker.

The scheduled conformance lane measures cold startup, warm cases per second,
p50 and p95 case latency, output bytes, worker restarts, cardpack loads, and peak
resident memory. It benchmarks at least 1,000 generated minimal cases in single,
one-worker batch, and multi-worker batch modes. The checked gate verifies worker
and cardpack-load counts plus single/batch semantic parity; the scheduled lane
flags a throughput or memory regression beyond its reviewed baseline.

The runner uses the Python standard library for process management, framing,
threads, queues, paths, and CPU-count discovery. It assigns one controller
thread to each bounded engine worker and does not create one thread or task per
case. A measured bottleneck may justify a compatible optional accelerator, but
the standard-library runner remains the normative implementation and result
oracle.

### 13.5 Runner and corpus consistency tests

The shipped Python test suite runs without Vizier or another real engine:

```text
python3 compliance/run.py self-test
```

It uses `unittest`, a deterministic fake adapter, and checked-in valid and
invalid vectors to cover:

- every grammar production, canonical printing, malformed input, duplicate
  fields, unresolved references, trailing input, and resource limits;
- manifest closure, stable case IDs, missing pairs, duplicate selection,
  normalized paths, suite aliases, coverage dispositions, and copied-tree use;
- partial state comparison, legal and illegal results, omitted facts, type
  mismatches, and stable failure diagnostics;
- single execution, batch framing split at every byte boundary, multiple frames
  per read, invalid lengths, wrong request IDs, truncated payloads, and bounded
  stdout and stderr;
- worker startup, capability rejection, timeouts, crashes, recycling, clean EOF,
  failure collection, deterministic sharding, and result ordering; and
- semantic parity across single and batch transports, worker counts, case
  order, and unrelated preceding requests.

The same grammar and protocol vectors drive Vizier's Rust parser and adapter
tests. Path-filtered CI runs the Python self-tests when the runner, grammar,
source schema, or adapter protocol changes. The normal gate validates fixtures
and executes them against the compiled adapter without repeating runner
self-tests for unrelated engine changes.

## 14. Implementation phases

### Phase 0: Freeze examples and vocabulary boundaries

- Create the standalone `compliance/` tree, runner package, root manifest,
  foundation and comprehensive manifests, set index, first set manifest,
  coverage ledgers, and local specification files.
- Seed each suite family with at least three reviewed case pairs. Foundation
  seeds cover life, mana and casting, and basic combat. Comprehensive seeds map
  simple legal and illegal cases to exact paragraphs in the pinned rules
  release. The first set suite covers Lightning Bolt, Grizzly Bears, and basic
  land mana under their canonical set code.
- Store a shared case once when several suite manifests select it.
- Add grammar examples and valid vectors covering targeting a player and
  permanent, an activated mana ability, a local generic 1/1 flyer, choosing a
  color/player/object, and choosing one, several, or repeated modes.
- Generate their fully expanded forms through the adapter and review each
  default.
- Define the initial external ability, choice, mode, and local-card vocabulary.
- Decide the exact rules and Oracle release identifiers used by the first
  checked-in corpus.

Acceptance: each suite family selects and runs at least three basic cases,
reviewers can explain every inferred fact, and no expected result supplies
information to input elaboration.

### Phase 1: Parser and typed interchange

- Add a dependency-free lexer, recursive-descent source parser, and source-span
  model in a test-support crate.
- Add the compliance Protobuf package and typed domain conversion.
- Keep expanded input typed and serialize adapter observations directly through
  the bounded fact registry. Parse expected results through the `.check` fact
  grammar.
- Parse fixture-local definitions, structured choice occurrences, and ordered
  choice values without a generic text payload.
- Check the Rust parser against the valid and invalid source vectors that the
  shipped Python runner will also consume.
- Add golden parser, malformed-input, resource-limit, binary Protobuf input,
  observation-fact, and `.check` round-trip tests.
- Freeze `compliance = 3` and `isolated_action_v3` only after the vectors pass.

Acceptance: all grammar constructs serialize without raw semantic strings or
opaque payloads; source elaboration is typed; and generated-message codecs
round-trip without semantic loss.

### Phase 2: Default elaboration and complete fixture state

- Implement profile defaults, source completion, name resolution, ability
  resolution, and default provenance.
- Compile fixture-local card, token, emblem, and effect definitions through the
  production content pipeline into a frozen case overlay.
- Add a fixture-only builder that constructs every state family in Section 6
  through typed validation.
- Add `check`, `expand`, and `abilities` commands.
- Test explicit and inferred forms against the same complete state.

Acceptance: the short Bolt case and generic-flyer case expand into valid complete
states without a production-engine test hook, local content has a stable overlay
hash, and ambiguous completion fails at its source span.

### Phase 3: Actions and legality boundary

- Compile high-level and primitive actions into current production commands and
  decision responses.
- Extend typed decision values and commands for color, player, object, mode,
  ordered, repeated, and divided choices; execute verified IR `Choose`
  operations through the resumable decision boundary.
- Implement settlement without advancing an empty stack priority window.
- Add the five process outcomes and typed error mapping.
- Prove that every current `MagicCommand` has a grammar form and production-path
  test.

Acceptance: legal cases exit 0; single-action illegal cases exit 1; all choice
domains preserve authority, occurrence, order, and multiplicity; invalid,
unsupported, and faulted cases cannot masquerade as rules illegality.

### Phase 4: Observation and partial assertions

- Project a complete typed portable state from authoritative state and cardpack
  data, then serialize its registered facts directly.
- Implement typed predicates over players, teams, zones, objects,
  characteristics, mana, turn, priority, stack, combat, effects, knowledge,
  decisions, and terminal results.
- Add matcher self-tests where one field changes at a time.
- Keep illegal stdout diagnostic-only and unmatched.

Acceptance: expected files constrain only written facts, including retained
local definitions and choices, while the adapter's legal stdout round trips as
a complete observation.

### Phase 5: Build the concurrent suite runner

- Implement the Python 3.11 standard-library runner inside `compliance/`,
  including suite discovery, validation, filtering, stable sharding, complete
  failure collection, summaries, and machine-readable reports.
- Implement its dependency-free source, `.check`, and observation-fact parsers
  against shared valid and invalid vectors.
- Implement concurrent single-process execution and the framed persistent batch
  worker pool with per-case limits, worker restart, and recycling.
- Implement the fake adapter and Python consistency tests from Section 13.5.
- Add capability-handshake, protocol-malformation, and single/batch parity tests
  that vary job count and case order.
- Add instrumentation for worker starts, cardpack loads, latency, throughput,
  output bytes, and peak memory.

Acceptance: one command runs every selected suite case and lists all failures;
the Python self-tests pass without Vizier; single and batch modes agree; a batch
run starts at most `--jobs` warm workers, loads the base cardpack once per
worker, survives a killed worker, and shows the expected startup amortization
on the 1,000-case benchmark.

### Phase 6: Integrate replay evidence and validate suite scaffolding

- Compile representative new cases into the existing scenario executor and
  compare live, checkpoint-restored, production-replayed, and audit-replayed
  state.
- Port focused behavior from current Rust tests without deleting tests that
  cover internal event or protocol contracts.
- Populate the numbered-rule ledger for the pinned release, leaving unbuilt
  coverage as explicit `pending` entries.
- Populate the set index for the pinned catalog with suite, `equivalent_to`, or
  `pending` dispositions. Do not create empty set suites.
- Validate that the foundation progression, comprehensive manifest, and first
  set suite each run their seed cases and share fixtures without duplication.
- Run the fast corpus lane from `scripts/verify.sh` and broader versions in the
  scheduled conformance workflow.

Acceptance: the initial corpus covers the current vertical slice, including
Bolt against either player or a creature, mana activation and payment, legal and
illegal timing, attacking, blocking, lethal damage, and empty-library loss. The
coverage ledgers expose every unimplemented rule and set suite.

### Phase 7: Prove portability

- Publish the grammar, manifest schema, adapter protocol, example adapter, and
  corpus license as standalone documents.
- Build a minimal second adapter or independent model that parses the same
  fixtures without importing Vizier domain crates.
- Add version negotiation and a conformance report that distinguishes passed,
  failed, unsupported, invalid, and engine-fault cases.

Acceptance: two independent adapters run the same fixture files and agree on
the result category and every asserted state fact.

### Phase 8: Document the rules-development process

- Create `design/rules-development-process.md` as the concise operating process
  for expanding Vizier after this framework work closes.
- Require each increment to select one foundation capability, card or mechanic
  from a set suite, or numbered rule with its prerequisites.
- Require the maintainer to add minimal legal, illegal, and interaction cases
  needed for that item before changing backend behavior.
- Implement the capability through the production content, command, decision,
  event, reducer, and replay paths until the selected tests pass.
- When a case exposes missing fixture-language functionality, update the
  versioned grammar and schema, `compliance/spec/fixtures.md`, valid and invalid grammar
  vectors, Python runner tests, and adapter parser tests before using the new
  construct.
- State which focused suite, prerequisite foundation levels, affected rules and
  set suites, and replay checks must pass before the increment closes. Include
  runner self-tests when the increment changes the framework.
- Record the defect-placement rule from Section 12.2 so later fixes strengthen
  the suite that should have caught them.

Acceptance: a maintainer can follow the document from selecting one rule or card
through tests, backend implementation, grammar evolution when needed, and final
suite verification without inventing a second workflow.

## 15. Completion criteria

This work item is complete after Phase 8 when the framework and scaffolding run
end to end. Completion does not require tests for every numbered rule or every
functionally distinct set. The ledgers retain that follow-up work as explicit
coverage. Completion requires:

- the grammar and default profiles are versioned and documented;
- the standalone `compliance/` tree ships its Python 3.11 standard-library
  runner, runner self-tests, fake adapter, grammar vectors, and protocol vectors;
- all current state families and commands have typed source and Protobuf forms;
- fixture-local definitions use the production content pipeline and a frozen
  content-addressed overlay;
- typed player choices preserve domain, authority, occurrence, order, and
  multiplicity without conflating choices with targets;
- legal output is complete, canonical, round-trippable, and partially matched;
- illegal actions use the distinct exit-code contract without diagnostic-text
  matching;
- ability references resolve by pinned structured identity;
- default expansion is deterministic, inspectable, and independent of expected
  output;
- fixtures execute through production validation, reducer, checkpoint, and
  replay paths;
- foundation, comprehensive, and first-set scaffolds each run at least three
  reviewed basic cases, with shared fixtures stored once;
- the numbered-rule and set ledgers reject missing dispositions and distinguish
  tested, equivalent, excluded, and pending coverage;
- escaped defects receive minimal cases in the suite that should have detected
  them rather than a generic regression suite;
- the suite runner reports every failing case, its Python consistency tests
  pass without an engine, and concurrent single and warm batch transports
  produce identical bounded results;
- a second adapter demonstrates that the corpus does not depend on Vizier IDs or
  implementation details; and
- `design/rules-development-process.md` records the test-first engine workflow
  and the required grammar-update path.
