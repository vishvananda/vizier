# Expansion consolidation and foundation throughput

Status: active

Updated: September 23, 2026

Review the accumulated ARN, ATQ, LEG, DRK, FEM and ICE work by subsystem.
Use the [earlier consolidation](card-engine-consolidation.md) as the starting
point, including its unfinished shared planner, continuation and operand work.
The next card pipeline should let an editor implement a foundation once and
admit its consumers through reviewed case templates.

## Remaining priorities

Per the owner's September 22 direction, defer compatibility tests and the full
integration gate until the planned changes are together. During implementation,
run focused behavior tests and quick checks; retain compatibility regressions
for the final combined-source validation. Do not merge to main or waive the
final acceptance gates. The run at `d6af7cd0c` stopped at the owner's request
during Clippy, after the repository checks; it supplies no passing gate receipt.

Offload remaining checks to Ralph, per the owner's follow-up. Use an isolated
checkout of an immutable source snapshot and bounded build parallelism. Leave
Ralph's main checkout and live workers unchanged. This placement change does
not authorize the deferred compatibility or full integration runs.

1. Validate the combined source before merging to main (C0). Composition merge
   `9016b6421` joins the nine reviewed slices to the foundation/scheduler work.
   Keep their pre-merge evidence separate and rerun the full gates against the
   final source.
2. Finish shared effect execution and exact rendering contracts (C1-C2).
   C3's consultation, Aura-return and marked-land operands are implemented;
   their deferred artifact, wire and replay acceptance belongs to C0.
3. Finish the foundation-to-cohort path (P1-P4/C7): current-base proof, complete
   typed card coverage, applicable templates, generated-case execution and
   normal promotion. Prove Hunding and Marhault's scheduler lifecycle while
   keeping the two-feature Craw Giant outside the Rampage-only contract.
4. Consolidate compiler walks and measure repeated runtime work (C4-C5).
   Resolve token combat admission through the existing bot plan (C6).

C3's marked-land implementation is merged into this branch at `ada28e71d`.
C4 now shares an exhaustive nested-effect traversal across the compiler census
and reference collection, and one typed snow-land cost predicate across tap and
sacrifice costs. A release probe measured runtime routing scans; it did not
justify an additional cache. The final combined-source gates and publication
artifacts remain C0 work.

P2 now prepares fresh class decisions before coordinator transactions and
routes admitted consumers into bounded template packets. Focused tests cover
reservations, deterministic generation and promotion obligations. The real
Hunding/Marhault execution-to-publication pilot and combined-source gates remain
open. Keep main and live pipeline state unchanged until their integration and
deployment gates pass.

The [MTGJSON assessment](../research/mtgjson.md) retains a supplemental pinned
corpus and recommends keeping Scryfall as the compiler's default input. MTGJSON
product data belongs to the existing collection ingest plan. An optional source
adapter must prove identity/face normalization and compiler parity; it does not
replace foundation cases or block this plan's card-intake work.
The same research adds a token-art follow-up to the hosted service's art plan:
use creator/token associations to select compatible printing art at build time,
without giving presentation metadata authority over compiled token behavior.

## Integration boundary

Work in `codex/consolidation-20260922`, based on `bf9024f5b`, outside the main
worktree. This branch includes `codex/fourth-reviewer`, the optional driver
scheduling defaults, and the browser's rejected-decision recovery. The puzzle
runtime changes already have equivalents on main. Avoid merging the older
bot-learning history a second time.

The owner confirmed the final Ralph fixes on September 22. Merge `72c95b543`
integrates `ralph:vizier-main` at `1e3ff3436` without conflicts, after the other
branches and the first cleanup slice. Ralph rebased onto the current main;
retain this history rather than merging the earlier bot branch too.
The merge includes token bindings/characteristics, recipient-state handling,
ordered selections, bot-learning measurements and roster diagnostics.
Recheck recipient export/checkpoint compatibility, profiling and generated
browser artifacts against this combined source before release.
The follow-up remote check confirms Ralph's HEAD still names `1e3ff3436`,
which is an ancestor of this branch. No additional Ralph merge is needed.

Merge `9016b6421` retains `codex/consolidation-composition-20260922` through
`c0488e21a`. The only conflict was the generated middle-tier census fingerprint;
regeneration from the combined compiler preserved its card inventory. The
combined strict architecture check and formatting pass. Rebuild the canonical
test inventory and publication artifacts, then complete workflow and integration
validation before merging to main. This merge does not complete C1.

The combined inventory rebuild accepts 2,785 Rust tests: 67 additions and no
removals. Workspace all-target Clippy passes. The publication owner refreshes
the set catalogs, protocol/client transcripts and WASM without tracked artifact
changes. The first workflow run exposes two cache-pruning fixture errors: the
copied scripts omitted `card_agent_paths.py`, so inherited Python paths made
their dry runs inspect this checkout's active Cargo cache. `7115bd24d` copies
the path/process helpers and asserts the fixture root. All 21 focused cache
tests pass alongside an active build. Rerun the complete workflow lane after
this correction; the earlier run supplies no passing receipt.

Merges `c0974a2c9` and `0a29bf715` add the complete targeted Rampage renderer
contract and the MTGJSON/token-art assessment. The integration run at
`08a1cf693` passed workspace Clippy, Rust tests, required analysis, adapter
builds and client transcripts, then failed during conformance preparation.
Concurrent preparation reused and replaced the same worktree-local corpus;
the conformance cases never started. The overlapping workflow run also failed
its input-stability check and retained the earlier cache-fixture failures.
Neither run provides a passing combined-source receipt.

Give each `run-conformance.sh` invocation an owned temporary corpus for its
full prepare-and-consume lifetime. The two tests that prepare real
coverage now use private output roots too. Focused regressions cover
overlapping consumers with different pending-case selections, cleanup and
failure status. The publication owner's stable derived output remains
unchanged. Rebuild the test inventory after the renderer merge and rerun the
workflow and integration gates before merging to main.

The isolated framework run then exposed a stale negative-test mutation:
`test_verified_card_requires_foundation_evidence` assumed an old order for
Lightning Bolt's foundation links and removed nothing. Select the card's
actual field, assert verified status and nonempty evidence, and require the
mutation to change the fixture before checking rejection. All 84 framework
assertions pass after this correction. The command still fails its two-second
per-test timing check on two tests (2.160s and 2.041s) on the loaded host;
portability execution did not follow. Keep that outcome separate from the
33 focused script tests and 14 runner/lane tests, whose commands pass.

Both timing failures were host load on growing work, not logic. Each
negative corpus test reloads all 1,877 cases; at load 5 on the same Mac the
slowest self-test takes 0.9 to 1.2 s, and the slowest ones start fake adapter
processes. Caching each corpus TOML parse by exact text cuts a warm load from
0.73-0.81 s to 0.57-0.59 s median CPU. CI and `VIZIER_REFERENCE_BUDGETS=1`
keep the two-second ceiling; local framework runs fail a test only above six
seconds and report slower ones. The local framework command then passes 88
self-tests (the 84 above plus four for the cache and ceiling) and all seven
portability cases in both transports. The exact-case selection test in
`test_increment_scope.py` timed out at 15 s because each call parses the whole
corpus in a fresh process: 5.4 to 6.7 s CPU at load 6 to 9, for 1,877 cases
against 1,134 when that watchdog was set. Its hang watchdog is now 45 s, and
the module's 11 tests pass. Neither command is a combined-source integration
receipt.

The post-renderer inventory rebuild accepts 2,791 Rust tests: six additions
and no removals. This refresh records selection, not another complete test
execution or a passing integration receipt.

## Findings and first consolidation slice

Implemented before the Ralph merge: query/proposal ownership in `09d01421c`,
spell-choice resumption in `cdb423003`, landwalk construction in `ee4698e90`,
and workflow-policy receipt binding in `e33285d89`.

1. **Foundation authors had to repeat query/proposal tags in four places.**
   `vizier-rules::model` declared the vocabulary while the ruleset hasher,
   content hasher and artifact codec repeated the numeric assignments. Use
   the existing `tagged_kinds!` owner for all 53 query and 11 proposal kinds.
   Preserve declaration order as well as wire tags: derived ordering is part
   of the existing behavior. Add literal tag/order/round-trip regression checks.

2. **Five spell families repeated the same object-choice resumption.**
   Draw/return-to-library, fractional resource sequences, each-player
   discard/damage, each-player permanent placement and resource equalization
   each checked authority, decision identity, candidates and the resume fence
   before executing the original command. Move that protocol into
   `game/in_flight_object_group.rs`; retain each family's choice calculation.
   Clone the original command rather than the stored outcome and its history.
   Test rejection without mutation and duplicate-answer idempotency through
   the production Pox continuation. This is a bounded part of E5, not a new
   universal continuation framework.

3. **Snow landwalk duplicated the ordinary captured-landwalk constructor.**
   Pass the existing typed effect-kind ID to one constructor. Preserve both
   registered operations, their captures, timestamps and duration. Remove the
   duplicate `effect_creation_ice.rs` implementation.

4. **Feature admission policy was absent from workflow receipt inputs.**
   Include `policy/proven-features.json` in `policy/python-test-lanes.json`
   and test receipt invalidation after a policy edit. A passing receipt from
   an older admission policy must not authorize the new policy.

These edits change ownership and remove repeated work. They introduce no new
card behavior or persisted representation. Validate existing hashes and
artifact round trips; do not bump versions to hide a representation regression.
Measure performance before claiming a speedup from the smaller resume clone.

### Implementation progress

- C0: `3b3b4baf4` assigns schema 27 to ordered announcement selections and
  registers that semantic boundary. Layout codec 1 remains unchanged. Old
  schema messages reject, and exporters/importers require a rebuild and fresh
  export. Tests cover ordered live/retained references, repetition, missing
  bindings, reconstruction bounds and recipient visibility. Workspace clippy
  and the canonical test-inventory rebuild pass. The full integration attempt
  stopped at an all-feature profiling Clippy error. `d890df711` fixes that
  type without changing profiling data; all-target, all-feature MTG Clippy
  passes. Full workflow and final integration validation remain open.
- C1: `37a00e369` on `codex/consolidation-composition-20260922` moves ordered
  library returns into the shared instruction evaluator and removes the
  duplicate spell and activated-ability handlers. It shares group-answer
  authentication with coordinated land selection and retains the original
  command receipt across choices and work slices. State codec 52 and hash
  profile 33 require pinned older engines for existing games. This isolated
  slice passes the runtime/wire suites and composition regressions.
  `485aba50d` adds admission checks for library choices with unsupported
  staging, including modal programs and payment preparation/alternatives.
  `e6e62fae2` separates random-card life-payment requests from ordinary discard
  requests, fixing mixed instruction sequences and computed procedure modes.
  This follow-up advances state codec/hash profile to 53/34; retain older
  games on their pinned engines.
  `cfce1746a` widens the staging gate to shared evaluator choices, using
  scoped operand facts from the IR owner. Known noninteractive random-hand
  payment branches retain their existing owner.
  `73d63b457` separates resource-sequence modes by continuation owner. Legacy
  modes require isolated whole-spell execution; coordinated land selection
  composes through the instruction evaluator in spells and activated abilities.
  `31cf67007` checks 17 legacy action kinds against
  their whole-effect invocation owners. Scoped boolean operands distinguish
  composable face-down exile from standalone attached-object movement.
  `c0488e21a` routes damage-linked life gain through the shared instruction
  evaluator and removes its whole-spell planner. Spell and activated-ability
  consumers compose with surrounding effects and repeated damage results.
  Broader composition admission remains open; do not merge or publish this
  slice as completion of C1.
- C2: `1034118ea` replaces permissive operation searches with exact decoders
  for both snow families. Amounts and regeneration flags render from operands;
  unsupported recipient, condition, selector and register wiring rejects.
  The content/compiler suites pass, including both-branch mutation tests and
  current-card source-blind rendering. Class generation now uses P1's compiled
  coverage and rendering gate; harvest admission remains open.
  The Rampage prerequisite replaces partial renderer checks with a shared
  content-owned grant/trigger decoder. It checks duration, effect wiring,
  continuous contributions and ability metadata. Class coverage now consumes
  that decoder and reports the amount for the bounded numeric Rampage class.
- C3: `af8893891` on the composition branch gives random-hand, linked-exile
  and resource-sequence modes shared typed contracts. Compiler lowering,
  semantic hashing, rendering and runtime decoding use those owners. Source
  counts retain their `u16` domain; evaluated operands retain valid `i64`
  values. Existing tags and published cardpack bytes match. The same slice
  fixes coordinated land-selection text accepting a different resource mode.
  Fixed consultation, aura-return and marked-land operands remain open.
