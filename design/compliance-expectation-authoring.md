# Compliance expectation authoring

Status: active

## Goal

Compliance authors need a short, typed way to state partial final-state checks.
The adapter should emit a complete typed observation in the same fact vocabulary
that authors use for checks. A corpus-facing syntax can lower into typed
predicates before the runner matches them against the observation. Vizier may
use `ComplianceObservation` Protobuf in memory, but adapters serialize facts
directly and maintain no observation ProtoJSON codec.

## Current corpus

The pre-migration inventory covered all `.out` files under `compliance/cases`
at `main` commit `53b9b5a`.

| Measure | Count |
|---|---:|
| Case files | 399 |
| Legal cases | 316 |
| Illegal cases | 83 |
| Assertions | 1,069 |
| Median assertions per legal case | 3 |
| Maximum assertions in one case | 19 |
| JSON source lines | 7,943 |
| JSON source bytes | 267,279 |

Each legal case contains at least one assertion. Each illegal case contains no
assertions.

### Predicate use

| Predicate form | Count |
|---|---:|
| `compare` with equality | 970 |
| `presence` with empty | 99 |
| `compare` with inequality | 0 |
| `contains` | 0 |
| `count` | 0 |
| present or absent fact checks | 0 |

All 99 empty checks target the stack's bottom-to-top object list. The corpus
uses equality and empty-list checks from the current four-form predicate schema.

### Fact use

| Fact | Count |
|---|---:|
| Object zone | 461 |
| Object tapped | 169 |
| Player life | 142 |
| Stack empty | 99 |
| Current power | 58 |
| Object damage | 47 |
| Current toughness | 41 |
| Player cards drawn | 16 |
| All other facts | 36 |

These eight forms account for 1,033 of 1,069 assertions. The corpus uses 17 fact
kinds across seven families. Values consist of zones, integers, booleans, ten
lists, player identities, and four small enums. Seven lists are one-element
color sets and three are ordered player queues.

The fact schema determines the value type in each current assertion. Authors do
not need ProtoJSON wrappers such as `{ "integer": "17" }` or full enum
prefixes to disambiguate a value.

## Recommended syntax

Use one paired `.check` file with typed fact lines:

```text
legal;
B.life = 17;
$bolt.zone = B.graveyard;
stack.objects = [];
```

The former equivalent `.out` file took 33 lines. The converted corpus uses
1,468 semantic lines: one result line per case plus one line per assertion. That
cuts the authoring surface from 7,943 lines to 1,468.

More examples:

```text
legal;
$black_a.power = 4;
$black_b.toughness = 4;
$green_b.power = 2;
```

```text
legal;
B.cards_drawn = 2;
result.ended = true;
result.reason = empty_library;
result.B = loss;
```

```text
legal;
$target.colors = [blue];
$set_color.zone = A.graveyard;
turn.upcoming_players = [A, B];
```

An illegal case contains one line:

```text
illegal;
```

## Implemented format

The Python runner accepts exactly one `.check` expectation per case and rejects
any legacy `.out` file in the corpus. Protocol version 2 requires adapters to
emit a complete version-1 observation fact stream. Both the Rust production
adapter and independent Python adapter serialize facts directly from typed
state; neither constructs an observation JSON tree.

The `.check` parser supports `legal;`, `illegal;`, typed equality, empty and
nonempty lists, comments, and the fact paths used by the committed corpus. It
maps friendly enum names to explicit schema values and resolves `$` aliases
from declarations in the paired `.mtg` file. It reports file, line, and column
for syntax and type errors. Legal cases require an assertion; illegal cases
reject assertions. Duplicate facts and unknown paths also fail corpus loading.

The `.check` parser produces `ComplianceExpectation` predicate classes. The
observation parser produces the same `FactReference` and `TypedValue` keys plus
typed action outcomes. The executor has no format branch. The matcher compares
registry-defined unordered lists without depending on emission order; ordered
turn, library, and stack lists compare by position.

