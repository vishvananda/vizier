# Private-default composition belief

Status: active

This work belongs to [PlayerView unification](player-view-unification.md).
The [composition-learning strategy](bot-composition-learning.md#prior-and-posterior-over-hidden-composition)
permits a broad-only prior when population data are missing and hard-evidence
conditioning before calibrated opponent-action likelihoods. General private-deck
search follows production cutover under the
[release-first scope](player-view-cutover.md#main-integration).
Finish current observation/privacy defects that affect that release, but do not
finish this probability program as a prerequisite for human play. Dated gate
statements below describe the earlier combined search/release milestone.

## Broad probability owner, 27 September 2026

`recipient_belief.rs` now owns a declared symmetric Dirichlet-multinomial
model over joint starting main/sideboard compositions. A caller supplies a
positive rational per-card pseudocount; we have not selected a production
concentration or claimed calibration. The model hash binds the concentration,
pack, construction policy, candidate domain, ante admission and arithmetic
version. Equivalent fractions and reordered artifact rows preserve the pin
and proposal stream.

The sampler reuses the typed pool and whole-deck construction owner. It can
sample the full-format research domain, including unsupported Oracle cards,
or the pack-defined match domain. The latter has a separate public admission
condition. The reported unsupported-card count remains a count, not an
estimate of excluded probability mass.

The owner accepts unknown sizes or exact disclosed sections and necessary
physical-copy lower bounds. Its sideboard-origin budget requires established
provenance. Balanced outside-game exchanges and generated cards still need
adapters before a live query can trust those bounds. We have kept this
owner outside `request_decks`; private-default queries still refuse an
undisclosed deck rather than run a proposal as a posterior.

## Proposal and correction

For a deck with main counts `m_c`, sideboard counts `s_c`, sizes `M`, `S`,
`N = M + S`, `K` candidate identities and per-card pseudocount `alpha`, the
raw model assigns this joint multiset mass:

```text
p(D) = M! S! / (K alpha)_N
       * product_c (alpha)_(m_c+s_c) / (m_c! s_c!)
```

`(x)_n` denotes a rising factorial. We condition this model on the pinned
construction and admission rules. Pool eligibility does not imply uniform
legal decks or competitive deckbuilding.

To reach rare hard observations without waiting for an unconditional draw,
the proposal anchors their multiset `r_c` in `R = sum r_c` slots. It chooses
the anchor slots uniformly among assignments with at most `B` sideboard
slots, shuffles the observed identities across those anchors, then fills the
remaining slots from the Polya urn with concentration `alpha + r_c`. It
checks the complete list after the draw. Pruning individual slot choices by
legality would require further proposal normalizers.

We correct the proposal with the following quantities:

```text
V = sum_(k <= B) choose(M, R-k) choose(S, k)
O = R! / product_c r_c! * product_c (alpha)_(r_c) / (K alpha)_R
Z(D) = sum_(a_c, sum a_c <= B)
       product_c choose(m_c, r_c-a_c) choose(s_c, a_c)

q(D) = p(D) Z(D) / (V O)
w(D) = p(D) / q(D) = V O / Z(D)
```

The bounded log-space polynomial for `Z` joins origins across card identities.
It does not assign separate sideboard budgets to each card. `O` describes
our anchor proposal; multiplying by `w` cancels that sampling bias. We do
not treat a player's chosen reveal or play as an independent random deck draw.

For example, a two-card pool with `alpha = 1` and a two-slot main deck assigns
equal prior mass to `AA`, `AB` and `BB`. Requiring at least one `A` leaves
equal conditional mass on `AA` and `AB`. An anchored proposal draws `AA`
twice as often. Averaging those proposals would introduce a second
observation likelihood; the correction restores the equal target mass.

## Finite particles and resource bounds

The rebuild samples up to the configured number of raw proposals, rejects illegal lists,
then normalizes the accepted importance weights. It reports proposal and
rejection counts, effective sample size, and a joint-mass estimate with its
Monte Carlo standard error. Rejected proposals contribute zero weight to
that estimate. The joint mass is `P(hard evidence AND admission)` under the
raw Dirichlet model; it is not the evidence probability among legal decks.
The finite self-normalized particle set has sampling error and does not prove
complete support. A future search source must resample its weights before
using today's equal-world averaging, or use weighted aggregation.

The owner caps a rebuild at 512 proposals and one million polynomial steps,
with at most 500 starting cards. Work exhaustion and finite proposal
exhaustion have distinct typed errors. Neither relaxes an observed fact.
Preparation and sampling belong at the root. No rollout node parses a
catalog, recomputes the belief or reads the match RNG.

## Exact disclosures and weighted roots, 27 September 2026

`disclosed_evidence` validates exact sections through the shared construction
owner and retains their canonical Oracle multiset. For one exact section `E`,
the unknown section follows the Dirichlet model conditioned on `E`; its Polya
base includes the disclosed copies. A log-space dynamic program sums the
ways an observation can originate in the exact section or the unknown one,
subject to the shared sideboard-origin budget. The sampler chooses an origin
allocation through that polynomial, then fills the remaining unknown slots.

For the same embedding count `Z(D)` defined above, let
`T = E[Z(D) | E]`. The conditioned proposal and raw-model correction are:

```text
q(D | E) = p(D | E) Z(D) / T
w(D) = p(E) T / Z(D)
q(D | E) w(D) = p(D), for compositions with the exact section E
```

The correction retains `p(E)` in the joint-mass estimate. Future mixture
conditioning needs that factor; dividing it away would change component
weights. A caller must distinguish an opponent disclosure from our own
chosen list: our list is an exact input, not likelihood evidence about an
opponent population. The root fixture uses no population mixture.

Two known sections collapse the composition to one particle; a size-only
empty section has one known empty multiset. The sampler
checks the copy bounds once and preserves the raw multiset mass. Hidden-zone
allocation remains uncertain; each root can still deal its own independent
hypothesis. The work budget now covers conditioned preparation, backward
origin sampling and the existing embedding calculation. The internal
evidence/proposal stream domain is version 2; the model distribution and
deployed gameplay ABI/schema numbers have not changed.

The test-only `WeightedFixtureSource` prepares beliefs from the decoded
PlayerView's context and recipient checkpoint. It draws one composition per
seat per world and passes its admitted definitions to the existing hidden-zone
dealer. It has no host reference, actual opponent list or match RNG.
It refuses a changed root graph and does not retry composition draws after
an allocation failure. Retrying until reconstruction succeeds would favor
compositions with easier allocations.

Sixteen independently seeded worlds reconstruct and re-export the same
recipient graph across two hosts whose private opponent lists differ. These
are fresh no-sideboard fixtures, before play; the bridge remains test-only.
It does not prove complete provenance, full games, live kernel integration
or private production delivery.

## Verification and remaining work

### Creation evidence, 27 September 2026

The provenance review found a missing primitive: `ObjectCreated` can put an
outside-game card into a hand without a zone-change predecessor. The old
knowledge source emitted no entry. A Ring of Ma'rûf regression retained one
hand card while the engine had two.

The source now emits a creation entry with no library origin, or a library
insertion without a disclosed position. `capture_recipient_knowledge_batch`
replays the next trusted native batch from its exact base and evaluates
disclosure after each event. It shares the bounded replay and hash checks
with rules-history capture. A later move in the same batch cannot substitute
its final location for the creation's disclosure. The legacy post-batch
adapter rejects a library creation whose later events prevent event-time
validation. See the [capture evidence](player-view-history-reconstruction.md#creation-aware-knowledge-capture-27-september-2026).

This fixes committed knowledge inputs. Game-core now retains a match-owned
knowledge fold for each recipient and publishes it in the same PlayerView.
The [retention tracker](player-view-history-reconstruction.md#match-owned-knowledge-retention-27-september-2026)
records checkpoint and reconnect behavior. A library-origin link records
which library supplied a hand card, without proving starting-main origin.
Ownership transfers, balanced outside-game exchanges and created objects in
hidden zones still need recipient-permitted provenance and root allocation.
Private queries retain their undisclosed-deck refusal.

### Concealed library movements, 27 September 2026

The history review exposed a privacy leak after a one-time library reveal.
The source published the old index of a secretly selected card. The fold
looked up that remembered position and identified the selected card in the
opponent's hand. A later shuffle cleared positions but retained the leaked
hand definition. Choosing a different card also changed the recipient cursor.

`WithdrawUnpositioned` and `InsertUnpositioned` now carry permitted
definitions and counts without private indexes. The fold clears stale
positions, retains membership and uses one shared withdrawal allowance for
an undisclosed selection. It can attribute that allowance after a permitted
disclosure. The source orders concealed withdrawal/entry groups and
insertions by disclosed facts. It orders remaining hand departures and
entries by the same rule; hand storage and chosen insertion order do not
enter the cursor digest.

`CardsDrawn` uses a separate top-draw contract. A remembered top card still
identifies an ordinary draw without a current reveal right. The direct draw
adapter rejects a non-top withdrawal. Generic moves and creations lack
recipient-specific placement evidence, so they keep membership and conceal
positions even if the rules could permit a participant to know them.
The [typed placement slice](#typed-library-placement-evidence-27-september-2026)
now covers the two ordered-return producers. Finish the other placement
families before complete private admission. Reconstruct these facts from
permitted primitive history; do not infer visibility from the native index.
Cross-zone stock correlations and physical provenance remain open.
Retained snapshots omit knowledge grants. For a whole-hand return, the source
now captures current granted definitions before the event and transfers that
inventory without attaching it to a concealed order. Finish the transfer ledger
for expired grants, other destinations and partial movements before claiming
complete admission. A hidden subset selection must not identify which
remembered copy left from a native object ID.

These are native observation operations. The published checkpoint fields and
deployed gameplay protocol numbers remain unchanged. Preserve the existing
canonical tags and append tags for the new operations.
Before adopting this contract, rebuild any retained fold from the leaking
source against trusted primitive history, or retire that match. Restoring a
trusted checkpoint cannot identify facts that the old source leaked.

Verification: 2,207 Linux library tests pass: 1,625 engine, 182 game-core and
400 wire. Seven added tests cover hidden-choice/checkpoint equality, secret
return order, canonical withdrawal/entry groups, non-top draw rejection,
unpositioned operation soundness and atomic errors. The 200-seed operation
sweep includes the new movements. The original selected-card leak fails
before the fix. Strict workspace/all-target Clippy and formatting across 68
Rust roots pass. These checks do not prove complete private search;
the slow card compatibility corpus remains deferred.

Fresh Linux main and recipient-only release artifacts pass the main ABI
check and native/WASM search, payment, history-admission and two-owner
publication probes. ABI 10, recipient ABI 7 and graph schema 90 remain
unchanged. The recipient build retains its two existing unused-field warnings.
Ralph's Node 22 build lacks TypeScript support; the host probe ran there after
the existing esbuild dependency bundled its unchanged source. The native
privacy regressions establish the secret-choice boundary; these WASM probes
exercise the retained runtime fixtures, not full private games or all placement
families. Retain `choice-main.wasm`, `choice-recipient.wasm` and the generated
`choice-fixtures` beside the logs as build evidence.

### Typed library placement evidence, 27 September 2026

The shared draw-then-return evaluator and ordered-zone-move resolver now retain
`LibraryPlacementEvidence` in the native zone transition. The producer declares
a public insertion edge and either public order or the choosing player. The
canonical reducer checks the active player-library topology and each insertion
step's index. The evidence does not disclose a definition. Replacements that
redirect a move discard the original placement evidence.

The knowledge source preserves the chooser's positions. Other recipients get
blind insertions at the public edge, followed by a canonical inventory group
for permitted retained definitions. For an entire hand returned to its owner's
library, committed capture also checks current grants before the move removes
them. It shares this event-time evidence with hand departures and library
insertions. A partial secret selection receives no per-object grant evidence.
The regression covers top/bottom twins, compact fold restore, and a reveal
earlier in the same native batch. Its pre-fix result loses both returned cards.
Expired grants and the other transfer families still need the ledger above.
`InsertedMembers` adds that
inventory without attaching it to the concealed order or erasing unaffected
positions. Mixed or unannotated insertion groups retain the membership-only
path. This covers public top/bottom groups; it does not authorize a private
partition between edges or cover the other movement/creation producers.

The regression also exposed private order through primitive history: departure
capture allocated snapshot anchors in native request order. Capture now orders
simultaneous departures by the recipient's issued handles before allocating
anchors. The pre-fix test returns different public history for opposite secret
orders of the same two graveyard cards. Knowledge and history must both agree
after the fix.

Private state codec 57, event codec 38 and hash profile 38 retain and commit the
evidence, including execution prefixes. Keep older games on their pinned
runtime. Their indexes cannot recover the omitted disclosure permission, and
no upcaster exists. The profile-37 frozen vector remains. Public gameplay,
PlayerView, graph and WASM ABI versions stay unchanged; this branch does not
deploy a replacement runtime.

The native witness is copyable and optional. Reducer validation returns before
building a size map for unannotated batches; annotated batches read counts
without cloning zone contents. Recipient history captures these primitives at
the export boundary, not inside each bot rollout. Dense-board performance and
complete private search remain separate gates.

Linux checks pass 2,224 native library tests, including the new placement,
transfer and private-codec cases. The focused recipient run passes 123 cases.
The granted-hand regression fails before the fix with zero remembered returns
instead of two. Keep the logs under `target/cutover-check/library-*` in the
dedicated Ralph checkout. No new WASM build or browser/full-game run belongs
to this slice; those remain consolidated cutover checks.
Strict workspace/all-target Clippy, 68-root formatting and the structure check
pass with this source/codec slice.

The source still needs an event-time authority audit for controlled-player
order and retained-snapshot disclosure. A post-event control grant cannot grant
access to an earlier secret choice. This belongs to C2 current privacy, not the
deferred probability model. Keep production view mode disabled until that audit
and the other current-fact gaps have evidence.

### Hidden-zone conditioning, 27 September 2026

The retained-memory regressions exposed two errors in the old dealer. It
treated remembered multiplicities as current guarantees despite unassigned
departures, and its greedy anchors excluded permitted allocations. A hand
that once contained `A` could still contain `B` after a concealed departure;
the dealer sampled only `A`. A three-card library remembered as `AABB`, with
one concealed draw, refused a root that the knowledge component permitted.

The dealer now conditions labelled-copy allocations on each zone's shared
withdrawal allowance. For one fixed composition and opaque assignment:

```text
sum_c max(0, remembered_c - allocated_c) <= withdrawn
allocation weight = product_c choose(free_c, free_hand_c)
```

It pins exact positions before counting, then samples these integer weights
and shuffles the free positions within each zone. Current rights, visible
hands and pending library inspections remain hard constraints. The root
retains the original grants; temporary inspection does not create a new
grant. Per-card composition floors subtract the withdrawal allowance, while
the dealer checks the stronger joint deficit bound.

These floors remain necessary conditions on a candidate composition. With a
remembered `AABB` library and one withdrawal, `ABCC` meets the per-card floors
but cannot supply a permitted three-card library. Composition admission now
has the deterministic support check described below. It must not retry
composition draws after allocation failures.

The sparse dynamic program uses exact integers through 2,048 combined hidden
cards. It caps retained states at 100,000, transitions at one million and
count-word work at 20 million. The integer ticket sampler caps rejection at
128 attempts. Exhaustion returns `WorkBudget` without weakening evidence.
Unconstrained free zones use a shuffled partition without the polynomial;
forced compositions also bypass counting.
Preparation runs at a sampled root, outside reduced rollout nodes.

The hypothesis RNG domain is version 2. Gameplay identity, engine rules and
published protocol/schema numbers do not change. Opaque matching still uses
a bounded augmenting-path proposal; we have proved conditional uniformity
given that assignment, not uniformity of the joint opaque/hidden allocation.
Joint opaque-allocation likelihoods remain a private-search gate. The hard
knowledge constraint makes no calibrated observation-action likelihood claim.

Verification: 2,195 Linux library tests pass across engine, game-core and
wire, with 15 added tests. The small-pool oracle enumerates labelled hand
subsets and checks terminal integer masses; it also tests sampled support,
including the forced and unconstrained paths. Native event-time capture
feeds 32 independent roots after a full reveal, shuffle and concealed draw.
They preserve the knowledge, re-export the same recipient graph and leave
the match RNG unchanged. Existing library-search coverage checks that current
inspection survives a prior-withdrawal allowance.

Strict workspace/all-target Clippy and formatting pass. A fresh optimized
recipient-only WASM build passes the existing ABI, resource, text and payment
probe plus exact native/WASM response bytes for two withdrawal-conditioned
worlds. That fixture synthesizes conservative retained knowledge from its
disclosed lists; the native capture test checks the production source.
This does not prove private belief weight parity or large-integer WASM vectors.

The 60-card root probe prepares and validates 1,000 worlds in 287 ms without
constraints and 4,340 ms with retained membership, in an unoptimized Linux
test build. The conditioned two-world WASM search takes 48 ms, including its
search work; it is not an allocator-only measurement.
Slow card compatibility remains deferred to consolidation.

### Joint current-zone admission, 27 September 2026

`BroadHardEvidence` binds a deterministic composition predicate to a canonical
root pin. It shares the rebuild's work allowance with proposal preparation
and importance accounting. A proved contradiction contributes zero weight;
work exhaustion aborts the rebuild. The accepted weights remain `p(D)/q(D)`
and the mass estimator keeps the raw proposal count as its denominator.
There is no retry-until-dealable proposal and no extra allocation-volume
likelihood. Adding a hard condition leaves the unconditioned API's stream
unchanged within the same belief-model version.

`hidden_zone_allocation_support` checks the same current library/hand
constraints as the labelled-copy dealer. It uses a boolean dynamic program
without RNG, binomial weights or retained prefix layers. Both paths share
cardinality bounds and deficit checks. A test-only, main-only adapter uses
this condition before resampling weighted roots. It does not enable live
private queries or establish physical provenance for production matches.

Current-zone feasibility is not complete historical feasibility. Suppose a
recipient saw an entire `AABB` library, then a shuffle and one concealed draw
into an empty hand. The library component has count three, remembered `AABB`
and one withdrawal. Together with an unknown one-card hand, those components
permit `AAB` in the library and `C` in hand. The actual history does not: no
copy left the combined inventory. Hand lineage can identify the source, but
its conservative origin upper bounds do not encode every joint constraint.
Do not treat this predicate as proof of all recipient history. Complete
correlations, introduced-card provenance, outside-game exchanges and joint
opaque allocations remain admission gates. Their compact facts must also be
recoverable from recipient history, without replay in rollout nodes.

Verification: 2,200 Linux library tests pass across engine, game-core and wire.
Five added tests cover hard rejection and raw proposal accounting, exact-list
contradictions, shared work, tiny-model probability mass and independent
weighted roots. The labelled-copy oracle also checks boolean support.
Strict workspace/all-target Clippy and formatting pass. Evidence is under
the hidden allocation validation checkout on Ralph.

### Cross-target probability arithmetic, 27 September 2026

The standalone probability vectors exposed host-math rounding differences
at concentration `1/3`. In one unconditioned vector, native and WASM returned
the same compositions and resampled roots, but 77 particle floating fields
differed. ESS was `96.14993306559577` versus `96.14993306559579`. Passing
integer-concentration vectors did not prove general weight parity.

The owner now uses `libm` 0.2.16 with software math forced for log, exp and
log1p. The exact implementation is pinned in belief-model version 2.
This changes bot-owned proposal and resampling streams; it does not change
gameplay RNG, PlayerView schemas, engine identity or command protocols.
The analytical Dirichlet model and importance correction remain unchanged.

The hosted service's `check-recipient-belief-wasm.sh` checks native/WASM byte equality
of compositions, raw log weights, normalized weights, diagnostics and
independent resampling. It also checks typed contradiction/work exhaustion.
The matrix covers concentrations `1` and `1/3`, joint current-zone admission
and an exact main with private sideboard. The extra WASM export exists only
in the example: do not ship that test artifact as a runtime bundle.

Verification: all 20 Linux native/WASM vectors match byte-for-byte across
334,964 compared bytes. The isolated test module uses 31,719,424 bytes of
linear memory and enforces a 512 MiB ceiling. Its per-vector timings include
decoding the pack and public pool again; they are not cached production
rebuild measurements. The 2,200 library tests and strict workspace/all-target
Clippy pass after the math change. Both main and recipient-only WASM targets
compile; the latter retains its two existing unused-field warnings.
A seed-sensitive exhaustion test now fully
anchors a legal deck instead of depending on the first proposal being legal.
The failing host-math artifact, corrected build and vectors are retained in
the hidden allocation validation checkout on Ralph.
Full-game/private-search parity and wider integer-allocation vectors remain
separate gates; slow card compatibility is still deferred.

### Probability checks

An independent oracle enumerates labelled sequences and anchor masks for
tiny joint main/sideboard decks. It checks model normalization, proposal
normalization and `q(D) w(D) = p(D)` for supported compositions. Cases cover
duplicate observations, multiple observed identities, empty evidence,
several sideboard budgets and concentrations `1` and `1/3`. The 500-card
case checks log-space arithmetic and typed work exhaustion.

Pool-backed cases cover rare-copy proposals, both possible starting origins,
row-order reproducibility, full-format unsupported cards, non-ante main-deck
rejection with sideboard support, impossible construction draws and a fully
anchored main deck. These tests validate this probability owner, not a
private hosted game or a full bot rollout.

Verification for the initial probability owner: 164 game-core library tests pass on Linux,
including 12 new belief tests. Workspace/all-target Clippy passes with
`-D warnings`; the format check covers 67 Rust roots. Both main and
recipient-only WASM targets compile. The recipient-only check retains its
two existing unused-field warnings. We have not claimed native/WASM belief
output parity or run the deferred card compatibility corpus.

The exact-disclosure extension passes 173 Linux library tests and strict
workspace/all-target Clippy. Nine added tests cover exhaustive exact-section
normalization, backward origin draws, shared work limits, full-disclosure
collapse, combined copy limits, disclosed sideboard attribution and the
weighted-root privacy/scope fixtures, with bit-identical weights after pool
rows and disclosed-list order change. Formatting passes across 67 Rust
roots, and both main and recipient-only WASM targets compile. This is not
native/WASM output-parity evidence.

Before enabling private-default search:

- Complete recipient-knowledge conditioning and provenance for introduced
  cards and outside-game exchanges. The exact-section probability owner now
  covers main-only, sideboard-only and full disclosure.
- Bind population and broad components to declared sources and parameters.
  Estimate or compute the broad legal/evidence normalizers needed to mix
  components, report missing population data, and test mixture probabilities.
- Materialize and re-export independent roots from the weighted belief.
  Preserve cross-zone copies, ordered knowledge, retained history and branch
  updates; label uniform hidden-allocation and hard-only likelihood assumptions.
  Replace or retire the unweighted proposal source during that integration.
- Add native/WASM determinism vectors, hidden-twin tests and fresh private
  full games. Measure rebuild latency, ESS, support exhaustion, memory and
  rollout throughput before choosing production limits or concentration.
- Complete the other graph, transport, text, Manabrew and history gates in
  the unification plan. Leave slow card compatibility tests for consolidation.

Linux test/lint evidence for the initial probability owner lives under
the broad belief validation checkout on Ralph.