- P1: class planning and generation now compile candidate sources through
  `cardpack class-coverage`. The report separates the bounded compiled
  creature shape from source-blind rendering. Generation rejects a batch
  before writing cases if either check fails. `e2398d1e8`, `710e6845f` and
  `e3aaee595` add owned foundation execution against committed source, using
  the existing corpus preparation and compliance runner. Class admission now
  requires current execution of its linked proofs. This adds no registry
  feature scope or template class; harvest admission and template interaction
  coverage remain open.
- P3: `31f7fc6c9` adds subject-role and numeric applicability contracts to
  the existing keyword templates. Flying defenders use a positive blocking
  foundation with Wall of Air as a real witness. Attacker templates reject
  defender; the reach template rejects masking flying and power above 19.
  The compiler reports constant stats so admission can check the bound against
  compiled behavior. This fixes the reproduced Wall of Air false positive;
  `fb0351f23` adds bounded Rampage subjects and typed stat expectations.
  Current-base admission passes for 70 published cards and two pending subjects;
  Hunding and Marhault pass their generated cases. Scheduler integration and
  normal per-card promotion still remain before the new-card pilot is complete.
- P4: `55d3223e2` ranks distinct pending consumers and includes paired-only
  dependencies. The corrected snapshot appears below. This report does not
  establish template applicability or executable proof.

C1 and C3-C7 remain active requirements. The changes above do not complete the
foundation-to-cohort pilot or authorize wider admission.

## Execution order

Keep each slice in a separate commit with its own evidence. Source findings
below establish hardcoding or missing contracts; they do not establish that a
published card fails. Start suspected defects with a regression reproduction.

| Slice | Result | Prerequisite |
|---|---|---|
| C0 | Validate the merged engine, recipient boundary and test inventory | Ralph merge, complete |
| C1 | Fail closed on unsupported compositions; execute the first shared continuation sequence | C0 |
| C2 | Render exact typed operands and reject unsupported shapes | C0; required before broader templates |
| C3 | Replace fixed card operands and raw mode switches with reusable contracts | Characterize consumers; version representation changes |
| C4 | Give compiler routing and repeated structural walks one owner | C1/C3 contracts settled for the selected family |
| C5 | Remove measured repeated lookup/derivation work | C0; independent of the larger refactors |
| C6 | Resolve combat-analysis admission and token coverage | C0; coordinate with the existing bot plan |
| C7 | Prove a foundation, generate a multi-card cohort and admit it without engine edits | C1/C2 plus only the operand work that cohort needs |

Start P1's proof inventory and P4's pending-card ranking during C1. Do not make
the first template pilot wait for unrelated C3-C6 work. Defer broad scheduling
or representation frameworks until a second consumer establishes the need.

## Foundation-first follow-up

`codex/fourth-reviewer` supplies the initial shared registry, admission check,
keyword-template lookup and foundation ranking. Continue those owners rather
than building another capability database.

### P1. Separate feature proof, card coverage and template eligibility

`card_agent_proven_features.ready()` checks registered printed features. It
returns true for unregistered behavior. `proven()` checks a nonempty list of
case IDs; it does not establish that those cases passed on the admitted base.
Keep that limited contract explicit until admission has stronger evidence.

Reconcile existing foundation cases before assigning new engine work. The tree
already has landwalk, trample, first-strike, protection, regeneration and
cumulative-upkeep cases, while the registry lists those features without proof.
Review and execute the relevant cases, then register the scope they establish.
An empty registry entry alone does not establish a missing engine feature.

The September 22 reconciliation executed 22 existing foundation cases through
the foundation proof owner on Ralph at `d7b990a42` (the integration head merged
with the scheduler fixes): all passed, none were missing. The registry now cites
them for typed landwalk, trample, first strike, regeneration, fear, banding and
an unconditional enters-tapped replacement. Each proven entry is scoped to what
its cases exercise, and a separate unproven entry names each printed variant
they do not: legendary, nonbasic and snow landwalk; bands with other; trample
over planeswalkers; and conditional or compound enters-tapped forms, including
the plural form that taps other permanents. A card naming any unproven entry
still waits, so the split fails closed for every variant it names. Protection
and cumulative upkeep stay unproven although their color and life-payment cases
pass: the catalog prints 91 other protection phrases and about twenty other
upkeep payments, which text patterns cannot enumerate without failing open.
Across the Oracle catalog, 2,438 cards no longer wait on a registered feature,
and none of them prints an uncovered variant. The six audited sets have no
remaining pending single-feature consumer. Registry proof still grants no
admission; it affects packet scheduling and the foundation ranking.

For a cheap consumer, require a complete supported behavior shape, linked
foundation evidence on the current engine, and complete rules-text rendering.
Use typed compiler/runtime vocabulary for the coverage check. Keep printed
keyword/text matching for discovery; do not grow regexes into a second rules
interpreter. Record unknown or partly covered behavior as requiring review.
Retain the normal per-card evidence and publication gates.

Before widening bulk admission, test missing proof IDs, stale proof evidence,
unrenderable compiled programs, unknown abilities and cards combining a proven
keyword with an uncovered effect. A failed proof or rendering check must keep
the card outside the cheap lane.

The first P1 implementation adds `cardpack class-coverage SOURCE` and calls it
from `card_class_cases.pending()` and `write()`. The compiler checks normalized
catalog definitions: a single normal creature face, constant stats with positive
toughness, supported card types/supertypes and mana-cost forms, no extra ability
programs, and no casting/deck restrictions. It reports intrinsic keyword IDs
through their registered external names. Python retains printed-text discovery
and checks agreement with that report before selecting a template. It invokes
Cargo for the supplied source batch and does not import a saved audit as proof.

The supported source has 67 prospective class cards; all 67 pass this shape and
rendering check. A synthetic batch rejects zero toughness, variable mana cost,
an extra draw activation and an unknown clause. Existing generated cases remain
unchanged. The typed report does not certify keyword interactions or foundation
execution.

`card_agent_foundation_proof` now owns execution for class admission. It binds
the committed source through `release_binding.source`, builds the fast adapter
through Cargo, and invokes the normal runner with its foundation suite's
checkpoint/replay policy. Corpus preparation uses the existing generator in a
private temporary directory. Selected case pairs must match tracked source;
ignored expectations cannot supply proof. The owner reads results from its own
child execution and provides no saved-report import. Missing cases, failed
expectations, unsupported/fault results, changed source or changed adapter bytes
deny admission. Source comparison includes file contents behind hidden Git index
flags. Class admission reloads the registry and checks the source across both
compilation and proof. Multi-set commands admit their inputs before writing the
first generated file, against one unchanged base.

On `e3aaee595`, the five registered keyword references, the generic-creature
reference and the legend-rule reference pass: seven foundations, no missing or
failed cases. The integrated class admission check accepts the 67 existing
supported candidates after six distinct required foundations pass. No support
record changes or new card verifications follow from this experiment. One warm
run took 24.55 seconds for the seven-proof operation and another took 32.93
seconds for the 67-card admission operation; these observations include source
binding and corpus preparation and do not establish a performance improvement.

P2 now uses this proof decision for class exclusion and removes packet-history
feature release. Finish the class-generator handoff and reconcile the remaining
registry features before widening cohorts.

### P2. Make proof completion release the same dependency everywhere

At the review baseline, `card_agent_optimistic_capability.FAMILIES` overlapped
the registry for banding, cumulative upkeep and rampage. `card_families()` kept
those families after the registry marked them proven; `select()` derived
unlocked families from settled packet history. Distinguish a stable scheduling
family from an unproven dependency and use one current proof decision for
admission.

The follow-up trace found two additional gaps. `jobs()` removed a parsed card
from model packets after source-only `class_cases.coverage()` without compiled
coverage or fresh foundation admission. Cards with no blockers or recognized
families entered harvest without a whole-behavior coverage contract.
Retain those cards for implementation/review until
current typed coverage, rendering and proof justify the cheaper route.

`catalog_pool()` reads the accepted base through `git archive`, while the
scheduler imports policy and helpers from its running checkout. Execute proof
against the exact accepted source and its policy, not whichever branch happens
to be checked out. Keep archive/catalog caching separate from an operation's
fresh proof decision; `_POOLS` must not retain passing execution across intake
operations. Perform expensive preparation before coordinator transactions,
then retain the existing base, ownership and capacity fences during admission.
Packet settlement remains scheduling history, not executable feature proof.

The accepted-base boundary now exists in `card_class_admission.at_commit`.
Commit `8c3f1cd6b` introduces this boundary and the internal
`card-class-admission-v1` request contract.
It runs the existing class admission owner through a bounded child request in
a private clone of the exact commit. The child imports that base's scripts and
policy and requires each input row to match its accepted set candidate. It
reuses `card_set.set_context` for source paths, including 2ED. Unknown source
rows, old or missing boundaries, wrong bases and malformed decisions reject.
The parent checks the source closure before and after execution, including
hidden index edits, and binds the response to the entire request. It accepts
no saved proof file and retains no passing-result cache.

A regression showed that reusing a Git-clean coordinator checkout permits
ignored Python modules to shadow accepted imports. The boundary therefore
uses a fresh tracked tree, even when the coordinator's HEAD matches the base;
Python runs in isolated mode without writing bytecode. Cargo reuses the
coordinator's target directory, while the foundation owner still checks its
built adapter around execution. This does not switch a user branch or register
a Git worktree. Tests also preserve a newer dirty coordinator while executing
the older accepted reader and policy.

The scheduler now separates `catalog_sources()` from job planning and caches
the immutable archive inputs, including the accepted feature policy. Each plan
and unapplied manifest runs `card_agent_capability_preparation` before taking
coordinator transactions. It batches pending parsed candidate rows across sets
through `at_commit`; repeated Oracle IDs use separate requests so one printing
cannot supply another printing's source. The scheduler excludes only positive
whole-card decisions from model packets. It keeps uncovered parsed cards in
implementation/review and uses stable families to avoid duplicate in-flight
work. Settled packet history no longer unlocks a feature.

The scheduler rechecks the prepared source identity, exclusions, base and
capacity under its existing locks, including after committing the legacy fence
and reacquiring both locks. Changed inputs reject the operation without running
proof under a transaction. Snapshot checks cover same-size/mtime replacement;
preparation verifies bytes and transaction-time checks include file identity
and change time. Completed admissions and staging-only completion recovery
retain their exact receipts without executing new proof.

`inputs.class_candidates` reports eligible consumers. Preparation now creates
template packets for them alongside model-authored packets for uncovered cards.
Plan remains read-only; apply reserves both kinds through the existing legacy
fence and staging transaction. Retain legacy evidence-packet identities and
receipts. Feature-level dependency release for consumers outside the whole-card
classes remains open.

The generation preparation slice adds `generate_at_commit` to the accepted-base
owner. It reruns admission in a fresh tracked checkout, then renders the linked
templates into a bounded inventory of case IDs, foundation IDs and paired file
contents. The receiving process checks request binding, admitted-card membership,
path ownership and headers. The operation writes no cases and reserves no cards.
The existing boolean admission contract remains unchanged.

The optional `template_generation` extension keeps the `parsed-consumer`
contract and Route A card-local authority. It declares each card's case IDs,
foundation links and paired-file SHA-256 values. The planner packs at most four
cards while retaining the existing evidence and exact-path bounds. Template
packets claim no engine semantics or serialized boundaries and grant no open
roots. Draft bindings include the manifest; old assignments omit it and keep
their previous bytes. Require each pending support shard to change through
promotion. Existing generated cases may retain their bytes; the content checks
still require the complete manifest's files and hashes.

The editor reruns accepted-base admission before writing into its clean private
worktree. It rejects changed generation, symlinks and hand-authored cases before
case writes, then selects per-card foundation links through the existing owner.
It starts no model and still runs the ordinary check, gates, audit and candidate
packaging sequence. Dispatch retains worker and fleet fences without consulting
model quota for this native step. Promotion, packet-union and epoch/cohort
preparation carry the complete per-card case list; content checks reject edits
to the admitted templates.