An in-memory conversion check rendered all 399 committed `.out` files as
`.check` text and parsed them again. All 399 produced equivalent typed
expectations after correcting the seven legacy color lists from ordered to
unordered. The corpus now contains 399 `.mtg` and `.check` pairs and no case
`.out` files. The new checks take 1,468 lines and 29,059 bytes, an 89.1 percent
byte reduction from the former ProtoJSON fixtures. The legacy decoder and its
conformance vectors have been removed.

### Name resolution

The first path component selects a typed family:

| Source form | Typed fact |
|---|---|
| `A.life`, `B.cards_drawn` | Player fact |
| `$card.zone`, `$card.tapped`, `$card.damage` | Object fact |
| `$card.power`, `$card.colors` | Current characteristics fact |
| `stack.objects` | Stack fact |
| `A.graveyard.objects`, `A.graveyard.order` | Ordered zone facts |
| `turn.upcoming_players` | Turn fact |
| `combat.present` | Combat fact |
| `result.reason`, `result.B` | Result fact |

The parser resolves `$` aliases against the paired input and rejects unknown or
ambiguous names. The selected fact supplies the expected value type. Zone
values use `battlefield`, `exile`, or a scoped value such as `A.hand` and
`B.graveyard`.

The parser lowers each line into the current typed predicate model:

- `=` becomes `ComparePredicate(EQUAL)`;
- `stack.objects = []` becomes the current `PresencePredicate(EMPTY)` or an
  equal empty ordered list;
- typed literals become the existing `Value` oneof variants.

The matcher compares typed values parsed from the complete observation fact
stream. It does not search output substrings.

### Future operators

The first grammar version needs `=` and `[]`. The existing predicate model
can support later source forms when cases need them:

```text
$bear.zone != battlefield;
present $bear.zone;
absent decision.current;
A.graveyard contains $bear;
count(A.graveyard, $bear) = 1;
```

Adding these forms after a real case needs them keeps the first parser and its
diagnostics small.

## Order-sensitive cases

Authors should prove an ordering rule through its observable result when the
rule produces one. The check syntax still needs exact ordered lists for rules
whose state includes order.

### Nether Shadow and graveyard order

A Nether Shadow test can put the same cards in two graveyard orders and assert
the Shadow's final zone:

```text
zone A.graveyard bottom_to_top {
  card "Nether Shadow" as $shadow;
  card @creature as $above_one;
  card @creature as $above_two;
  card @creature as $above_three;
}
```

```text
legal;
$shadow.zone = battlefield;
```

A paired case places one creature below the Shadow and leaves two above it. Its
check keeps `$shadow.zone = A.graveyard`. Those two outcomes prove that the
engine counts creature cards above the Shadow instead of counting the whole
graveyard.

The current implementation cannot build this fixture yet. The design describes
ordered zone blocks, while `parse_state` accepts no `zone` declaration. The
default elaborator and engine region builder also mark graveyards unordered.
Nether Shadow support therefore needs three input and state changes:

- parse ordered zone blocks and preserve their declared orientation;
- give graveyards a stable top-to-bottom or bottom-to-top region order;
- make zone changes place cards on top without permitting unrelated reordering.

The existing observation decoder already represents zone objects as an ordered
list. The check grammar can expose that value when a test needs to inspect the
order itself:

```text
A.graveyard.order = bottom_to_top;
A.graveyard.objects = [$below, $shadow, $above_one, $above_two, $above_three];
```

List equality compares position as well as membership. A renderer may print one
line, but the matcher must retain the typed ordered-list value.

### Layer, timestamp, and dependency order

Layer tests should arrange effects in an order that changes current
characteristics, legality, or the result of an action. Paired cases can reverse
timestamps or dependency inputs and assert values such as:

```text
$target.power = 7;
$target.toughness = 2;
$target.colors = [blue];
```

This style tests the rules result and permits the engine to change its internal
effect storage. A direct effect-order check remains useful when the ordered
effect record forms part of the portable contract. The Protobuf schema already
names effect layer parts, dependencies, and timestamps, but the Python matcher
does not decode effect facts and the adapter does not observe live effect
records yet.

Stack and trigger order can use exact list checks at a checkpoint:

