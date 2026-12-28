# Migration lane

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Owner direction, 2026-10-14, after the [shared rules-text grammar](rules-text-grammar.md)
landed (main `adab85f60a`): bring existing implementations onto the shared,
generic owners through dedicated migration packets, not inside card packets
and not as one rewrite. Three kinds of migration are in scope: legacy text
forms onto the selector grammar, duplicate definitions consolidated into more
generic ones, and near-duplicate compliance cases converted to templates.

This page is the plan. Stage 1 and the first step of stage 2 (the
[template interface](compliance-templates.md)) landed in main `fe43f79c46`;
the lane itself is built for all four kinds (see
[the lane as built](#the-lane-as-built)), each enabled by its own slot in the
driver's `max_migrations`.

## Why

Measured on the October 14 tree:

- **Text forms.** Magic's compiler spells subjects into clause forms: the
  literal "you control" appears in 97 compiler files and "target creature" in
  74; static power/toughness alone has eleven subject forms.
  `TargetSpecPredicate` has 70 variants, most of them special cases of one
  selection.
- **Definitions.** The card-scale census reports `EffectSpec` at 229 variants
  with 96 single-consumer, and `ActionKind` at 115 of 120 used with 54
  single-consumer. A single-consumer variant is either a real one-off or a
  parameter of a more general effect spelled as a type.
- **Cases.** Of 11,738 compliance cases, 3,024 are already generated from
  class templates. Among the hand-written rest, 1,513 share an exact skeleton
  (card names, numbers and bindings abstracted) with another case, in 577
  groups; 235 are in groups of five or more. Near matches, which differ by a
  line or two, are not counted yet. Recognizable families include team pump
  spells, "enchanted creature doesn't untap" Auras, defender walls, landwalk
  creatures and mana producers.

None of this is wrong. Every migrated owner compiles verified cards whose
programs and hashes are committed, so every migration has to prove it changed
nothing it did not mean to change.

## What the template report found

A first run on main `adab85f60a` (heuristic clause splitting; the counts are
relative sizes):

- Hand-written cases for one Oracle shape rarely agree: the 40 cases for
  "~ enters tapped. {M}: Add {M} or {M}." use 37 skeletons, cover 15 rules
  between them but only 3 in common, and share 4 check lines. Charge and
  Righteous Charge print the same shape and test different things. A template
  replaces that with one uniform, complete test.
- Of 5,270 cards with hand-written set cases, 284 are already wholly
  templated, 37 lack only composition of templated units, 2,818 lack exactly
  one unit, 1,472 lack two and 538 three or more.
- The missing units, by hand-cased cards that need them (and corpus cards that
  print them): "Enchant creature" 268 (891), as Auras are not a template
  subject kind; two-color mana 167 (347); Cycling 124 (225); "Draw a card." 98
  (336); Aura "+N/+N" 75 (177); Equip 54 (550); any-color mana 46 (208); Flash
  45 (620); then Enchant land, Flashback, land entry life gain, "can't block",
  "can't be regenerated", modal "Choose one", team pump, cumulative upkeep,
  "Activate only as a sorcery", Morph and Convoke.

So the template lane's main work is authoring units and composing them
([template composition](card-template-composition.md#1-composition)), with
conversion of hand cases following each new unit.

## One lane, four packet kinds

A migration packet is a zero-card job, like a
[discovery repair](discovery-fix-lane.md#shape): job kind `migration`, set
`XMG`, no assigned cards, a manifest naming exactly what it migrates, and a
path grant over the owners that manifest names. Its claims are
`migration:<kind>:<subject>` keys, so two packets never migrate the same
subject. Each kind has a deterministic acceptance check, and that check runs
inside the editor's loop as an exit criterion, not first at integration.

| Kind | Moves | Acceptance |
| --- | --- | --- |
| `text-form` | A legacy recognizer onto `vizier_content_text::selection` and the game's dialect rows, or deletes one the general form subsumes | Every card the form matched compiles to a byte-identical program; only syntax provenance and evidence change |
| `definition` | Single-consumer IR variants into a more generic owner (an `EffectPrimitive`, a parameterized `EffectSpec`, a `Selection` lowering) | Paired characterization proof (`scripts/card_agent_characterization.py`): full normalized state identical for every case touching the affected cards, native and through PlayerView; encodings kept through hash adapters, or a declared format step |
| `template-unit` | Authors a template for a unit the report ranks: its generic foundation case, shape registration, matcher pattern, parameter extraction and derivation | The generated case passes for every exemplar card, natively and through PlayerView, and covers at least the union of the rules its exemplars' hand cases cover, or names each rule it drops and why; the template exit check (`card_agent_foundation_template`) passes |
| `template` | Hand-written set cases into [template instances](compliance-templates.md) once every unit of their cards is templated: manifest lines and support citations, no case files | Each instance passes and the instances cover at least the rules (`covers`) of the hand cases they replace; the hand cases are removed in the same packet |

`text-form` and `template` packets are mechanical once their candidates are
chosen and suit Luna. `definition` and `template-unit` packets choose a
general shape and suit Sol; a `template-unit` packet reads its exemplars' hand
cases as the specification of what the template must check. A `template` packet that only applies an existing proven shape needs no
model at all: the binder writes the card's instance lines and the packet is a
deterministic job, integrated on the cases-only path with no model turn.

## Candidate reports

The planner admits nothing a report did not name. Each report is a read-only
script over the staging base, and its output is the lane's backlog:

1. **Subsumption** (`text-form`). For each Magic recognizer that spells a
   subject, compile every card it matches through the general selection forms
   too. A form whose cards all produce identical programs is *subsumed*; one
   whose cards differ is *portable* with the differing cards listed; one with
   no general counterpart is *unported*.
2. **Consolidation** (`definition`). From the census, group single-consumer
   variants into name families and, per family, the generic owner they fold
   into; list each group with its consumers, the files the fold changes,
   whether it is representation-only or changes an encoding, and its rank
   (see [definitions](#definitions)).
3. **Template units** (`template`). Templates are discovered, not only
   applied. The report splits every card's Oracle text into units (a clause or
   keyword with its name read as `~`, numbers as `N` and costs as `{M}`), asks
   the class matcher (`card_class_cases.coverage`) whether each unit alone is a
   template, and ranks the units no template covers by the cards each would
   complete: cards whose every other unit is already templated. It lists, per
   unit, its exemplar cards and their hand-written cases, the union of the
   rules those cases cover, and the check lines they share.

`policy/migration-backlog.json` records each report's counts per kind and
status (subsumed, portable, unported; consolidated, pending; generated,
pending), so the backlog is a number on the dashboard, as the
[transition plan](shared-backend-transition.md#effectspec-the-basics-first-then-a-porting-pass)
asks for effects. A test fails when a landed change adds a new legacy subject
form or a new single-consumer variant without a backlog entry.

## Scheduling

- **Its own slots.** A `migration` planner in the campaign tick, beside the
  discovery planner, admits at most `max_migrations` packets in flight
  (starting at one per kind). These slots sit outside the campaign's card
  in-flight bound, so migration neither starves card work nor waits behind
  it, the starvation the harvest reserve suffered.
- **Overlap gate.** A candidate is admitted only when no in-flight packet
  (queued through consolidating) has a candidate diff or path grant touching
  the files it would change. The read-only overlap scan the porting plan uses
  becomes the planner's predicate.
- **Order.** First, the next packets in the
  [porting plan](shared-effect-porting.md); then forms that keep discovery
  from reporting gap components; then the largest case clusters with a
  proven shape; then consolidation groups in the files card packets touch
  most, since those reduce future merge conflicts.
- **Integration.** Ordinary batches. `template` packets change only cases and
  integrate on the cases-only path. `text-form` and `definition` packets
  change compiler and engine files and join model batches; a `definition`
  packet that changes an encoding waits for a declared format step under
  [serialized boundary admission](serialized-boundary-admission.md).

## Workers

- **Prompts.** One `card-agent-migration-prompt-v1.txt` with a section per
  kind: the manifest, the acceptance command, the placement rubric, and the
  rule that a migration changes representation only. A packet that would need
  a behavior change returns `needs_review` naming the cards.
- **Review.** Packet review checks the acceptance evidence and placement; it
  does not re-derive equivalence. `template` packets with an existing shape
  skip model review, as class admissions do.
- **Organic migration continues.** Card packets that must change a legacy
  owner still move it while they are there (card-worker.md); a migration
  packet whose candidate was already moved that way is withdrawn.

## Stages

Each stage starts on owner approval.

1. **Reports.** The three reports and the backlog file, read-only. Exit: the
   counts above per candidate, and the first candidate lists reviewed.
2. **Templates.** First the [compliance template interface](compliance-templates.md):
   templates executed directly by the runner from instance manifests, with the
   existing generated cases replaced. Then `template-unit` packets for the
   top-ranked units (Aura subjects and two-color mana first), each followed by
   deterministic `template` conversions of the cards it completes, on the
   cases-only path.
   Newly templated units also verify pending corpus cards through the class
   lane, so a unit is worth its corpus count, not only its hand cases.
3. **Text forms.** `text-form` packets on Luna, subsumed forms first, then
   portable ones.
4. **Definitions.** `definition` packets on Sol, representation-only groups
   first (built 2026-10-16, see [definitions](#definitions)); encoding
   changes wait for the format-step cadence under
   [owner decisions](#owner-decisions).
5. **Composition.** Cards whose units are all templated but which need
   several composed, under the
   [template composition plan](card-template-composition.md); stage 2
   converts them as composition lands.

## Stage 1 as built

`scripts/migration-reports.py report --output DIR [--write-backlog]` writes the
three reports (module `scripts/card_agent_migration_reports.py`, tests
`scripts/tests/test_card_agent_migration_reports.py`); `check` recomputes the
tracked counts without compiling and fails when one grew past
`policy/migration-backlog.json`. The run takes about a minute and a half on
alpha with the snapshots restored.

- **Text forms** read every supported clause from
  `fixtures/cardpacks/supported-playtest/cards.evidence` with its inner syntax form,
  and compare each with the general selection forms through the
  `selection-subsumption` binary (`vizier_content_magic_compiler::selection_subsumption`:
  the chosen form's ability against the general form's). Of 980 forms, 11 are
  subsumed (eleven of the static power/toughness subject forms), 2 portable,
  294 spell their subject with no general form yet (the largest:
  `activated.target_pump` 116 clauses, `spell.pump_eot` 103,
  `activated.destroy_target` 100, `activated.set_tapped` 95), and 673 are
  neutral.
- **Definitions** take variant use from the card-scale census: 105
  single-consumer `EffectSpec` and 67 `ActionKind` variants. Variants whose
  names share most of their words form families; 14 `EffectSpec` and 9
  `ActionKind` families hold a single-consumer variant (damage prevention and
  redirection, entry choices, shuffles, source moves and schedules,
  discard-then-draw). Since 2026-10-16 the report also lists each family's
  consolidation groups (below).
- **Template units** cover the 30,704 cards of the supported sets: 1,193 are
  wholly templated, 80 need only composition, 10,721 lack one unit, and 1,375
  distinct units would complete at least one hand-cased card. The top units by
  hand-cased cards completed: Cycling (48), two-color mana (41), "can't block"
  (24), entry scry (21), "can block only creatures with flying" (20),
  any-color mana (20), team pump (19), attack pump (18), Morph (17).

The text-form heuristic that marks a clause as spelling its subject is a
report heuristic, not grammar; the template report splits units on lines,
sentences and keyword lists, not on the compiler's ability boundaries. Both
are good enough to rank candidates, and each packet's acceptance check is
exact.

## The lane as built

Built for all four kinds. `template-unit` is described in this section, the
`template` kind under [conversions](#conversions), `text-form` under
[text forms](#text-forms) and `definition` under [definitions](#definitions)
below.

- **Packet.** `contract.MIGRATION_KIND` (`migration`), set `XMG`, no card. Its
  `migration` marker names the kind, the unit, its exemplar cards (name,
  Oracle ID, the set of the record that holds it), their hand-written cases,
  the frozen manifest, the report's digest and the base. The subject is
  `contract.migration_subject(kind, unit)`; the packet claims and reserves
  `migration:<kind>:<subject>` (`contract.exclusive_keys`, which discovery
  fixes share). It holds an open grant that requires
  `policy/proven-features.json`, and runs on `sol-foundation-edit`.
- **Planner.** `card_agent_migration_planner.tick` runs in the driver beside
  discovery when `migration: {"intake": PATH, "max_migrations":
  {"template-unit": N}}` is set (N at most 4). It reads
  `PATH/template-units.json` and refuses one not computed at the staging base.
  When the base moves, the tick starts one bounded background refresh
  (`refresh`, at most 30 minutes, status in `PATH/refresh.json`, log in
  `PATH/refresh.log`): it fetches the base into the intake's own clone of the
  staging repository (`PATH/tree`), restores the snapshots from the runtime
  checkout, runs that tree's `scripts/migration-reports.py report
  --no-compile` (about a minute on alpha) and swaps its report in. A failed
  base is retried after 30 minutes; the tick never waits. Candidates come in
  `policy/migration-priority.json` order (two-color mana, then any-color
  mana), then by the report's rank. A subject in flight waits, and a subject
  admitted from a report is not planned again from that report, published or
  released. The overlap gate holds a unit only while an in-flight packet holds
  one of its exemplars or changes one of their cases or records: those are
  the specification the template is written against. Everything else is the
  integrator's to merge.
- **Approval and fence.** The admitting transaction records
  `migration-approved`, bound to the frozen manifest under
  `<driver state>/migration`; dispatch refuses the packet alone if the
  manifest changes, and the rest of the queue launches. Its fence is
  card-less (`"cardless": true`), as a discovery fix's is.
- **Slots.** Admission is outside the campaign's card in-flight bound.
  Dispatch gives migrations their own class, `MIGRATION_SLOTS` (one per
  model kind: three since 2026-10-16), inside the editor pool beside the
  foundation slots, so a migration does not wait behind queued foundations.
- **Acceptance** (`card_agent_migration_acceptance`), run by `template-check`
  without spending a check, by `check` after the corpus, and by the native
  foundation review's certification on the exact candidate: the registry gains
  a `keyword` or `shape` template for a family the packet adds or changes; the
  class matcher covers every exemplar; the family template gate
  (`card_agent_foundation_template.exit_check`) passes with the exemplars in a
  family foundation's place; and the rules the exemplars' hand cases cover are
  covered by their generated cases. A rule no template can cover ends the
  packet in `needs_review` naming it; `check` never accepts a drop.
- **New shapes.** A unit may need a shape, matcher or derivation the class
  generator lacks. Its grant names the generator modules and tests a family
  foundation's template may change (`card_agent_foundation_template.PATHS`),
  and its acceptance judges the candidate's generator, not the pinned
  runtime's: `card_agent_class_tree.run` evaluates it in a child process whose
  editable class modules (`card_class_cases`, `_numeric`, `_shapes`,
  `_triggers`, `_equipment`) are the tree's and whose gates (the acceptance,
  the template gate, the mutation runner, the registry decoder) are the
  runtime's, imported first. The first live unit (two-color mana, 2026-10-15)
  authored `activated-tap-mana-choice` and parked: its template-check imported
  the runtime's shapes and its grant refused the generator files.
  Integration needs no runtime switch for such a packet. The pinned
  registry check that blocked a batch carrying new shapes on 2026-10-11
  (`foundation_template.required`, through the proposal and handoff checks)
  runs only for family foundations, and the pinned generator ignores registry
  rows of shapes it does not define, so until the next switch the class sweep
  admits no card of the new shape and nothing else changes. Family
  foundations that add shapes still judge them with the pinned generator;
  moving them onto `card_agent_class_tree` is the same change.
- **Editor.** `card-agent-migration-prompt-v1.txt` and its goal, with
  `migration-context` (the unit, its exemplars as printed and their hand cases
  with the rules they cover). The packet changes representation only; a
  behaviour change returns `needs_review`. It does not delete hand cases: a
  `template` conversion does, once the template lands.
- **Review and integration.** As a foundation-editor packet it takes the
  no-model foundation review, then ordinary model batches.

### Conversions

A `template` packet converts one card's hand-written set cases into its
template instances, with no model (`card_agent_migration_conversion`).

- **Plan.** `scripts/migration-template-convert.py plan --all` decides per
  card: `convert` when the generated cases cover every rule the hand cases
  covered and no other record cites them (a card's reprints convert
  together). Each convert row carries the printing's exact outputs
  (`card_agent_template_conversion.outputs`): the instances its record lists,
  the case files still written (its printed-characteristics case), the hand
  files it deletes, its promotion, and whether every template case runs as an
  instance. The refresh writes this plan beside the unit report at each base
  (about a minute on alpha). On `1c217caf34` it planned 303 conversions, 181
  of them instance-only.
- **Planner.** One packet per card, offered only when every printing converts
  and every template case runs as an instance (owner, 2026-10-15: start with
  the templates step 2 converted; 102 cards on `1c217caf34`), within the job's
  path and evidence bounds. It claims `migration:template:<subject>` of the
  card's name and uses the same overlap gate, approval and fence as a
  template unit; `max_migrations: {"template": 1}`.
- **Packet.** The marker's `conversion` lists each printing's exact outputs;
  the grant is exactly those files, the deleted hand files, each record and
  each set's playtest evidence, and the evidence is the outputs' cases, so
  the job digest binds the conversion as a class packet's descriptor does.
  Reprints often cite one hand case filed under one set, whose printing then
  writes its own generated case at that path: a hand file is deleted only
  when no printing writes it, and once.
- **Editor.** No model (`class_assignment.native`, the fleet's class bound).
  It re-derives the conversion on its base and refuses one that differs,
  admits the cards through the generator's compiled admission, writes the
  outputs, deletes the hand files and lists the instances, then runs `check`,
  whose increment gate executes the new cases and promotes each record to
  cite them, and `gates`. Converted hand cases are deleted (owner,
  2026-10-15); they are set cases, never foundation cases.
- **Review and integration.** Its role is the foundation editor's, so its
  review is the no-model foundation review, which reruns `check` (and with it
  the exact-outputs check) on the candidate, and no model reviewer takes it.
  Its diff stays inside the cases-only allowance, so its batch integrates
  without a model turn.
- **Drift at compose and retarget** (`card_agent_conversion_drift`, after
  incident 3ea1c23d, 2026-10-17). The frozen outputs are rendered by the
  tree's class generator, and the merged tree's own
  `test_committed_generated_cases_are_current` judges them. When main changes
  the generator between a packet's base and its integration target (typed
  template bindings reworded the characteristics case title on 2026-10-16),
  the frozen bytes fail that test and regenerated bytes fail `check_outputs`;
  the batch cannot pass a round. So before a batch is frozen, and before one
  is retargeted onto a newer main, the integrator re-derives each conversion
  member on the target: a temporary detached worktree of the staging
  repository at the target, a child interpreter whose path is that tree's
  `scripts` and `compliance/runner` only, calling the tree's
  `card_agent_migration_conversion.derive`. A member whose derivation differs
  from its frozen conversion, or that the target refuses, is released for
  re-planning (`release_drifted`, `packet-released-drifted`, which the planner
  reads as a release and re-plans from the next report) with the drift in the
  record: base, target, and per printing the files, instances or cases that
  changed, were added or were removed. At compose the rest of the selection
  freezes; at a retarget the batch dissolves (`dissolve_drifted`, cause
  `conversion-drift`), because a retarget successor is prepared from the
  retained proposal commit, which carries the drifted member's bytes; the
  kept members return to reviewed and the next tick composes them on the new
  main, through the same predictor. The frozen hashes stay the contract; a
  failure of the evaluation itself (the worktree, the child) raises and
  releases nothing. Comparing the generator's inputs by tree hash was
  rejected: they include `policy/proven-features.json` and
  `compliance/cases/foundation`, which most model batches change, so nearly
  every conversion would be released at every cases-only-lane retarget.

### Text forms

Oracle Grammar replaces the parser this lane consolidated. Current cardpacks
carry zero primary legacy clause receipts, and the report confirms that
condition without invoking a comparator. The workflow below describes the
historical text-form lane. Template and definition reports keep their
current entry points.

A `text-form` packet moves the clauses one legacy syntax form reads onto the
shared selector grammar, on Luna.

- **Report.** The compiled report (`migration-reports.py report`, with the
  `selection-subsumption` comparison) lists every subsumed and portable form
  with its exemplar cards and the compiler files that name it
  (`card_agent_migration_reports.migratable_forms`). The refresh compiles it
  whenever `text-form` is on; a report written without the comparison is
  refused. On `2e30849cb0`: eleven subsumed forms (the power/toughness anthem
  branches of `compiler_static_power_toughness.rs`) and two portable ones.
- **Planner.** Subsumed forms first, then portable ones, most clauses first;
  `max_migrations: {"text-form": 1}`; the overlap gate also holds a form while
  an in-flight packet changes one of its files.
- **Packet.** Luna (`luna-edit`), an exact grant over the files that name the
  form and the compiler's dialect rows (`oracle_dialect.rs`), the form's
  source files required. It claims `migration:text-form:<subject>`.
- **Acceptance** (`migration-check`, and `check` after the parsed gate):
  `cardpack catalog-identity` compiles the whole supported pack with the tree,
  from freshly drafted evidence, and requires the committed pack's catalog
  hash, so every supported program is byte-identical and only which syntax
  form read a clause may change; and the drafted evidence reads no clause
  with the form any more.
- **Review and integration.** The ordinary model packet review and model
  batches. Its compiled output does not change; its evidence does, and
  publication regenerates it.
- **Slots.** Dispatch and the remote editor hosts give migrations
  `MIGRATION_SLOTS` (three): a Sol template unit, a Luna text form and a Sol
  definition fold each run beside the others.

Aura subjects are not a unit the report ranks: Aura cards lack two or more
units ("Enchant creature" and what the Aura grants), and Auras are not a class
template subject kind yet. They need that subject kind first, as a
[composition](card-template-composition.md) step, before the planner can
offer them.

### Definitions

A `definition` packet folds a family's single-consumer IR variants into their
generic owner, on Sol, representation only (built 2026-10-16; owner go given
the same day, with the format-step cadence left open).

- **Report.** `definitions.json` (`card_agent_migration_reports.definitions`,
  `consolidation_groups`) now names its base and lists one group per
  (family, generic owner): the family's single-consumer variants that fold
  into the same member (`target_for`: the member with more than one consumer
  sharing the most words of the moved variant's name, the most-used first;
  none when no member shares two words, and such a group is listed without a
  target and never offered), their consumers as exemplar cards with the set
  of the record that holds each, the files the fold changes (`owners`: every
  Rust source naming `EffectSpec::V` or `ActionKind::V` qualified or in a
  brace import, read in one pass, plus the enum's own source; sorted into
  compiler, hash adapters, engine, codec and tests), whether the fold is
  representation-only, and its rank. The representation-only test: an
  `EffectSpec` group is representation-only unless one of its owner files
  sits under a path a serialized boundary owns
  (`policy/serialized-boundaries.json`); `EffectSpec` is the compiler's
  authoring type, so its lowering emits the same programs and its hash
  adapters keep the moved variants' tags. Every `ActionKind` group changes
  an encoding: `ActionKind` is the runtime action vocabulary
  (`tagged_kinds!`, `crates/vizier-rules/src/model.rs`), its tags are in
  every compiled program and the artifact codec, so folding one re-emits
  programs and moves the catalog hash, a format step under
  [serialized boundary admission](serialized-boundary-admission.md). The rank
  is the porting plan's order first (continuous stat modification, counters,
  prevention shields, keyword grants, zone moves, life, by the registry
  families of `policy/shared-effect-porting.json` and then by the variants'
  words; the rest after), then the owner files card packets touch most
  (`touch`: the distinct commits of the last 90 days that changed them); the
  list puts representation-only groups first and groups whose target shares
  the moved name's verb or extends it (`strong`) before those sharing only
  words (`weak`). The backlog counts the groups and the two halves. On
  `57c523a8cc`: 25 groups; 13 representation-only `EffectSpec` groups with an
  owner, 2 `EffectSpec` families with no generic owner (both members one-offs:
  the two stored-integer choices, the two Reverse Polarity and Simulacrum life
  gains), 10 encoding-changing `ActionKind` groups. The first offered:
  `EntersChooseCharacteristics -> EntersChooseValues`,
  `ScheduleObjectSetDestroy -> DestroyObjectSet`,
  `PlotLibraryTop -> LibraryTop`, `MoveSourceThen -> MoveSource`,
  `ScheduleEffectUnlessPaid -> ScheduleEffect`.
- **Planner.** `max_migrations: {"definition": N}`; the groups come in the
  report's order, representation-only groups with a target, exemplars and at
  most 48 owner files; a group that changes an encoding is skipped. The
  overlap gate holds a group while an in-flight packet (queued through
  consolidating) holds a consumer of a moved variant (the one card whose
  compile path the fold changes; the owner's other consumers are proved, not
  held) or an in-flight candidate's diff adds a construction or match of a
  moved variant (`Enum::V`, or a bare `V {`/`V(`; read from the candidate
  commits in the staging repository, about ten milliseconds each), the one
  change the fold cannot be merged around. Changed files never hold a
  definition: on the first live day (2026-10-17) the enum's source, the
  hash adapters and the walkers held all thirteen groups behind sixty
  in-flight foundations, and holding only the group's specific owners
  still held twelve of thirteen, since some foundation touches every
  compiler file; conflicts there are the integrator's to merge (integrate,
  don't lock), and the acceptance re-proves the fold on the merged tree.
  The report still lists the owners every packet touches under
  `owner_kinds.shared` (the enum's source, the hash adapters and files
  naming 32 or more of its variants) for `migration-context`. It claims
  `migration:definition:<subject>` of the group's subject
  (`EffectSpec::Moved -> EffectSpec::Owner`); the refresh writes the report
  at every base (no compilation is needed, so `definition` alone does not
  compile the refresh).
- **Packet.** Sol (`sol-foundation-edit`), an open grant whose exact list
  names the owners the report found and whose required path is the enum's
  source, which every fold changes. The grant is open rather than exact
  because a fold touches every constructor, match and hash adapter of the
  moved variants, which a text search predicts but cannot enumerate (aliases,
  helpers, the tests that move with them, a primitive the placement rubric
  puts in `vizier-content-text`), and the first live template unit showed
  what an exact grant computed by search costs (a refused edit and a parked
  turn); Sol holds open grants by policy (tier 2 of the serialized boundary
  guardrails), and the diff rule still refuses every boundary path since the
  packet claims none. The marker's `group` records what folds into what and
  that it is representation-only; the contract refuses a group that is not
  (`validate_definition_group`), so an encoding-changing group cannot be
  admitted by any path.
- **Acceptance** (`migration-check`, and `check` after the corpus on the
  implementation path, inside one acquisition of the shared check lock;
  `card_agent_migration_acceptance`, `card_agent_definition_proof`), in
  order, cheapest first:
  1. the fold predictor, in seconds and without a build: at least as many of
     the group's variants are gone from the enum as it moved (so the owner
     may be folded into the one-off when that is the real generic form), no
     Rust source still constructs or matches a gone variant, one owner
     remains, and the diff changes no serialized-boundary path (a
     `needs_foundation` refusal naming the boundary), no compliance case and
     nothing publication generates;
  2. the supported pack's identity: `cardpack catalog-identity` compiles the
     whole pack with the tree and requires the committed pack's catalog hash,
     and every card's `structured_import_hash`, `catalog_hash` and
     `semantic_catalog_hash` in the drafted evidence must equal the
     committed evidence's, which is where the hash adapters' tags are
     committed: a dropped or renumbered tag fails here naming the cards;
  3. the paired full-state proof: every case touching the group's consumers
     (the cases their support records cite, their template instances
     expanded with the runner's own grammar, and every case file quoting one
     of their names; the consumers are every supported card compiling any
     variant of the group, the owner's included) runs on the base tree and on
     the candidate, natively and through PlayerView, through the
     characterization probe's sibling
     (`scripts/card-agent-definition-probe.rs`, appended to the unchanged
     `characterization_tests.rs` of each tree), and each run's outcome
     category, command trace, event chain, canonical state hash and
     normalized wire bytes must be identical. The base runs in a persistent
     detached worktree under the shared Cargo target, kept at the base so its
     build stays warm, and its report is cached by the base tree, the probe
     and the exact case texts; the candidate is the editor's worktree,
     instrumented in place and restored to the byte, and a run killed
     mid-way leaves the probe appended, which the next run strips before
     judging the module and reports as healed. The base worktree
     (`<editor root>/target/definition-proof-base`) is a registered worktree
     of the root's repository: the state GC collects only whole finished
     attempt roots, idle top-level volume worktrees, temp roots and unpinned
     runtime checkouts, never a `target/` inside a live root, so the base
     worktree goes with its root when the attempt is retired and
     `git worktree prune` (run by the proof before it adds the worktree)
     drops the stale registration. The base report cache
     (`<git common dir>/card-definition-proof-cache/`) is small JSON, one
     file per base tree, probe and exact case texts, and needs no cleaning
     beyond the repository's own. A case failing the same
     way on both trees is reported, not a difference; a PlayerView run the
     recipient refuses (an illegal action the native path reports as
     illegal: 37 of the 207 cases of the first measured group) records the
     refusal as its outcome, which must match too. The scope on
     `57c523a8cc` runs from 5 cases (the landwalk group) to 207
     (`MoveSourceThen -> MoveSource`, 76 cards). Measured on alpha on an
     unchanged tree with warm builds (2026-10-16): the identity step takes
     about 66 seconds (the whole supported pack compiles), the paired proof
     173 seconds for the 5-case group and 261 seconds for the 207-case
     group (both probe builds included), so the acceptance fits an editor
     turn at four to six minutes; the editors' four-job builds add to the
     first run.
  The predictor is the in-turn early signal the gate-parity rule asks for: a
  tree that has not folded, or that touched a boundary, fails before any
  build. The characterization proof-source fence is unchanged: a definition
  touches neither the probe module nor the retained cases.
- **Editor.** The prompt's "What to do (definition)" section: the target is
  the report's suggestion, not a design, and the editor may fold into another
  member of the family as long as the moved variants disappear and one owner
  remains; representation only, `needs_review` when a consumer's state would
  change, `needs_foundation` when the fold needs a codec tag, wire or
  state-schema change. `migration-context` prints the enum, each variant with
  its signature, consumers and the files naming it, the owner, the grant and
  the proof's scope.
- **Review and integration.** As a foundation-editor packet it takes the
  no-model foundation review (whose certification is the runner's `check`,
  `gates` and `audit` on the exact tree), then ordinary model batches.

## Owner decisions

Decided 2026-12-11:

- The [Oracle lowering reset](oracle-lowering-reset.md) replaces
  `text-form` and `definition` migration for Magic's Oracle lowering. Node
  lowering retires the matcher forms and single-consumer variants that
  those packets would move one at a time. The planner stops offering
  candidates whose owners the reset retires.
- During the reset, a representation change is accepted on behavior: every
  case that touches the affected cards passes natively and through
  PlayerView. Byte-identical programs, hash adapters and declared format
  steps are not required.
- `template-unit` and `template` packets are unaffected.

The planner offers only `template-unit` and `template` packets
(`card_agent_migration_planner.PLANNED`), and a driver setting that asks for
`text-form` or `definition` packets is refused.

Decided 2026-10-15:

- The slot budget: one packet in flight per kind.
- A converted hand-written case is deleted even when it is the only case
  covering a rule, unless it is a foundation case: the instance's template
  covers that rule.

Open, and set aside until the reset closes:

- The format-step cadence for `definition` packets that change encodings:
  every `ActionKind` group (10 on `57c523a8cc`) and any `EffectSpec` group
  whose owners reach a serialized boundary. Proposal for the owner: one
  declared format step per landing cadence (at most one a week), opened by
  the operator as a `typed-foundation` packet on Sol that claims
  `artifact-codec` (and `semantic-hash` when a program hash moves) with
  `version-migration`, folds every encoding-changing group whose owners no
  in-flight packet touches, moves `cardpack-envelope` and the catalog section
  version by one with one migration record each, and recompiles the packs;
  the planner offers encoding-changing groups to that packet only, never on
  its own, and the step's packet reports which groups it folded so the next
  report drops them. Until the owner decides, the planner skips these
  groups, the contract refuses them, and an editor who finds a fold needs an
  encoding returns `needs_foundation` naming the boundary.
