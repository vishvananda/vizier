# Render PlayerView text in the client

Status: active

Use the [release-first cutover scope](player-view-cutover.md) for current gates.
Client text/choice correctness and pinned public content remain requirements;
the lightweight presentation-only artifact can follow cutover. Dated evidence
below records the earlier combined gate.

The [unification plan](player-view-unification.md) assigns prose to the client.
Core now exposes recipe rendering in the isolated recipient WASM. It uses the
same decoded PlayerView and pinned public cardpack as planning. Rendering does
not construct a hypothesis, query a live match or submit a command.

## Renderer and port

`VisibleTextRecipe::render_with` uses `vizier-content-magic::RulesTextRenderer` and
its semantic cache. The legacy projector shares the report-to-display-block
conversion. Clients receive token kinds, text, ability identity and provenance
in the existing rendered-model shape. They must not interpret this prose as
rules or use it to bind actions.

Grouping needs both copy and printed membership. A partially copied ability
group can remain wholly printed on the recipe's face; checking individual
provenance alone would mislabel it. The formatter checks that face in the
pinned public catalog. Keyword groups retain the recipe's copy/grant facts.
Names and ordered text substitutions pass through the shared renderer.

Native callers use `RecipientSearchKernel::render_player_view_text_bytes(epoch)`.
The optional ABI-6 export is `vizier_recipient_render_text(u64 epoch)`. Browser
callers use `RecipientSearchCore.renderPlayerViewText(epoch)` or
`RecipientPreparationWorker.renderPlayerViewText(epoch)` after loading the view
in that same instance. The worker serializes these requests with preparation.
An older module lacking the export refuses this operation; it does not enable
client text merely by reporting ABI 6.

The JSON result has `schema_version: 1`, root epoch, match ID, viewer,
revision, projected event, projection epoch and cardpack hash. Match/content
identities use lowercase hexadecimal; u64 scope fields use decimal strings.
`objects` binds each permitted recipe to its decimal-string handle. `triggers`
binds each trigger recipe to its u32 candidate `option_id`. Both entry forms
carry `rules_text` and `rules_text_complete`.

The client kernel now checks the result's scope against its accepted view and
binds entries to that view's recipe identities. Its
`apply_player_view_text(delivery, root_epoch, bytes)` port supplies those
derived fields in the same Rust render model. It emits only `Render`, leaving
protocol sequencing, pending commands, action offers and persisted state
unchanged. WASM exposes the same optional method.

`AcceptedPlayerView.delivery` names the exact connection-local server sequence
as decimal u64 text. A public scope alone cannot distinguish cancel/reannounce
or a same-scope redelivery. The kernel expires the text binding on a new view,
an invalidating receipt, disconnect, sequence gap or reload. The preparation
cache loads the accepted bytes once and formats text from that same worker
epoch before preparing offer batches. It drops replies from expired cache
generations; the kernel also checks the exact delivery. JavaScript installs the
kernel's returned model and owns no second text projection.

The client also derives each face-visible permanent's optional
`ability_identity` from its typed recipe. Ordered source rebinding compares
this opaque key, definition and controller before sending another command.
It does not wait for formatter output or compare prose. This conservative
fence may stop a flush after a recipe change; it is not a host action ID or
proof of legality. Legacy rendered models retain their earlier text fence.

The kernel checks schema, match, recipient, content, revision, event, view
epoch, worker epoch and the exact ordered object/trigger entry lists before
changing text. It refuses recipes on concealed or absent objects, duplicate
identities, unbound trigger candidates, unknown token/provenance kinds and
unknown JSON fields. Malformed results leave the model unchanged. A formatting
refusal leaves incomplete text in place while legal offers and preparation
remain available. Full recipient admission still belongs to the worker.

## Work and memory bounds

The kernel memoizes at most 256 semantic render reports and one rendered
result per loaded view. Pack replacement clears the semantic cache. A new
load, failed load or clear expires the rendered result. A stale epoch,
legacy checkpoint or committed prefix cannot render the former root as a
current view.

The JSON writer stops at one MiB without returning a partial result. An
oversized result clears its report cache and returns a capacity refusal.
Individual report construction retains the shared renderer's expansion
budget; the WASM instance retains its 512 MiB ceiling and worker watchdog.
Formatting errors set `rules_text_complete` false. They leave view offers,
choices and command legality unchanged. Search does not call this port, so
rollout nodes still skip prose work.

## Remaining cutover work

- Pin and verify the public rendering content used at cutover. This port can
  use the existing public cardpack; publish the lightweight presentation-only
  artifact after cutover, with release load/memory measurements retained.
- Finish hosted and resident-local transport delivery. The opt-in shared
  decoder and session now connect the worker's scoped text output; retained
  production sessions still use legacy text.