```text
stack.objects = [$bottom_trigger, $top_trigger];
```

Some ordering bugs leave the same final state while changing events, choices,
or information exposure. Those cases need portable event, decision, or action
outcome predicates. Final-state checks cannot distinguish them. Add that
surface when such a case enters the corpus instead of encoding internal effect
arena order in the first `.check` grammar.

## Completed snapshots that lose rule facts

A test can expose a transition through a card that reacts to it or by ending
the action sequence at a rules suspension. A private exposure inside one
resolution has no such endpoint. These three cases mark the boundary.

### Event batching: Blood Artist and Wrath of God

Suppose A controls two Blood Artists and Wrath of God destroys both. Each Blood
Artist sees both creatures die, so the game creates four Blood Artist triggers.
A broken reducer could move the two creatures one at a time and create three
triggers while leaving the same cards in the same graveyard.

Blood Artist supplies a semantic witness. A targets B with all four
triggers and checks the completed state:

```text
legal;
A.life = 24;
B.life = 16;
$artist_one.zone = A.graveyard;
$artist_two.zone = A.graveyard;
stack.objects = [];
```

This case tests the one-batch death semantics without inspecting event IDs,
reducer calls, or replay records. Blood Artist's card ruling confirms that it
triggers for itself and each other creature that dies with it. Internal tests
should still inspect committed event batches when they test reducer or replay
contracts rather than card behavior.

### Choice sequence: Council's Judgment

Council's Judgment asks its controller to vote first, then asks each other
player in turn order. Each voter knows the votes that came before. A fixture in
which A and B vote for the same permanent produces the same exile result if an
engine asks B first, so a completed snapshot cannot prove the decision
sequence.

Separate cases can stop at successive decision boundaries. The case after A's
vote could use facts like these:

```text
legal;
decision.current.subject = B;
decision.current.authority = B;
choices($judgment).votes = [A:$candidate];
```

The first prefix case stops before any vote and checks that A owns the pending
decision. A second prefix supplies A's vote, stops while B's decision remains
open, and checks the public attributed vote history. These cases test the
sequence through suspended state and keep the output file as typed fact lines.

The portable Protobuf includes `DecisionDescriptor` and choice facts,
but the implementation has four gaps:

- the executor rejects an action that ends with an unanswered decision;
- the adapter does not project live decisions into the observation;
- the Python matcher does not extract decision or choice facts;
- `ChoiceValue` has no subject, authority, ordinal, or visibility for a choice
  repeated across players.

Add an attributed choice record and let a compliance case end at a suspended
decision. Separate prefix cases avoid checkpoint-specific output blocks.

### Private knowledge: Gitaxian Probe

Gitaxian Probe lets A look at B's hand and then draw a card. The final card
locations and counts remain the same if an engine draws the card without
showing B's hand to A. An omniscient state snapshot knows the hand definitions,
so that snapshot cannot prove which viewer received them.

No later game action supplies a sound witness. Magic permits a player to name
or choose a hidden card without knowing its identity, and the fixture author
knows the initial hand. A fixed choice could pass even if the engine omitted
the private exposure.

A viewer-indexed known-card state supplies the final-state witness if the
portable contract retains remembered identity after the look permission ends:

```text
knowledge(A).B.hand.known_objects = [$secret_one, $secret_two];
knowledge(A).$secret_one.facts = [definition, face];
knowledge(A).$secret_two.facts = [definition, face];
B.hand.visibility = owner_only;
```

The knowledge record must belong to a viewer. A zone-wide `known` flag would
lose the difference between looking and revealing. The record must also split
remembered definition or face from the current permission to inspect the card.
Gitaxian Probe ends the permission when its effect finishes, while A can retain
the definitions that A saw.

The engine must invalidate or weaken the record when a zone change or identity
epoch makes the card untrackable. Exact known-object lists can also prove that
an uninvolved viewer received no knowledge. `KnowledgeDescriptor` and the
engine's `KnowledgeMask` design provide these concepts, but the adapter does not
project knowledge facts and the matcher does not extract them.