Packet review of a template packet is native as well. Dispatch runs it as its
own workload class, outside reviewer slots, the reviewer's placement and its
credential hold, with a fleet worker slot and no large-model slot; the remote
reviewer never takes one. `card_agent_class_review` reads the candidate from
Git objects. It must be one commit directly on the assignment base, change only
granted paths and every required support shard, delete nothing, carry every
assigned output at its descriptor SHA-256, and hold each support record equal
to the base record promoted with the job's per-card case list. The editor's
retained state must declare that exact candidate generated without a model. The
review accepts the candidate unchanged; its `packet-reviewed` receipt names a
`native-template-review` execution bound to the executor commit and the review,
assignment and promotion helper digests. It does not rerun accepted-base
admission, which the editor already ran on the same base against the reserved
descriptor, and it does not judge the derived playtest evidence file, which
integration normalization regenerates. A rejection is an ordinary
`packet-review-failed` under the existing retry budget and never falls back to
a model review. The handoff accepts native evidence only on a template packet
and only by repeating the review, and it checks the assigned output bytes of
every template packet, including those a model reviewed earlier. A template
packet that an earlier model review pinned to a newer base fails native review
and needs an operator.

The final focused rerun passes 53 Python tests across class assignments,
native execution/dispatch and existing capability preparation/intake. Separate
checks cover the admission boundary and legacy contract parsing. These tests
mock foundation execution and normal-exit commands where needed; they do not
prove real card execution or
publication. Run the real P2/C7 pilot on the combined source before closing the
lifecycle. Defer compatibility and combined integration validation until the
planned changes are together, per the owner's September 22 direction.

The real private-clone run on `8c3f1cd6b` executes seven foundations and admits
Hunding Gjornersen, Marhault Elsdragon, Wolverine Pack, Glacial Wall, Bog Imp
and Vodalian Soldiers across LEG, ICE, DRK and FEM. It rejects Craw Giant and
Goblin Digging Team. The operation takes 257.6 seconds, including a 179-second
fast-profile workspace rebuild. Sharing Cargo's target directory reuses
dependencies, but a fresh source path still causes workspace recompilation.
Address that measured preparation cost before frequent intake use; retain
fresh proof execution and source isolation when improving build reuse.
Class coverage invokes Cargo's default dev profile, while the foundation owner
builds the fast profile. Measure shared-profile reuse before introducing another
artifact cache; retain the current compiler and adapter provenance checks.

The scheduler preparation probe reads the real ARN/ATQ/LEG/DRK/FEM/ICE
catalogs at `53f842c50`, excluding published support. It sends eleven parsed
pending LEG candidates through the accepted-base owner in one request. Four
foundations pass with checkpoint/replay checks; class admission accepts Hunding
and Marhault and keeps Craw Giant, Ragnar and Ramirez in review. Preparation
produces 63 review packets covering 182 cards, with no new harvest packets.
It takes 327.2 seconds, including 10.9 seconds to read the catalog and a
223-second fast-profile build. Concurrent test runs prevent using this timing
as a performance comparison. No coordinator, support or publication writes
follow from the probe.

The real plan/apply probe at `b97b04bad` completes against disposable staging
and legacy coordinators. Plan identifies Hunding and Marhault as class
candidates and selects four review packets covering ten cards without writing
reservations. Apply reruns the four foundations, admits those review packets
and reserves their ten cards. Repeated apply returns `already-admitted` in
0.02 seconds without new proof. Plan takes 270.0 seconds and apply 263.8
seconds, including separate fast-profile builds of 182 and 188 seconds.
The probe leaves live coordinators and support unchanged; class candidates
still have no generator handoff or promotion. An earlier probe rejected an
unknown card identity because its disposable fixture seeded candidate rows
instead of the full audited membership. The corrected fixture and a focused
regression preserve review of audited consumers without candidate sources.

The driver runs the campaign and dispatch in sequence on every tick, and the
campaign plans on each one, including at its in-flight bound, where template
packets still qualify. A denied candidate stays unstaged until a review packet
takes it, so each tick repeated the same proof: the preparation cost above,
ahead of every dispatch. The campaign now retains proof denials between its own
plan and apply operations, keyed by accepted base, policy digest and exact card
row, bounded in size and expiring after an hour, because a replaced adapter
denies rather than raising. A retained denial routes the card to the review
packet any uncovered card receives; it cannot admit one. Every operation still
executes proof for each admission, and direct plan and apply calls retain
nothing. No real-host timing accompanies this change: it removes repeated proof
for denials; it does not make a proof cheaper.

Stable families still group review packets, but only a family the base may
lack now holds other packets behind its in-flight pioneer: a hand-written
shared rule, or a registered feature that cites no foundation case. Grouping on
every registered name serialized each proven keyword; flying is the most
frequent family in the six audited sets. A registered reference is scheduling
evidence only and releases no card.

Test the lifecycle: blocked consumers before the foundation, one foundation
implementation, fresh proof on the accepted base, then admission of consumers
without another engine-edit packet. Preserve ownership and in-flight bounds.
Include two-feature consumers and mixed sets so one completed dependency does
not release a card that still needs another.

### P3. Extend templates with explicit applicability contracts

`card_class_cases` supports vanilla creatures, five plain keyword templates
and bounded intrinsic Rampage. Plain templates replace one generic subject
without changing assertions. Rampage derives the subject's two stat assertions
under the contract below. Neither contract covers arbitrary numeric abilities,
target restrictions, choices or durations.

Add the next class as a small extension to `Coverage` and `CLASSES`. Specify
the accepted whole-card shape and the required subject properties. For cases
that depend on a number or another typed operand, design bounded typed
parameters with deterministic assertions; do not introduce unrestricted text
substitution. Keep generated output as ordinary `.mtg`/`.check` cases so the
existing runner, evidence and promotion checks remain authoritative.

For example, `foundation.combat.trample_damages_defending_player` assigns five
damage from a 5/5 and asserts three damage to the player. Substituting a 3/3
without changing the scenario would be invalid. The existing swampwalk case
sets up a Swamp, so a forestwalk template needs a matching typed land parameter
or a separate foundation case. Preserve the original proofs while adding the
contracts needed for broader substitution.

Each class needs multiple real-card substitutions with different printed
stats/costs and a near-miss rejection. Include interaction cases for combined
features rather than assuming separate keyword proofs establish composition.
Keep a canonical real-card witness in each new foundation.

The September 22 real-card probe reproduced a false-positive substitution:
`set.2ED.wall-of-air.flying` used the flying foundation that attacks and then
attempts a ground block. The adapter returned category 1 with `illegal_attacker`,
satisfying its bare `illegal;` expectation before the blocking action ran.

`31f7fc6c9` fixes this by selecting templates through closed subject contracts:
attacker, blocker or rejected attacker, with explicit keyword exclusions and
an optional integer power bound. The feature registry now requires schema 2.
That slice introduced class-coverage report schema 2 with compiled constant
power/toughness; the numeric extension below requires schema 3. Admission
checks source agreement before using those bounds. Old internal reports and
policies reject. Engine and persisted game formats remain unchanged.

