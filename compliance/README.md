# Magic Rules Compliance Suite

This directory contains an engine-neutral Magic rules corpus and its reference
runner. Copying `compliance/` into another checkout preserves every path needed
to validate and run the suite.

## Requirements

The runner supports Python 3.11 or newer and uses only the standard library. An
engine supplies a command-line adapter that implements
[`spec/adapter-protocol.md`](spec/adapter-protocol.md).

## Commands

Validate manifests, grammar, fixture pairs, and coverage ledgers:

```text
python3 compliance/run.py check
```

Run the runner's consistency tests without an engine:

```text
python3 compliance/run.py self-test
```

Run this command after changing the runner, grammar, source schema, or adapter
protocol. Path-filtered CI runs it for those changes. The normal repository
gate executes the corpus against the compiled engine and does not repeat these
framework tests.

Run a suite against an adapter:

```text
python3 compliance/run.py test foundation \
  --adapter target/release/vizier-compliance-adapter

python3 compliance/run.py test comprehensive \
  --adapter target/release/vizier-compliance-adapter

python3 compliance/run.py test set:2ED \
  --adapter target/release/vizier-compliance-adapter

python3 compliance/run.py test all --transport batch \
  --adapter target/debug/vizier-compliance-adapter

python3 compliance/run.py test portability --transport single \
  --adapter python3 --adapter-arg compliance/example_adapter.py
```

Use `--transport single`, `--transport batch`, or `--transport auto`. Batch mode
keeps engine processes warm. `--jobs N` bounds the worker count.

