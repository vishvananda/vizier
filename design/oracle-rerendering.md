# Canonical rules-text codec and current-object projection

Status: implemented

Completed: 2026-08-31

Vizier now uses the canonical codec, coverage gate, current-object projection,
protocol fields, and Vue rendering path. Applied-effect annotations remain a
separate UI feature because external modifiers do not become rules text on the
affected object.

The typed card refactor completed the 292-card Unlimited pack before this work
started. The supported publication grew to 312 cards during implementation.
All 312 compile as `parsed`; none depend on a native mechanic. The backend
representation supplies canonical text without an Oracle-text field in the
cardpack.

## Goal

Vizier needs two distinct text products:

- exact imported Oracle text for a card definition and source release; and
- canonical text for a visible object's effective rules characteristics.

Exact source text supports reference and audit uses. Canonical effective text
lets the client show copied or granted abilities, current keywords, and
text-word changes without parsing prose or reproducing the layer system.

An optional third product can explain continuous effects that apply to the
object. Those annotations must remain distinct from the object's rules text.
A power-and-toughness bonus or attack restriction from another permanent can
affect the object without becoming text on that object.

## Lowering reset decision

Owner decision, 2026-12-11: the
[Oracle lowering reset](oracle-lowering-reset.md#rules-text) takes
effective text from the Oracle AST. Each ability's AST node becomes a
template of typed tokens at pack build, from its Oracle source text or a
verified Oracle Grammar print. The pack stores the template in a display
section outside the catalog and program hashes. The engine joins the templates of the effective ability and
keyword IDs and applies the typed substitutions.

The decision keeps the goal, the exact source sidecar, the token and
projection model, provenance, the cache, the reminder and layout policy
and applied-effect annotations. It replaces these parts of this page:

- the decision below to decode typed programs, and the rule that the
  cardpack stores no display model;
- the formatter rule per action, contribution and program pattern under
  [backend renderability](#backend-renderability); and
- the checked decoder and canonical formatter that the
  [completeness contract](#completeness-contract) requires for each
  semantic addition. Every ability ID that can appear in
  `CurrentCharacteristics.abilities` still needs text.

Text no longer shows what the engine executes. Card-specific compliance
and the AST review of the reset's
[second pass](oracle-lowering-reset.md#second-pass-card-verification)
carry that check.

The sections below describe the implemented path until the reset replaces
it. An ability that node lowering admits gets a template. No change adds a
decoder for a program shape.

## Decision after the typed refactor

Render canonical rules text from `CardDefinition`, `AbilityDefinition`, and
their typed programs. Do not add a second per-ability display model to the
cardpack unless a complete coverage run finds a rule-relevant fact that the
backend does not retain.

```text
Oracle clause
  -> shared syntax fragments
  -> AbilityAst
  -> normalized AbilitySpec
  -> AbilityDefinition + typed programs

backend-authored ability
  -> AbilityDefinition + typed programs

AbilityDefinition + typed programs
  -> checked semantic decoder
  -> CanonicalAbility
  -> canonical formatter
  -> RulesTextBlock + RulesTextToken
```

`CanonicalAbility` is a transient typed view. The renderer constructs it from
the cardpack and discards it after producing tokens. The cardpack stores no
duplicate display semantics.

The server, or the same rules WASM running in the browser, performs the decode
and formatting steps. The Vue layer renders typed blocks. It does not inspect
program operations or parse Oracle grammar.

### Evidence from the final backend

The final cardpack retains the structure needed for standard rendering:

- card name, type, keywords, and casting restrictions;
- public ability boundaries and source ordinals;
- activation costs, targets, triggers, modes, and links;
- ordered typed program operations and constants; and
- registered action, contribution, restriction, query, and duration kinds.

The renderer can use simple composition rules: put casting restrictions first,
format the activation or trigger prefix, render target phrases from target
predicates, walk effects in program order, and append conditions or durations.
A high-level `ActionKind` owns a canonical phrase for the complete rule it
implements. The formatter validates the program shape before using that phrase.

The source-blind probe rendered these final-pack cards:

| Card | Backend feature stressed | Result |
|---|---|---|
| Balance | multiplayer equalization action | exact |
| Volcanic Eruption | X-scaled targets and destruction-count damage | exact |
| Berserk | ordered effects, captured power, duration, and delayed condition | exact |
| Fireball | per-target cost and divided damage program | exact |
| Camouflage | casting restriction and block-declaration replacement | exact |
| Raging River | attack trigger and partition decision | exact |
| Word of Command | target-player controlled-play action | exact |
| Kudzu | attached-object trigger and optional reattachment | exact |
| Animate Dead | linked triggers, attachment transition, and static modifier | exact |
| Lich | five replacement, restriction, and trigger abilities | exact |

The first pass matched seven cards. Three deterministic rules closed the
remaining gaps:

- pluralize a subtype when X determines the target count;
- carry the modifier direction to zero, as in `-1/-0`; and
- use the card name for a self-reference in the controlled-play template.

The comparison tool read Oracle text only after rendering. The checked-in final
cardpack passed `cardpack verify` before the run.

### Implemented coverage

We ran the checked source-blind report over `supported-playtest.vzc` and its
pinned source snapshot and measured:

| Cards | Complete | Exact source matches | Presentation gaps |
|---:|---:|---:|---:|
| 312 | 312 | 258 | 54 |

The coverage gate requires `complete == cards` when tooling builds or loads a
cardpack. Exact equality remains a report because reminder text, keyword line
grouping, and equivalent wording do not change game semantics.

New card-worker evidence also runs `rules-text-report --require-oracle` for
the assigned identities against the pinned source snapshot. That narrower
acceptance gate strips reminders with the compiler's reminder policy,
normalizes whitespace and consecutive keyword-only lines, and requires the
remaining wording, punctuation, and order to match. It rejects missing source
or cardpack identities. The source enters only the comparison after rendering.
Equivalent wording outside this policy requires review rather than an
automatic pass; the legacy all-card coverage report keeps its existing scope.

During the second Revised import, the coverage gate reported eight new program
shapes: attached and target counters, milling, destruction followed by
mana-value life gain, source death life gain, upkeep damage, owned-object-set
movement, and life gain equal to damage dealt. Checked decoders and shared
formatters cover each shape. All eight match the pinned Oracle source and
survive compile, render, recompile, and rerender tests. The implementation also
fixed Atog's sacrifice cost through the shared activation-cost formatter,
which raised the exact count by one.

The next compiler refresh admitted shared last-drawn-card costs, static
granted abilities, and composed source-history trigger conditions. The codec
now renders those shapes from typed costs, contribution selectors, granted
ability definitions, condition programs, and resolution programs. Jandor's
Ring entered the supported publication as an exact source match; synthetic
compliance overlays remain exempt from the publication coverage gate because
their local-only definitions are not client-visible cards.

After the engine added color-qualified untap restrictions and per-selected-
permanent resolution payments, the same typed path rendered Magnetic
Mountain's complete two-line text exactly. It composes color, card-type, tapped
state, mana cost, payment scope, and the final tap state from the definition;
no card name or stored sentence is involved. Magnetic Mountain is still a
candidate rather than a verified supported card, so this does not change the
312/258/54 publication totals above.

### Information retained by action contracts

Some semantics live in the registered action implementation rather than in
separate operands. Volcanic Eruption's action binds the number of Mountain
targets to X. Animate Dead's attached-object action changes which object the
Aura can legally enchant while the move resolves. The runtime already depends
on those action contracts. A renderer linked to the same action version can
format them without card-specific data.

The renderer must therefore pin the action schema and formatting registry to
the engine build. A remote frontend must receive formatted tokens or run the
matching rules WASM. It cannot interpret an unfamiliar action tag on its own.

The experiment found no rule-relevant information loss in the complex sample.
The backend does lose source presentation choices such as reminder wording,
keyword separators, number words, and equivalent self-reference forms. A
canonical policy resolves those choices.

## Canonical text as serialization

Canonical rules text can be treated as a human-readable serialization of the
backend's public ability semantics:

```text
compile(parse(format(decode(definition)))) ~= definition
format(decode(compile(parse(text)))) = canonicalize(text)
```

`~=` means semantic equivalence after dense IDs, register allocation, and other
nonsemantic compiler choices are normalized. Match execution never parses the
formatted text.

Exact source round-trip is not a goal. Oracle text is many-to-one at the
semantic boundary. Reminder wording, keyword separators, number words,
self-reference, and equivalent clause forms can disappear during parsing.
Exact source text stays in a separate sidecar.

### Shared syntax fragments

Parser and formatter code should share terminals and semantic fragments for:

- mana and tap symbols;
- numbers and numeric expressions;
- card, object, player, and zone references;
- target predicates;
- costs and activation timing;
- triggers and intervening conditions;
- durations;
- keyword names; and
- ordered effect composition.

The parser composes those fragments into `AbilitySpec`. The checked decoder
recovers the same semantic values from the backend. A mechanic ID may route to
a formatter, as it did in the prototype, but the formatter must validate the
typed ability and program shape. It must not dispatch on card name or Oracle
ID.

A full-clause parser production may still have a syntax-form ID for coverage
and diagnostics. That ID records how source was accepted. It does not choose
the canonical output wording. Mechanic IDs likewise describe reusable rules
semantics and capability coverage, not surface grammar.

## Storage and rendering contract

### Exact source sidecar

Store exact Oracle text outside the match-critical cardpack, keyed by Oracle
identity and source release. The match engine never reads it. A reference view
may request it when available.

The sidecar is the only source for exact reminder wording, historical wording,
and source-specific line layout.

### Backend renderability

Do not store `RulesTextSpec` in the cardpack for the first implementation.
Require every public backend ability to decode into canonical text. Each new
public `ActionKind`, `ContributionKind`, `RestrictionKind`, and structural
program pattern must add or reuse a formatter rule.

If a formatter cannot distinguish two rule-relevant meanings, improve the
typed backend representation. Execution, replay inspection, bots, and rules
text all benefit from that correction. Use a typed display hint only after a
coverage test demonstrates a presentation distinction that no general
canonical rule can resolve. An opaque prose field is not an acceptable hint.

Cache formatted blocks by cardpack hash, ability ID, text substitutions, and
reminder policy. The cache avoids decoding unchanged definitions for every
projection without adding data to the cardpack.

## Current-object projection

The refactored engine already computes the essential inputs:

- `CurrentCharacteristics.abilities` contains the effective ability IDs,
  including copied and granted abilities;
- `CurrentCharacteristics.keywords` contains effective keyword IDs; and
- `CurrentCharacteristics.text_substitutions` contains ordered color and basic
  land type substitutions.

Build current text from those values:

```text
effective ability IDs
  -> cardpack AbilityDefinition + programs
  -> checked semantic decoder
  -> ordered text substitutions
  -> canonical formatter

effective keyword IDs
  -> canonical keyword blocks

formatted blocks
  -> viewer-filtered RulesTextProjection
```

The rules engine owns characteristic derivation, copy effects, layer ordering,
and text substitutions. The decoder produces tagged semantic atoms, then the
display codec applies the derived substitutions before formatting. The
frontend never matches selectors or changes words inside a rendered string.

This path naturally handles:

- an ability copied from another definition;
- an activated ability granted by a static effect;
- a keyword gained or removed in the ability layer; and
- ordered color or basic-land-word changes in the text layer.

It also prevents a stale printed image from claiming an ability that the
object no longer has.

### Applied-effect annotations

Some useful explanations are not part of the affected object's rules text.
Examples include a power-and-toughness modifier, an external attack
restriction, or control granted by another permanent.

If the UI shows those effects, project them as `AppliedEffectBlock` values with
their source and duration. Use the engine's resolved continuous-effect or
matching-static-contribution data. Do not infer them from the target's current
power, toughness, or ability list, and do not merge them into canonical rules
text.

## Projection model

The viewer-specific protobuf embeds rules text in visible permanents and stack
objects. These are additive schema-27 fields: older clients ignore them and
continue to play. A current client that receives an incomplete text projection
from an older server shows a compatibility warning before falling back to the
printed card face:

```text
VisiblePermanentDetail | VisibleStackObject {
  rules_text: [VisibleRulesTextBlock]
  rules_text_complete
}

VisibleRulesTextBlock {
  tokens
  provenance: printed | copied | granted
  ability?
}

RulesTextToken =
  Text
  | ManaSymbol
  | TapSymbol
  | Number
  | CardName
  | Keyword
  | CardType
  | Subtype
  | Color
  | Zone
  | PlayerReference
  | Counter
```

The extra typed tokens are important after the refactor. Color, subtype, and
card-type words must remain distinguishable so text changes and links do not
depend on English string replacement.

Provenance distinguishes printed, copied, and granted content. Viewer
projection hides a source the viewer cannot identify while retaining the
public text needed to operate a visible object. Face-down objects project an
empty complete result.

`RulesTextCache` keys formatted current text by cardpack hash, effective name,
ability IDs, keyword IDs, ordered substitutions, and reminder policy. The
engine rebuilds viewer projections from current characteristics and uses the
cache for repeated semantic inputs.

### Stack ability source presentation

Frontend host API 1.6 adds optional `object_kind`, `source`, and
`source_definition` fields to stack objects. Spells retain their own
`definition`; an ability retains its independent stack handle and identifies
its source separately. The source handle is present only while that source is
visible and live. A public last-known source can retain its card definition
after leaving play without exposing an expired handle. Private and face-down
sources do not reveal their printed identity through this presentation path.

Ability rules text is rendered from the source's current or last-known
characteristics, filtered to the definition of the activated, triggered, or
reflexive triggered ability. Its existing rules-text blocks carry the exact
ability ID and provenance. This uses the canonical codec rather than splitting
printed Oracle text in the frontend.

The protobuf fields are optional additions to the viewer boundary. They do not
change canonical state, events, replay hashes, or the public schema version.
Historical snapshots without these fields remain valid. Older clients ignore
the additions; frontends running on older hosts retain their existing fallback
presentation. Deploy the new browser host and matching client/game artifacts
together at the next backend rollout. Publishing a Vue-only release does not
require that rollout.

Frontend `v0.8.0` is published at `a34973b9bdcd854d07b8a84549a34462f8ed02b1`
in the frontend repository, revision `61a8dff6-f604-4740-8c17-782187935608`.
It inherited a host API 1.5 requirement from frontend main. On 2026-09-05,
production build `c19bc7a839dac41ed3a8d3e55f125d5d62a9610f` still advertised
host API 1.4, so the signed-in selector correctly disabled that release.
Keep 0.7.7 active until the coordinated backend rollout. Then preview 0.8.0,
start a fresh Goldfish game, play a card, and check Collection artwork and an
opening with a fresh browser cache before running the independent frontend
activation dry run and activation. Do not lower the vendored host requirement
or redeploy only an advancing browser host to bypass this boundary.

The source-presentation change passes `scripts/verify.sh` (1,252 Rust tests,
compliance, WASM ABI, web, and Chrome) and the native/Wasmtime/workerd parity
and recovery checks. The additional `scripts/check-service-workers.sh` run
stops at browser report reproduction: the existing Rust
`GAME_CORE_SCHEMA_VERSION` is 6, while
`workers/game-cohort/src/service-wire.ts` still encodes version 5. Both values
are already present in the branch's `6f9e53a69` baseline. This is a separate
rollout blocker affecting connect, dispatch, and replay, not just stack
presentation. Reconcile those bridges with each selected executable's version,
preserving retained schema-5 hosts, and rerun the complete Worker suite before
deploying the backend.

The Shahrazad release branch now binds these envelopes to the selected
executable. ABI-10 adds an optional `vizier_game_schema_version` export; current
engines report 6 and retained pre-export engines use 5. Connect, dispatch and
replay validate that selected schema, including nested dispatch responses.
Hosted matches, browser-local games and report reproduction use the same bound
codec. Focused tests exercise both versions and reject cross-version envelopes.
The 2026-09-07 combined rollout completes
the full Worker gate and production hosted/local command, replay and restore
checks. It deploys matching Game, Meta and browser hosts while preserving all
three previous executable tuples. The independently selected frontend has
advanced to 0.9.5; this rollout preserves that selection and performs no Vue
activation. The preceding 0.7.7/0.8.0 instructions record the earlier rollout
state, not the current selected release.

Regression coverage lives in `rules_text_projection_tests`, the MTG wire
projection roundtrip tests, public MTG snapshot validation, and client-core
projection rendering tests. It covers distinct abilities from one source,
source sacrifice, triggered text, hidden source protection, optional historical
fields, invalid source handles, and the rendered JSON contract.

## Reminder and layout policy

Generated text accepts one of three policies:

- `none` for compact card faces;
- `standard` for registry-owned keyword reminders; or
- `source` when the exact sidecar supplies source text.

The canonical formatter owns keyword order, capitalization, punctuation, and
line grouping. It should not guess source reminder text.

A scan of the pinned Oracle snapshot examined 1,066 cards whose text starts
with at least two keyword abilities. Oracle placed keyword-only blocks without
reminders on one line in 897 of 899 sampled cases. Reminder text accounted for
most split blocks. Canonical output should therefore combine consecutive
keywords by default and split only when the selected reminder policy requires
it.

## Historical prototype evidence

The archived prototype read only the compiled cardpack, decoded typed programs,
and compared generated text with source Oracle text afterward. It never read
`oracle_text` while rendering.

| Run | Cards | Exact | Reminder-only | Keyword layout | Wording | Unsupported |
|---|---:|---:|---:|---:|---:|---:|
| Original prototype | 162 | 158 | 3 | 1 | 0 | 0 |
| Expanded prototype | 173 | 168 | 4 | 1 | 0 | 0 |
| Last archived run | 196 | 168 | 4 | 1 | 1 | 22 |

At 173 cards, removing reminder text and normalizing consecutive keyword lines
made all 173 outputs semantically equal. The remaining exact differences were
source presentation choices on Chaoslace, Nightmare, Will-o'-the-Wisp,
Mahamoti Djinn, and Wall of Swords.

These runs predate the final typed pack. The implemented codec replaced native
decoding with registered action and structural-program decoders while keeping
the same reusable-mechanic routing rule.

## Frontend rendering policy

Use a hybrid presentation:

- deckbuilder results and unchanged game objects use cached complete card
  images;
- a detail preview can use live rendering when source text must be selectable
  or an image is unavailable; and
- an object whose effective abilities, keywords, or text substitutions differ
  from its printed definition uses live rendering.

The Vue renderer consumes the typed blocks from the client-core model. It may
use shared raster frame layers, SVG symbols, and ordinary text nodes. It must
not parse Oracle strings, use untrusted card data with `innerHTML`, or install a
mutation observer on each field. Batch text fitting after relevant content,
dimensions, or fonts change, and release resize observers on unmount.

Catalog search continues to use lazy complete images and bounded result pages.
Live composition remains limited to detail views and changed game objects.

## Completeness contract

The renderer must return canonical typed blocks for every ability ID that can
appear in `CurrentCharacteristics.abilities`. It must also render every
intrinsic keyword and casting restriction.

Each public semantic addition needs:

1. a checked decoder for its ability and program shape;
2. a canonical formatter built from shared fragments;
3. tagged tokens for transformable rules terms; and
4. semantic round-trip and source-comparison tests.

The cardpack coverage gate must fail when a visible ability has no renderer.
Internal linked helpers may fold into their public parent by ordinal and link,
or carry a narrow, tested non-renderable classification.

A card authored through backend definitions receives text through the same
gate. Authors do not supply Oracle strings or duplicate display specs. A new
backend action is incomplete until its canonical rendering contract exists.

## Implemented path

1. `vizier-content-magic::rules_text` decodes typed definitions and returns
   `CanonicalAbility`, `RulesTextBlock`, and `RulesTextToken` values.
2. Parser and formatter share mana, color, cardinal, casting-restriction,
   activation-cost, and linked-clause fragments.
3. `rules-text-report` compares source-blind output with a source snapshot
   after rendering and reports exact matches and gaps.
4. Cardpack artifact and direct engine loaders reject incomplete public text.
5. The engine formats current permanent, spell, and stack-ability text from
   effective characteristics and typed substitutions.
6. The wire and client-core layers preserve typed tokens and provenance. Vue
   uses them for live card faces and hover zooms, replacing raster art when
   effective text differs from printed text.

Optional `AppliedEffectBlock` annotations remain parked. They need resolved
continuous-effect provenance and duration data rather than another ability
formatter.

Keep these test contracts separate:

- parser/backend-renderer semantic round-trip;
- backend-only definition rendering;
- normalized coverage across the 292-card Unlimited pack and 312-card supported
  publication;
- exact source display from the pinned sidecar; and
- runtime projection under copy, grant, removal, and text-word effects.

Runtime tests cover a granted regeneration ability, temporary Flying entering
and leaving current characteristics, Copy Artifact, Magical Hack, and Sleight
of Mind. Stack tests verify changed spell text as well as permanent text.
Applied-effect tests should cover Animate Wall or a Ward when that feature is
implemented.
