# Oracle AST lowering backlog

Status: active

Implement Oracle AST forms as reusable, typed engine semantics. Compile
each form into the [verified effect IR](spec.md#6-typed-effect-ir-and-rule-programs)
so it composes with other forms through explicit operands, bindings and
execution order. Cards acquire support wherever their AST uses the
supported forms. Each packet adds or extends foundation compliance using
printed Oracle identities. Follow-up card packets own set cases, generated
template instances and promotion to the verified cardpack.
Use the [printed-card compliance contract](real-card-compliance.md) for
shared rules cases and card-specific coverage.

## Current checkpoint

Oracle Grammar 0.20.1 uses schema 240. The current 39,245-card audit admits
11,367 catalogs and records 27,878 refusals and zero catalog errors. It
preserves all 11,349 previously admitted catalog hashes. The verified
cardpack contains 8,640 Oracle IDs. The schema 240 inventory lists 4,193
forms and named refinements. At least one admitted card supplies a witness
for 1,696 forms. The admitted pass records six complete literal color
mappings, 195 scoped partial reviews, 1,493 provisional partial assessments
from catalog witnesses, and two scoped correctness findings. All 107
operation variants with admitted witnesses have scoped reviews or findings.
These rows include structural forms and operands that can occur together
in one ability.
See the [release record](oracle-grammar-cutover.md#oracle-grammar-0201).

## Tracker

Keep packet decisions and dependencies here. Generate the complete inventory
under `target/oracle-lowering` using the published-archive
[compiler audit](../crates/vizier-content-magic-compiler/src/bin/oracle-grammar-audit.rs),
[AST inventory](../scripts/oracle_ast_inventory.py) and
[report writer](../scripts/oracle_lowering_report.py).

- `forms.tsv` lists every enumerated schema variant and named form with its lowering
  status, supported operands and contexts, engine form and evidence. It also
  includes card outcomes and a witness path into the published face archive.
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
  first-blocker cohort. Check presentation requirements on each witness before
  widening a matcher.

The inventory expands the six vocabulary enums omitted from the schema 240
descriptor using the [pinned enum variants](../research/oracle-ast-vocabulary-240.json).
It reports any remaining type whose variants are unavailable.

Review the forms one at a time in [oracle-lowering-status.json](oracle-lowering-status.json).
Record a precise operand and context scope and cite the engine lowering and
the test or printed-card compliance case that proves it.

- **Unreviewed** means the inventory lists the form and it has no explicit
  lowering review.
- **Partial** means at least one operand and context combination has verified
  lowering and broader coverage remains open.
- **Gap** means a scoped probe identified a missing lowering. Record the
  missing operation and the failing witness.
- **Verified** means the form's full contract lowers and has applicable
  execution evidence. This checks off the form.
- **Potentially incorrect** records an exact admitted use with a semantic
  discrepancy or an unresolved interpretation. Record the witness, the
  affected context and the nature of the discrepancy.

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

Use the form report to choose the next implementation. Use the complete card
audit to measure progress toward compiling every card. A card with multiple
abilities enters the catalog when every ability and the catalog checks pass.

Keep the audit inputs together in one run directory. Use the expanded schema
descriptor produced by the pinned `oracle-ir` build and project the pinned
Scryfall source with its `decode_scryfall_json_line` adapter. Preserve the
rejected source rows separately. Exclude the sticker-sheet identities from
the compiler input and pass the original face archive to both tools so its
verified digest remains valid.

```sh
cargo build --locked --profile fast -p vizier-content-magic-compiler \
  --bin oracle-grammar-audit
audit_bin=target/fast/oracle-grammar-audit
out=target/oracle-lowering
"$audit_bin" "$out/ordinary-sources.jsonl" \
  --published-faces research/snapshots/oracle-faces.jsonl.gz --jobs 12 \
  > "$out/audit.jsonl"
python3 scripts/oracle_ast_inventory.py research/snapshots/oracle-faces.jsonl.gz \
  "$out/schema-240.json" "$out/inventory.json" --compiler-audit "$out/audit.jsonl"
python3 scripts/oracle_lowering_report.py "$out/inventory.json" "$out"
```

A packet starts in **triage**. Record the AST variant and operand forms, typed
inputs and outputs, supported contexts, and engine owner. Move it to **ready**
when its semantics and dependencies are clear. Record the base commit,
assigned owner, owned paths and case IDs at **in progress**. Mark **blocked**
with the specific foundation, source or grammar issue. Mark **verified** when
the claimed forms have lowering, runtime and paired compliance evidence.
Record the verification commit and audit delta. If another ability blocks a
printed witness, record that dependency and any existing proof of the form.

Prioritize missing operations and the value, selector and control-flow forms
that let them compose. Include forms that never appear as a first refusal.
Treat the inventory's admitted witnesses as evidence that a form works in
some context. Track the supported operands and contexts directly. Report
removed first blockers and newly admitted Oracle IDs as outcomes of the
work. Re-run the whole audit on the combined base at batch close or when the
grammar pin changes. Keep source, grammar and catalog issues visible.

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
| Land entry and source pump | Steppe Lynx and Akoum Hellhound. Compare each controller's land entry, repeated entries, cleanup and the source leaving before the trigger resolves. Adventuring Gear adds a separate attached-source follow-up. | [Pump trigger lowering](../crates/vizier-content-magic-compiler/src/compiler_oracle_grammar_pump_triggers.rs) and [zone trigger lowering](../crates/vizier-content-magic-compiler/src/compiler_oracle_grammar_zone_triggers.rs). First probe existing trigger and temporary modifier contracts. Share this owner with other entry-trigger work. |
| Top-card inspection and conditional movement | Lantern of Revealing. Cover land, nonland, decline and empty library, and compare what each player learns before and after the choice. | [Library inspection lowering](../crates/vizier-content-magic-compiler/src/compiler_oracle_grammar_library_inspection.rs), [library receipts](../crates/vizier-content-magic-compiler/src/compiler_oracle_grammar_library_receipts.rs) and [top-card resolution](../crates/vizier-magic/src/game/resolution_evaluation_library_top.rs). Verify the same inspected card is moved. A new private continuation needs its own foundation. |
| Named and chosen counter movement | Nesting Grounds, then Goldberry, River-Daughter. Cover the selected counter kind, insufficient or missing counters, replacement, and source or destination reincarnation. | [Counter move contract](../crates/vizier-rules/src/counter_move_action_contract.rs) and [Magic counter-move planning](../crates/vizier-magic/src/game/counter_move.rs) already handle a bound kind and quantity. Test reuse before widening choices or introducing a typed counter inventory. Keep doubling and all-kinds movement with this owner where they share that inventory. |
| Opponent elections and atomic payments | Start with the retained Worms of the Earth lookback proof and Desecration Demon. Check APNAP, no available sacrifice, decline, repeated elections and the state observed by a sacrifice trigger after a mixed payment. | [Election lowering](../crates/vizier-content-magic-compiler/src/compiler_oracle_grammar_batch_payment.rs) and [engine election stage](../crates/vizier-magic/src/game/batch_optional_payments.rs). Own the shared transaction and continuation first. Clackbridge Troll currently fails earlier on token creation and Rottenmouth Viper on casting. Re-audit their later election shapes after those blockers. |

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

## Parallelism and integration

Start with three isolated worktrees at the same accepted main commit for
land-entry modifiers, library inspection and counter movement. They can
investigate and write their own printed-card cases in parallel. If the
probes reach the same runtime contract, give one packet ownership of that
foundation and let the other packet prepare its cases against the contract.
Merge/rebase the foundation before completing dependent lowering. The
existing-case worker keeps its own fixture paths and templates. Route any
template-binder overlap through one owner.

| Shared resource | Integration order |
| --- | --- |
| Local compiler matcher and existing typed effect | Independent workers may land from separate lowering modules. The integrator owns shared dispatch entries and checks matcher ordering on the combined tree. |
| Payments, event proposals and committed-event batching | One owner per shared contract. Land the proposal or transaction foundation before its dependent replacement, damage and multi-player clauses. |
| Decisions across suspension, private information and PlayerView roots | One owner for a changing continuation family. Disjoint decisions can be developed separately if they share an accepted action, serialization and admission contract. |
| Public enums, tags, registries, snapshots, replay and cardpack schemas | Review the affected mappings and allocate tags centrally. Integrate version and evidence changes together under the repository's [serialized boundary policy](../policy/serialized-boundaries.json). |
| Generated case indexes, support aggregates and published packs | The integrator regenerates them from the combined tree once per batch. Workers own fixture pairs and per-card support records. |

Use the existing cap of two typed foundations per integration batch. Keep
parallel investigations small enough to rebase on each accepted foundation.
The [integration latency evidence](integration-latency.md) documents the
cost of combining four concurrent foundations and of colliding tag and
designation assignments. Do this work on main-based branches. The hosted
PlayerView cutover branch keeps its separate frozen scope.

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

## Engine and evidence constraints

Use the lowest applicable extension level in [spec §5](spec.md#5-rule-extension-ladder).
Bind Oracle references, numeric expressions, selectors and permissions once
in the compiler. Reuse verified typed queries, actions, event proposals and
the committed reducer. New runtime behavior needs a typed capability with
declared visibility, continuation state and work bounds under
[spec §6](spec.md#6-typed-effect-ir-and-rule-programs). Keep the facts in typed
form from source through replay and projection. Check all recipient enum
mappings exhaustively when new variants cross the boundary.

Choose the narrowest existing event, zone, source, relation or affected-object
index that supplies all candidates. Record the candidates, maximum visits,
allocations, remaps and dirty dependencies of the new path. Use deterministic
ordered iteration and bound retained receipts and continuations by the actual
selection or rules horizon. Charge skipped candidates and preserve a resumable
cursor whenever a legal operation can exceed one slice. Measure before adding
an index or cache. In checked mode compare against the existing complete scan
or recomputation and assert that unrelated commands do no new work. Use the
[runtime workload matrix](runtime-performance-optimization.md#workload-matrix)
for affected paths, including U100 for proposal selection, L200 for layers,
P32 for payments, and O2 and C4 for replay and integrated regressions. See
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