Use `--json-report native.json --also-player-view-report recipient.json` to run
both boundaries from one validated corpus. With an adapter advertising
`paired_boundaries_v1`, each worker runs the two fresh fixtures consecutively,
sharing immutable compiled content. Each boundary has its own expectation
checks, CPU timing and report. Other adapters keep separate passes. The
production wrapper `scripts/run-conformance.sh fast --player-view` selects this
mode; see [the execution contract](../design/compliance-throughput.md#paired-execution-contract).

The wrapper defaults to the checked-in Oracle Grammar cardpack. Pass another
pack from the pinned compiler to verify it with the same corpus.

```sh
scripts/run-conformance.sh fast --player-view --oracle-pack path/to/cardpack.vzc
```

The adapter checks the current published compiler pin and admits the pack before
the corpus runs. Batch, single-case, and budget remeasurement runs share the same
run-local copy. The `scheduled` lane also accepts `--oracle-pack`.

The synthetic `all` suite selects every fixture exactly once even when
foundation, comprehensive, and set manifests overlap. It is the canonical
production-adapter execution.

Pass `--case CASE_ID` more than once to run an exact set of cases in one
persistent adapter session. Exact selection rejects IDs outside the named
suite, removes duplicates in suite order, and is mutually exclusive with
`--filter`. The focused card gate uses this form so shared foundation evidence
is executed once per increment.

Pass `--oracle-ids` to send a selection of real-card cases to a grammar version
5 adapter. The runner resolves canonical names to Oracle IDs from the bundled
index after template expansion. Cases that already use version 5 pass through
directly. Local card bodies and ambiguous or unknown names fail during
preparation.

Pass `check --oracle-ids` to require this identity contract across the prepared
corpus, including standalone and generated template cases.

During migration, the framework lane checks the pinned legacy input list in
`catalog/oracle-legacy.json`. It rejects new nonportable cases and changes to
listed inputs. Remove a list entry when its case becomes Oracle-ready or moves
to a private test. The strict `check --oracle-ids` form never accepts legacy
entries.

`select all --filter PATTERN --filter PATTERN --case CASE_ID` lists a focused
increment from one validated corpus load, without an adapter. Each filter must
match a case ID or input path; an unmatched literal also tries a substring
match. Exact `--case` evidence never expands. The selector deduplicates the
union in suite order, and the focused gate passes that list to `test --case`.

Independent card lanes can add a set case before the integration lane rebuilds
the derived card-coverage tracker. `--pending-set-case set.SET.case_id` admits
that exact owned case for `check`, `select`, or `test`; the runner rejects IDs that are
absent, indexed, or owned by another set. `scripts/check-card-increment.sh`
supplies this option from its `--promote` declarations. Publication and routine
corpus checks omit it and keep the portable tracker strict.

### Cantrip scenarios

Run original `.cantrip` files, discover them recursively in a directory, or
select an exact set with `--manifest`. Manifest paths are one per line and
relative to the manifest file.

```sh
python3 compliance/run.py test-cantrip ../cantrip-rs/scenarios \
  --adapter tools/cross-engine-compliance/target/debug/vizier-cantrip-scenarios \
  --jobs 24 --json-report cantrip-results.json
```

The Cantrip adapter runs decisions through each seat’s PlayerView and checks
the original assertions. A fixture mismatch or unsupported scenario fails the
command by default. Use `--allow-skips` to measure partial coverage while
keeping unsupported cases in the results. See the adapter’s
[build instructions](../tools/cross-engine-compliance/README.md).

The [expected differences](cantrip-expected-differences.json) record the
fixture digest, exact diagnostic, and reason for each agreed divergence.
The runner executes those fixtures and reports a matching failure as
`XFAIL`. A passing result is `XPASS` and fails the run for review. A changed
fixture, a different failure, or a newly unsupported result also fails the
run. The JSON report preserves the original adapter verdict and diagnostic.
Use `--expected-differences PATH` to supply another list.

### Execution policy

Suite manifests own routine persistence checks. Their `execution` table can
request a final checkpoint round trip and final production replay. The runner
canonicalizes those directives into an execution-only copy of each source case
before sending it to either adapter transport. Checked-in fixtures therefore do
not need trailing `checkpoint;` or `assert_replay;` statements.

An explicit `checkpoint;` remains appropriate when the case specifically proves
that a pending choice, payment, hidden-zone operation, delayed action, or other
continuation survives restoration at that exact boundary. `assert_replay;` is
always supplied by suite policy. Focused checkpoint cases belong in foundation
persistence coverage rather than a canonical set-card composition proof. Give
each one a unique `persistence:<family>` tag; the corpus rejects unnamed,
unpaired, or duplicate persistence families.

`example_adapter.py` is an independent typed Python model only for the named
`portability` seed suite. It imports no Vizier engine code. Framework tests run
those fixtures in single and persistent-batch modes and also prove capability
negotiation and typed `unsupported` results. New production card semantics do
not require a matching Python rules implementation.

### Choice lists

Use `A mulligan;`, `A keep opening_hand;`, and `A concede;` for player game-
control actions. Each submits one production command. Concede has no target:
the named player concedes the game they are playing, including a subgame.
It does not require priority. The engine rejects a mulligan after setup.
An older adapter that lacks these actions must reject them rather than skip
them; existing version-3 inputs and default-profile meanings do not change.

For multiplayer fixtures, declare additional players, such as
`player C { life = 20; }`. The isolated profile retains A and B and adds
declared players, object owners/controllers, and action actors in label order.
Multiplayer turn order follows that order even if another player acts first.
These are free-for-all fixtures; shared-team fixture authoring remains separate
work. Existing two-player fixtures keep their prior completion and identities.

Opening-hand bottom choices use the ordered object-list form below, with
occurrence 0. For this player-owned decision, `$source` is a fixture anchor;
it does not constrain the cards offered. The adapter tracks the next player's
choice after each answer and preserves it through a checkpoint.

Use the existing `choose` action to answer a pending group selection or ordering:

```text
A choose for $source choice 0 = [$first, $second];
A choose for $source choice 0 = [1, 3];
A choose for $source choice 0 = ordered [2, 1];
```

Object-group lists accept fixture aliases or one-based ordinals from the current
candidate list. Ordinals let a case select newly created objects without adding
fixture names for them. `[]` selects no objects when the decision permits it.
Use `ordered` only for a decision that requires an order.

A controller's simultaneous-trigger decision requires an ordered integer list
containing each offered option once. The list specifies bottom-to-top stack
placement, so its last trigger resolves first. `$source` anchors the fixture;
this controller-wide decision does not filter its options to that source.
The adapter submits the answer to the engine, which checks the deciding player,
revision, and complete permutation.

## Fixture pairs

Each test has one `.mtg` input and one same-basename `.check` expectation. Input
files declare a stable `id`, a human case name, pinned rules and Oracle releases,
initial state, and actions. Check files contain typed partial predicates:

```text
legal;
A.life = 17;
$bolt.zone = B.graveyard;
stack.objects = [];
```

An illegal check contains `illegal;`. The fact path determines the value type,
and omission leaves a fact unconstrained. `$` aliases must come from the paired
input. `.check` is the only expectation format; the corpus checker rejects
legacy `.out` fixtures.

The adapter's successful stdout is a complete versioned fact stream beginning
with `observation = 1;` and `legal;`. Adapters serialize facts directly from
their state model. The runner parses the same path and literal vocabulary used
by `.check`, validates required total facts and action outcomes, then compares
only the predicates authored in the paired check. Third-party adapters need no
Protobuf runtime or generated compliance binding.
The versioned registry is documented in
[`spec/observation-facts.md`](spec/observation-facts.md).

Input omission selects a rule from the pinned default profile. Output omission
places no constraint on that fact. Run an adapter-backed expansion to inspect
all inferred input:

```text
python3 compliance/run.py expand compliance/cases/foundation/01-life/\
bolt-damages-player.mtg --adapter ./engine-adapter
```

Cases use exact canonical Oracle names. Generic mechanic tests use local `@`
definitions, while `$` aliases identify runtime objects inside one case.
Use `static rampage <positive-integer>` for a local Rampage subject. The adapter
reuses the Oracle compiler's source-only ability grant and blocker-count trigger.
The amount is a positive signed 64-bit integer; template fixtures must specify
their own narrower applicability bounds and expected power/toughness changes.
The class generator's Rampage template checks its declared blocker count and
derives only the subject's typed power/toughness expectations. It requires
fresh execution of the blocker-count, one-blocker and expiry foundations before
generation. Additional keywords such as trample need their own interaction
contract; independent feature proofs do not admit that combined card.
Local `abilities` entries are a versioned typed vocabulary. The initial
executable entries are `mana add <kind>`, `mana add any_color`, and
`mana add <kind> <positive-count>`. Producible kinds are `white`, `blue`,
`black`, `red`, `green`, and `colorless`; generic is a cost requirement and is
never a kind of mana in a pool. The omitted count is one. Spell operations are
`spell deal_damage target <positive-amount>` or
`spell deal_damage target <positive-amount> source_controller <positive-amount>`,
`spell deal_damage_divided_evenly chosen_x extra_target_cost generic
<positive-amount>`,
`spell deal_damage_each <nonnegative-amount|chosen_x> creature
with_keyword <keyword> and_players` or the corresponding `without_keyword`
form,
`spell deal_damage_each <nonnegative-amount|chosen_x> attacking_creature`
damages only creatures currently declared as attackers,
`activated deal_damage_each <nonnegative-amount|chosen_x> creature all
and_players { mana_cost = [...]; }` applies the same typed mass-damage program
from a normal activated ability. It may be activated repeatedly when its cost
can be paid and does not target any recipient,
`spell grant_extra_turn source_controller`,
`spell aura_enchant_creature`,
`spell aura_enchant_land`,
`spell aura_enchant_artifact`,
`spell aura_enchant_enchantment`,
`spell aura_enchant_subtype <subtype>`,
`spell regenerate_target`,
`spell reassign_defending_blocker`,
`spell force_block_all_attackers`,
`spell power_based_trample_and_delayed_destroy_if_attacked`,
`spell pump_until_end_of_turn <power> <toughness>`,
`spell pump_until_end_of_turn <power> <toughness> target blocking_creature`,
`spell pump_until_end_of_turn <power> <toughness> each attacking_creature`,
`spell pump_until_end_of_turn <power> <toughness> each blocking_creature`,
`spell grant_keyword_until_end_of_turn flying target creature`,
`spell set_color <color>`,
`spell tap_or_untap target card_types [artifact, creature, land]`,
`spell tap_all_lands_and_empty_mana target player`,
`spell forced_mana_transfer target player`,
`spell draw_cards <positive-count>` or `spell draw_cards chosen_x`,
`spell random_discard target <nonnegative-count|chosen_x>`,
`spell gain_life <nonnegative-count>` or `spell gain_life chosen_x`,
`spell gain_life damage_this_turn_by <permanent-type> times <positive-count>`,
`spell add_mana <kind> <positive-count>`,
`spell sacrifice_creature_for_mana_value <kind>`,
`spell counter_target_spell`,
`spell counter_target_spell mana_value <nonnegative-integer|chosen_x>`, and
`spell destroy_target card_type <type>` or
`spell destroy_target card_types [<type>, ...]`, and
`spell destroy_all card_type <type>` or
`spell destroy_all card_types [<type>, ...]`. Subtype-wide destruction uses
`spell destroy_all subtype <subtype>` or
`spell destroy_all subtypes [<subtype>, ...]`. Targeted zone movement uses
`spell move_target owner_hand card_type <type>` or
`spell move_target owner_hand card_types [<type>, ...]`; `owner_hand` is
resolved from the object's owner when the effect resolves. Controller-relative
graveyard targeting uses
`spell move_target owner_hand from your graveyard any_card`,
`spell move_target owner_hand from your graveyard card_type <type>`, or the
corresponding nonempty `card_types` list. Here `your` is locked to the spell's
controller and checked both when targets are chosen and when the spell resolves.
The same controller-relative source selector can move a creature to the spell
controller's battlefield with
`spell move_target source_controller_battlefield from your graveyard card_type
creature`. The destination creates a permanent controlled by the spell's
controller; it does not infer control from the card's owner.
Destruction that explicitly forbids regeneration uses
`spell destroy_target_without_regeneration subtype <subtype>` or
`spell destroy_all_without_regeneration card_type <type>`. These forms bypass
an existing regeneration shield without consuming it. Ordinary destroy forms
continue to consult and consume the shield.
Characteristic exclusions use
`spell destroy_target_without_regeneration card_type <required-type> excluding
card_type <excluded-type> color <excluded-color>`. The adapter preserves the
required type and both exclusions as typed operands.
Compound creature exile followed by life gain uses
`spell exile_target_gain_life_equal_power card_type creature`. It reads the
target's current controller and power before the zone change, treats negative
power as zero, then orders the target's exile before the life change.
The power and toughness operands of a temporary pump may be signed integers or
`chosen_x`; a chosen-X life gain, pump, or mass-damage operation uses the cast's typed
`variable x = <nonnegative-value>` choice. The same binding supplies every
`chosen_x` operand on that spell and is also included in its locked mana cost.
Evenly divided damage accepts an explicit `target_group 1 = [...]` containing
any number of distinct players or creatures, including zero. Each target after
the first adds the declared generic cost. Resolution rechecks the group,
divides X among the remaining legal targets, and rounds each share down.
`spell reassign_defending_blocker` has one target: a creature controlled by a
defending player. It can be cast only during the declare blockers step. As it
resolves, the target leaves combat, attackers it alone blocked become
unblocked, and the spell controller may choose another attacking creature for
it to block. Answer with `A choose for $spell choice 0 = $attacker;` or decline
with `A cancel decision;`. The choice and either response can cross a
`checkpoint` directive. Concise fixture mana is appropriate when these cases
prove combat targeting, reassignment, or the optional choice rather than mana
production or payment behavior.
`spell force_block_all_attackers` has the same defending-player creature target
domain and can be cast only during combat before blockers are declared. Until
end of turn, the target has no numeric blocking-capacity limit and must block
every attacking creature it can legally block. Blocking restrictions still
apply, and omitting any individually legal attacker makes the declaration
illegal. Concise fixture mana is appropriate when payment is incidental.
Entry-counter replacement effects use
`static enters_with_counters <counter-kind> <positive-count>`. The portable
power/toughness counter kinds are `plus_one_plus_one` and
`plus_one_plus_zero`. The counters are present on the battlefield successor as
it enters, so its first observed characteristics already include them.
Entry-copy replacement effects use
`static enters_as_copy <permanent-type> copy_colors <boolean>
retain_upkeep_recopy <boolean>`. The copy choice is optional. A false
`copy_colors` flag preserves the entering object's colors, and a true
`retain_upkeep_recopy` flag adds the recopy ability to the resulting copiable
values.
An Aura with `static as_enters_choose_basic_land_type` opens one mandatory
resolution-time choice after its target is revalidated. Pair it with `static
attached_basic_land_type chosen`; the attached land becomes the selected
Plains, Island, Swamp, Mountain, or Forest and receives only that type's
intrinsic mana ability. Answer with `A choose for $aura choice 0 = forest;`.
An attached creature blocking requirement uses
`static must_be_blocked_by_all_able where attached_creature`. Every defending
creature must block the attached attacker when able. Ordinary blocking
restrictions and capacity still apply; when competing requirements cannot all
be satisfied, a declaration must satisfy the maximum possible number.
Static power/toughness contributions use
`static modify_power_toughness <power> <toughness> where creature`, followed by
an optional `color <color>`, `controller source_controller`, `tapped`,
`untapped`, or `attacking` selector qualifier. Qualifiers are typed and may be
combined. Creature subtype selectors use `subtype <subtype>`, and
`exclude_source` removes the source object from the live affected set. A
compound static contribution may append `grant_keyword islandwalk` or
`grant_keyword mountainwalk`; the power/toughness change and keyword grant are
one typed ability program. The
selector is reevaluated from live state; it is not a target or a locked list.
An intrinsic conditional modifier uses
`static source_power_toughness <power> <toughness> while controller_controls
basic_land <type>`. It modifies only its source and reevaluates the source's
current controller and the current battlefield land subtype during
characteristic derivation.
Intrinsic protection uses `static protection_from color <color>`. It lowers to
one typed continuous program consulted for target legality, blocking, damage
prevention, and Aura legality; fixtures do not emulate those consequences with
separate flags.
Unblocked combat-damage replacement uses
`static redirect_unblocked_combat_damage_to_self`. It applies only while its
source is an untapped permanent. One applicable source redirects automatically;
when several apply, the defending player uses the existing per-source combat
damage choice to select one. Damage from a blocked creature, including trample
damage assigned to a player, does not qualify.
Source-conditioned static damage rules use
`static damage_interception outcome <prevent|redirect_to_source|controller_life_floor>
[minimum <positive-count>] source <any|card_types <types...>|subtype <subtype>>
recipient <source|source_and_band|controller> condition <always|attacking|untapped>`.
The life-floor outcome alone requires `minimum`. Named subtypes are one
alphabetic or hyphenated word and are represented as typed subtype data. These
forms share the engine's ordered prevention and replacement pipeline; they do
not encode a card name or inspect rendered rules text.
Creature Auras use `spell aura_enchant_creature` plus
`static modify_power_toughness <power> <toughness> where attached_creature`.
Land Auras use `spell aura_enchant_land`; a basic-land-type-setting effect adds
`static set_basic_land_type <type> where attached_land`.
The global subtype form is
`static set_basic_land_type <type> where land_subtype <type>`.
Basic lands can be animated with
`static animate_basic_land <type> <power> <toughness>`, optionally followed by
`color <color>`. The permanent remains a land and retains its existing subtype
and abilities.
An artifact Aura can add
`static animate_attached_noncreature_artifact_mana_value`. While its attached
artifact is not already a creature, that artifact retains its types, gains
Creature, and has power and toughness each equal to its mana value.
An Aura can combine a live keyword grant and an attachment restriction with
`static attached_grant_keyword <keyword> card_type <type>
cant_be_enchanted_by_other_auras`. The granting Aura is exempt; other Auras are
illegal targets and existing other Auras are removed by state-based actions.
Independent static rules over the same permanent selection compose as
`static selected_permanents <type> [excluding <type>] [controlled_by_source]
[while_source_untapped|while_source_tapped] effects <effect>...`. Supported
effects are `grant_keyword <keyword>`, `cant_be_enchanted [source_exempt]
[preserve_existing]`, and `cant_change_controller_to_other_players`. The
selector and each effect stay independently typed; ordering the effects does
not turn their combination into a card-specific operation.
A symmetric hand reset uses
`spell each_player_discard_hand_then_draw <positive-count>`. All participating
players discard their hands in one simultaneous zone-change batch, then draw
one card at a time in active-player-first turn order.
A shuffle reset uses
`spell each_player_shuffle_hand_graveyard_then_draw <positive-count>`. Each
participating player moves their hand and graveyard into their library, each
library is shuffled through the match RNG, and the players then draw one card
at a time in active-player-first turn order.
An unrestricted search uses `spell search_controller_library_to_hand`. The
controller chooses one card from their library, moves it to its owner's hand,
and shuffles the remaining library. An empty library skips the choice and is
still shuffled.
A turn-damage transfer uses
`spell gain_life_then_damage_controller_creature_equal_to_controller_damage_this_turn`.
It targets a creature the spell controller controls, gains life equal to the
damage dealt to that player during the current turn, then deals that much
damage to the target.
Global untap-step suppression uses `static players_skip_untap_steps`.
Unlimited land plays use
`static source_controller_may_play_any_number_of_lands`. The permission applies
only while its source is a live, non-phased-out permanent controlled by the
acting player; otherwise the ordinary one-land-per-turn limit applies. A
later-land damage trigger uses `trigger source_controller_plays_land
after_first_this_turn effect damage_source_controller <positive-amount>`.
It observes the source controller's second and later land-play actions, not a
land merely moved onto the battlefield by a spell or ability. Concise fixture
mana is appropriate when a case proves these land-play semantics rather than
mana production or payment provenance.
An untapped source can limit the turn-based action to one otherwise eligible
land with
`static untap_maximum card_type land 1 while_source untapped`. When more than
one land is eligible, the active player answers the suspended priority pass
with the existing object-choice action, using the restricting source as the
choice source. An unconditional creature limit uses
`static untap_maximum card_type creature 1`. Distinct type limits are answered
in sequence and the selected permanents still untap simultaneously.
Subtype Auras use `spell aura_enchant_subtype <subtype>`. A typed Wall Aura can
grant an attack permission with
`static can_attack_as_though_no_defender where attached_subtype wall`; this
does not remove the Defender keyword or change unrelated Walls.
An Aura grants only the attack portion of haste with
`static attached_can_attack_as_though_haste card_type creature`; this bypasses
summoning sickness for attack declarations without permitting tap-cost
activations.
An Aura grants a color protection while retaining its own attachment with
`static protection_from color <color> where attached_creature
source_attachment_exempt true`. The exemption applies only to the Aura that
supplies that contribution; the granted protection still applies to other
matching-color sources.
An attached creature can be restricted to Wall blockers with
`static blockable_only_by subtype wall where attached_creature`.
That selector may append a supported `grant_keyword` qualifier. An activated
temporary modification uses
`activated attached_pump_until_end_of_turn <power> <toughness> { mana_cost =
[<typed requirements>]; }`. All three forms compile to typed attachment
recipients; fixture execution never searches Oracle prose or card names for the
enchanted object.
An activated regeneration ability uses
`activated self_regenerate { mana_cost = [<typed requirements>]; }`. Both that
form and `spell regenerate_target` lower to the same typed regeneration-shield
operation; the engine does not inspect card names or Oracle text at runtime.
An Aura can use `activated attached_regenerate` with the same cost block; it
selects the Aura's attached object through the existing typed relation.
Static blocking restrictions use
`static cant_block_power_at_least <power>`. The engine compares the attacker's
current derived power when blockers are declared; the threshold is typed card
data, not a client-side legality rule.
An intrinsic combat requirement uses `static attacks_each_combat_if_able`.
An intrinsic block prohibition uses `static cant_be_blocked`.
An intrinsic Wall blocker prohibition uses
`static cant_be_blocked_by subtype wall`. Both are checked against current
derived characteristics during the corresponding combat declaration.
The general permanent-type form is
`static cant_be_blocked_by card_types <types...>`, where types are one or more
of `artifact`, `creature`, `enchantment`, and `land`. Arbitrary typed landwalk
uses `static landwalk subtype <subtype>` and checks the defending player's
current lands rather than a card-name or keyword-text table.
Additional blocking capacity uses `static additional_block_capacity <count>`.
The engine groups one blocker's declared edges, applies the current summed
capacity, and keeps all blocked attackers in one combat assignment.
Characteristic-defining power and toughness use
`static power_toughness_equal_to count <selector> [plus <integer>]`. Supported selectors are
`battlefield_creatures_named_source`, `source_controller_non_wall_creatures`,
`source_controller_swamps`, `opponents_artifacts`, and
`source_controller_or_attacking_defender_forests`. The last selector counts
the source controller's Forests while the source is not attacking and the
current defending player's Forests while it is attacking. The count is live
and the optional checked adjustment is applied before the value defines both
power and toughness. Ordinary counters and modifiers apply afterward.
Reusable scalar characteristic expressions use prefix form inside
`static define_power_toughness power <expression-or-none> toughness
<expression-or-none>`. Expressions are `constant <integer>`, `count
<selector>`, `stored_integer <slot> <default>`, `add <left> <right>`, or
`subtract <left> <right>`. Power and toughness are independent axes; at least
one must be present. `static enters_choose_stored_integer <slot> <minimum>
<maximum>` stores a bounded value as the permanent enters, and `trigger
upkeep_choose_stored_integer <slot> <minimum> <maximum> <optional>` updates the
same slot. Answer either bounded scalar decision with the ordinary
`A choose for $source choice 0 = <integer>;` action.
Zone-change triggers use
`trigger zone_change from <zone> to <zone> matching card_type <type>
controller <scope> excluding_source <boolean> effect <effect> <player> <amount>`.
The current zones are `any`, `battlefield`, and `graveyard`. Controller scope
is `any` or `source_controller`. Effects use `deal_damage` or `gain_life`, and
the player selector is `ability_controller` or `subject_controller`. The
engine captures the changed object as a typed reference. If that object leaves
the battlefield before resolution, the engine queries its last controller
from last-known information.
An Aura can use `trigger attached_creature_dies effect deal_damage
subject_controller subject_toughness`. The trigger observes only the creature
currently attached to that Aura as it moves from the battlefield to a
graveyard. Resolution reads that creature's last-known controller and
toughness, floors negative toughness at zero, and deals that much damage even
if state-based actions have since put the Aura into its owner's graveyard.
A creature can use `trigger creature_damaged_by_source_dies effect
put_plus_one_counter source`. Final, unprevented creature damage creates a
typed source/object marker only for sources with this trigger. The marker
survives later actions in the same turn and follows both object references
through zone changes. When the marked creature dies, resolution adds one
ordinary `+1/+1` counter if the source object is still on the battlefield;
fully prevented damage, damage from another source, and a departed source do
not add a counter.
A creature can use `trigger source_is_dealt_damage effect put_plus_one_counter
source`. Each final, positive damage assignment to that creature creates one
trigger after prevention. Resolution adds one ordinary `+1/+1` counter if the
source object is still on the battlefield. Damage to another object and fully
prevented damage do not create the trigger.
A creature can use
`trigger upkeep source_controller become_copy_target_creature`. Its controller
chooses the target when the trigger is put on the stack, then separately
accepts or declines the optional copy as the trigger resolves. The retained
Vesuvan form preserves the source's color and this upkeep ability across each
new copy snapshot.
A creature can use `trigger source_damages_opponent effect random_discard
that_player <positive-count>`. It captures each opponent actually dealt
positive damage by that source. Damage to a permanent, the source's
controller, or a teammate does not match. Random selection and its RNG
transcript are committed before the selected cards move to their owners'
graveyards.
An object can use `trigger source_controller_is_dealt_damage effect
add_source_counters_equal_to_damage vitality`. Each committed damage event
that deals positive final damage to its controller creates one trigger and
captures the total matching damage after prevention. Resolution adds that many
vitality counters if the source remains on the battlefield.
An artifact can use `trigger source_dies arm_counter_cleanup mire` after a
matching mire-marker activation. When the source leaves the battlefield for a
graveyard, the trigger locks the lands marked by that source. At the beginning
of each later upkeep of its controller, that player chooses one still-live
locked land and removes all of its mire counters. The trigger continues to use
the departed source's last-known lineage.
A source-death trigger can defer capture-free token creation with
`trigger source_dies schedule_token next_end_step { ... }`. Its field block
uses the same `count`, `name`, `colors`, `types`, `subtypes`, `power`,
`toughness`, and `keywords` fields as activated token creation. The ability
lowers to the production linked scheduler and ordinary token effect. Tokens
that were not assigned an input alias are exposed to `.check` files in stable
object order as `$created_token_1`, `$created_token_2`, and so on.
A state trigger can use
`trigger state_no_controlled card_type <type> effect sacrifice_source` or
`trigger state_no_permanents card_type <type> effect sacrifice_source`. The
first tests permanents controlled by the source controller; the second tests
the whole battlefield. Both use current derived types and the production
state-trigger machinery.
An artifact can use `trigger creature_dies source_controller
may_pay_gain_life <positive-amount> { mana_cost = [...]; }`. Each creature
death creates a separate trigger. As that trigger resolves, its controller can
answer with the ordinary `payment auto` or `payment cancel` action; only a paid
trigger gains the stated life. The trigger and payment remain valid if the
artifact left the battlefield in the same zone-change batch.
`trigger spell_cast color <color> source_controller may_pay_gain_life
<positive-amount> { mana_cost = [...]; }` uses the same payment flow whenever
any player casts a spell of the selected current color. The artifact's current
controller controls the trigger, answers the payment, and gains the life.
`trigger spell_cast card_type enchantment source_controller may_draw
<positive-count>` observes only enchantment spells cast by the source
controller. Its resolution uses an ordinary cancelable choice: choosing the
source accepts the draw, and `cancel decision` declines it. Each matching
source creates an independent choice, and the trigger remains valid after its
source leaves the battlefield.
An enchantment can use `trigger land_tapped_for_mana effect deal_damage
activating_player <positive-amount>`. It observes a land mana ability with a
tap cost after that ability produces mana, including a source activated inside
another payment. The resulting nonmana trigger waits on the stack and captures
the activating player. Nonland mana sources and nonmana land abilities do not
match.
An Aura can use `trigger attached_land_tapped_for_mana effect add_mana
activating_player <color> <positive-amount>`. It observes only the mana ability
of its currently attached land and is a triggered mana ability: its verified
program resolves immediately without using the stack, including while another
cost is being paid. Several matching Auras add their mana independently.
An enchantment can use `trigger land_tapped_for_mana effect add_mana
activating_player produced_kind <positive-amount>`. It is the global form of a
triggered mana ability. The added mana has the kind selected for the land's
mana activation, belongs to that land's controller, and resolves immediately.
Nonland mana sources do not match, and several matching enchantments add mana
independently.
An artifact can use `trigger land_subtype_tapped_for_mana <subtype> effect
add_mana activating_player <color> <positive-amount>`. It checks the tapping
land's current subtype and adds the fixed mana kind immediately. Basic-land
type changes therefore affect whether it matches; the triggering artifact's
controller does not change the recipient.
An Aura can use `trigger attached_permanent_becomes_tapped effect deal_damage
attached_controller <positive-amount>`. It observes only an untapped-to-tapped
transition of the Aura's current attachment, including both mana and nonmana
causes. The Aura's controller controls the trigger, while the attached
permanent's controller at the time of the event is captured for damage.
An Aura entry trigger that checks its attachment, deals damage, and arms a
while-source keyword removal uses `trigger source_enters intervening
attached_has_keyword flying effect deal_damage attached <positive-amount> and
remove_keyword attached flying while_source`. The condition is checked after
the Aura's entry attachment exists and again on resolution.
An enchantment can use `trigger opponent_permanent_becomes_tapped subtype
<subtype> effect gain_life source_controller <positive-amount>`. It matches
the tapped permanent's current subtype and controller, using team topology to
exclude both the source controller and their teammates. The enchantment's
controller at trigger time is captured for the life gain.
An Aura upkeep trigger uses
`trigger upkeep attached_controller effect deal_damage <positive-amount>`.
The engine observes it only as the upkeep of the currently enchanted
permanent's controller begins, then captures that player for resolution. The
trigger is put on the stack before the active player receives priority.
Step-triggered keyword grants use `trigger <upkeep|draw_step|beginning_of_combat>
source_controller grant_keyword <keyword> recipient <source|target ...>
duration <end_of_turn|end_of_combat|next_upkeep>`. A target recipient currently
uses `target creature excluding_subtype <subtype> controller
<any|source_controller|opponent>`. Step, recipient, target predicate, and
duration are independent typed operands; the adapter does not select a
card-shaped operation for any combination.
`trigger upkeep source_controller may_remove_source_counter_gain_life vitality
<positive-amount>` uses the ordinary cancelable object choice. Choosing the
source removes one vitality counter and gains the stated life; canceling does
neither. If the live source has no vitality counter, the unavailable option
resolves as declined without opening a decision.
`trigger upkeep attached_controller may_pay_any_to_prevent_damage
<positive-amount>` offers that player a nonnegative amount through the typed
variable decision before using the normal mana planner. Answer it with
`B variables x = <amount>;`. Zero is legal, and the maximum includes the
player's legal mana-source activations rather than stopping at the damage
amount. Concise fixture mana can satisfy the announced amount immediately;
explicit sources continue through the ordinary payment-source decision.
An Aura can grant its attached permanent an upkeep payment trigger with
`trigger upkeep attached_controller may_pay_gain_life <positive-amount>
{ mana_cost = [...]; }`. The attached permanent's current controller controls
the trigger, chooses whether to pay the fixed cost, and gains the life only
when the payment succeeds.
`trigger upkeep source_controller sacrifice_another_creature_or_damage
<positive-amount>` triggers only at the source controller's upkeep. On
resolution, that player must choose another creature they control when one is
available; answer the non-cancelable choice with
`B choose for $source choice 0 = $creature;`. If there is no eligible
creature, the source deals the stated damage to its controller. The engine,
not the fixture or client, enumerates the eligible objects and excludes both
the source and permanents controlled by another player.
`trigger upkeep source_controller pay_or_sacrifice_source { mana_cost =
[...]; }` and `trigger upkeep source_controller pay_or_damage
<positive-amount> { mana_cost = [...]; }` offer the source controller a fixed
mana payment as the trigger resolves. Answer with the ordinary `payment auto`
or `payment cancel` action. Paying skips the fallback; declining sacrifices
the source or applies the stated damage. Concise fixture mana is appropriate
when the case proves the branch rather than mana provenance. Cases about mana
production, source choice, expiration, restrictions, or payment interactions
use explicit battlefield sources.
`trigger upkeep source_controller may_pay_to_untap_source { mana_cost =
[...]; }` offers the same fixed payment and untaps the source only when its
controller pays.
An every-upkeep damage trigger uses
`trigger upkeep active_player effect deal_damage <positive-amount>`. Dynamic
basic-land damage uses
`trigger upkeep active_player effect deal_damage_equal_to_controlled_basic_land <type>`.
The
engine observes it as each player's upkeep begins and captures that active
player for resolution.
A draw-step trigger uses
`trigger draw_step active_player source_untapped <boolean> effect draw_cards
<positive-count>`. The engine captures the active player as the draw step
begins. When `source_untapped` is true, it checks the live source both when the
ability would trigger and when the ability resolves.
`trigger draw_step source_controller source_tap tapped effect deal_damage
<positive-amount>` applies the same two checks to a tapped source and captures
its controller for the damage effect.
An end-step intervening condition uses
`trigger end_step intervening_no_permanents card_type <type> effect
sacrifice_source`. The engine checks that no matching permanent is on the
battlefield both as the end step begins and when the trigger resolves. Phased-
out permanents do not satisfy the condition. The trigger remains valid if its
source leaves, although sacrificing that old object then has no effect.
Combat-block delayed destruction uses
`trigger combat_block source_role <either|attacker|blocker> matching
<subtype|non_subtype> <subtype> effect destroy_at_end_of_combat`. The source
role says whether the source may be on either side of the block relation or
must be the attacker or blocker. The matching counterpart is captured as a
typed object reference; the delayed trigger survives the source leaving and
uses the shared destruction and regeneration path when it resolves.
An end-of-combat participation trigger uses
`trigger end_of_combat source_attacked_or_blocked effect
change_source_counter plus_one_plus_zero -1`. It triggers after any combat in
which its source attacked or blocked, regardless of whose turn it is. The
condition is checked both when the trigger would be created and when it
resolves.
Untap-step restrictions use `static does_not_untap_during_untap_step`. The
restriction applies to its live source during its controller's untap step; it
does not prevent spells or abilities from untapping that permanent.
Append `creature_power_at_least <power>` to restrict every creature whose
current power meets the threshold. The engine evaluates power as the untap
step begins, after applying counters and continuous effects.
Mana spending permissions use
`static mana_spend_as <actual-kind> <allowed-kind>`. Both operands are typed
mana kinds. The permission applies only while paying a cost: the mana keeps its
actual kind in the pool and payment record. Exact-kind matches are consumed
before permitted as-though matches. The same permission is available while
the payment planner activates paid mana abilities during a spell or ability
payment.

Mana costs use typed `colored`, `colorless`, `generic`, and `snow`
requirements. A spell cost may also contain exactly one `variable 1`
requirement, which represents `{X}` but never mana in a pool. Such a cast uses
an inline `variable x = <nonnegative-value>` choice. The adapter requests X
before targets and validates its affordability with the normal payment planner,
including paid mana filters, tap or sacrifice costs, output choices,
restrictions, and spend-as permissions. The chosen value is locked into the
stack object and supplied to `chosen_x` operations at resolution.
Targeted repeatable prevention uses
`spell prevent_damage <amount> repeatable_payment generic <cost> prevent
<amount>`, where the initial amount is an integer or `chosen_x`. After the
spell resolves, `A take special_action;` selects the single offered typed
effect action in a focused fixture. If payment needs mana sources, follow it
with the ordinary `A payment auto;`, `activate`, `commit`, or `cancel` action.
The special action uses the production payment planner, does not use the
stack, and remains repeatable while its until-end-of-turn permission and
locked target remain valid.
Chosen-source prevention with linked life gain uses
`spell prevent_next_damage_from_chosen_source gain_life;`. Its controller
chooses a permanent or spell as it resolves. The next damage event that source
would deal to that player this turn is prevented, and the player gains exactly
that much life.
Turn-scoped combat prevention uses `spell prevent_all_combat_damage;`. It
prevents combat assignments through the rest of the turn without affecting
spell or ability damage.
Paid self-modification abilities use
`activated self_pump_until_end_of_turn <power> <toughness> { mana_cost =
[<typed requirements>]; }`,
`activated self_pump_and_keyword_choice_until_end_of_turn <power> <toughness>
<keyword> <keyword> ... { mana_cost = [<typed requirements>]; }`, where the
controller chooses exactly one listed keyword as the ability is activated, or
`activated self_pump_with_delayed_sacrifice <power> <toughness>
after_activations <positive-count> { mana_cost = [<typed requirements>]; }`.
The latter counts committed activations of that exact ability during the turn,
including activations later countered, and schedules a sacrifice of the same
object at the beginning of the next end step once the threshold is reached.
The count clears with the turn and does not follow a permanent that leaves and
returns as a new object. Other paid self-modification abilities use
`activated self_grant_keyword_until_end_of_turn flying { mana_cost =
[<typed requirements>]; }`. A targeted temporary Banding grant uses
`activated grant_keyword_until_end_of_turn banding target creature {
mana_cost = [<typed requirements>]; ... }`. The unblockable operation
`activated cant_be_blocked_until_end_of_turn target creature power_at_most
<nonnegative-power> { ... }` creates an until-end-of-turn blocking restriction.
The creature's current power is checked when it is targeted and again when the
ability resolves. Characteristic changes use one typed aggregation operation
with independent recipient, card-type, optional subtype, optional base
power/toughness, duration, and activation-timing axes. A fixed source change is
written as `activated change_characteristics source card_types [artifact,
creature] subtype <subtype> <replace_types|retain_types> power_toughness fixed
<power> <toughness> duration <end_of_turn|end_of_combat|next_upkeep|permanent>
timing <any|combat> { mana_cost = [<typed requirements>]; }`. A mana-value
target change uses `target <required-type> excluding <excluded-type>` and
`power_toughness mana_value`. The power/toughness axis may be omitted for a
type-only change. A target change may begin with `counter plus_one_plus_one
<positive-count>` to apply that counter change before the continuous type
effect. Targeted damage abilities use
`activated deal_damage target <positive-count> { ... }`. Append
`source_controller <positive-count>` when the same ability also damages its
source controller. For delayed source effects, keep the immediate operation,
boundary, payload and activation timing separate:

```text
activated deal_damage target 1 {
  mana_cost = [generic 2];
  timing = continuously_controlled_since_turn_start;
  schedule next_end_step { destroy source; }
}
```

Both `deal_damage target <positive-count>` and
`prevent_damage target <positive-count>` accept a source schedule. Choose
`next_end_step`, `next_end_of_combat_step` or `next_draw_step`, with either
`destroy source;` or `move source owner_hand;` as the payload. The adapter
rejects multiple companions and unsupported immediate-effect combinations.

An optional `timing` field selects `any`, `controller_turn`, `sorcery`,
`opponent_turn_before_attackers`, `combat` or
`continuously_controlled_since_turn_start`. For a step window, use
`timing = step <upkeep|draw|beginning_of_combat|end_of_combat|end>
<any_turn|activators_turn>;`. Omission retains the operation's timing; an
explicit field cannot override a restriction embedded in an older operation.

The v3 reader retains `deal_damage_and_destroy_source_next_end_step` and
`prevent_damage_and_return_source_next_end_step` as compatibility aliases.
They decode through the separate fields and the same compiler. New cases use
the separate fields; an alias cannot also specify timing or schedules.

Base power/toughness changes use
`activated set_base_power_toughness target creature other_than_source <power>
<toughness> { ... }` for an until-end-of-turn base power/toughness effect whose
source is excluded from the legal target set. Controller-relative draw
abilities use
`activated draw_cards source_controller <positive-count> { ... }`. The
controller is determined when the ability is put on the stack and is not a
target. Combat isolation uses
`activated untap_and_prevent_combat_damage target
attacking_creature_you_control { ... }` untaps that target and prevents all
combat damage dealt to and by it for the rest of the turn. Private hand
inspection uses
`activated look_at_hand target player { ... }`. Only the ability controller
sees the cards present in the targeted player's hand as the ability resolves;
cards added later remain hidden. The compound keyword operation
`activated grant_keyword_and_destroy_next_end_step flying target
source_controller_creature_toughness_less_than_source_power { ... }` targets a
creature its source controller controls whose current toughness is less than
the source's current power. It grants Flying until end of turn and destroys
the same live object at the beginning of the next end step.
Activated prevention uses
`activated prevent_damage target <positive-count> { ... }` for any target or
`ability_controller` for its source controller.
`activated prevent_next_damage_from_chosen_source color <color> { ... }`
makes the ability controller choose a currently matching permanent or spell
for a one-event prevention shield; that resolution choice is not a target. A
chosen unblocked combat source uses
`activated prevent_chosen_unblocked_combat_damage_to_controller except
<nonnegative-count> { ... }`; it chooses a current unblocked attacker on
resolution and prevents all but that count of its next combat damage to the
ability controller this turn. A
targeted permanent-state change uses
`activated set_tapped target <boolean> card_types [<types>] { ... }`; `true`
taps and `false` untaps. The target types are a nonempty typed union, and the
target may already have the requested state. A source-relative form uses
`activated set_tapped source <boolean> { ... }`; it creates no target choice
and resolves against the ability's source.
The compound form
`activated tap_and_restrict_untap_step target card_types [<types>] duration
while_source_tapped { ... }` taps one permanent in a nonempty typed target
union and prevents that permanent from untapping during its controller's
normal untap step while the source remains continuously tapped. Other effects
may still untap the permanent. The duration ends when the source untaps and
does not resume if that source is tapped again.
An Aura can use
`activated set_tapped attached false controller_turn once_each_turn {
mana_cost = []; }` to untap its attached creature. This exact form is the
portable vocabulary's explicit zero-mana, no-tap-cost exception; it is legal
only on the Aura controller's turn and records one activation per source and
printed ability each turn.
`activated destroy_target target tapped_creature { ... }` limits an activated
destroy effect to tapped creatures. A destroy ability can instead use
`target permanent_color <color>` or `target permanent_subtype <subtype>`.
Colored spell counters use
`activated counter_target_spell target spell_color <color> { ... }`.
A controller-turn chosen discard uses
`activated chosen_discard target player controller_turn { ... }`. The targeted
player chooses one card from their own hand; an empty hand resolves without a
choice.
`activated draw_then_discard_chosen <draw-count> <discard-count> { ... }`
draws the cards before its controller makes each required discard choice.
`activated deal_damage_to_target_and_opponent_chosen_target <amount> { ... }`
has two independent one-target groups: the ability controller chooses the
first target and an opponent selected by that controller chooses the second.
When the second chooser differs from the activating player, express the
continuation as `B choose for $source choice 0 = <target>;`.
An upkeep-only mire marker uses
`activated put_counter_set_basic_land_type target land mire swamp
controller_upkeep { ... }`. Its target must currently be a non-Swamp land.
Resolution adds a mire counter, replaces the land's existing land subtypes
with Swamp while a mire counter remains, removes its old intrinsic mana
abilities, and grants the Swamp black-mana ability.
An activated source-bounded type effect uses `activated
set_basic_land_type_until_source_leaves target land <basic-land-type> { ... }`.
It locks the target, replaces its land subtypes and intrinsic mana ability, and
ends when the live source leaves. If the source left before resolution, the
ending event preceded the effect and the type effect is permanent.
An upkeep-only bounded counter activation uses
`activated put_source_counters_up_to_x plus_one_plus_zero maximum
<positive-count> controller_upkeep { mana_cost = [variable 1]; ... }`. Append
an inline `choosing { variable x = <nonnegative-value>; }` block to the
`activate` action to announce and pay X. When the ability resolves, answer its
separate inclusive zero-through-X choice with
`A variables y = <nonnegative-value>;`. The effect rechecks the source's
current counters and never raises their total above the authored maximum.
These predicates use current derived characteristics both when the target is
selected and when the ability resolves. Every activated block requires
`mana_cost`. The list may be empty when `taps_source = true` supplies the
activation cost or for the explicit attached-creature untap form above. A
block may combine a nonempty mana cost and `taps_source = true`.
`once_each_turn = true;` restricts any activated block to one activation
each turn (CR 602.5d); it cannot combine with an operation that already
tracks its own activations.
An activated block may also contain repeatable typed numeric predicates such
as `condition = activator_hand_size equal 7;`. Conditions are conjoined and
checked both when actions are offered and when activation is attempted. The
comparison vocabulary is `equal`, `not_equal`, `less_than`,
`less_than_or_equal`, `greater_than`, and `greater_than_or_equal`.
Mana abilities default to a tap cost when the entry has no block. A paid mana
ability uses `mana add any_color { mana_cost = [generic 2]; taps_source = true;
}`; its optional typed `mana_cost` and `taps_source` fields use the same cost
vocabulary as other activations. `sacrifices_source = true` adds the source's
sacrifice as a typed nonmana activation cost. At least one mana, tap, or
sacrifice cost is required. Repeat
`spend_restriction = cast_spell <card-type>;` to constrain the produced mana
compositionally. The portable card types are `artifact`, `creature`,
`enchantment`, and `land`; restrictions are conjoined and payment checks the
spell's current derived card types.
The action `A activate $source ability printed N` selects the one-based ability
order on the card's face. Append `targeting <target>` for an ability with one
target. Append `producing <mana-kind>` to choose the output of a mana ability;
only white, blue, black, red, green, and colorless are producible. Mana
abilities resolve immediately and cannot use `targeting` or `hold`. Append
`hold` to leave a nonmana ability on the stack.
During spell or ability payment, paid mana abilities participate as ordered
sources: earlier mana abilities may pay their activation cost, and only then is
their output available for the enclosing payment. Tap and sacrifice costs are
committed in the same transaction; mana that remains after a source is
sacrificed retains last-known source provenance.
Activation costs use the same typed `colored`, `colorless`, `generic`, and
`snow` requirements as other mana costs, and may contain exactly one
`variable 1` requirement for X. No test adapter parses a rendered cost or
Oracle sentence at execution time.

An attack declaration may append one or more explicit bands:
`A attack [$bander, $companion] at B band [$bander, $companion] hold;`.
Repeat the `band [...]` suffix to declare several bands. The adapter sends each
member list through the production attack command. The engine validates
Banding membership, propagates blocks across a band, and requests combat damage
from the player named by rules 702.22j and 702.22k.

An initial-state declaration such as `mana A = { white: 2, red: 1 };` is the
concise form for tests whose proof does not concern mana production. During
fixture elaboration, every declared unit is non-expiring and receives a
deterministic internal command-zone source object. Colored units use the
matching basic-land
representation; colorless and snow units use a neutral placeholder
representation because the source is provenance, not production. The
source participates in typed validation, payment provenance, state hashing,
checkpoint restore, and replay, but it is not an untapped battlefield land and
does not add a playable mana ability. Concise mana may prove total-cost
arithmetic and rejection for an insufficient total. Use explicit battlefield
sources when a case proves tapping, source choice, production, expiration,
spend restrictions, or ordered source activation during payment. Generic,
variable, and unspecified pool units remain invalid.
The currently portable permanent types are `artifact`, `creature`,
`enchantment`, and `land`; the list form is a logical union and must be
nonempty and contain unique entries. The portable subtype vocabulary currently
contains the five basic land types and `wall`:
`plains`, `island`, `swamp`, `mountain`, `forest`, and `wall`. A selector cannot
mix card types and subtypes. Unknown entries are invalid fixtures, never rules
prose to interpret.

## Templates

A `compliance = 4` case is a template: a foundation case whose generic subject
a real card can take ([design](../design/compliance-templates.md)). It adds a
`template` block after the header and may use placeholders anywhere a value
appears, in the input or the check:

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

`subject @pumper` names the one local definition an instance replaces. Define
it once and place it (`card @pumper as $...`) exactly once.
`subject @pumper from "Card Name"` selects a card from the catalog for the
standalone case. Place the alias exactly once and omit its local definition. Each
parameter declares the generic subject's value, and that default's kind is the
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

Run alone, a template is its version 3 expansion with the defaults: both
parsers expand it before lexing, so adapters only ever see version 3. An
instance runs it with a real card and bindings. A card's instances live in its
support record (`fixtures/card-support/<SET>/cards/...`, `instances`: case id,
template and bindings). A binding is written as its value's spelling: an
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
ill-formed entry is refused. The vectors in `spec/vectors/templates` pin the
expansion for the runner (`mtg_compliance.template`) and the Rust base crate
(`vizier_compliance_core::template`): `subject-only`, `parameters` (integers)
and `typed`, `catalog-subject` (a catalog default and a string binding), and `invalid` with the
refused templates and instances.

Typed parameters extended `compliance = 4` in place rather than adding a
version 5: every version 4 case and instance written before them keeps its
exact meaning, since an integer default and its placeholders parse and expand
as before; the version's contract, a template that expands to version 3 before
any adapter sees it, is unchanged; and a parser without the extension refuses
a typed default as invalid input instead of reading it another way, which is
what this suite requires of unknown syntax.

## Set card coverage

`coverage/sets/2ED.conf` accounts for each Unlimited collector number and
Oracle identity. Each card records its importer status and the foundation,
numbered-rule, and set evidence required for verification. The corpus checker
rejects missing cards, duplicate collector numbers, stale membership hashes,
unknown case references, and `verified` cards that lack one of those test
layers.

Numbered-rule case links, the generated design view, importer audit, candidate
and playtest sources, evidence, cardpack, and browser manifest
are refreshed together with:

```text
scripts/update-unlimited-increment.sh
scripts/update-unlimited-increment.sh --check
```

The command rejects a snapshot or inventory whose SHA-256 differs from the
tracker before compiling any selected card. It writes the stable ranked audit
to `fixtures/cards/unlimited-audit.json`.

## Suite ownership

The corpus stores each fixture pair once. Suite descriptors select cases from
their fixture-header IDs and tags, so adding a case does not edit a shared case
list. Small explicit lists remain only for policy suites such as portability.

- `foundation` orders capabilities into an implementation sequence.
- `comprehensive` tracks every numbered rule in the pinned rules release.
- `set:<CODE>` covers behavior introduced or exercised by a Magic set.

When a defect escapes, add its reduced case to the earliest foundation level,
numbered rule, or set behavior that should have caught it. Do not create a
generic regression suite.

The Comprehensive Rules ledger gives each numbered entry a disposition. A set
with no distinct functional behavior uses an `equivalent_to` entry instead of
an empty or copied suite.

Run `python3 scripts/generate-compliance-indexes.py --check` to diagnose the
derived rule and card coverage indexes. Authors edit fixture headers or
per-card verification records, then use the complete increment command; they
do not copy case IDs or numbered rules into generated maps.

## Grammar changes

Change the versioned grammar, README, valid and invalid vectors, Python tests,
and adapter tests together. Existing grammar versions retain their meaning.
Unknown syntax fails as invalid input; adapters cannot guess from rules prose.
The current tuple is `compliance = 3` with `isolated_action_v3`; `compliance = 4`
adds templates (see Templates), with typed parameters since 2026-10-16, and
expands to version 3. Versions 1 and
2 are retired, not reinterpreted. Version 2's parallel combat spellings are one
canonical `attack ... [hold]` and `block [...]` grammar in version 3. Version
1's transport-shaped `disconnect` and `resend` directives remain in network
scenario tests, which own connection and command-ID semantics.

## Exit status

The runner exits 0 when all selected cases pass, 1 for case failures, 2 for an
invalid corpus or command, and 3 when it cannot start or communicate with the
adapter. Adapter case results use the five categories documented in the adapter
protocol.

## License and source data

All Vizier-authored material in this directory, including the compliance
corpus, specifications, and runner, is licensed under the
[Apache License 2.0](LICENSE). Copyright (c) 2026 Vizier contributors.
The corpus records release identities and hashes rather than redistributing
the full Comprehensive Rules or Oracle database. Card names and rule
references identify the external material an adapter must supply.

In compliance language 5, `A activate $source ability granted $grant slot 1`
selects an ability granted to `$source` by the permanent object `$grant`.
The positive, one-based slot is the occurrence within that object's published
granting clause; it is not a printed ability position on `$source`. The same
`targeting`, `choosing`, and `hold` suffixes apply. The adapter must resolve
and validate the granting object and ability at the activation boundary.