- Move action and choice prompts/labels through typed presentation inputs.
  This port formats object and trigger recipes, not those other labels.
  Until that typed port exists, human PlayerView activation offers retain
  their normal source-aware rendered labels. Suppressing those labels creates
  blank choices for multiple abilities. Search/evaluation still omit them;
  permanent, stack and trigger prose continues through the client recipes.
  This changes presentation only, without adding fields or action authority.
  Object-payment labels likewise describe the pending typed additional cost:
  Sacrifice, Exile, Discard, Return to hand or Tap. The historical `sacrifices`
  offer field carries all these operations. Its name is not a cost type. The
  shared choice-count owner distinguishes an unfinished printed cost from a
  later static sacrifice tax; crew and variable sacrifice costs retain their
  own selection semantics. Commands and projections continue to bind issued
  IDs, never these display strings.
- Check release timing/memory and text parity before cutover, alongside complete
  current graph facts/actions and private-default payment preparation. Broader
  content/throughput optimization follows the measured release baseline.

## Decoder integration checks, 26 September 2026

Ralph passes 43 client tests, the retained protocol transcript, 116 game-core
tests, strict workspace/all-target Clippy and workspace formatting. The shared
integration test exports an issued payment view, feeds its exact bytes through
the client decoder and recipient kernel, and installs text in the same model.
It verifies unchanged offers, pending decision and protocol checkpoint. Focused
checks cover stale deliveries with identical public scopes, reannounced
parents, invalidating receipts, disconnects, sequence gaps, restore, concealed
objects, duplicate recipes, malformed text and the one-MiB limit.

Web tests verify one worker load for text and preparation, generation expiry
and continued preparation after a text refusal. Typed-recipe fences work
before text arrives and ignore later formatting. Two Chrome contexts finish
the retained legacy smoke game with six UI actions in 0.563 seconds.
The final API 1.7.5 publication passes web typecheck and 233 tests, with 37
optional worker tests skipped. Five actual recipient-artifact consumer checks
run in that count.

The Linux client WASM matches native output across seven real-view steps,
including text installation and old-delivery rejection. The ABI probe passes
actual recipient-WASM text from the accepted decoder bytes into client WASM;
the small Lotus fixture formats in 1.675 ms. This reading does not establish
dense-position performance. The module is 1,610,939 bytes, compared with the
preceding decoder's 1,469,934 bytes. Its SHA-256 is
`43d1413ba66c8e46e6f6031b56e535a3954da92c1160da7727320d5af0d12094`.
Ralph built it in 17.646 seconds. Retain it, the payment fixtures and native
transcript under `target/player-view-text-delivery-20260926`.

The artifact audit found that the existing provenance helper omitted the new
PlayerView, checkpoint and knowledge schema roots. The helper now hashes them;
eight provenance tests check schema-root coverage and missing-input refusal.
The original Linux package remains as evidence. A warm build writes
`client-verified` under the same fixture directory with a complete manifest;
its runtime bytes and bindings match the original. Source verification passes
against this checkout on Mac and Ralph.

The probe reuses the unchanged recipient production module with SHA-256
`c68a2c62682a6ccdadfca7d7eaab1008132747d4e1a77c1fa5e0218c9a359dac`.
Fresh native payment fixtures match it, including Lotus's new graveyard face
and premium printing while opponent hand metadata stays concealed. The work
adds no PlayerView state facts or wire command forms. Production transport,
complete graph/private-default admission and presentation publication remain
gates; cardpack compatibility stays deferred.

## Formatter checks, 26 September 2026

Ralph's isolated CoW worktree passes 107 kernel, 1,518 engine and 376 wire
library tests, strict workspace/all-target Clippy and workspace formatting.
Recipe checks cover copied and granted text, substitutions, hidden-source
suppression, grouped provenance and trigger candidates. Kernel checks cover
private-default rendering without a hypothesis, unchanged host state, stale
and cleared roots, pack replacement and the output bound.

Web typecheck and 215 tests pass, with 41 optional tests skipped. Worker tests
cover same-epoch requests, capability refusal without a worker fault, and
shutdown of a pending render. Two isolated Chrome contexts complete the
retained fallback game with six actions in 0.495 seconds. That harness checks
legacy compatibility, not live PlayerView cutover.

Four real-artifact browser consumer tests pass, including text and root-feature
decoding. This lane caught the browser's stale feature-schema-1 check; the
decoder now pins schema 2, matching the kernel's ownership-aware feature ABI.

The Linux-built recipient WASM passes native parity for text, feature bytes,
search, prepared batches and payment/announcement previews. The small fixture
renders text in 0.296 ms in an unoptimized native build and 1.913 ms in WASM.
Its WASM instance uses 5,570,560 bytes at the root and 6,881,280 bytes after
search. These fixture readings do not establish dense-position performance.

The module is 14,016,338 bytes, with SHA-256
`bd816a6816c9980af73541413338b42cedd12d741bbab83db32b661aaf58f134`.
The prior retained worktree module was 13,967,503 bytes. This comparison
includes the branch's intervening changes; it is not an isolated formatter
size experiment. Ralph retains the fixtures in
`target/player-view-text-20260926` and the module in
`target/recipient-search-wasm/vizier_recipient_search.wasm`.
Cardpack compatibility remains deferred until the unification changes finish.