A specific exposure record remains necessary in two narrower test classes. An
effect may show cards and randomize them before the compliance runner can take
a snapshot, leaving no valid remembered object identities. A protocol test may
also need to prove that the server delivered information at the right revision
and never sent it to another viewer. Those tests inspect projected events or
deltas rather than current game knowledge. Gitaxian Probe card compliance does
not require that extra record if final knowledge retains the hand contents.

### Coverage decision

Use this order when selecting a test surface:

1. Add a rules witness and assert its completed state, as in Blood Artist.
2. End a separate case at a stack or decision boundary and assert that state,
   as in Council's Judgment.
3. Assert viewer-indexed knowledge for information that the viewer can remember,
   as in Gitaxian Probe.
4. Add exposure or event predicates when a rule erases that knowledge before a
   snapshot, or when the test covers delivery, reducer, or replay contracts.

The first `.check` parser still needs only typed paths, `=`, and lists. Decision,
choice-history, and knowledge paths can extend the fact vocabulary without
adding another file format. Exposure paths can wait for a case that loses its
knowledge before the runner can observe it.

Sources for these examples:

- [Magic Comprehensive Rules, August 7, 2026](https://media.wizards.com/2026/downloads/MagicCompRules%2020260819.txt), rules 101.4, 603.3b, 603.10a, 701.20, and 701.38;
- [Blood Artist card text and ruling](https://mtg.wtf/card/dsc/132/Blood-Artist);
- [Council's Judgment card text and rulings](https://mtg.wtf/card/sld/1635/Councils-Judgment);
- [Gitaxian Probe card text](https://mtg.wtf/card/sld/2067/Gitaxian-Probe).

## Human-readable state output

There are three different outputs in this workflow:

1. the complete adapter response used as a cross-engine contract;
2. a complete or filtered state view used to inspect a run;
3. the partial expected facts stored with a compliance case.

Use one typed fact vocabulary for all three. The adapter can emit a complete
text fact stream, the runner can filter or group the parsed facts for
inspection, and authors can copy individual lines into `.check` files. Engines
remain free to use native Protobuf or another representation behind their
adapter process.

### Measured shape of complete observations

Five successful production-adapter observations were serialized as compact
ProtoJSON, native Protobuf, indented ProtoJSON, and YAML. The sample covers
direct damage, an Aura, banding combat, extra-turn ordering, and an Aura
becoming illegal after protection changes.

| Rendering | Average lines | Average bytes |
|---|---:|---:|
| Compact ProtoJSON | 1 | 5,264 |
| Native Protobuf | Not applicable | 530 |
| Indented ProtoJSON | 246 | 7,058 |
| YAML generated from the ProtoJSON tree | 157 | 3,297 |

YAML removes about 36 percent of the lines and 53 percent of the bytes from
indented JSON in this sample. Most remaining noise comes from the schema rather
than punctuation. The Bolt observation still contains eleven zone records,
nested `zone.kind` objects, and values such as
`PARTICIPATION_PLAYING`, `ZONE_ORDER_UNORDERED`, and
`OBJECT_ROLE_ZONE_CARD`.

The [ProtoJSON mapping](https://protobuf.dev/programming-guides/json/) also
prints 64-bit integers as strings. A generic YAML conversion therefore emits
values such as `life: '17'`. Removing the quotes would change the serialized
type even though the state looks the same to a reader.

At the measured `512eb15` snapshot, 310 legal cases used 1,936,386 bytes of
compact ProtoJSON and 215,948 bytes of native Protobuf. The averages were 6,246
and 697 bytes per successful observation. Native Protobuf removed 88.8 percent
of the payload bytes.

An optimized Rust microbenchmark over the Bolt observation measured 2,000
iterations of each codec. Descriptor-backed ProtoJSON encoding averaged 68.1
microseconds and native Protobuf encoding averaged 2.3 microseconds. Rust
ProtoJSON decoding averaged 124.3 microseconds and native decoding averaged 6.5
microseconds. These numbers isolate Rust codec work; the shipped runner uses
Python's JSON parser and handwritten fact projection.

The complete 393-case suite at that snapshot took 2.05 seconds with the release
adapter, eight persistent workers, and the ProtoJSON protocol on the measurement
machine. The Rust JSON encoder accounted for about 21 milliseconds across 310
legal observations at the measured per-message rate. Native Protobuf saved
payload bytes and codec CPU, but the local suite spent most of its time on
fixture elaboration, execution, runner work, and worker scheduling.

The measurements used an x86-64 Intel i7-9750H Mac, Rust 1.98, Python 3.14, and
`prost` 0.14. They provide a local comparison rather than a portable performance
limit. A temporary test ran each fixture through `execute_source`, decoded the
resulting ProtoJSON into the generated observation type, and encoded that same
message with `prost::Message`. The codec loop reused one decoded Bolt
observation for 2,000 iterations. The temporary instrumentation was removed
after measurement.

The implemented version-1 fact grammar covers the portable fields exercised by
the corpus and action outcomes. The Rust serializer fails if nonempty state
falls outside that registry. Repeated paths make text larger than native
Protobuf but remove nested message wrappers and enum prefixes. The conformance
lane now measures the completed text path across all legal cases.

### Format comparison

| Format | Complete schema fidelity | Partial checks | Authoring properties | Recommendation |
|---|---|---|---|---|
| ProtoJSON | Generated canonical mapping | Verbose | Python standard-library support; large field and enum overhead | Removed from compliance observations |
| Native Protobuf | Generated schema | Poor | Small and fast; requires a runtime and generated bindings | Keep inside Vizier or as a future optional transport |
| YAML | Possible with a restricted mapping | Nested partial documents stay verbose | Compact and readable, but indentation and scalar typing affect meaning | Optional generated diagnostic view |
| TOML | Requires a custom Protobuf mapping | Better for scalars than repeated messages | Deep state becomes arrays of tables; oneofs and object lists are awkward | Do not add |
| Typed fact text | Needs a path for each exposed fact | Direct fit | One assertion per line, existing aliases and typed values | Use for the required adapter response, state inspection, and `.check` authoring |

YAML mappings do not carry order; ordered zones, the stack, and turn queues
must remain YAML sequences. If YAML is accepted as input, use a strict
[YAML 1.2.2](https://yaml.org/spec/1.2.2/) subset: the JSON scalar schema,
unique keys, and no anchors, aliases, tags, or merge keys. The Python runner
uses only the standard library, so accepting YAML would add a parser
dependency and a second semantic codec. A generated YAML view does not need to
be accepted as input.

TOML works best for configuration-shaped tables. A complete observation needs
repeated players, zones, objects, mana pools, effects, and decisions, which
become repeated `[[state.zones]]` and `[[state.objects]]` tables. The
[TOML 1.1 specification](https://toml.io/en/v1.1.0) preserves array order but
only recommends signed 64-bit integer support. Protobuf `uint64` fields would
still need strings or application validation. TOML provides no offsetting
benefit for this state shape.

### Implementer-facing contract

The `.mtg` and `.check` files alone do not form a sound adapter contract. The
runner must receive actual typed state from the engine while keeping expected
predicates outside the adapter. A versioned observation text grammar supplies
that third surface.

The former design chose ProtoJSON for one concrete reason: the Python 3.11
runner and independent example adapter can use the standard library while a
generated or descriptor-backed serializer fixes field names, enum spellings,
integer encoding, and default omission. Native Protobuf would remove most wire
and codec cost, but every adapter and the runner would need a Protobuf runtime
and generated bindings.

If a future optional binary adapter response is needed, native Protobuf is the
candidate. ProtoJSON retains only its dependency-free Python advantage. The
[ProtoJSON documentation](https://protobuf.dev/programming-guides/json/) also
gives the binary format better efficiency and schema-evolution behavior.

That tradeoff disappears if the portable contract uses typed text. Require
third-party adapters to implement these surfaces:

- read the versioned `.mtg` source language;
- emit a versioned, complete observation fact stream for a legal execution;
- emit a bounded UTF-8 diagnostic and result code for other outcomes;
- support the single-process command, with the existing length-framed batch
  mode as an advertised optimization.

The runner keeps the `.check` file private from the adapter. It parses the full
actual fact stream, parses the partial expected predicates, and performs the
comparison. An adapter cannot pass by implementing its own matcher or by
returning a bare “pass” result.

A successful response can use the same lexical forms as `.check`:

```text
observation = 1;
legal;

A.life = 17;
B.life = 20;
B.graveyard.objects = [$bolt];
$bolt.zone = B.graveyard;
$bolt.definition = "Lightning Bolt";
stack.objects = [];
turn.active_player = B;
priority.holder = B;
result.ended = false;
action[0].result = committed;
```

An actual observation contains every required fact for its advertised schema
and capability set. A `.check` file contains the subset that defines the test.
The parser rejects duplicate actual facts, missing required subjects, malformed
identities, unknown paths for the negotiated version, and conflicting result
lines. It derives value types and collection order from each path, so
implementers do not encode `Value` oneofs or `ordered` flags.

This contract does not dictate an engine's network, replay, state, or in-process
representation. Vizier builds a typed `ComplianceObservation` in memory and
renders fact text at the CLI edge. Another engine can construct the lines from
its own state model. Protocol version 2 leaves engine internals free and removes
the Protobuf requirement at the adapter edge.

Keep the `.proto` schema only as Vizier's in-memory binding and a
machine-readable reference. The fact-path registry is the normative compliance
schema: each entry defines its path, subject shape, value type, presence rule,
and collection semantics. Shared valid and invalid vectors hold the Rust
emitter and Python parser to that registry. A generator can produce Protobuf
fact enums or documentation from the registry if retaining two handwritten
schemas starts causing drift.

Do not add negotiated ProtoJSON and native-Protobuf responses to the first text
protocol. Supporting three equivalent observation encodings multiplies
conformance tests and lets implementations disagree at conversion boundaries.
Add an optional binary response only after a benchmark shows that text parsing
or pipe traffic limits a larger corpus. The existing byte-counted batch frames
already carry binary payloads, so a later capability can select native
Protobuf without redesigning framing.

This architecture change is recorded in `design/spec.md` and
`design/rules-compliance-tests.md`. Protocol version 2 is the reviewed cutover;
there is no dual-format transition window.

### Recommended text view

Make typed fact text the successful adapter output. The runner should parse it
into typed facts, sort it for display, and print optional grouping comments:

```text
observation = 1;
legal;

# players
A.life = 17;
A.participation = playing;
B.life = 20;
B.participation = playing;
B.spells_cast = 1;

# zones
B.graveyard.order = unordered;
B.graveyard.visibility = public;
B.graveyard.objects = [$bolt];
battlefield.objects = [$default_mana_source_B_1];
stack.objects = [];

# objects
$bolt.definition = "Lightning Bolt";
$bolt.owner = B;
$bolt.zone = B.graveyard;
$bolt.colors = [red];
$default_mana_source_B_1.definition = "Mountain";
$default_mana_source_B_1.controller = B;
$default_mana_source_B_1.tapped = true;

# turn
turn.number = 1;
turn.active_player = B;
turn.phase = precombat_main;
priority.holder = B;
result.ended = false;
```

This abbreviated example is derived from the real Bolt observation. A complete
adapter response would also print the empty zones, teams, default-valued turn
usage, mana expiry, object role and face, topology, and action outcome. The
runner should offer three explicit views:

- `facts`: every parsed fact in canonical display order, including false, zero,
  and empty values;
- `diff`: facts whose values differ from the expanded initial state, plus the
  action result;
- `raw`: the exact text response for adapter debugging.

The `facts` mode gives authors a reliable copy-and-delete workflow. A copied
line has the same path and literal syntax as a `.check` statement. The `diff`
mode is a convenience for finding likely assertions; it is not a complete
snapshot and should say so in its header.

YAML can remain a later output-only runner view. It should be generated from
the parsed fact map and never accepted as an alternate adapter response. The
fact view removes more domain noise and provides the copyable output needed by
compliance authors, so it should come first.

The first text protocol needs a canonical path for every fact that the portable
compliance contract exposes. Vizier's internal `StateDescriptor` may contain
additional fields. Those fields remain outside the portable contract until a
new observation-language version adds paths and presence rules for them.

### Current implementation

The Python runner's `deserialize_observation` parses the fact stream into a
`dict[FactReference, TypedValue]` and typed action outcomes. The `.check` parser
uses the same registry and lexer. Matching code has one state model and no JSON
fallback.

Zone-object ordering derives from each emitted zone order. Battlefield, hand,
color, type, and subtype collections compare as unordered multisets; turn,
library, and stack collections preserve position. Optional controller facts are
absent when inapplicable. Total booleans, numbers, and collections are emitted
even when false, zero, or empty.

The Rust serializer rejects nonempty state families that observation language
version 1 does not yet register. This prevents a future engine feature from
being silently omitted and requires a reviewed language-version extension.

### Rendering rules

The Python observation parser, `.check` parser, matcher, and display renderer
should share a registry for each fact path, value type, presence rule, and
collection-order rule. Adapter conformance vectors apply the same rules to
emitters in other languages.

- Map enum values through typed tables: `PARTICIPATION_PLAYING` becomes
  `playing`, for example. Do not use prefix-stripping heuristics.
- Print zero, false, and empty values for total facts defined by the schema in
  `facts` mode. Omission in a `.check` file means “unconstrained,” so output
  omission must not imply a default value. Keep optional or inapplicable facts
  absent.
- Preserve order for the stack, libraries, ordered graveyards, decision
  history, and turn queues. Sort unordered collections by stable identity for
  deterministic diffs. The path's type determines whether list comparison
  observes order.
- Apply viewer projection before rendering knowledge or hidden objects. The
  formatter must not receive omniscient state when asked for a player's view.
- Quote strings with the existing input lexer rules and preserve `$` aliases.
  A rendered fact line must parse back to the same typed `FactRef` and `Value`.
- Reject duplicate paths in `.check` input even though the renderer emits each
  path once.

Defaults may introduce objects such as `$default_mana_source_B_1` that have no
alias in the source fixture. The renderer should label generated aliases. A
generated alias is copyable only when its naming rule belongs to the portable
default profile; otherwise the fact vocabulary needs a stable semantic path
before a corpus expectation may refer to it.

An engine adapter only needs to emit valid facts; it does not need to reproduce
the runner's grouping comments or display order. The runner parses semantic
values before matching and owns canonical presentation for diagnostics and
copying.

## Options considered

### One typed `.check` file

This option gives authors one line per asserted fact. The parser reuses the
input lexer's aliases, identifiers, lists, integers, booleans, comments, and
source spans. It shares value and path syntax with the observation protocol and
preserves the typed matcher.

This is the recommended option.

### Partial state blocks

A state-shaped file would reuse more of the input grammar:

```text
legal;
state {
  player B { life = 17; }
  object $bolt { zone = B.graveyard; }
  stack { objects = []; }
}
```

Grouping helps cases with many fields on one object. Most legal cases contain
three checks spread across different subjects, so the braces add more syntax
than they remove. This option also risks applying input defaults to expected
state. A separate expectation lowering pass would need to prohibit that.

### Separate present and absent files

The proposed `case.present` and `case.absent` files can contain canonical lines
from a rendered final state. None of the 399 current cases needs an absent fact
or a not-equal check. The absent companion would stay empty across the current
corpus.

Raw line absence also has two meanings. A fact may disappear, or it may remain
with a different value. Typed operators distinguish those cases. Two files
split one expectation across paths and make result handling awkward.

A text observation command can still print canonical fact lines for copying.
The `.check` parser should turn copied lines back into typed facts before the
runner compares them.

### Full golden observations

A full state snapshot would let authors copy adapter output without selecting
facts. It would also constrain defaults, priority details, zone ordering, and
other facts unrelated to the rule under test. Small engine changes would force
large fixture edits. Keep complete observations at the adapter boundary and
partial checks in the corpus.

### Inline `expect` blocks

The same fact-line grammar could live at the end of the `.mtg` file:

```text
expect legal {
  B.life = 17;
  $bolt.zone = B.graveyard;
  stack.objects = [];
}
```

This removes the paired file and keeps aliases close to their checks. It also
mixes executable input with expected output and requires a larger corpus-format
migration. File placement is independent of the fact-line grammar. Start with
paired `.check` files, then revisit inline blocks after authors use the syntax.

## Random-discard integration

The branch now rests on `53b9b5a`, which includes Hypnotic Specter, Mind Twist,
and six random-discard compliance cases. The parser implementation did not
conflict with that work. The typed conversion audit includes all six cases and
the other 393 cases in the rebased corpus.

Hypnotic Specter and Mind Twist do not require a new exposure record for card
compliance. A one-card Hypnotic hand and a Mind Twist that discards the whole
hand have deterministic final-state witnesses. Three of the six live cases are
deterministic by nonselection or by exhausting the hand. The other three pin
selected aliases: the foundation trigger and Hypnotic Specter discard `first`,
while Mind Twist leaves `first` and discards `second` and `third`.

The portable defaults specify `sha256_case_id_v1` seed derivation, but the
public compliance specification does not define the selection algorithm that
turns that seed into random indices. Exact selected aliases therefore test the
Vizier RNG rather than an engine-neutral card rule. Either publish the full RNG
algorithm as part of the portable contract, or make partial random-discard
cases assert hand and graveyard counts rather than identity. This is the first
concrete corpus need for the deferred `count` operator. Internal systemic tests
can continue checking exact committed RNG transcripts, replay, rollback, and
viewer projection.

The `.check` fact registry treats hand object lists as unordered, and the matcher
uses the expectation's collection semantics instead of the ProtoJSON list flag.
The later observation-text decoder should derive zone ordering from
`ZoneDescriptor.order`.

## Migration plan

1. Completed: add the `.check` parser using the existing lexer and source-span
   diagnostics, convert all cases, and remove the legacy expectation decoder.
2. Completed for language version 1: define required facts, optional presence,
   collection semantics, and action outcomes for the current portable surface.
   Nonempty decisions, viewer knowledge, and other unregistered families fail
   serialization until a new language version defines their paths.
3. Completed: add shared valid and invalid observation vectors. Make the Python runner
   parse text into its existing typed fact dictionary, and make the Rust and
   independent Python adapters emit the text form.
4. Add a runner command with `facts`, `diff`, and `raw` views. Render selected
   observation facts as canonical check lines, so authors can copy a passing
   engine state and delete irrelevant lines.
5. Completed: convert all 399 corpus files with a mechanical tool, compare the
   lowered typed expectations against the old `.out` messages, and delete the
   case JSON files.
6. Completed by direct cutover: increment the adapter protocol, remove the
   observation ProtoJSON codec and dual-format runner path, and serialize facts
   directly from the in-memory typed state.
7. Completed: update `design/spec.md`, `design/rules-compliance-tests.md`, the adapter
   protocol, README, capabilities, and resource limits in the same reviewed
   architecture change.

The corpus checker should reject duplicate fact checks, conflicting checks, an
illegal result with assertions, unknown paths, mismatched value types, and a
legacy `.out` files in the corpus.

## Acceptance checks

- All 399 converted cases lower to the same result and 1,069 typed predicates.
- The production adapter passes the converted `all` suite.
- Parser errors include file, line, and column.
- A legal file needs at least one check; an illegal file permits none.
- The runner performs no substring or regular-expression matching against
  adapter output.
- Ordered list comparisons preserve element position and zone orientation.
- Unordered collection comparisons ignore serialization order while preserving
  multiplicity where the schema permits duplicates.
- Every line from the `facts` renderer parses back to the same typed fact and
  value.
- The `facts` renderer prints false, zero, and empty values; the `diff` renderer
  labels itself as incomplete.
- The Rust adapter and independent Python adapter emit observations that lower
  to the same typed facts for shared vectors.
- The runner and adapters contain no legacy observation JSON branch.
- Third-party adapter instructions require no Protobuf runtime or generated
  binding.
