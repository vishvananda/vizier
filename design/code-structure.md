# Rust Code Structure

Status: normative

These limits apply to checked-in Rust source. Generated files under `OUT_DIR`
do not count.

## Content package boundary

`CatalogTable` owns both dense and sparse row storage. Sparse tables preserve
release-wide indices while retaining only resident payloads; use `indexed()`
where iteration needs an ID, and `get()` for membership. `len()` is resident
count; `index_extent()` alone does not prove a reference exists. Program-plan
caches use the same sparse namespace. Whole-pack artifact admission remains
dense until the separate core/fragment loader is implemented. The cold
`catalog_closure` owner walks typed definition references; it is not a second
runtime or a live match/hidden-zone inventory source.

`vizier-content-magic` owns the runtime card model, artifact format (on the shared
`vizier-content-codec`), validation, hashing, and rules-text rendering. Runtime engine crates depend only on this
package. `vizier-content-magic-compiler` sits above it and owns source adapters,
authoring types, Oracle parsing and lowering, evidence, audits, and cardpack
authoring binaries. It reuses and reexports the runtime types instead of
copying them. Source-compilation dependencies must not leak back into
`vizier-content-magic`.

Oracle lowering has one owner module per Oracle AST type under the
[lowering reset](oracle-lowering-reset.md#one-owner-per-ast-type). An owner
emits `ProgramIr` and catalog definitions directly and matches its enum
exhaustively under `#![forbid(clippy::wildcard_enum_match_arm)]`.
The whole-ability matcher modules are gone. Unsupported Oracle readings
return refusals. The remaining `AbilityAst`, `AbilitySpec` and `EffectSpec` builders serve
structured inputs and shared program construction. Migrate those callers to
the Oracle AST or direct IR before deleting the builders. The rest of
[phase 3](oracle-lowering-reset.md#3-retire-the-matcher-pipeline) removes
`vizier-content-text`. The few pieces of that crate that still have a
vizier consumer move into the crate that uses them. A game that pins a
vizier commit takes over what it still needs when it moves its pin.

Base and overlay preparation belongs to `CatalogCompiler` in the compiler
package. The compliance adapter admits its finished typed catalog through
`CardPack::from_compiled_catalog` and retains the verified base pack for empty
overlays. Serialized packs still enter through `CardPack::from_artifact`.
For synthetic overlays with an explicit execution identity, the compiler can
return `CompiledExecutionCatalog`. It uses the same source binding, syntax-use,
construction and admission checks, but produces no publication receipts. Normal
`CompiledCatalog` output still binds receipts to the actual complete graph hash;
the execution identity never substitutes for that publication carrier.
Keep the adapter's normal dependency graph free of compiler dependencies under
runtime crates. The dependency-policy check inspects that actual Cargo graph;
all-feature workspace tests may still enable optional source conveniences.

Runtime pack extension reuses invocation admission only after proving that all
prior ability/program rows and verifier inputs are preserved. It checks every
new ability, including invocations of old programs; changed prefixes fall back
to full admission. The global permanent-type gate remains complete.

Ruleset builders retain the frozen semantic registry and collect changed entries
separately. Freezing merges the sorted base and edits, checks all dependencies,
and computes the ordinary complete ruleset hash. An unchanged registry keeps
its shared storage. Builder equality compares semantic values regardless of
whether they came from a frozen base or fresh registration.

Conformance prepares the complete base catalog once per run, then passes its
typed definitions to independent workers through an ephemeral prepared-catalog
envelope. The envelope reuses the bounded artifact codecs, checks their versions
and its checksum, and binds the inputs to the exact adapter executable. Workers
repeat catalog and runtime admission. This transport carries no promotion
evidence and is rejected by the published cardpack loader. It is deleted with
the run directory; old builds must prepare again rather than migrate it.
The conformance wrapper runs corpus generation and validation in one process.
Generation passes its parsed cases directly to validation using the run-private
paths. The loader rechecks current paths, source and expectation bytes, and
limits before reusing a case; coverage, suite, release and pairing checks still
run. This handoff does not depend on the bounded parse cache. Large integrated
preparations use up to eight parser processes. Each runs the same full parser and
policy checks, returning compact checked metadata, expectations and execution
inputs. Syntax trees stay worker-local. Policy failures are deferred until that
policy is selected; chained rewrites reconstruct the original input and prior
policy with the ordinary checks. Children are joined and results retain path
order. Small corpora and ordinary standalone loads keep the serial loader. Generated
TOML indexes are also parsed in bounded preparation workers. Their run-local
results are reused only for the same root, path and current text. Consumers
still read files, validate all metadata/references and receive private decoded
values; changed text uses the ordinary parser. Unused index errors remain
deferred until the ordinary loader consumes that file. Preparation of
another worktree keeps that worktree's grammar in a separate process. Base
catalog preparation overlaps corpus preparation, but must finish successfully
before gameplay workers start; failures reap the owned preparation process.
Gameplay cases retain the full base and its definition IDs. Local Oracle or
structured overlays still compile through the ordinary append path, with the
source compiler initialized lazily for authoritative relink fallback.

`vizier-card-authoring` is a separate cold consumer of the compiler and MTG
runtime for [local pack composition](editor-card-authoring.md). Runtime crates
MUST NOT depend on this authoring package. It requires complete canonical text
and native artifact admission; it does not publish synthetic test overlays.

After moving a module, remove its old source and check the compiled module
graph for leftovers. Cargo cannot type-check an unreferenced copy. The
architecture check enforces one source owner for `AbilityAst`, `EffectSpec`,
`NumberExpr`, `AdditionalCostSpec`, `EffectPrimitive`, `ModeSpec` and
`ModeChoiceSpec`, including uncompiled files in the shared
text and Magic content packages.
`AbilityAst` lives in `vizier-content-text` over an `AbilityVocabulary` trait;
Magic retains its public alias and supplies the existing leaf types. Magic's
`EffectSpec` stays in its compiler package and embeds shared `EffectPrimitive`
for draw, damage, shields, characteristic operands and counter operations.
Shared `AbilitySpec<G>::from_ast` owns common normalization over three game
hooks. Magic's public spec adapter adds its game-specific fields after that
pass.

`NumberExpr<V, X>` lives in shared text over game-owned variable and extension
leaves. Magic retains its public alias, variable vocabulary, counter-count query,
codec tags and hash encoding. Shared numeric lowering admits an operator before
walking its left and right operands; adapters retain register allocation, supported
operations, numeric domains and IR emission. Magic damage sums consume this
traversal without widening their admitted forms.

`AdditionalCostSpec<S, E, T, L, X>` owns selected-object sacrifice, exile,
exhaustion and life payment, with typed game selection/expression leaves and a
named extension. Magic keeps compound procedures in `AdditionalCostExtension`
and lowers both core and extension costs into its existing runtime definitions.
Announcement-time cost objects remain distinct from resolution targets and
source disposition. Magic pays selected-object costs through the shared engine
procedure.

`EffectPrimitive<G, N>` uses `EffectVocabulary<N>` for separate draw, damage,
prevention, replacement, counter and characteristic operands (`N` defaults to two).
`CharacteristicValues<K, V, N>` binds ordered values to a game-defined key
vocabulary at the type level; missing definitions remain distinct from zero.
It does not evaluate expressions or impose a characteristic count on a game.
Magic supplies its numeric expressions,
recipients, source predicates, prevention kinds and riders.
The first five stat forms share additive scaling, definitions and base-setting
nodes. Magic retains color/combat filters in `MagicCharacteristicSetSelection`,
its power/toughness key vocabulary, keyword riders, count timing and layers.
Player-counter application and counter distribution share the same counter-kind
vocabulary as counter-scaled characteristics. Recipient expressions, legal
amounts, allocation constraints and decision timing remain in the game adapter.
Source/object counter mutation and entry-counter forms remain in Magic pending
the rest of the counter packet.
Selected-set and attached-object movement use shared nodes with game-owned
selection, destination and relation policy. Magic retains its object-owner reference,
tapped-entry flag and library-shuffle flag in typed leaves. The game continues
to own transition timing, region placement, attachment selection and
incarnation policy.
Each compiler still admits and lowers supported operand combinations. Compound
effects remain in the game envelope. The census looks through that envelope,
counting shared verbs individually; extraction must not hide variants from the
architecture ratchet. Game hash adapters preserve existing tags and operand
encodings, including prevention 45 and replacement 91 in Magic.

`ModeSpec<T, E, D>` and `ModeChoiceSpec<M, X>` own mode-local declarations,
selection bounds and ordered alternatives. Magic uses its existing target,
effect and duration types, with Overload and Entwine in `ModeChoiceExtension`.
The shared lowering procedure assigns consecutive one-based ordinals, preserves
branch-local targets/programs/reports and stops at the first branch error.
Games retain per-mode normalization, verification and final catalog admission.

Shared text primitives live in `vizier-content-text`; that crate depends on no
game and holds no phrase. Its `shape` functions find clause structure, and its
`selection` module parses subjects into base predicates, from rows each game's
dialect declares (Magic's `magic_selection`); see [shared rules-text grammar](rules-text-grammar.md). Its `ProgramDecoder` uses the common IR to index constants and validate
expected operand shapes; game renderers retain their vocabulary and error
adapters. Structural decoding does not replace IR verification. Counted draw
IR construction is shared through `draw_program`; each game retains its
amount domain and recipient-binding policy. The Magic compiler uses
`CompiledMode<T, P>` for mode-local targets, programs and verification reports;
runtime admission rechecks those records before selecting a mode.
`ProgramIr<Q, A, C>`/`OperationIr<Q, A, C>` provide the shared instruction representation,
with Magic preserving its existing aliases and contract tables. `ProgramQuery`
and `ProgramAction` own typed signatures and work bounds. `ProgramContribution`
owns declarative output signatures at the common emission price; action contracts also
declare scope and suspension. Shared instruction pricing supplies both verification
and runtime dispatch. Native resolution admission retains decoded effects and
prices derived from their exact instruction groups; host continuation prices
come from that pinned declaration, not checkpoint fields or effect-name tables.
`vizier-engine::query_aggregate` owns ordered integer sums/counts and maxima
over finite game collections. It checks an optional game-declared collection
bound before qualification and stops at the first query or arithmetic error.
Magic supplies current-characteristic creature qualification. The drain
procedure remains available for synchronous callers. Its sliced driver charges
each examined item, including excluded items, before qualification.
Instruction pricing remains separate from per-item staging credit.
The shared `query_scan` reducer owns draining, host admission, prefix progress
and short-circuit completion. Integer aggregation delegates to that loop.
Capabilities, frozen rulesets and the shared
verifier use the selected action vocabulary. Game-owned query, action and
contribution types are separate from wire namespaces: game-owned artifact
admission must select and pin the vocabulary before decoding it. The
normal-graph compiler-edge check covers the compliance adapter.

The shared text package owns `compilation::lower_and_record`, the ordered
prepare/normalize, lower, verify and record procedure. Game policies retain
program construction, declaration admission and coverage schemas. Failed
lowering or verification cannot call the recording hook. Magic companion
abilities keep their independent verification and diagnostic policy.
Whole-catalog admission remains a separate boundary. Games build cold
definition-key indexes with
`vizier-content-text::catalog::DefinitionIndexBuilder`, which checks canonical IDs,
capacity and uniqueness without sorting or renumbering records. Magic assembler
completion and artifact decoding rebuild that index from actual definitions.

Whole-catalog compilation uses
`vizier-content-text::catalog_compilation::build_admit_and_record`. Its owned
stage transitions prevent recording after a failed build or admission. Games
retain their graph storage, linking and admission hooks. Magic validates the
artifact decoder's structural constraints, all derived indexes, ability shapes,
capabilities and programs before recording catalog syntax evidence. Its synthetic
overlay policy skips only complete rendered-text coverage. Final Magic cardpack
compilation uses the same catalog boundary after evidence promotion, before
constructing the artifact manifest. Encoding retains its
independent manifest and coverage validation.

Magic's compiled-card source entry point remains private provenance on the owned
result. Catalog construction rechecks Oracle frame costs, restrictions and
registered keyword occurrences before linking, even for synthetic overlays.
Keyword obligations reuse the accepting registries and normalized clause order;
each face/position/registration occurrence needs its own receipt. Successful
compilation also privately retains the frame binder's exact typed values and
source occurrences. Deleting both a field and its receipt, or changing a field
under its old receipt, cannot erase or replace that obligation. Catalog linking
and compilation use the same frame capture owner. Structured input retains its
origin-free frame contract and rejects injected Oracle frame claims. Oracle results also retain the complete typed ability and generated-token
output from successful compilation. Catalog admission checks bodies, programs,
modes, links, reports and origins against that private snapshot; origin-free
companions remain part of the producing source's obligations. Structured inputs
retain their runtime admission policy without claiming Oracle provenance. These
cold distinctions change neither runtime storage nor artifact hashes.

The syntax registry can retain accepting registration metadata in
`Registered<T>` across authoring transformations. Shared
`lower_registered_and_record` publishes that origin only with a successfully
verified result. Structured inputs share compilation without claiming a
parsed origin. This metadata remains cold; it does not change runtime packs.

Magic retains accepting registrations alongside existing leaf IDs on verified
abilities. Its `CompiledCard.frame_syntax` separately records recognized face
costs/permissions with their face, clause and typed destination. Evoke, Madness
and Suspend share one accepting identity between their procedure and face fields;
Evoke retains nonmana exile costs and Suspend retains its time-counter count.
The printed-procedure collector preserves their existing dispatch order. These frame
records require successful source compilation. `catalog_frame_syntax` captures
expected typed fields, resolves their subjects after catalog admission and
returns `CompiledCatalog.frame_syntax` alongside the actual graph hash. Shared
`syntax_binding::bind_registered` refuses missing or changed definitions and
preserves input order. Magic's ability linker
captures accepting origins alongside assigned definition IDs; composite source
ordinals are not unique keys. Shared `bind_definitions` checks the full linked
definition, direct compiled program bodies and mana-cost values after admission.
`CompiledCatalog.ability_syntax` pins those records to the same graph hash.
The bare runtime-catalog builder skips collecting cold origins; both paths use
one linker. Magic evidence v1 retains these records under the admitted graph
hash; they do not change runtime catalog definitions. Oracle compilation also
requires receipts for all populated parsed frame costs and restrictions before
returning a compiled card. Structured imports do not claim printed origins.

Closed vocabulary tables use `vizier-content-text::define_vocabulary!` so parser
spellings and exhaustive constant renderers share one declaration. The framework
refuses empty/duplicate spellings at compile time; games own their words, typed
enums and aliases. Magic color/mana-kind words consume this contract at source and display boundaries. Numeric vocabularies use
shared `CardinalVocabulary` with compile-time uniqueness checks; aliases and
count grammar stay game-owned. Shared decimal validation selects lexical policy
without replacing the caller's typed range or the game's execution bounds.
Magic cardinal words share one table between parser and renderer.

`vizier-content-codec` is the bounded artifact codec every game shares: the
byte codec and the structural program codec with game-owned `Leaf`
vocabularies. It builds without a game. Each game owns its catalog and artifact
types on top of it, as Magic does in `vizier-content-magic`. `CardDefId` lives in core and is
re-exported by content so recipient knowledge has no content-package dependency.

Program hashing belongs to `vizier-rules::program_hash`. Games own canonical
query and contribution leaves and action tags; content retains compatibility
adapters and game-owned numeric-expression leaf encodings. Derived indexes and reports do not create a second owner.

The artifact package owns one bounded structural program codec for every game.
Game-owned leaves select query, action and contribution encodings. Magic v90
bytes use Magic's own artifact format; older formats require their pinned
runtime.

Compilers use `vizier-content-text::evidence` for retained-record
insertion, matching, hashing and hexadecimal encoding. Game-specific compilers
own subject schemas and artifact build contracts. Runtime crates do not depend
on a compiler.

## Search changes

A search fork shares the card pack and unchanged game state with its
parent. Use a borrowed read for a query. Obtain mutable access only after
deciding that a value will change. In particular, taking a mutable
reference to a shared directory or a history chunk can copy it even if
the operation then returns early. Test a write on one fork against both
its parent and a sibling. Keep mutable index cells local to each fork
so a game can move between threads. Share immutable entries across forks.

Classify printed facts once in `cardpack_runtime_index.rs`. Keep live
facts in the state indexes that observe their writes. When adding a
static rule, trigger, replacement, cost, or grant, review the fast paths
that depend on its absence. A board with no relevant static modifiers
can still have triggers. A power and toughness bonus can still change
lethal damage or a legal target. Keep the general rule path available
when the index cannot establish every precondition.

- Keep direct object IDs inside the hypothetical position. Export
  recipient actions through the normal projection and admission code.
- Before committing a settled transition, check its pending choices,
  observers, history, and state-based actions. Compare event order and
  the resulting decisions with the general transition.
- When direct step enumeration applies, keep the projected handle order,
  the action prefix at each limit and both completeness flags. Apply the
  inert-hand filter after bounding the offer. Clear the direct handle table
  with the action context whenever a fork changes.
- Discard event records only for disposable, unhashed search transactions.
  Preserve the event cursor, rules history, priority cause and turn end.
  Compare both players’ views after payment and resolution. Reversible
  journals still need their records.
- Implement `legal_actions_after` only when widening retains exactly
  the ordered prefix and the same decision identities. Otherwise return
  `Ok(None)` and let search enumerate the actions again.
- Restrict `fast_transposition_key` to one search. Keep the canonical
  rules key for shared memo entries, replay, and persisted identities.
  Check both ordering modes. Settling an announcement can file a
  canonical key before a node widens. Use `with_quick_order()` to test
  widening on a local list.

Use `VIZIER_VERIFY_MEMOS=1` with the `search_node_bench` binary to
compare optimized derivations with their reference paths. Exercise the
ordinary boards, the wide board, and the lord board. Run the timing
sample separately with verification off. Add a focused case on each
side of a new eligibility check and run the affected printed cases
through native and PlayerView compliance.

## Limits

| Scope | Target | Hard limit | Enforcement |
|---|---:|---:|---|
| Implementation module | 800 code lines | 3,000 code lines | workspace structure check |
| Interface module | 800 code lines | 2,400 code lines | workspace structure check |
| Model module | 800 code lines | 1,800 code lines | workspace structure check |
| Function, method, closure or macro definition | 80 code lines | 240 code lines | workspace structure check |
| Function, method or closure with a match of at least eight arms | 80 code lines | 360 code lines | workspace structure check |
| Function parameters | 5 | 7 | Clippy `too_many_arguments` |

The structure check counts lines with Rust tokens and excludes blank and
comment-only lines. Declare model and interface roles in the size check.
Other Rust modules use the implementation limit. Modules named `common`,
`misc`, `utils` or `helpers` also have a 250-physical-line limit.

Tests use the same hard limits. Place large test data in fixtures. Extract
repeated setup or assertions when the helper makes the behavior easier to review.

Line counts are tripwires, not size goals. Split code at semantic boundaries
before it reaches a hard limit. Good module boundaries include domain types,
validation, reducers, hashing, codecs, projections, fixtures, and tests. Do not
split one operation into numbered fragments to satisfy a count.

The native on-demand content producer and decoder live in
`vizier-content-magic/src/artifact/parts*`. They share the existing canonical catalog
row codecs through `catalog_parts.rs`; sparse fragments are not a second card
model. The sparse loader alone may admit noncontiguous rows after proof and
complete merged-graph validation. Whole-pack and compiler admission remain
dense-only. Coverage archives belong to cold production/reassembly, not match
loading. See [on-demand content](on-demand-card-content.md).

## Lint policy

The structure check enforces code size. The Clippy line-count lint is disabled.
Clippy denies functions with more than seven parameters.

Use a lint exception only when the lint cannot describe the boundary, such as
the module that includes generated Protobuf code. Write the narrowest exception
and include a `reason`. Prefer `#[expect(..., reason = "...")]` when the lint
must remain present; an unfulfilled expectation then fails the lint run.

`cargo clippy --workspace --all-targets --all-features -- -D warnings` is the required lint
command. Root `clippy.toml` sets the parameter limit. The `vizier-structure`
workspace check applies the code size limits to complete Rust syntax.

Run the full repository gate with `scripts/verify.sh`. Focused checks during
development help isolate errors. Every change still needs the workspace
lint and structure checks before publication.

Any change to a hard limit requires a design change and review. A local lint
annotation cannot change the standard.