The original flying proof remains intact. Flying defenders select
`foundation.combat.flying_defender_blocks_flying`, a positive blocking case with
a real Wall of Air beside the generic subject. Admission requires the primary
flying witness, the selected interaction case and the defender proof. Defender
combined with haste or vigilance stays outside the class until an applicable
interaction template exists. Reach subjects must lack flying, which could mask
reach, and had power at most 19 while the reach fixture asserted that its
20-toughness attacker survives; on 2026-09-24 that assertion went (a template
asserts only what its keyword produces, see
[rules development](rules-development-process.md#61-cards-whose-cases-are-generated))
and the bound with it. These are fixture bounds, not engine limits.

Wall of Air and Wall of Swords, with different printed stats and costs, pass
generated blocking cases through the normal runner with final checkpoint and
replay checks. Removing flying from the generic subject fails with
`illegal_blocker`; increasing its power to 23 still passes because this case
does not require the attacker to survive. The 67 existing prospective class
cards pass integrated admission after seven current foundations execute on
`31f7fc6c9`. This revalidates existing supported cards; it verifies no new card
and does not complete the bounded numeric-ability template or C7 pilot.

#### Numeric Rampage contract

The Rampage extension implements the prerequisites for Hunding and Marhault:

1. The portable local-card vocabulary now accepts `static rampage <amount>`
   through the compiler's shared positive-amount constructor, including its
   source-only static grant and triggered ability. Local and Oracle inputs
   have equal ability specifications, resolution programs and contributions
   at amounts 1, 2, 3 and 16. Parser and protocol tests reject malformed or
   nonpositive inputs. Three executable foundations cover blockers beyond
   the first, no bonus for one blocker, and expiry at end of turn. Each uses
   Frost Giant as a real witness; the multiple-blocker case also has an
   unblocked control. The generic subject has three blockers while Frost
   Giant has two, so the case distinguishes each attacker's blocker count.
2. Compiled coverage uses the content-owned decoder for the complete
   grant/trigger/effect graph. The printed face contains one static grant;
   its triggered template belongs to the owner outside that printed list.
   Schema 3 adds nullable `rampage_amount`; admission requires an integer
   amount matching source discovery. Extra abilities, duplicate grants and
   combined keywords stay outside this class.
3. `card_class_numeric` parses the existing input and typed expectation forms.
   It changes only the subject's equality assertions for power and toughness.
   The closed `rampage_blockers` field permits one to three blockers and must
   match the fixture. Printed stats, positive toughness and Rampage amount
   must fit signed 64-bit integers; the bonus and resulting stats must not
   overflow. The current template uses three blockers and stops before combat
   damage, so it needs no fixed damage assignment for each card's power.

The registry retains schema 2 with this optional typed field. Older strict
readers reject the new field; deploy policy and reader changes together.
The numeric class requires all three Rampage foundations, plus the legend-rule
foundation for legendary subjects. Admission validates the template before
proof execution or file writes. The output remains ordinary `.mtg`/`.check`
cases, with no new assertion interpreter or per-card engine branch.

Require current-base execution of the linked foundations before generation,
then execute the generated cases through the normal runner with checkpoint
and replay checks. Keep Craw Giant outside this class until a combined
trample/Rampage contract has its own evidence. On `fb0351f23`, owned admission
executes ten foundations and accepts 70 already-published cards plus Hunding
and Marhault; it rejects Craw Giant. This includes the prior 67 plain-class
cards and three already-published numeric subjects: Frost Giant, Aerathi
Berserker and Wolverine Pack. The warm-build admission operation takes 31
seconds on this workstation; it grants no reusable proof receipt.

The existing writer generates Hunding and Marhault's cases after a separate
clean-base proof run. All four generated cases pass through the normal runner
with final checkpoint and replay checks. Their Rampage expectations are 7/6
and 6/8, respectively, while Frost Giant remains 6/6. The trial files remain
in a temporary corpus, outside the committed set cases. No support shard or
published artifact changes, and no newly verified card is claimed. P2 scheduler
integration and normal per-card promotion still remain before completing C7.

#### September 23 templates and re-promotion

The proven keywords without a template got one, each written for
substitution rather than reused: first strike (the subject blocks a 20/1
attacker and survives only by killing it first), trample (the blocker leaves
combat and the generated case derives the defending player's life from the
card's power), fear and the swamp, forest, island and mountain walks (a
green, or a colorless artifact, blocker with reach cannot block), and banding
(the subject bands with a creature without banding). The haste case now
asserts the declared attack instead of the tap, which vigilance prevents.
Subject contracts gained stat bounds and `compatible_keywords`, and
`card_class_cases.py mutations` checks that each template fails without its
keyword. On Ralph every template passes and every mutant fails, and the
dry run over every set but 2ED at `f3ae0f17b` covers 218 set entries (152
cards) where the base covered 5 (the four haste and vigilance cards the
operator had excluded). Written in a disposable worktree at `17fd47949`, all
516 of their generated cases pass. Protection
stays without a template: the class compiler reports it as an ability, not
an intrinsic keyword with a typed quality.

A keyword family foundation now adds its template (see
[card pipeline](card-pipeline.md)), and the driver's `class_admission:
"on-change"` re-promotes: the campaign digests the registry, template cases,
class generator and class compiler at the accepted base, proves every
candidate once per digest, retains the decisions, and admits no-model
template packets for covered cards. Execution proves each card again at its
packet's base, and the integrator's gate and publication promote it. A
single bulk promotion packet, as the manual `class-promote.sh` run does, would
need a new job kind with its own execution, review and handoff; the template
packets already have all three, at the cost of the campaign's cohort bounds.
Since 2026-09-24 a template packet holds up to 16 cards and fills across sets instead of holding one set's newly admitted cards
(51 open packets held 104 cards that day, 22 of them one card each; see
[rules development](rules-development-process.md#61-cards-whose-cases-are-generated)).

#### Shape templates

Keyword templates verify a creature whose whole text is templated keywords,
and the Rampage class one numeric keyword. A September 23 survey of the
2,190 unverified cards that already compile found that most of the rest have
one short non-keyword sentence, repeated across hundreds of cards with only
the numbers, the cost and a target word changing. A *shape template* verifies
such a card the same way: a generated case, no model.

**Declaring.** A shape is code in `scripts/card_class_shapes.py`: a name, a
pattern over the card's normalized text (reminder text dropped, the card's
name and "this creature" read as the subject, everything else literal), the
typed parameters the pattern binds (a mana cost of `{N}` and single-color
symbols only; signed and unsigned integers; a fixed target word), the local
case-language ability its generic subject prints, and the derivation that
turns a matched card into a generated case. Its registry entry in
`policy/proven-features.json` carries `"shape": NAME` where a keyword entry
carries `keywords`, and otherwise the same vocabulary: `proof`,
`substitutable`, template rows with `case`, `subject`, `subject_contract`
and `compatible_keywords`. Subject contracts gain the role `source`, the
ability's source on the battlefield; a row may name the part its mutant
removes (`"mutation": "once_each_turn"`) when the template proves a
restriction rather than the effect. Shape names are classified as
template-expressible families (`card_agent_foundation_template`), so a
foundation packet that registers one owes its template like a keyword
family.

**Matching.** `shape_class` joins `CLASSES`: a single-faced creature with
whole-number stats and text that one shape's pattern matches whole. The
source's keyword list is the second reading, as it is for keyword cards: it
may name only the keyword actions the shape's text uses (Scryfall lists
`Regenerate`, and `Heal` for its reminder text), never a keyword ability
the pattern did not see. The parameters must fit the derivation (a cost the
mana pool can state, a toughness that stays positive after a `+N/-N` pump,
signed 64-bit stats) and the subject contract. The compiled card is the
third reading: the class compiler decodes the card's one compiled ability
through the content-owned decoders the rules-text renderer also uses
(`decode_activated_pump`, `decode_activated_regenerate`) and reports the
typed parameters (cost symbols, power and toughness change, once-each-turn
tracking); admission requires the compiled parameters to equal the
text-derived ones. Report schema 4 added the nullable `activated_pump` and
`activated_regenerate` fields beside `rampage_amount`; schema 5 (below) adds
the land and spell shapes. Older readers reject each.

**Proving.** A shape template is a foundation case written for substitution:
its generic subject prints the shape's local ability with nonzero
parameters, is placed once, and pays from a stated mana pool (`mana A =
{...}`) rather than from lands, so the pool is the one thing the state
derivation rewrites. `card_class_numeric.pump_case` reads the generic
subject's printed stats, its `+dP/+dT` and its cost from the template,
checks the pool equals that cost paid as many times as the actions activate,
and rewrites the pool to the real card's cost and each subject stat
assertion to the real card's printed number, with or without the real
card's change as the generic assertion was with or without its own. Nonzero
generic changes keep that mapping unambiguous. An `illegal;` template (the
second activation of a once-each-turn ability) has no assertions to rewrite.
`card_class_cases.py mutations SHAPE` removes the ability, or the named
option, from the generic subject and requires the case to fail; `--card`
runs a card's generated cases, which must pass.

**Card kinds (September 24).** A shape names the card kinds it covers
(`card_class_shapes.kind_of`): a creature or artifact creature with
whole-number stats, a land or artifact land, or an instant or sorcery alone.
The class compiler's report (schema 5) makes `power` and `toughness` nullable,
null for a land or a spell, and adds `activated_tap_mana`,
`spell_pump_target`, `spell_damage_any_target` and `enters_tapped`; the
type contract admits those kinds, and a land's intrinsic basic-type mana
abilities, when the compiler prints them, are set aside one against each
type before its shape is read. The characteristics case asserts a spell in
its owner's hand and pins no stats on a land or a spell. Four shapes use
this, each with a foundation template written for substitution and a
derivation in `card_class_numeric`:

- `activated-tap-mana`, `{T}: Add {M}` on a creature or a land: the
  template's consumer costs one mana of the generic subject's color from an
  empty pool, and the derivation rewrites that one cost to the real card's
  color, so only the card's tap can pay it.
- `spell-pump-target`, `Target creature gets ±N/±N until end of turn`: cast
  from hand at a 20/20, whose stats the check asserts as 20 plus the change;
  a toughness change below -19 stays out (Overkill).
- `spell-damage-any-target`, `~ deals N damage to any target`: cast from
  hand at player B, whose life the check asserts as 20 minus N; N of 20 or
  more stays out.
- `land-enters-tapped`, `This land enters tapped` as the whole text of a
  typed dual (its mana is CR 305.6's): played from hand and asserted tapped;
  the derivation changes nothing.

The mutation check now removes a `spell`, `static` or `mana` entry as it
removed an `activated` one. Left out, with the reason: the 40 `enters tapped`
plus `{T}: Add {M} or {M}` lands and 31 other choice-mana cards fail
rendering (`mana.add_choice_sequence`), so they do not compile; equipment
(`Equip`), `{N}, {T}: Add {M}{M}` and `Creatures you control get +N/+N` are
unsupported by the compiler; the ten Kaldheim snow duals are snow permanents,
which every class excludes; a Phyrexian or hybrid cost has no pool to state.

**Composition.** The first version requires the shape to be the whole text:
a creature printing "Flying" and "{R}: this creature gets +1/+0 until end
of turn" is outside every class. The compiled report already separates
`keywords` from `activated_pump`, so composition needs no compiler change,
only a matcher that pairs each keyword template with the shape template and
a contract that says the pairing was checked. That contract is the reason to
wait: every keyword template's `compatible_keywords` lists what its author
checked it against, and none has been checked against a card that also has
an activated ability, nor a shape template against a keyword. An unactivated
pump is inert in a combat case and a keyword is inert in a pump case, so the
check is expected to pass, but the class is built on stating such checks
rather than assuming them; `compatible_shapes` on keyword rows and
`compatible_keywords` on shape rows is the next step once the shapes exist.

**Order.** Shapes, with their whole-card counts among the 2,190 compiling
unverified cards (text normalized: name and "this creature" to `~`, numbers
to N, colored mana to `{M}`):

1. Activated pump `{cost}: ~ gets ±N/±N until end of turn`, with `Activate
   only once each turn`: about 90 creatures (37 with a colored cost, 34
   `{N}{M}`, 14 `+N/-N`, 8 once each turn).
2. Activated regenerate `{cost}: Regenerate ~`: 31.
3. Simple targeted activations: `{cost}, {T}: Tap target creature` 17;
   `{T}: Prevent the next N damage that would be dealt to any target this
   turn` 11; `{T}: ~ deals N damage to any target` 8; `{cost}: You gain N
   life` and its relatives, few among compiling cards but asked for.
4. `~ enters tapped` (about 32 alone) and mana abilities: `{T}: Add {M}`
   19 creatures, `{T}: Add one mana of any color` 8, tap lands with `enters
   tapped` and `{T}: Add {M} or {M}`.
5. Attack and block pump triggers: `Whenever ~ attacks, it gets +N/+N until
   end of turn` 17 and the `blocks or becomes blocked` variants.
6. Restriction statics: `~ can't block` 20, `~ attacks each combat if able`
   14, `~ can't attack unless defending player controls a LAND` 7.
7. Instants, sorceries and auras last: `Target creature gets ±N/±N until
   end of turn` 31, `+N/+N and gains trample|first strike` 23, `~ deals N
   damage to any target|target creature|target attacking or blocking
   creature` about 40, `Enchant creature / Enchanted creature gets ±N/±N`
   16. The subject model allows these: a case may place a real card in a
   hand and cast it (`card "Name" as $spell { zone = hand; }`, `A cast
   $spell targeting ...`), so a `spell` subject role is a contract change,
   not an engine one. The characteristics case that every generated card
   gets today asserts a battlefield permanent's stats and needs a hand or
   stack form for a spell subject.

Every shape keeps the keyword templates' rules: the generated case asserts
the effect on the real card (the pumped stats, the tapped target, the life
total, the prevented damage), the mutant fails, and a card whose text has
anything beyond the shape does not match.

#### Triggered shapes before their foundations

Five registered families are triggered abilities with a fixed effect and no
proof yet: enters-gain-life, enters-draw, dies-draw, enters-pump-target and
enters-damage. On 2026-09-24 each became a shape in
`scripts/card_class_triggers.py`, which plugs into `card_class_shapes.SHAPES`
through `extend`, so that when a family's foundation lands the `on-change`
class sweep promotes its whole-card creatures with no model turn instead of
sending about a hundred of them through harvest packets. The shape's registry
entry is the family's own: it keeps the text patterns that mark the waiting
cards and names the shape, with `proof: []`. Nothing generates a case before
proof: `shape_class` selects templates from `shape_templates`, which lists
proven entries only, the mutation run reads the same list, and the class
compiler's report is required to carry a shape's field only once its family is
proven. The families were reclassified from untemplated to shape families (in
code then, in each registry entry's `"template"` since the classification moved
there later that day), so the planner's foundation packet claims
`template:NAME`; its `check` then runs
the template as written, its mutant and each exemplar's generated case, and
first requires the class compiler to report the shape of every exemplar
(`compiled_shapes`): a shape foundation owes the compiled decoder and report
field as well as the case-language spelling of its generic subject's trigger
(`trigger source_enters effect gain_life source_controller N` and the four
others named in the module), none of which `vizier-compliance` parses yet.

A template row may carry a `variant`, the binding of a shape's word it serves:
enters-damage has one row per recipient (`any_target`, `target_creature`,
`each_opponent`, `you`) and a card whose recipient has no row stays outside the
class. The generated case casts the real card from a pool rewritten to its
printed cost and moves the one assertion the amount decides: A's life for
gain-life, the chosen target's stats for pump-target, the recipient's life or
the victim's damage for enters-damage; the draw shapes keep their check.

Measured on Ralph's pending set of 2026-09-24 (1,556 pending Oracle
identities, 441 in these families), the shapes match 63 creatures and nothing
else: enters-gain-life 27 of 144, enters-draw 14 of 141, enters-damage 9 of
102 (4 target creature, 4 any target, 1 each opponent), dies-draw 5 of 32,
enters-pump-target 8 of 24. Every whole-card match is a creature printing
"this creature"; no land, artifact or Aura prints these sentences alone, so
the subject is a creature. Three whole-sentence draw creatures have hybrid
costs the stated pool cannot pay (Wistful Selkie, Pond Prophet, Gallant
Citizen) and two damage creatures hit "target player or planeswalker", a
recipient the shape does not bind. The commonest leftovers are a keyword
beside the trigger (Flying on 20-odd, then Defender, Flash, Trample,
Vigilance: composition with keyword templates would take these), the 30 gain
lands and 10 damage lands with `enters tapped` and a mana ability, "for each"
and "equal to" amounts, "draw a card, then discard a card", Auras and other
second sentences.

### P4. Rank work by runnable consumers

The review snapshot's `rank` command reported 122 parsed card/set entries waiting on
exactly one registered feature: cumulative upkeep 28, regeneration 20,
enters-tapped 13, landwalk 13, first strike 12, trample 12, protection 9,
banding 7, rampage 6 and poison counters 2. These counts include audited
entries regardless of existing verification and can repeat an Oracle across
sets. They estimate dependencies, not new cards ready for publication.

Joining this snapshot to the support records gives 118 verified entries and
four pending cards, all in LEG: Hunding Gjornersen and Marhault Elsdragon
(rampage), Ragnar (regeneration), and Ramirez DePietro (first strike). The 122
entries have distinct Oracle IDs in this snapshot. Reconcile proof coverage
for the existing cards, and use pending-card counts to choose new work. These
four cards need different applicability checks. Hunding and Marhault have
only Rampage 1 beyond their legendary supertype; Ramirez has only first
strike. Ragnar has a targeted regeneration activation. The existing class
owner already cites the legendary-rule foundation for legendary subjects.

Before choosing the first bulk cohort, report distinct pending Oracle IDs,
template-covered consumers, renderer gaps and multi-feature dependencies.
Include features that occur only in paired dependencies; the review snapshot's
ranking started from single-feature consumers and omitted those rows.
Prefer a cohort with an implemented foundation and a small template contract
to prove the whole release path before expanding the feature vocabulary.

The September 22 ranking correction joins support status before counting,
deduplicates Oracle IDs across sets and includes paired-only features. It
reports four single-feature pending consumers: two rampage, one first strike
and one regeneration. It also reports Craw Giant, which needs both rampage
and trample. The JSON fields `pending_single_feature`, `pending_multi_feature`,
`oracle_ids` and `paired_oracle_ids` replace the earlier release estimate.
Tests cover reprints, verification in another set, paired-only dependencies,
missing support and mismatched support identity. Template coverage, renderer
gaps and fresh proof remain separate work before choosing a cohort.

Hunding and Marhault remain the pilot candidates: both have Rampage 1,
with printed stats 5/4 and 4/6. P3 now supplies the bounded foundation/template
contract and Frost Giant witness. Finish scheduler integration and normal
promotion using that evidence. Craw Giant supplies the two-feature negative:
proving rampage alone must not admit its trample/rampage behavior.

Admission now uses that ranking. Across the whole corpus, catalog order would
put a rule gating hundreds of cards in a late set behind small work in early
ones, so selection orders packets by the waiting cards their unbuilt rule
gates across the candidate pool: the pioneer for the largest unlock is chosen
first, and packets that wait on nothing keep catalog order in the remaining
slots. The registry also cites foundation proofs for three hand-written
scheduling families, so they no longer hold packets one at a time: the legend
rule (three cases), snow mana and snow lands (four) and end-of-combat delayed
triggers (one). All eight passed through the foundation proof owner on Ralph
at `e56145074`. The world rule and next-upkeep draws have no covering case and
still serialize.

The owner's review of the first live cohort on September 22 found no
foundation packet in that design. A pioneer was whichever card packet sorted
first: Graveblade Marauder pioneered deathtouch with a graveyard-counting
trigger, Dragonlord Dromoka pioneered lifelink with two unrelated rules, and
nothing registered the family afterwards, so the next card of the family
became another one-card pioneer. The planner now builds each rule once
(`card_agent_foundation_family`):

- For each scheduling family among the candidates that the registry does not
  reference with proof, it emits one `typed-foundation` packet with an open
  grant, the Sol foundation role and semantic claim `feature:NAME`. Its
  contract is the rule: implement it in its canonical owner, prove it with
  new foundation cases, and add or extend the family's registry entry with
  those cases as `proof`. The registry is a required path of its grant.
- Its one to four exemplars are the simplest cards needing the rule: only
  this unbuilt family, then the fewest other compiler blockers, then the
  shortest text, catalog order last. They may come from any set; the extra
  ones have no other blocker. A card needing a second unbuilt family is no
  exemplar. When every card of a family needs another family that has no
  clean exemplar either, the simplest card builds both in one packet, so two
  rules printed only together cannot wait on each other. The contract keeps
  at least one card: a family among the candidates always has one, and the
  exemplar is the real-card witness P3 asks for.
- Registration is an exit condition. The editor's `check` runs every proof
  case the entry cites and `audit` refuses an unregistered family; the native
  foundation review decodes the registry at the candidate commit with its
  own validator and refuses a family without proof or a cited case missing
  from the tree; the integrator's report check refuses a HEAD that dropped
  the registration.
- A family's other cards wait while its foundation is in flight, through
  review and integration, and group into ordinary Luna consumer packets once
  the registration reaches the base. The foundation for the family gating
  the most cards goes first.

The same review found the planner made no packets for cards that already
compile: 4,540 no-blocker slots sat in weight-zero packets behind every
foundation. A card with no compiler blocker whose families are all registered
now joins a compiled-card consumer packet of up to eight (`-ev-`), edited by
Luna and model-reviewed. A rolling campaign reserves `COMPILED_IN_FLIGHT`
(three) of its in-flight bound for these packets and gives the rest to
foundation and capability packets; a cohort takes the two kinds alternately
and lends room one kind cannot use to the other. This replaces the two-packet
harvest allowance beyond the bound.

On September 23 the owner decided that packets group by feature across the
whole corpus, not within one set. Planning set by set split a newly unlocked
family such as lifelink, 357 cards over more than 100 sets, into packets of
one or two, and planned a reprint once in every set that prints it. The
planner now pools every set's candidates, one entry per Oracle identity
under its canonical set: the earliest-released imported set that prints it,
the set code breaking a tie, which is the printing the supported pack keeps
as a reprint's representative. It then groups by the same keys as before:
compiled cards form one corpus-wide group sorted by feature and packed eight
to a packet, blocked cards group by their families, and a foundation's
exemplars come from any set. Each card carries its set in `source.set`; its
case is `compliance/cases/sets/<SET>/<slug>.mtg` with ID `set.<SET>.<slug>`,
and its support shard and the set's playtest evidence belong to that set.
A job's `set_code` is its first card's set, so a job planned one set at a
time reads as before. Such packets are named `corpus-cap-`, `corpus-ev-` and
`corpus-fnd-` (not `all-`, which is Alliances). The runner checks each
card's set suite and pinned printings; `check` refreshes each touched set's
catalog, then promotes and packs each set; the packet union runs all
implementation packets in one group that promotes and packs every set its
cards touch.

`card-agent-optimistic.py release-queued PACKET --approved-by --reason`
retires a queued packet that never started, freeing its staging reservation
and its cohort's legacy owner reservation under a recorded fence successor.
It retires the packets the pioneer design admitted. It also retires a queued
packet an editor retry requeued, when every earlier attempt parked: no
candidate, review or batch history names it, every `editor-started` attempt
has its `editor-parked`, and nothing still runs it (every dispatch intent
completed, every fleet reservation released). That release is recorded as
`packet-released-requeued` (`card-optimistic-requeued-release-v1`) with each
parked attempt and its error; the attempts stay on disk. It was added for
three layout-transform foundation packets that duplicate the one being
built (2026-09-26).
`release-parked PACKET --approved-by --reason` retires a parked packet with
no candidate whose assignment can never pass, once nothing runs it: every
dispatch intent naming it completed and every fleet reservation it held was
released. `release-failed PACKET --approved-by --reason` does the same for a
`review-failed` packet whose last `packet-review-failed` error starts
`packet review returned needs_foundation:`, the engine lacking a rule that
no retry or same-card supersession can supply. It refuses any other status,
any other failure (a `needs_review` stop is a continuation or retry), and a
packet in a batch. The packet's attempts, candidate and retained review
draft stay in place; its `card-optimistic-failed-review-release-v1` record
(`packet-released-review-failed`) carries the approver, the reason, the
candidate's digest and the failing review's history id, attempt and error.
`dissolve-batch BATCH --release PACKET... --approved-by --reason` retires an
integration batch the integrator reported blocked (`integration-blocked` not
followed by `integration-unblocked`): the merged tree needs an authority no
frozen packet carries, nothing can amend frozen authority, and no packet could
leave the batch (batch f949c871, 2026-10-04: a pre-cutover foundation whose
correct support needs wire changes it never claimed). The batch row becomes
`dissolved` with a `dissolution` record in its manifest, the named members are
released as `packet-released-dissolved`
(`card-optimistic-dissolved-release-v1`, naming the batch) so the planner
re-plans their work on the live base, and every other member returns to
`reviewed`, from where the composer freezes the next batch. The integrator's
checkpoint is not carried over. A rerun with the same list completes any
release that did not finish; a different list is refused.
All three release both reservations under a recorded fence successor, and
the planner treats a released packet's cards as unstaged and re-plans them
(an identical assignment keeps its retired identity until the base moves):
the payable cards of the two compiled-card packets whose
hybrid-cost cards failed review on 2026-09-25 return to compiled-card
packets, and the hybrid-cost cards, which the registry's `cost_symbols`
matcher names without a compiler blocker, become exemplars or consumers of
the `hybrid-mana` foundation.

#### Gap discovery

The planner sorts every pending card into three buckets. A card that
compiles and names only built rules joins a compiled-card consumer packet. A
card naming a registered family the base has not built waits for that
family's foundation packet. Every other card has compiler blockers no family
names. On September 25, measured against the live pool on Ralph, that third
bucket held 27,015 of 29,848 pending cards in 7,026 packets of four, in
nearly alphabetical order: equipment first appeared at packet 116,
planeswalkers at 4,594, and equip alone touched 300 packets, so it would have
been built ad hoc hundreds of times.

The owner decided that registration is automatic, ordered by impact, with an
operator override through the same process. `card_agent_gap_discovery`
clusters the blockers no registered or built-in family claims:

- a keyword blocker, or a syntax blocker that starts with a keyword the card
  prints (`equip {mana}`) or names it or its participle (`equipped creature
  gets +{number}/+{number}.`), belongs to that keyword, described from its
  Comprehensive Rules entry; a clause naming a keyword whose rule is already
  built (`other creatures you control have flying.`) is its own clause's;
- a layout blocker belongs to its Scryfall layout, matched by the registry's
  `layouts` field (a job's card carries no layout, so the planner reads it
  from the card's layout blocker), and a keyword action named like the
  layout joins it (the transform layout and transform are one family);
- a loyalty ability (`+{number}: ...`) on a planeswalker belongs to the card
  type, matched by `card_types`;
- any other syntax blocker is its generic clause, matched by literal text
  patterns: the clause itself, else its longest literal run of three words or
  more, else the at most eight instances its cards print. A clause the
  registry's matcher cannot find in its cards' Oracle text is reported as
  unmatchable, never registered.

A candidate is precise when its matcher names no card that compiles and at
most a tenth as many blocked cards without the gap as with it; a keyword that
is not (every Aura prints enchant) is split back into the clauses its cards
failed on. Clauses with the same literal run are one family, and a clause
family whose every card a larger family already names is reported as
subsumed. Names are kebab-case slugs of the cluster, with a digest of the
cluster when shortened or shared, so no name depends on a count.

At plan time every precise candidate naming at least `DISCOVERY_MIN_CARDS`
(eight) pending cards joins the plan-time `FamilyPolicy` beside the accepted
registry (`plan_policy`, called from capability preparation). Nothing is
written to the repository. The planner then treats it as a registered
unbuilt family: `foundations` plans one foundation packet on its simplest
exemplars, selection orders it by unlock weight, and its cards wait as
consumers. The foundation job differs from a registered family's in one
field and one sentence: `registration` carries the unproven entry (name,
description, proposed template classification, matcher, `proof: []`,
`discovered: {at, cards}`) and the exemplars' Oracle IDs, and the contract
tells the editor to add exactly that entry with its proof cases. The job
contract validates the field, and every registration check (`check` and
`audit` in the editor's worktree, the native foundation review, the handoff
and the integrator's consolidation report) refuses a landed entry that
changes a field the planner wrote, other than the classification, or adds
anything but proof and template fields. Once the entry with proof reaches
the base, the family is registered and nothing is discovered for it again.

The registry's `hold` applies to discovery as it does to registered
families: a gap a held entry's matcher claims is never discovered again,
and a card that needs a held family is in no packet. The owner held the planeswalker card type beside `trample-over-planeswalkers`
and the saga layout until each is planned deliberately, so both are
registered unbuilt with a hold rather than discovered: on September 25
the saga layout's 180 cards all failed on chapter text too, and its
foundation would have fallen to Roll-Roll-Roll-Roll. The owner lifted both
holds on October 5 so each is planned as a foundation.

Discovery proposes each entry's template classification by the criteria the
native review weighs a `none` against (`card_agent_foundation_opt_out`): a
keyword that at least ten of its cards print as the whole text of a
creature is `keyword`; a clause that is the whole text of at least ten of
its cards, and more than half, is a new whole-text `shape` named after the
entry; anything else is `none` with a one-line reason. The plan-time
policy counts the `keyword` and `shape` proposals as templated, so their
foundation gets the keyword or shape template contract and the class
generator's paths exactly as a registered templated family does, but no
`template:NAME` claim: the proposal is not binding, and the editor may land
`none` with a reason, which the review then weighs against the pending
cards. On the September 25 pool nine of 381 discovered families propose a
keyword template (convoke, hexproof, prowess, changeling, infect, shroud,
exalted, horsemanship, wither) and the rest `none`. Registered shape
families now get the shape wording of the template contract rather than the
keyword wording they shared before.

Discovery is deterministic for a pool and registry, and `discovered.at` is
the base commit's day, so two plans of one base produce the same jobs. Two
plans on different pools may differ: the card count in the entry, the
exemplars, or a candidate crossing the threshold. That changes an unadmitted
foundation's identity, as a changed exemplar always did, and selection takes
the current one. An admitted foundation keeps its family alive: selection
adds every in-flight packet's registration back to the policy, so consumers
stay locked though the pool without its exemplars no longer discovers the
family, and a second foundation for the same name is held.

The registry matches families four more ways beside printed keywords and
text patterns: `layouts`, `card_types`, and `cost_symbols`, which names
classes of mana symbol in any face's mana cost (`hybrid` for {G/W},
`generic-hybrid` for {2/W}, `phyrexian` for {W/P}; a hybrid Phyrexian symbol
is both). The compiler's `unpayable_cost` blocker, with its `cost:phyrexian`
fragment (the engine pays hybrid and generic hybrid mana, so only Phyrexian
and unrecognized symbols block), is its cost family's, and discovery folds
such gaps into a cost family rather than a clause. An entry's `boundaries` names
the serialized boundaries its foundation changes; the planner copies them
into the foundation's `claims.serialized_boundaries` and grants the format
files (`card_agent_foundation_authority.FORMAT_PATHS`). On September 25 the
owner decided to build hybrid and Phyrexian mana through this path, so
`hybrid-mana` and `phyrexian-mana` are registered unbuilt with the state
schema, snapshot codec and version migration as their boundaries (a boundary
that moves a version constant brings the ledgers' boundary with it).

The claim is enforced on the diff. Each serialized boundary owns paths
(`card_agent_contract.BOUNDARY_PATHS`: the MTG wire crate, `proto/`, the
engine codec constants, the cardpack envelope and the two compatibility
ledgers), and a candidate that changes one of them under a job that claims no
owning boundary is refused with the paths, the boundary and the family whose
foundation claims it, by the editor's `check` before a check is spent, by
`audit` and `candidate-audit` at packaging, by the packet review's same
commands and by the handoff proof. Harvest packet corpus-ev-7c96db31 shipped
new wire mana requirement kinds for Riot Spikes under empty claims on
September 26 and its integrator moved both public versions to 42 inside a card
batch; that editor now returns `needs_foundation` naming `hybrid-mana`. A
packet review records that it applied the rule (`boundary_check`), and the
handoff refuses only under a review that did or that started after the rule's
runtime (19:31 UTC that day); a candidate reviewed before it is grandfathered
and its undeclared paths are recorded in a `boundary-grandfathered` history
row, as the composition rule's frozen reviews were. How a foundation that
claims a boundary is admitted, and what its editor must then move, is
[serialized boundary admission](serialized-boundary-admission.md): the
obligations are one policy table, a large-model foundation is admitted by
policy, and anything else needs an operator approval.

Cards no family names still form the third bucket, now ordered by the number
of pool cards sharing the card's commonest gap cluster, largest first, before
the old tie-breakers, so the largest shared gaps come first even when no
precise matcher exists for them. Foundation exemplars rank by rules text
without reminder text: Short Sword's reminder had measured 110 characters
against Bonesplitter's 39.

The operator override is `policy/card-priority.json`, now
`{"schema": 1, "cards": [...], "features": [...], "discovery_min_cards": N}`
with every key optional, and the earlier cards-only file still reads. A listed
feature's foundation is selected before unlock weight orders the rest, and
the families a listed card waits on, registered or discovered, count as
listed, so prioritising a card pulls its foundations forward and then its
consumer packet, never straight into an implementation packet. A listed
feature or card also brings its discovered candidate into planning below the
threshold. `scripts/card-agent-gap-discovery.py report` prints the ranked
candidates with matcher, card counts, clean cards and exemplars (and writes
JSON), and `propose --min-cards N` registers precise candidates by hand as
unproven entries in `policy/proven-features.json`. The dashboard's unlock
view counts discovered families' cards and labels their foundations.

## Engine and compiler slices

### C0. Validate the combined branch

Run the merged runtime and wire tests, including Ralph's token, required
attacker, multi-ability and ordered-selection regressions. Validate the Rust
test inventory rather than accepting its merged hash without checking.
Check recipient-only selection visibility, departed references and wire round
trips. Decide whether the additive `References.ordered` field and its semantics
need a graph-schema increment under the existing compatibility policy; add
old/new-message tests for that decision. Do not assume protobuf's additive
field compatibility proves semantic compatibility.

Run workspace clippy, the architecture ratchet and the normal integration
gates. Refresh generated manifests/WASM from the final source through the
publication owner before release. Keep results from the pre-Ralph snapshot
separate. Completion means the merged branch has current evidence, not merely
a conflict-free merge.

### C1. Make action composition an executable contract

`game/resolution_dispatch.rs` routes several choices only when the complete
effect list matches `[effect]` or a particular pair. The fallback in
`game/core_action_plan.rs::plan_resumable_action` panics for a spell and rejects
a trigger. The five-spell resume helper shares the answer protocol but does
not remove that whole-spell restriction.

The September 22 reproduction verifies typed resolution programs containing
life changes before, between and after two `LibraryTopChoiceAfterDraw`
actions, then submits them through the public engine API. The spell panics at
`core_action_plan.rs:411`; the activated ability returns
`Faulted(UnsupportedTriggerEffect)` before its first choice. The scratch tests
in `codex/consolidation-composition-20260922`,
`crates/vizier-magic-wire/tests/resolution_composition.rs` at `81c5f2aa0`, both
fail against the baseline merged libraries. These synthetic compositions establish an execution
contract gap; they do not establish a failure in a published card. Preserve
the tests for the shared-continuation implementation. The first implementation
now reaches and passes their checkpoint and duplicate-answer assertions.

First reproduce a supported choice action with another effect before or after
it. Test each execution context its contract admits, including activated
abilities that use resolution programs. Reject unsupported combinations before
execution; an engine panic must not be the admission boundary. Then extend the
shared planner/continuation owner for one choice family so execution resumes
at the next instruction without repeating prior mutations. Keep subject,
decision authority and completion policy explicit.

Acceptance: before/choice/after ordering, two sequential decisions, replacement
effects, invalid and duplicate answers, checkpoint/replay and cancellation
where allowed. Preserve APNAP order, visibility, fences and transaction
ownership. Keep existing card outcomes and event bytes as characterization
unless the slice fixes a reproduced rules defect.

Admission needs operand-aware suspension requirements, not just the live
evaluator's routing predicate. `RandomHandProcedure` includes both a conditional
life-payment choice and a noninteractive ownership exchange. Applying
`supports_invocation()` to all programs selected by `handles()` rejected the
existing ownership-exchange payment alternative and broke catalog admission.
Keep that characterization when extending the gate. Validate resolution modes
and payment preparation/alternative programs as well as the primary program.
The first admission slice covers library-choice staging; whole-effect shape
constraints remain open C1 work. Reuse C3's typed mode contracts when widening
this check.
`af8893891` supplies those domains and identifies the random-hand mode that
needs a player choice. Admission must establish the mode at the current
instruction; a capability or a constant elsewhere in the program cannot
supply that fact.

`cfce1746a` checks the shared evaluator's choice actions and
explicit `Choose` operations across primary, modal and payment-branch
programs. `vizier-rules::inspect_invocations` owns the scoped IR inspection;
runtime admission interprets its operand facts through the typed mode contract.
Only a dominating direct constant can establish a noninteractive random-hand
mode. Computed, captured or parameter modes require a choice-capable invocation.
Sibling-local registers do not share bindings, and inspection checks both
branches without predicting runtime conditions. Preserve the existing
noninteractive payment owner and optional color-choice owner.

The shared-evaluator gate alone does not cover legacy whole-effect dispatch.
Continue checking those owners before claiming broad composition admission,
and keep IR inspection out of the runtime literal-decoder inventory.

`73d63b457` separates the resource action's continuation owners.
Fractional loss, optional discard/damage and permanent placement use isolated
whole-spell handlers. Coordinated land selection uses the instruction evaluator.
The loader previously admitted the legacy modes on activated abilities and
with surrounding spell effects; both admission regressions reproduce that gap.
Require an established mode and compatible invocation before loading the pack.
Unknown modes cannot choose an owner from an unrelated capability.

Keep action-isolation analysis in `vizier-rules`: exclusive branches take the
maximum action count, sequences add counts, and loops apply their bounds.
Other effect-producing instructions, including opaque native calls, cannot
establish isolation. A program must not mix legacy and instruction-level owners
across branches even if each branch has one action, because current routing
selects an owner for the program. Preserve isolated modal spells; reject resource
procedures in payment branches.

`31cf67007` checks 17 action kinds across 20 spell/ability
contexts, including the older fractional-loss action, chosen-hand discard,
ordered region movement, spell copying and attachment choices. Admission
requires an isolated action path and its existing execution owner, including
modal programs. Payment preparation and alternative branches cannot use those
standalone handlers. The baseline admits fractional loss on an activated
ability and on a spell with surrounding life changes; both regressions now
reject at load.

Retain operand-specific owners. `MoveAttachedObject` with a true face-down
flag emits a composable core exile action; false emits the standalone attached
movement effect. A kind-only restriction rejected the published Necropotence
activation, which exiles a card and schedules its return. Scoped boolean facts
from `vizier-rules::inspect_invocations` preserve that composition. Unknown
flags require an invocation that supports both paths. Tests cover direct,
computed, captured and parameter flags, plus distinct branch-local values.
Chosen-hand discard retains the sacrifice-trigger owner with the `Sacrificed`
outcome; a trigger without that staging cannot reach its handler.

This slice passes 1,309 runtime, 302 wire and 91 rules tests, plus seven public
composition cases, required workspace Clippy, formatting and the architecture
ratchet. Necropotence, Dance of the Dead and Mindstab Thrull pass through the
normal compliance runner with final checkpoint and replay checks. Preserve the
existing representation versions.

`c0488e21a` moves damage-linked life gain into the existing instruction
evaluator. The public reproduction executes life changes before, between and
after two damage-result/life-gain pairs, with no unrelated choice action to
select that evaluator. The baseline faults with `InvalidResolutionEffect` for
the spell and `UnsupportedTriggerEffect` for the activated ability. Both now
complete through shared damage resolution and the existing life-gain planner.
The duplicate whole-spell planner and its exact-pair dispatch are gone;
recipient and variable-mana bounds retain their shared helpers.

Tests cover partial and complete prevention, recipient-visible choices,
unauthorized and stale answers, duplicate-answer idempotency, concession and
checkpoint restoration through one-unit work slices. Production and checked
runs match state and event batches. A prevented proposal retains its prevention
outcome event with zero damage. Admission rejects unsupported number staging
and payment branches, including modal invocations.

Validation passes 1,310 runtime, 302 wire, 91 rules and 164 compliance unit tests,
plus 11 public composition tests, workspace Clippy, formatting and the
architecture ratchet. The existing specialized-path command/event hash checks
pass, including Drain Life. Six compliance cases cover Drain Life, recipient
life/toughness caps, prevention and black-mana payment, plus Soul Burn's
variable-mana life-gain bound, with final checkpoint and replay checks.
The slice changes no persisted representation or format version.

Library search/reorder sequences and conditional tapping from a damage result
still need execution contracts. Conditional tapping has payment and sacrifice
staging, including a `DeclinedOrUnavailable` sacrifice outcome. Migrate that
staging before routing the action through the shared evaluator. Include normal
answers and interrupted-resolution paths: `unavailable_sacrifice_plan` and
`declined_resolution_plan` evaluate and plan effects outside ordinary answer
dispatch. Do not replace those obligations with another whole-program decoder.

The public coordinated-selection case executes life changes before, between
and after two choices through both invocation types. Checkpoint restore,
one-unit work slices, checked/production equality, recipient visibility,
malformed and duplicate answers, corrupted requests and concession pass.
The existing typed request and format versions remain unchanged.

The follow-up public-API reproduction composes ordinary discard, conditional
random-card life payment and another ordinary discard. Before the fix, the
first instruction presents one life-payment candidate instead of three hand
cards because the resume path scans the whole program. `e6e62fae2` replaces
that scan with `EvaluationRequest::RandomHandLife`, selected from the evaluated
instruction. Its sole operand is the recipient; it does not reuse a discard
count or chooser. The ordinary discard owner retains its existing request.

Spell and activated-ability sequences pass with a computed mode, payment and
refusal, one-unit work slices, checkpoint/replay, unauthorized and duplicate
answers, corrupted request rejection and concession. Canonical request tag 8
and private request field 8 encode the new meaning under state codec 53 and
hash profile 34. Preserve old tags, public wire schema 41 and event codec 34;
reject older state tuples and keep their pinned engines. This fixes request
ownership, not broad composition admission or the scheduler's proof release.

### C2. Make rendering follow typed behavior

`rules_text/snow_land_render.rs` finds operations with `any()` and prints a
fixed rider amount. `conditional_snow_damage_render.rs` checks damage loops
but prints fixed recipient wording without establishing the selected sets.
The mechanic-string dispatch in `render_effect_dispatch.rs` also spreads
knowledge of related behaviors across many formatters.

Start with exact decoders for those two program families. Read amounts,
recipient sets, conditions and destruction flags from typed operands, or
reject a shape outside the formatter contract. Share decoded structures with
related formatters where their semantics match. Keep mechanic IDs for routing
and provenance; do not use them as a substitute for validating behavior.

Acceptance: current-card round trips and mutations of amounts, target/player
registers, branch conditions, selectors and regeneration flags. A changed
program must produce matching text or a render error. Gate cheap admission on
this coverage before generating a cohort.

The numeric-pilot trace adds Rampage to this prerequisite. The baseline
`rampage_pump_amount()` ignored duration and `CreateContinuousEffect` operands.
Its grant/trigger checks also omitted selector conditions and extra metadata.
Two public-renderer regressions reproduce unchanged standard Rampage text for
a permanent pump and a tapped-only grant. The permanent-duration program still
passes the IR verifier, so IR validity alone cannot establish rendered meaning.

The shared `vizier-content-magic::decode_rampage_keyword` now checks the source-only
grant and its full trigger graph. It validates the blocker-count calculation,
capture layout, end-of-turn duration and power/toughness contribution, with
exhaustive ability metadata checks. Rendering uses this owner for intrinsic
Rampage and equivalent structured grants; Rapid Fire retains its targeted grant
contract and shares the exact trigger decoder. The renderer no longer uses
the old partial decoder.
Mutations cover extra zones, conditions, payment staging, effect wiring and
contribution kinds. Positive checks retain Frost Giant, Wolverine Pack, Aerathi
Berserker and Craw Giant rendering, plus multiple numeric values. Recognizing
Craw Giant's Rampage graph does not cover its separate trample behavior.

The local-input rendering check exposed dependence on the generic grant's
mechanic label. Route an exact intrinsic graph through the same decoder before
generic grant formatting. Local and Oracle Rampage now share standard rendered
text without copying AST construction or decoding semantics into Python.
Compiled class coverage and fresh foundation execution remain separate pilot
requirements; this change widens neither the registry nor card admission.
The outer targeted first-strike/Rampage review reproduced two more failures:
a permanent duration and an unrestricted target still rendered the unchanged
temporary creature grant. Its formatter now uses a shared typed decoder for
the entire surrounding graph, replacing the first-strike `any()` search.
It checks the target cardinality, chooser and creature predicate; spell zone,
traits and staging metadata; locked-target captures; resolution wiring and
end-of-turn duration; both continuous contributions; and the granted Rampage
trigger. Unsupported shapes fail rendering rather than receiving stock text.
Mutation checks cover those contracts, with positive renamed consumers at
amounts 1, 3 and 7, both with and without the conditional Rampage grant.
The six new regressions pass with all 15 focused Rampage tests, 78 content
unit tests and 531 compiler unit tests (one pre-existing ignored test).
This closes the identified outer-grant formatting gap, not all C2 contracts or
whole-card template coverage. Source lowering and persisted formats are unchanged.

### C3. Remove fixed card operands and ambiguous modes

At the review baseline, `game/named_library_consultation.rs` fixed the initial
exile count at six. `game/return_target_and_auras.rs` fixed the aura color to
white, while its authoring `EffectSpec` omitted that constraint.
`game/marked_land.rs` accepted only mire counters and the Swamp mask despite
accepting explicit operands.

For each family, identify the existing selectors/actions that can express it.
Put varying counts, colors, ownership and land/counter kinds into typed
operands. Retain a dedicated bounded procedure where current IR cannot express
the required ordering or suspension. Do not replace it with a card-specific
native operation, or delete a legitimate rule primitive for having one current
consumer.

`EachPlayerResourceSequence` also routes an integer mode plus a parameter that
means a divisor, a discard maximum or a required zero. Linked-exile and
random-hand actions use related raw-mode patterns. Centralize mode/tag decoding
and validate each mode's operands at the contract boundary. Preserve existing
wire numbers during ownership changes; treat richer persisted operand or
capture layouts as separate versioned migrations.

The mode-contract slice preserves the source enums through reexports from
`vizier-rules`, and replaces raw runtime switches with shared decoding.
Resource decoding rejects nonpositive divisors, negative discard maxima and
nonzero reserved parameters. It does not narrow valid evaluated counts to the
source compiler's range. The coordinated land-selection renderer now checks
the full program shape, mode, reserved parameter and register wiring. Its
regression first reproduced unchanged text after substituting another mode;
the corrected renderer rejects those mutations and extra effects.

Acceptance: the existing card, a renamed equivalent, at least two different
operand values and invalid combinations. Cover hash/artifact round trips,
replay and renderer agreement. For marked lands, include counter removal and
source departure; for aura return, include ownership and nonmatching colors.

The consultation operand slice uses IR 98's initial-exile count operand.
The compiler, source hash and engine carry it through both resolution paths.
The renderer checks the complete choice/count program.
Source counts use a nonnegative cardinal parser; the existing positive,
bounded parser retains its choice-enumeration contract. Both parsing and word
rendering now use one cardinal-word table, including eight.

Five compiler and four engine focused tests pass, covering different counts,
invalid input and life changes before and after consultation. The engine test
driver answers the pending command at the committed decision boundary.
Artifact/hash and replay regressions are written but
deferred at the owner's request, along with combined compatibility validation
and publication regeneration. Keep old IR-97 games on their pinned engines.
The later C3 slices below address Aura return and marked lands. C1's remaining
whole-program dispatch paths still need work.

The Aura-return slice uses IR 99, which keeps action tag 103 and adds a
nonempty color-mask operand. The compiler accepts named colors and OR lists;
the renderer checks the target, staging metadata and complete operand graph.
The shared action planner now prepares the target and matching owned Auras
as one zone-change batch, replacing the whole-spell shortcut.

Production `cargo check` and eight focused compiler/evaluator and board tests
pass. The board cases cover ownership versus control, nonmatching colors and
attachments to another creature. Synthetic spell and activated-ability IR
consumers execute life changes before and after the return through the shared
instruction evaluator. The composition test first reproduced a reducer fault
through the old whole-program evaluation route; routing this action through
the instruction evaluator fixes it. Source rendering remains limited to the
validated spell form.

Keep artifact/hash and replay regressions for the final compatibility run.
The full integration gate and publication regeneration remain deferred.

The marked-land implementation now uses the shared counter vocabulary and
basic-land type operands. IR 101 replaces the old dedicated counter tag;
the renderer checks the target exclusion, activation timing and complete
program wiring. Cleanup retains the counter kind through scheduling and
stack resolution and matches the source incarnation, ability and counter.

Counter-bounded type changes use the existing conditional-duration owner.
Removing the last matching counter ends the effect; adding another later
does not restore it. Source departure leaves the land's type change active
until its counter condition ends. The runtime no longer registers the fixed
mire/Swamp operation or polls counters in a separate type-layer path.

State codec 55, event codec 36 and hash profile 36 cover the new duration
condition and capture layouts. Keep older games on their pinned runtimes.

C3 implementation was merged into the shared branch at `ada28e71d` before C4.
On Ralph snapshot `b3454d17e`, 30 focused tests pass: 12 marked-land/duration
checks, eight Aura-return checks and ten consultation checks. They cover
counter removal/readdition, source departure, mixed counter kinds and a land
leaving and returning as a new incarnation. Scoped Clippy passes with warnings
denied for the rules, content, compiler, engine and wire libraries and tests.
The lint cleanup also moves single-zone-move planning beside its batch owner
without changing the request or knowledge updates.

The final test filters exclude
compatibility, round-trip, replay and artifact names. An earlier focused run
also matched one existing fast operand round-trip test; it passed, but supplies
no combined-source compatibility receipt.

C3 acceptance remains open for the deferred hash/artifact, wire round-trip and
replay regressions. Run those with the final combined-source validation after
the planned changes. The full workspace/integration gate, publication
regeneration and card-intake pilot remain deferred. Leave main and live
pipeline state unchanged at this checkpoint.

### C4. Consolidate compiler routing and traversal

`9c8f4ba59` gives the compiler one exhaustive `EffectSpec` child visitor for the
middle-tier census and the token, keyword, permanent-type and subtype reference
collectors. It includes subgame aftermath, delayed effects and the fallback of
`SacrificeObjectSet`. The old numeric-lowering unreachable inventory is gone;
its fallback still fails closed, and the shared visitor is the compile-time
variant tripwire. Hashing retains its operand-aware order and tags. A nested
branch hash regression verifies that changing a child changes the semantic
hash. `7f0440b06` makes snow tap and sacrifice costs share one typed land
predicate; conditional static authors share their optional wrapper. Accepted
syntax and near misses retain focused coverage.

On Ralph's isolated snapshot `46a293e37`, focused nested-reference, nested-hash
and snow-cost tests pass, as does scoped compiler Clippy with warnings denied.
The wider compiler run passed 471 tests, failed eight source-blind rules-text
tests, and ignored one. Those eight load checked-in cardpacks whose programs
predate the current exact renderers. The representative failure and the strict
architecture check fail identically on the pre-C4 C3 snapshot `b3454d17e`.
The architecture check still reports the deferred compatibility migrations and
middle-tier census refresh, plus its existing compiler debt counts. Rebuild
publication artifacts and rerun these gates on the final combined source under
C0, per the owner's deferral.
The structure check also fails on both this snapshot and pre-C4 C3:
`evaluator_action.rs` has 1,506 lines against the 1,500-line limit, and
`consultation-lookup-measurement.md` has an unsupported status value. Resolve
these existing C0 gate debts before final acceptance.

A release-profile probe on Ralph used a 34-operation resource program and
100,000 iterations. The scalar-choice walk took 134 ns per call, scoped
resource-invocation inspection 1,926 ns, and combined routing 2,072 ns. This
synthetic probe establishes per-call cost, not match frequency or a cache win.
The runtime only invokes the scoped inspection for programs declaring the
resource action. Keep the verified-program cache unchanged; revisit it with
representative command and validation counts under C5 if that family becomes
a measured hot path. The temporary benchmark was removed after measurement.

Counter identity is a prerequisite for widening marked-land operands. The
engine assigned ID 19 to both storage and -0/-1 counters. The regression
reproduced the alias; storage counters could apply the toughness penalty.
The fix retains storage ID 19 and assigns -0/-1 ID 35 under state codec 54,
hash profile 35 and event codec 35. Old games require their pinned engines.

One content table now owns counter names and tags for source parsing, typed
rendering and artifact encoding. IR 100 adds mire at content tag 35, mapped
to existing engine ID 2. The subsequent C3 slice moves that table into
`vizier-rules`, with a content reexport, for use in shared duration conditions
and replaces the dedicated marked-land operands.
Five focused tests pass: the shared vocabulary covers all 35 kinds, entry
counter sources compile and render, engine IDs remain distinct, and storage
costs do not remove -0/-1 or mire counters. A source comparison confirms that
the 34 existing content tags retain their values. Defer compatibility and
publication work.

`compiler_numeric_effect_unreachable.rs` repeats a large effect inventory to
assert that other owners route those variants. Hashing, reference collection
and lowering maintain further structural walks. Consolidate one family at a
time with shared traversal/routing definitions, keeping exhaustive matches and
semantic operand hashing. Test nested effects so a new child cannot disappear
from reference collection or hashes.

The invocation gate now shares scoped operands and isolation analysis through
`vizier-rules`. Its load operation reuses each program's summary across admission
checks and referring abilities; it retains no independent runtime cache.
Resource routing still computes summaries during resolution.
Measure repeated scans alongside the existing choice walk. Reuse the cardpack's
verified-program cache for immutable summaries if that measurement warrants it;
do not add an independent cache or a runtime mode decoder.

Also share the snow sacrifice/tap predicates and conditional static wrappers
that repeat existing builders. Preserve accepted syntax, near-miss rejection
and semantic tags. Module renames and fewer enum variants are not acceptance
criteria; fewer independent semantic owners are.

### C5. Remove repeated work with measurements

The named-library consultation builds revealed movements with a linear
`find()` over requests and transitions for each revealed card. Index those
lookups once, preserving object and successor ordering. Measure short libraries
and a long/no-match library; keep identical proposals, knowledge and events.

The [consultation lookup experiment](consultation-lookup-measurement.md) replaces
the repeated scans with a temporary sorted index. Focused movement, knowledge
and reducer-equivalence tests pass. The allocation measurements favor the
vector over the first BTreeMap attempt; the current timing harness still needs
an interleaved repeat on the combined source. Keep final compatibility and
integration validation deferred until the planned changes are together.

The permanent-condition path scans objects and derives characteristics for
candidates. Use `L200-conditions` counters to separate repeated derivation
from required layer work before changing it. Include absent and late witnesses,
multi-game/controller scoping and checked reference results. Report timing,
allocation and work-count deltas; retain no cache without invalidation proof.

### C6. Resolve the combat-analysis profile boundary

Ralph adds token binding and characteristic access, but its work index records
a combat-analysis profile that admits no token-producing pack. Review
`analysis/profile.rs`, `rules_profile.rs` and `position.rs` against the
production query owners. Choose capability-based admission with evidence, or
retire the redundant restricted analysis in favor of the production recipient
path. Do not widen the ruleset-hash allowlist without proving its assumptions.

Acceptance: token attackers and blockers through an admitted production path,
flying/reach and changed characteristics where supported, unknown identities
rejected, and public/recipient information boundaries preserved. Add a combat
foundation case with a real token. Link results to the existing
[bot search plan](bot-search-agent.md) instead of opening a second bot roadmap.

### C7. Run the foundation-to-cohort pilot

Execute P1-P4 above on a bounded cohort chosen from current pending support
records. Preserve existing verified evidence while reconciling the registry.
Build only the missing foundation or template applicability contract, then
generate ordinary set cases and use the existing execution/publication lane.

Acceptance: one accepted foundation releases multiple eligible consumers with
no per-card engine edit; missing/unknown behavior and stale proof remain
blocked. Include a two-feature card to prove partial completion does not grant
admission. Report distinct new verified cards and preparation cost separately
from revalidated cards and template-generation counts.

## Acceptance and handoff

Follow the [card pipeline](card-pipeline.md) for admission and integration.

For this first slice, run rules/content/compiler/runtime tests, changed-file
format checks, workspace clippy and the architecture ratchet. Run continuation
cases and content artifact round trips; keep the workflow and browser results
separate from engine validation. Record incomplete checks as incomplete.

For the foundation rollout, demonstrate one feature unlocking a multi-card
cohort through current proof, template generation, real execution, complete
rendering and normal publication evidence. Require no card-name branch in the
engine and no copied engine implementation in generated cases.

This review follows shared owners and representative consumers. It is not a
claim to have audited each imported card. Complete C0 before merging this work
into main. This plan does not authorize deployment or changes to live pipeline
ownership, active jobs or retained receipts.

Validation on September 22:

- The scheduler slice `b97b04bad` passes 189 targeted Python tests across intake,
  campaigns, legacy source/packet admission, class admission and foundation
  proof. Its routing and transaction-fence subset passes 42 checks. They cover
  raw catalog reuse with fresh proof on each plan/apply, changed proof decisions,
  accepted policy despite a dirty coordinator policy, writable coordinators
  during proof, snapshot replacement with preserved size/mtime, changed base,
  ownership and capacity, exclusions after fence commit, and completion recovery
  without new proof. The snapshot regression first failed before adding byte
  and file-identity rechecks. The six-set preparation probe above exercises the
  real accepted-base proof owner rather than a mocked decision map. Workspace
  all-target Clippy, formatting and the strict architecture check pass. The
  class-generator handoff, full workflow receipt and merged integration gates
  remain open.
- The preparation module passes 17 tests after adding the audited-noncandidate
  regression. The real disposable-coordinator plan/apply and receipt-recovery
  probe above also passes. These checks add no new verified cards.
- The accepted-base class boundary passes 87 focused Python tests, including
  real Git/child-process checks for older accepted policy, a newer dirty
  coordinator, ignored import shadowing, hidden index edits and clone cleanup.
  The ignored-module regression fails under the attempted Git-clean checkout
  reuse. The private-clone correction passes. Response tests reject wrong
  commits, altered requests, missing identities and non-boolean decisions;
  source tests reject changed candidate rows before admission. A real
  eight-card mixed-set request executes seven foundations with checkpoint and
  replay checks and returns the six admissions and two rejections recorded
  above. Workspace Clippy, formatting and the strict architecture check pass.
  This adds no workflow receipt, scheduler routing change or card promotion.
- The numeric Rampage extension passes 73 focused Python tests, 521 compiler
  library tests (one ignored), 12 cardpack tests and five integration tests.
  All three new foundations pass through the normal runner with final
  checkpoint and replay checks. Mutating the primary fixture's amount from
  one to two fails both subject stat assertions: observed 7/7 versus expected
  5/5. Restoring the fixture returns all three cases to passing. Direct
  compiled coverage accepts Hunding and Marhault and rejects Craw Giant.
  Workspace all-target Clippy, formatting and the strict architecture check
  pass. The architecture report records one new local-fixture operation, with
  no baseline exception or census change. Clean-base owned admission on
  `fb0351f23` passes ten foundations and admits 72 subjects, including 70
  already-published cards. Four generated Hunding/Marhault cases also pass
  with checkpoint and replay checks; support records remain unchanged.
  The 340-module broad Python diagnostic run stopped after its source changed
  during review. It supplies no complete workflow receipt. Rerun that gate
  against the final clean merged base as part of C0.
- The Rampage prerequisite passes 167 compliance unit tests, 78 content tests,
  521 compiler library tests (one ignored), 11 cardpack tests and five compiler
  integration tests. The baseline renderer regressions fail for permanent
  duration and conditional grants; the corrected shared decoder rejects both.
  Local-versus-Oracle tests check equal compiled behavior at four amounts and
  exact rendered text. The first full run exposed the structured-grant rendering
  gap; the corrected full rerun passes. No foundation case, registry proof,
  generated cohort or support record changes in this slice.
  Workspace all-target Clippy, formatting and the strict architecture check
  pass. Census regeneration changes only the input fingerprint; no persisted
  format changes or architecture-baseline exceptions are needed.
- The resource-sequence slice passes 90 rules tests, 1,302 runtime tests,
  302 wire tests and seven public composition tests. Workspace all-target
  Clippy, formatting and the strict architecture check pass with zero debt
  growth. Both initial admission regressions fail on the baseline. The public
  test's first run assumed a suspended outcome after a committed prefix;
  the corrected test checks the retained decision through recipient projection.
  Final tests cover modal and payment slots, isolated branches, mixed owners,
  sequential actions and unknown modes. Other legacy families, the canonical
  test inventory and merged full gates remain open.
- The shared-invocation admission slice passes 88 rules tests, 1,294 runtime
  tests, 302 wire tests and five public composition tests. Workspace
  all-target Clippy, formatting and the strict architecture check pass with
  zero debt growth. The initial regressions reproduce admission of ordinary
  discard and interactive random-hand procedures with unsupported staging.
  The corrected gate covers direct/computed modes and sibling-local bindings,
  while preserving noninteractive payment branches. The first implementation
  added a runtime literal decoder; moving scoped inspection to the IR owner
  removes that growth without a baseline exception. Legacy whole-effect
  admission, canonical test inventory and merged full gates remain open.
- The mixed random-hand/discard slice on the composition branch passes 1,290
  runtime tests, 302 wire tests and five public composition tests, plus
  workspace all-target Clippy, formatting and the strict architecture check
  with zero debt growth. The public reproduction first fails at the first
  choice's candidate count. The first broad run exposes a stale current-codec
  assertion in the snow checkpoint test; the correction retains its explicit
  codec-44 rejection, and the full wire/composition rerun passes. Request wire
  bytes and canonical hash tag have literal checks. Canonical test inventory,
  merged full gates and generated artifacts remain open before publication.
- The subject-contract slice passes 69 focused Python tests, the compiler's
  all-target suite (515 library tests, one ignored; 11 cardpack tests; five
  integration tests), workspace all-target Clippy, formatting and the strict
  architecture check with zero debt growth. The two initial template
  regressions failed against the baseline. Normal-runner checks cover the new
  foundation, both real substitutions, a high-power mutation and the expected
  rejection after removing flying. Integrated class admission on the clean
  commit passes seven foundations and accepts all 67 existing candidates in
  one warm 32.11-second operation. This is an observed preparation/execution
  cost, not a performance comparison. Full merged gates and publication remain
  open; no generated set cases or support records changed.
- The owned foundation follow-up passes 62 focused Python tests, workspace
  all-target Clippy and the strict architecture check. Tests cover missing
  proofs, partial dependency completion, source/policy/adapter changes,
  same-size and same-time edits hidden from Git status, ignored expectations,
  prepared-case mutation, runner-result consistency and multi-set admission
  before writes. The initial real run exposed missing derived coverage; the
  existing corpus-preparation owner fixes that prerequisite. A second run
  denied all cases because macOS temporary-path aliases differed; canonical
  path normalization and a regression fix that lookup. The subsequent owned
  and class-admission runs pass as recorded above. That run also exposed the
  Wall of Air template defect; the P3 slice above supplies the correction and
  interaction evidence.
- The class-coverage slice passes the compiler's all-target suite: 515 library
  tests (one ignored), ten cardpack tests including five new coverage tests,
  and five integration tests. Workspace all-target Clippy and the strict
  architecture check pass with zero debt growth. The focused class, feature
  registry and capability-selection Python suite passes 45 tests. The new
  write-boundary test rejects an uncovered batch before creating files.
- Before Ralph, the cleanup passed 1,269 runtime tests, 78 content tests,
  513 compiler tests (one ignored) and the final 83 rules tests.
- The branch integration passed 81 focused Python tests, browser typechecking
  and 18 browser runtime/bot/database/wire tests.
- Changed Rust files pass formatting checks, including the new continuation
  helper; `git diff --check` passes.
- The pre-merge architecture ratchet reported zero growth. Census regeneration
  changed only the source fingerprint; the cleanup commits include it.
- Stopped the unfinished pre-merge full workflow and workspace clippy runs
  before changing the branch. Retain their logs as incomplete diagnostics,
  not passing receipts for this merge.
- Post-merge `cargo check --locked -p vizier-magic -p vizier-magic-wire --lib`
  passes. The strict architecture check passes with zero debt growth.
- The schema-27 merged snapshot passes 1,283 runtime tests and 300 wire tests.
  A subsequent focused run passes the added ordered-selection reconstruction
  test. The renderer snapshot passes 78 content tests and 515 compiler tests
  (one ignored), including current-card and operand-mutation checks.
- Changed-file formatting and `git diff --check` pass. Workspace clippy first
  caught the plan's invalid status line, then identical mutation-test match
  arms; both are corrected, and the required all-target workspace command
  passes. The all-feature canonical rebuild selects 2,718 tests: exactly the
  four new regressions, no removals and no missing required tests. The accepted
  inventory includes that reviewed count and fingerprint. Full workflow,
  integration and publication validation remain C0 work; there is no full-gate
  or release claim yet.
- The full integration attempt at `c3e9d2d2e` passes toolchain, format,
  architecture, structure, dependency, provenance and puzzle-binding checks.
  All-feature Clippy then rejects the profiling span map's tuple type at
  `state/profile.rs:19` (`clippy::type_complexity`). The gate stops before
  executing tests. `d890df711` names the map's value type and passes MTG
  all-target, all-feature Clippy plus the strict architecture check. Rerun the
  full gate; this package check does not establish a workspace gate pass.
- The workflow attempt overlapped the integration cache lease. Two dry-run
  cache tests received busy status 75; the run was stopped and supplies no
  passing receipt. Rerun it after other cache-using validation has finished.
- The corrected pending-consumer ranking, class-template and capability
  selection passes 42 focused Python tests, including verified support outside
  the audited sets. Post-Ralph browser typechecking and 18 focused runtime,
  bot, database and recipient-wire tests pass.
- The isolated C1 slice passes 1,284 runtime tests, 301 wire tests and three
  public-API composition tests. They cover both admitted contexts, effects
  before/between/after two choices, one-unit work slices, checked/production
  event equality, rejected and duplicate answers, typed-request corruption,
  hidden choice projection, draw selection and outside-card replacement,
  checkpoint/replay and concession cleanup. MTG/wire all-target Clippy and
  strict architecture checks pass. Preserve codec-44/46/50 rejection tests
  and add codec-51 rejection through the existing previous-version checks.
  Refresh the canonical test inventory, merged workspace gates and generated
  artifacts after the remaining C1 admission work; this is not release proof.
- The library-choice admission follow-up passes 1,287 runtime tests and the
  three public composition tests, plus workspace all-target Clippy, formatting
  and the strict architecture check. Its three new regressions first failed
  because the loader accepted unsupported staging. The broader trial gate
  rejected a valid random-hand ownership-exchange alternative; keep its
  failure separate from the corrected, passing library-family gate. The
  published catalog and existing ownership-exchange tests pass after that
  correction. The canonical test inventory and merged full gates remain open.
- The mode-contract slice passes 86 rules tests, 78 content tests, 519 compiler
  tests (one ignored), 1,290 runtime tests, 301 wire tests and the three public
  composition tests. New checks cover dynamic operands, invalid mode/parameter
  combinations, wide integer values, renamed real-card consumers and renderer
  mutations. Rebuilding the full supported cardpack with its checked evidence
  produces byte-identical output. Workspace all-target Clippy, formatting and
  the strict architecture check pass. Census regeneration changes only its
  input fingerprint. No new format version is needed for this ownership move;
  canonical test-inventory and merged full-gate validation remain open.
