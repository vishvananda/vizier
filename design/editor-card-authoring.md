# Local card compiler foundation

Status: active

Compiler and browser-workshop foundation; selected runtime admission is defined
in [the Editor runtime contract](editor-runtime.md#selected-local-cardpacks).
User-facing catalog selection and existing-position migration remain pending.

The cross-repository scope is `vizier-editor/design/editor-plan.md`, stage 5A.
`vizier-card-authoring` is an optional cold package above both the source compiler
and the MTG runtime. Normal game/frontend builds MUST NOT depend on it. It owns
immutable local-pack composition, canonical display text and native admission;
it owns no match, checkpoint, database or frontend state.

## Identity and artifact compatibility

A definition has exactly one logical identity: a lowercase official Oracle UUID,
or `LocalCardId { namespace, card, revision }`. Both local strings are lowercase
UUIDs; revision is positive. The local namespace is a user/workspace ownership
identifier, not an Oracle or printing identifier. The legacy `oracle_id` field
is empty for a local definition. Catalog lookup uses the complete local tuple;
two revisions of a card are distinct definitions. A local source MUST NOT claim
an official printing UUID, face Oracle UUID or external component identity.
Local art and catalog-provider integration remain separate work.

The combined backend uses artifact envelope 90. Official-only packs use catalog
section 203 and coverage 84; packs containing local definitions use catalog
section 204 and coverage 85. The earlier editor tuple was envelope 89 with local
catalog 203. Both envelope-89 variants require their exact pinned runtime; their
bytes are not relabeled. Current official-only encoding retains the backend's
format and semantic hashes. Old official-only readers refuse local section 204.
Section numbers share one namespace within an envelope. Compile-time assertions
prevent official/local catalog or coverage tags from colliding, and round-trip
regressions exercise both identity decoders. Future format changes must keep
that separation and record their migration.
Local identities participate in both catalog and structured-evidence hashes.
Duplicate identities, invalid tuples and coverage/catalog disagreement are
refused. Official and local identities cannot alias even if UUID text matches.

Local coverage uses `LocalValidated`, distinct from official `Verified`.
Official evidence drafting/promotion refuses local definitions. Local validation
means complete compilation, canonical rendering, typed artifact checks and native
runtime admission; it is not a claim of official card certification or extensive
mechanic-specific behavioral testing. Hashes identify bytes and semantics, not
an author's trustworthiness.

## Preparation and composition

`PreparedMtgCompiler::prepare_published` prepares the archive-built artifact by
checking its compiler fingerprint and its hash of the exact JSONL source
bytes, then passing the validated artifact to the native admission checks.
The worker reuses that decoded catalog and its verification reports for
admission and derives guided fields and card references from the same data.
It loads the bundled grammar on the first local draft and reuses that parser
for subsequent calls. Both fresh composition and development extensions use
the strict append linker to preserve existing IDs.

The build and package commands transport the original JSONL as the
opaque source asset through the existing bounded ABI. Successful preparation
advertises `oracle-grammar-v1`. Compiler package schema 2 pins the gzip WASM
bytes, their expanded length, the base artifact and the exact source asset.
Serve `compiler.wasm.gzip` as an opaque file so the Editor can verify the gzip
bytes before compiling a bounded decompression stream in the worker. The
compiler asset budget is 32 MiB stored and 128 MiB expanded. The worker's
WASM linear memory limit is 512 MiB. Official card revision lookup uses the
retained JSONL in schema 2 packages. The hosted service builds and packages
the Oracle authoring WASM from `vizier-card-authoring`.

`compile` accepts only explicit local revisions. It sorts them deterministically,
links them with the base using `RequireComplete`, renders every local face, encodes
the pack and calls `CardPack::from_artifact`. No result is released until the
native engine accepts it. The synthetic `CatalogCompiler` overlay mode is not
used. Empty additions return the exact original base artifact. A failed request
leaves the prepared base untouched. The result contains pack bytes, base/catalog
hashes and local identity/definition mappings with canonical per-face text.
The additive `local-catalog-v1` capability supplies a complete named-card
reference map, including official Oracle IDs and explicit local revision tuples.
Each reference resolves to an ID in the result pack only; names are labels, not
lookup identity. Empty composition returns the base reference map. Local faces
include registry-derived type groups, typed mana symbols, intrinsic face colors,
separate color indicators/identity and canonically rendered numeric stats. The
additive `mana_value` field comes from `DefinitionCatalog::face_mana_value` with
X equal to zero for catalog search. Consumers MUST NOT infer it from displayed
symbol text. Older compiler outputs may omit it; dependent search filters must
require an upgraded compiler rather than silently guess.
The MTG characteristic owner supplies intrinsic colors (including Devoid), rather
than inferring them from cost or re-parsing source. Supplied color indicators and
explicit colors remain separate fields; this does not add guided indicator edits.
Presentation does not execute rules and does not install a catalog into a match.
Base and result pack hashes use the engine artifact identity, not the catalog
hash or raw file SHA-256. Consumers must retain these distinct identities.

Adding a card can reassign pack-local card, face, program and registry IDs.
Consumers MUST NOT replace content inside an existing match. Applying a composed
pack to an existing position requires the separate definition-migration/fork work
in the Editor plan; this compiler does not implement that migration. A new
isolated authoring runtime may select the complete composed pack and its rebound
presentation under the runtime contract. Old games retain old pins.

## Worker prototype and limits

The hosted service's `build-card-authoring-wasm.sh` builds an isolated `wasm32-unknown-unknown`
package with a 512 MiB linear-memory ceiling. Prototype ABI 1 exposes allocation,
owned input/output/artifact pointers, prepare and compile. Additive exports
`vizier_authoring_compile_oracle` and `vizier_authoring_parse_cost` are advertised
by prepare capabilities `oracle-source-v1`, `guided-vocabulary-v1` and
`mana-cost-v1`; `local-catalog-v1` adds reference and typed-face metadata. Consumers must require them before using the guided adapter. Pointers expire on the
next mutating call; callers copy results before allocating again. The module has
no host imports. JSON metadata and binary artifacts have separate buffers.

Preparation input is the artifact followed by its exact JSONL source bytes.
The caller supplies the artifact prefix length. Compile input is a JSON array
of local sources in the compiler's `CardSource` schema. The Oracle command
requires empty keyword metadata and takes declared abilities from the typed
Grammar reading. The low-level command verifies any supplied keyword hints
against that reading. Both commands preserve original source byte ranges.
Failure returns a category and source diagnostics with UTF-8 byte ranges where
the compiler supplies them. Failure clears result artifact bytes;
replacing a base clears the old compiler even when replacement fails.

Bounds are 16 MiB each for the base artifact and serialized base sources, 8,192
base source cards, 2 MiB serialized local sources, and 256 local revisions.
ABI input is at most 32 MiB; metadata and artifact outputs are individually at
most 32 MiB. These are prototype refusal limits, not measured mobile budgets.
The underlying artifact decoder and source parser retain their own limits.

Compilation is synchronous inside a disposable worker. Terminating that worker
cancels preparation or compilation; a fresh worker must prepare the pinned base
again. The eventual UI must also fence request generations and preserve its last
valid pack/draft independently. No in-process cooperative cancellation or
incremental single-card linking is promised by this prototype.

## Guided fields

Preparation returns schema-1 MTG vocabulary. Supertypes and card types have an
adapter-owned display order; choices absent from the admitted base are marked
unavailable with `not_admitted_in_base`, not claimed to be universally unsupported.
Creature/Kindred subtypes come from the pinned rules vocabulary. Other subtype
families are derived from unambiguous admitted base types. Mixed permanent types
must not turn Forest into a creature subtype or Vehicle into a creature type.
Ambiguous families and multiword subtype names that the current source parser
cannot preserve remain unavailable. These field choices do not certify arbitrary
combinations: every finished draft must still compile and pass native admission.

The mana palette uses the existing typed cost parser to mark availability,
including explicit unavailable Y/Z and unsupported hybrid-Phyrexian forms.
`parse_cost` accepts a JSON string or null independently of preparation, checks
a 2,048-byte decoded field limit, and returns canonical braced text, ordered
symbols and ordinary cost-derived colors. The input budget allows JSON escaping;
invalid syntax and unavailable symbols return exact UTF-8 byte ranges. Cost
commands invalidate previous artifact/output buffers like other ABI commands.
A missing printed cost is null, distinct from `{0}`; color identity and color
indicators are independent. This proves field representation, not the pending
end-to-end no-mana-cost casting behavior check.

## Enforcement and remaining work

`cargo test -p vizier-card-authoring --lib` covers domain separation, revisions,
exact retained official artifact round trips, strict full-base reconstruction,
invalid sources and duplicates, promotion refusal, failure-buffer invalidation,
and an authored spell cast/resolution/checkpoint continuation in the native game.

The hosted service's `check-card-authoring-wasm.mjs` probes the built module in disposable
Node/V8 workers. It measures package bytes, instantiation, full-base preparation,
repeated linking and linear memory; it checks cancellation/restart, deterministic
bytes, revision hashes, invalid drafts, exact empty-base output and memory limits.
This does not establish physical-phone browser performance.

The independent Editor consumer (`ec24366`) lazily verifies this package and
runs it in a disposable browser worker, with cancellation, response fencing and
download-failure recovery. Its implementation ledger owns browser evidence.
Editor `605b8b6` adds a guided single-face workshop and durable source/compiled
revisions. Its ledger and `design/card-workshop.md` own the consumer workflow,
validation evidence and remaining UI coverage.

Remaining integration: tested suggestions, broader card characteristics, public
local card references in frontend/decks, catalog installation,
position migration and bundle export/import.

## Prototype evidence (2026-10-06)

Final native validation passed eight authoring tests, 86 content tests, 42
artifact regressions, two source-normalization tests, two catalog-linking tests
and three evidence tests. Full workspace/all-target Clippy passed with the
`vizier-game-core/authoring` feature. Dependency policy passed for 238 packages;
its five graph tests passed. The architecture/compatibility check passed with
`--defer-middle-tier-refresh`; the full check reports a stale middle-tier census,
which remains an integration refresh obligation.

The final Node/V8 probe used the same 4,479-card artifact as the staged Editor:
3,155,157 artifact bytes and 2,624,416 JSON-array source bytes. Engine base identity
is `905a644a2be9a5dd317740dba715b8a6cd6875bfce64b62cb0461d3bab52278f`.
The optional compiler WASM is 7,309,407 bytes (2,096,369 gzip), SHA-256
`8bd6cadccf5411892b67eee4b677652c637275c9068f46af4425f0a1eae45f6b`.

One final desktop sample measured 14.7 ms module compilation, 0.52 ms
instantiation, 1.44 s base preparation, 1.07 s first link, 0.98 s repeated link
and 1.06 s revised-card link. Linear memory grew to 102,039,552 bytes and remained
there across those requests. Preparation and linking were each cancelled by
worker termination; fresh workers successfully restarted. The probe also passed
invalid-draft refusal, canonical text, deterministic artifact bytes, exact empty
base output, distinct revision hashes and enforced 512 MiB maximum memory.
Earlier measurements under concurrent build load took 2–5 seconds per link.
These are feasibility samples, not browser/mobile latency commitments. Keep
full pack linking off the UI thread and separate it from immediate face preview.

## Guided adapter evidence (2026-10-06)

Eight focused compiler field tests and all eleven native authoring tests pass.
Oracle-only adaptation preserves both ability programs and canonical rendered
text for all 4,479 retained sources. This includes the Channel label used by the
existing renderer. Negative cases cover granted/mentioned keywords, malformed
reminders, unsupported costs, byte ranges and stale artifact invalidation.
Workspace/all-target authoring Clippy passes. The architecture check passes
with the same `--defer-middle-tier-refresh` census exception described above.

The updated optional WASM is 7,390,278 bytes (2,120,000 gzip), SHA-256
`ee661806394b93b0956480d34eec61781d8577b93d7840fe7472a213e77e7740`.
The Node/V8 probe passes the added vocabulary, Oracle-input and cost exports,
including exact artifact equality with explicit keyword metadata. One desktop
sample measured 1.70 s preparation and 1.09 s first/warm links, with unchanged
102,039,552-byte linear memory and a 512 MiB ceiling. Cancellation during both
prepare and compile, restart, invalid drafts and exact empty-base output pass.
These remain desktop feasibility measurements.

`scripts/package-card-authoring.mjs` publishes `compiler.json`, `compiler.wasm`
and `sources.json` as a separate cold package. Packaging first reconstructs its
base in the built WASM and verifies exact empty composition. The manifest pins
ABI/capabilities, raw file sizes/checksums, and the separate engine base identity.
A consumer supplies that exact base artifact; changing a runtime or source pin
requires a new immutable package. Packaging alone does not install local cards
into a game or claim compatibility with an older engine's local-artifact reader.

## Reference and face metadata evidence (2026-10-06)

Thirteen native authoring tests pass, including the full retained-base link,
reference rebinding, distinct Oracle/local identity domains, Devoid's intrinsic
color versus its black cost/color identity, explicit color/indicator metadata,
and the reported sacrifice/surveil canonical-wording regression. The intrinsic
color helper is shared with production MTG characteristics; this factors the
existing Devoid behavior without adding a separate authoring rules evaluator.
Workspace/all-target authoring Clippy passes. The architecture check passes with
its existing `--defer-middle-tier-refresh` exception.

The optional WASM is 7,422,509 bytes (2,126,499 gzip), SHA-256
`42f3f29589f9aba59ba06d820260fc2726d20db04958854e11dfa1d2b472b7f4`.
The Node/V8 probe passes reference-map and face metadata checks, deterministic
artifacts, distinct revisions, exact empty-base output, both cancellation points,
restart and refusal. One retained-base-plus-local-card result contains 4,480
references in 561,576 metadata bytes. Linear memory remains 102,039,552 bytes;
the 512 MiB ceiling is enforced. Under concurrent machine load, preparation took
3.41 s and linking 1.97/1.95 s. These are desktop samples, not phone budgets.
Packaging verifies the exact base and advertises `local-catalog-v1` additively;
existing ABI-1 consumers can continue ignoring the added fields.

## Append-only development packs

`append-catalog-v1` adds `vizier_authoring_extend_oracle(parent_length)` to
ABI 1. Input is an admitted parent artifact followed by bounded local Oracle
sources. Existing definitions, faces, abilities, tokens, costs, programs,
components, printings and semantic registry entries retain their exact IDs and
values. New entries append. Duplicate revision identities and incomplete rules
are refused. Portable consumers retain the original full-link batch and every
append batch; rebuilding must reproduce the exact artifact hash.

Fresh and append-only catalogs use the shared build/admit/record procedure.
The append builder preserves existing IDs; both paths enforce required source
receipts, admit the complete graph and programs, then record syntax evidence.
A valid parent does not exempt newly compiled definitions from admission.

Editor API 1.21 adds `replace-definitions-v1` and a `recompile` command. The
native authoring ABI admits the candidate pack, checks its entire old prefix,
replays typed draft edits and replaces every affected physical component in a
new root. Object identity, location, counters and other instance facts survive.
The input checkpoint and durable source draft stay unchanged. A stale source,
nonempty stack, pending triggers, multi-face replacement or affected compound
permanent is refused. Captured copies retain their captured definition.

An optional typed Add operation runs under the new pack before returning the
candidate. It supports creating a card directly in a table zone, atomically with
pack admission. Consumers must admit that candidate and fence both source and
local-set revisions before activating a persistent development-set pointer.
Existing saved games continue to use their immutable catalog and runtime pins.

`extension_tests` proves changed cost and draw behavior, retained prefixes,
physical-copy replacement and failure isolation. The hosted service's
`check-editor-definitions-wasm.mjs` checks the real authoring/game ABIs, direct
insertion and stale-head refusal.

The editor WASM proof requires `authoring` on both the hosted game kernel and
`vizier-client-core`, plus `wasm` on the client. Build a separate client package
with wasm-bindgen and pass that package directory to
`check-editor-definitions-wasm.mjs`. The standard game/client packages omit
private editor exports and cannot serve as this proof's inputs.
