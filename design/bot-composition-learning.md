# Composition-conditioned bot learning

Status: active

19 September 2026. Build a shared evaluator whose strategy depends on both
decks, the match's legal card pool, and a changing belief about hidden cards.
Pretrain card and composition representations before competitive self-play,
then tune them for decisions and outcomes. This document specifies proposed
work; no embedding model, metagame prior, or unknown-deck posterior is shipped.

This extends [learned search](bot-learned-search.md) and supersedes its proposed
per-monster weight files as the default direction for specialization. Separate
per-deck models remain an experimental baseline. Its recorded experiments and
the [search agent](bot-search-agent.md), [recipient boundary](bot-generic-state.md),
and [checkpoint](bot-checkpoint.md) work remain applicable. Representation
pretraining can start independently; gameplay claims still require executable
coverage and recipient-limited search.

## Problem and current boundary

One shared parameter set can express many strategies if the model conditions
its evaluation on context. A fixed additive price for every feature cannot
express arbitrary interactions. Merely adding a deck score to a position score
does not fix this: the deck term is constant across choices with the same decks.
The matchup must change the value of position features or candidate actions.

The current implementation provides:

| Component | Existing capability | Missing capability |
| --- | --- | --- |
| [Token encoder](../crates/vizier-magic/src/bot_search/features.rs) | Identity, characteristics, hand size, own hand cards, selected crosses | Learned card/deck vectors and contextual interactions |
| [Linear evaluator](../crates/vizier-magic/src/bot_search/linear.rs) | Integer sum of scalar token weights | Composition-conditioned weights or nonlinear value |
| [Recipient knowledge](../crates/vizier-engine/src/recipient/knowledge.rs) | Counts, remembered membership, positions, concealed withdrawals | Probabilities over compatible contents |
| [Root sampler](../crates/vizier-magic/src/game/analysis/semantic_hypothesis.rs) | Joint hidden assignments constrained by supplied decklists and knowledge | Unknown-deck prior and posterior |
| [Evaluation observation](../crates/vizier-magic/src/game/analysis/simulation_evaluation.rs) | Viewer-limited position facts | Explicit permitted deck, pool, and belief context |

The first learning run found substantial deck recognition and poor arena
performance, with many unfinished games. That motivates within-matchup decision
evaluation, not removing useful deck information. Terminal-outcome labels can
train useful values; that run does not establish that such labels inherently
cannot distinguish good positions. Richer representations alone do not fix its
sampling, target, or measurement limitations.

## Match context: possibility and probability

Introduce a typed bot context prepared at the match boundary. Reuse the
production format and content validators; do not implement a second legality
system in the bot. Keep these inputs distinct:

- **Legal starting-card pool and construction constraints:** the pinned format,
  ruleset, cardpack, allowed definitions, quantities/restrictions, deck sizes,
  sideboard rules, and relevant variant restrictions. A sealed pool, campaign
  collection, commander, or roster may narrow possibilities only to the extent
  that the recipient is entitled to know it.
- **Deck disclosure:** exact lists where permitted, partial disclosures where
  applicable, otherwise no opponent list. Distinguish registered main/sideboard
  lists from the current game's allocation after sideboarding. Our own starting
  list and sideboard are normally exact. An available host-side list or
  collection is not automatically bot knowledge. Disclosure may differ between
  seats and games.
- **Metagame prior:** a versioned population distribution over legal deck
  compositions for the relevant format, queue/campaign, and period. Include
  archetype frequencies, variation within archetypes, source provenance,
  sample counts, collection window, and uncertainty. Archetype names are report
  labels; runtime semantics use typed identities and compositions.
- **Permitted observations:** a recipient's contiguous history, current rights,
  remembered facts, and explicit memory-completeness markers.

The legal pool constrains what could have started in a deck; the metagame weights
what probably did. The encoder receives a summary of both, so a card can have a
different strategic context when available opposing threats and answers change.
Pool membership alone does not define a probability distribution, and a legal
pool does not imply equally likely cards or equally likely decks.

Pin the pool and format policy to the actual match, including custom overrides.
Keep engine support separate from legality. A legal but unsupported card must
not disappear from the prior because the simulator cannot execute it. Report
the unsupported probability mass and follow the existing explicit admission or
fallback path. It is not permissible to claim support for the full format by
silently conditioning on the executable subset.

Starting-deck legality is not a filter on every card later present in a game.
Tokens, copied characteristics, and cards introduced by effects or outside-game
access follow production rules and permitted provenance. Account for introduced
physical cards separately; never subtract them or repeated sightings of one
card as additional starting-deck copies. Sideboarding changes the distribution
over the next game's list according to the format and available observations.

## Prior and posterior over hidden composition

Let `F` denote permitted match constraints, `M` a pinned metagame snapshot, `D`
a starting deck, `S` its starting sideboard/outside-game inventory where
applicable, and `X_t` the current joint hidden assignment, including hand,
library, face-down exile, and remaining outside-game inventory. Maintain an
approximation to:

```text
b_t(D, S, X_t) = P(D, S, X_t | F, M, permitted observations through t)

p_0(D, S | F, M) = (1 - epsilon) p_meta(D, S | F, M)
                  + epsilon p_broad(D, S | F)
```

Both prior components have support only on valid starting lists. `p_meta` can
begin with weighted roster/decklist templates and legal substitutions; a later
model can generate compositions conditioned on the format and legal pool.
`p_broad` supplies a wider distribution over valid compositions, including rare
cards and unfamiliar combinations. It should use structural deckbuilding
statistics when available, not independently fill every slot uniformly. Its
support must cover the admitted domain beyond the finite template roster.
Select smoothing and prior-strength settings using held-out calibration.

Reduce reliance on `p_meta` when its data are sparse, stale, or mismatched to
the environment. With no suitable metagame data, use the broad prior and report
the missing source. A closed roster may provide an exact population prior;
player-built decks require broader support. Win rate and deck prevalence are
different quantities: tournament winners alone do not estimate the decks a
random opponent brings.

Exact current-game main and sideboard lists collapse uncertainty about `D` and
`S`, but not about `X_t`. Registered lists alone may not disclose that allocation.
At each permitted observation, update the joint belief with production state
transitions, hard knowledge constraints, and any supported observation
likelihood. For a fixed initial state, an ordinary uniform shuffle is a
reasonable distribution over unknown order. After mulligans, selected plays,
tutors, and concealed choices, remaining zones need not be uniform.

Start with hard evidence conditioning and explicitly label any remaining
uniform-allocation approximation. Then add calibrated action likelihoods:
played or revealed cards are selected observations, not independent random
samples from a deck. Passing with mana open is soft evidence, not proof that a
counterspell is absent. Marginalize hidden choices and distinguish our own
interventions from evidence about the opponent's policy. Do not multiply by an
observation twice when rebuilding from a retained history.

A bounded weighted particle set is the first implementation target. Each
particle holds a legal deck/sideboard hypothesis and compatible joint
assignments; sample without replacement and preserve cross-zone copy constraints. Reweight,
resample, and rejuvenate with reproducible bot-owned randomness. Track effective
sample size, resampling, constraint rejection, and approximation error. A
particle set exhausting its support is not proof that the observation is
impossible: rebuild from the broader prior conditioned on all retained hard
facts, or report a typed failure. Never weaken a known fact to save a sample.

For example, suppose the prior assigns 70% to one legal archetype and 30% to
another. An unknown hand slot reflects their remaining-card probabilities and
observed play, not a 50/50 choice between archetypes and not a generic unknown
vector. An unusual revealed card may move most posterior mass to the second
archetype or to the broad component. These percentages illustrate behavior;
they are not proposed metagame measurements.

### Updating beliefs after sideboarding

Carry a match-level posterior over registered inventory and opponent tendencies
between games. At a game boundary, pass each hypothesis through a legal
sideboarding transition rather than copying the previous game's deck belief or
resetting to the game-one population prior:

```text
p_next(D', S') = sum_(D,S) p_end(D, S)
                * K(D', S' | D, S, permitted match history, F)
```

`p_end` marginalizes the previous game's hidden assignments. `K` is a normalized
distribution over legal next-game allocations. Weight swaps by matchup,
observed cards, game number, and known play/draw context when available. The
opponent's choices depend on what they could know about us; do not condition
their modeled sideboarding decisions on our undisclosed exact list or swaps as
if the opponent saw them. Any inference about their private knowledge must be
marginalized. Start with smoothed templates or broad legal swaps and learn a
calibrated transition model when suitable match data exist.

Preserve total registered copies across main and sideboard when the format
requires it; derive size and exchange constraints from the production format
policy instead of assuming fixed deck sizes or one-for-one exchanges. A known
registered inventory constrains the broad transition component too: smoothing
cannot invent extra cards. Track an uncertain registered inventory jointly with
its allocation. Our own selected swaps are exact inputs, not likelihood evidence
about the opponent. Exact disclosed current-game allocations override the
transition uncertainty.

Cards seen in game one remain evidence about available inventory and strategy,
but are not guaranteed members of the game-two main deck. Old hand membership,
graveyard contents, and library positions do not carry into a fresh game.
Initialize its zones from the new allocation under the actual setup/mulligan
rules, then update from new observations. Recompute deck, sideboard, hand, and
draw probabilities and invalidate affected context/value caches. Distinguish
the sideboard remaining during play from the registered inventory restored or
reconfigured at the next game's setup; use the match lifecycle's rules.

For example, a sideboard answer that cannot be drawn in game one can have
nonzero game-two draw probability after an unobserved legal swap. Moving a copy
into the deck also reduces the copies available to an outside-game effect in
that hypothesis. A Wish-like retrieval during a game updates the remaining
outside-game inventory and destination jointly. Neither event creates a second
copy, and the next reveal can revise both main-deck and sideboard beliefs.

## Representation hierarchy

The order to build this in, and the one constraint the learned-search
measurements put on it, are in
[composition embeddings](bot-composition-embeddings.md): a deck embedding is
the same for every candidate at a decision, so it can condition a leaf value
but must never be added to one.


### Card definitions and runtime objects

Build a learned card encoder over typed costs, colors, types, characteristics,
and ability/effect structure, preserving targets, restrictions, quantities,
conditions, and links between abilities. Keep numeric values alongside any
buckets. Compare a semantic encoder alone with one that adds a regularized
identity residual. Stable source identities bind training records; loader-time
mapping resolves them to the pinned pack's `CardDefId`. Dense pack indexes are
not portable identities across packs.

Use the same definition embedding in every zone, with separate zone, owner,
controller, knowledge, and current-characteristic inputs. Printed embeddings
do not replace derived battlefield characteristics, temporary effects, or
relations. An unseen definition can use its supported semantic structure;
unknown mechanics require an explicit coverage indicator, not a fabricated
semantic interpretation. An unseen definition and a hidden card are different
conditions.

### Decks, hands, and libraries

Encode exact decks and unordered hands as count-preserving multisets. Begin
with a small learned set encoder:

```text
z_deck = rho(sum_c count(c) * phi(card_embedding(c)), deck_size)
```

Retain count and distribution information; normalization must not make one and
four copies indistinguishable. The nonlinear `rho` is essential to interactions
beyond additive prices. Evaluate a small attention/set encoder if this
compression cannot distinguish relevant combinations. For limited-size
representations, neither sum pooling nor attention guarantees preservation of
every strategic relationship.

Represent the original deck separately from remaining resources. A spent
finisher still describes the original plan but may no longer support it.
Known hands must influence current tactics directly; they must not be hidden
inside a deck vector that stays constant throughout the game.

| Knowledge state | Encoder input |
| --- | --- |
| Exact card | Definition embedding, multiplicity, zone, knowledge tag |
| Unknown card from a constrained pool | Posterior-weighted embedding plus uncertainty and pool context |
| Partly known hand | Known members, unknown count, joint remainder belief |
| Known library membership | Multiset constraints without invented positions |
| Known top/bottom or other position | Definition and position under the zone's order convention |
| Known relative order or membership in a segment | Explicit supported relation or segment constraint |
| Unknown library remainder | Unordered residual inventory belief and size |
| Graveyard | Ordered permitted objects, positions, characteristics, and relevant relations |
| Exile | Known objects and hidden partitions, with visibility, links, and access conditions |
| Sideboard/outside-game inventory | Separate count-preserving inventory, disclosure, current access, and joint allocation belief |

For a zone `Z`, a cheap first-moment summary is:

```text
mu_Z = sum_c E[count(c in Z) | b_t] * card_embedding(c)
```

Keep known and uncertain contributions separate, with counts, a calibrated
uncertainty summary, and memory completeness. A marker may identify hidden
content, but `UNKNOWN` is not its sole representation. Likely legal cards carry
more weight than unlikely ones; impossible starting cards carry none in the
starting-deck prior.

The mean is not the belief. A two-card hand that is certainly `{A, B}` and one
that is equally likely `{A, A}` or `{B, B}` have identical expected counts but
different combo availability. Keep joint particles underneath, and compare
mean-only encoding with weighted nonlinear encodings of complete hypotheses.
In general `E[f(X)] != f(E[X])`. Use sampled contents only as explicitly tagged
hypotheses, never as factual cards in the viewer's hand or opponent's hand.

Unknown order receives no arbitrary positional encoding. Shuffle and concealed
chosen reorder discard the relevant positions but have different probability
updates. A known top card moving to hand updates both zones together. Retain
relative/segment order only where the knowledge owner supports it; extending
that owner is a prerequisite, not something an embedding can silently supply.

### Graveyards, exile, and outside-game inventory

Extend the shared card representation to every strategically relevant region.
Learn each region's contribution from context; do not hardcode a lower weight
for these regions. Recursion, graveyard resources, exiled playable cards, and
outside-game access can make them central to a deck's strategy.

Graveyards require an ordered encoding alongside any aggregate summary. Preserve
the production region's order convention, top card, and relevant relative
positions, including changes caused by simultaneous-entry choices. Do not apply
hand/deck permutation invariance to graveyards indiscriminately. Format-specific
reordering permissions come from the engine; they do not justify dropping order
that an admitted mechanic can observe.

Exile needs more than a card count or bag of identities. Encode permitted
face-up identities, face-down counts/knowledge, grouping, linked effects, return
conditions, counters, and cast/play permissions with their duration and costs
where supported. An exiled card with a usable permission differs from one with
no such access. Preserve order only where the rules expose a meaningful order
or partition relation; physical display order is not a learned signal. Unknown
exiled cards share the constrained inventory belief with other zones.

Sideboards belong to the outside-game inventory, not an invented in-game zone.
Represent their composition separately from the main deck and from the larger
format-legal pool. Wish-like effects consult production rules for which
outside-game inventory, cards, and choices are accessible in this match; do not
assume every Wish accesses the whole sideboard or the entire legal card pool.
The value path should express interactions between a Wish in hand or otherwise
accessible, available mana/timing, and eligible remaining targets. Knowing a
target exists outside the game does not make it immediately castable or drawable.
Exile remains distinct from outside-game inventory.

Reuse recipient graph rows and knowledge where supported. The current
[reference graph boundary](bot-state-coverage.md#players-in-the-reference-graph)
exports outside-game inventory only as a count. Permitted owner-side identities,
hidden exile knowledge, access relations, and executable retrieval need explicit
admission/transport support before deployment. A learned encoder cannot bypass
that boundary. Extend the shared knowledge owner for those scopes; do not build
a second visibility or identity-tracking system in the bot.

## Conditioning evaluation and search

Use a shared model with a compact context adjustment. An initial architecture
is a low-rank bilinear evaluator:

```text
c_t = context(z_my_deck, z_opponent_belief, z_legal_pool, z_meta, uncertainty)
g_t = gate(c_t)
value(o_t, b_t) = base(o_t) + dot(g_t, accumulator(o_t, b_t))
```

The accumulator contains a small vector per active position token; context
changes how its components contribute. This is equivalent to adjusting each
token's weight from shared parameters without materializing a million new
weights at each decision. Hand/library, ordered graveyard, exile, and accessible
outside-game summaries contribute to the dynamic position path, with small
nonlinear interactions where needed.
Train the card encoder, set encoder, gate, and value/policy heads together after
pretraining. Dimensions and rank are experimental choices, not fixed promises.

Aggression is an outcome to measure: changing willingness to race, exchange
creatures, spend life, commit resources, and retain answers. Do not force all
these decisions through one scalar. The same deck should be able to take a
different role against a different opponent and change roles during the game.

Compute definition embeddings offline and pool/deck summaries at preparation
or relevant context changes. Update zone order, access permissions, remaining
inventory, and knowledge summaries in each hypothetical branch, including
outside-game retrievals. Caching only root knowledge and using it unchanged
after a hypothetical draw/reveal is not correct. A root-frozen
opponent deck posterior can be an explicitly measured early approximation;
branch-local hard knowledge must still advance.

Expose permitted context through the evaluation boundary or an explicitly
bound evaluator context. Key caches by model/context identity, perspective,
knowledge state, and the existing relevant position state. Two histories with
the same board but different remembered cards must not share a value blindly.
No model input may acquire private contents, live RNG, allocation order, or
unpermitted collection information from the reconstructed or authoritative
world. Train and infer from the same recipient information contract.

Feed the same belief to search sampling and evaluation. Initially draw worlds
from the posterior and retain equal averaging over those draws. If search
instead consumes weighted particles or a different proposal distribution,
extend aggregation explicitly with normalized or importance weights. Do not
weight posterior samples by their posterior probability a second time. Keep
the root action shared across worlds and report finite-sample uncertainty.
Belief embeddings do not solve determinization's strategy-fusion problem.

The [private-belief tracker](player-view-private-belief.md) records the first
bounded broad particle owner. It defines a joint Dirichlet-multinomial model
and importance-corrects forced observation anchors, with tiny enumeration
tests. It now conditions exact sections and has a test-only weighted
recipient-root bridge. Population/broad mixture normalization and live root
integration remain; no production concentration or action likelihood has
been calibrated.

Score already enumerated complete decisions for policy ordering. Legality,
terminal values, and proof validity remain owned by the production engine and
exact search. At finite budgets even ordering can change the selected action or
whether a proof is found, so strength and proof-completion gates still apply.

Training may use an offline ML framework under the dependency policy. Shipped
inference stays small and compatible with the Rust/WASM worker. Quantized
nonlinear models are possible: specify accumulator widths, rounding, overflow
bounds, activation approximations, and operation order. Preserve native/WASM
byte parity with tests; nonlinearity does not inherently require surrendering
it. Measure total decision latency, including belief updates and encoder work,
alongside leaf cost, memory, and download size.

## Pretraining before competitive play

Tokenization defines stable typed input units; embeddings are learned vectors.
No text tokenizer is required for the typed path. A language-model embedding
table is normally learned during model pretraining; separately trained vectors
are an optional initialization, not a requirement inherited from language
models. Compare these complementary sources:

1. **Card mechanics:** reconstruct masked typed properties or effect structure,
   predict mechanical properties, and optionally align typed encodings with
   rules-text embeddings computed offline. Preserve numeric and targeting
   distinctions. Use semantic equivalence for positive pairs only when justified;
   similar prose is not proof that two effects are interchangeable.
2. **Deck composition:** predict masked card identities and counts from a
   partial deck, its legal pool, and format. Use deck co-occurrence as a cheap
   baseline. Include realistic variations and condition on card availability;
   same-color co-occurrence alone is not evidence of strategic synergy.
3. **Partial information:** predict hidden composition from masked lists and,
   when available, recipient observation prefixes. Vary disclosure, known
   membership, and order. Train calibrated probabilities, not just a single
   guessed completion. Random masking is useful pretraining but does not model
   selected reveals during play; validate and adapt on actual histories.
   Include joint main/sideboard completion and next-game allocation prediction
   from permitted match prefixes. Train on ordered graveyards and exile access
   relationships as well as hands/libraries; avoid erasing their semantics with
   unconditional set pooling or order augmentation.
4. **Engine behavior:** generate supported situations and predict consequences
   of legal decisions or short production-engine continuations. This supplies
   mechanics-grounded supervision without requiring a strong self-play agent.

Then fit values and candidate rankings from complete-decision search and play,
including the existing plan's calibrated search/outcome targets. Compare frozen
pretrained encoders, joint fine-tuning, and training from scratch. Keep identity
regularization and family ablations. There is no uniquely optimal deck vector
independent of the downstream task; retrieval or reconstruction quality alone
does not establish playing strength.

Retain typed permitted inputs or replayable recipient histories in the training
corpus, with game/match boundaries, main/sideboard disclosure and allocations,
permitted swaps, pool/prior/model identities, candidate decisions,
search completion metadata, and outcomes. Existing hashed token slots alone
cannot train a new semantic encoder. Full hidden ground truth may label an
offline belief task but must stay out of its inputs. Record unresolved and
unfinished games instead of turning them into fabricated outcomes.

## Data, artifacts, and metagame updates

Prepare metagame data offline from attributable datasets appropriate to the
target environment. Deduplicate related decklists and event records, record
sampling bias and coverage, and keep roster, constructed, and limited sources
distinct. No live network lookup belongs in a search. Public card definitions
may be available during pretraining even when those cards are absent from
gameplay training; describe that evaluation as unseen in play, not unseen in
all training.

Pin the encoder schema and weights, card identity mapping, compatible content
and format versions, pool identity, prior snapshot and generator, calibration,
sideboarding transition model, arithmetic contract, and bot RNG version.
Metagame/model versions are bot policy identities, separate from the match's
rules semantics. New population data
produce a new artifact; an ongoing game updates its posterior from observations
against its pinned prior, without silently swapping priors or learning weights
online. Persist enough recipient/belief state and bot randomness to reproduce a
decision. Bound particles, proposals, history handling, and decoder sizes; make
exhaustion and schema incompatibility explicit.

Population snapshot schema 1 is an input contract, not an inferred metagame.
It carries a cardpack hash, format-policy hash, population and source IDs,
collection dates, total sample count, and observed templates. Each template
has a label, a sample count, and sorted `(Oracle ID, copies)` rows for main
and sideboard. The loader rejects duplicate compositions and any list the
pinned construction policy would reject. Its canonical digest uses Oracle
IDs, so reordering the eligibility table does not rename the snapshot.
Unsupported-but-legal templates remain in the denominator and their sample
weight is reported separately. A source label is provenance metadata, not
proof that the sample represents the target queue; collection bias and the
broad-prior smoothing still require measured corpus work. Loading a snapshot
does not enable private-default search on its own.

Split training and evaluation by deck family, matchup, and chronology before
fitting priors or embeddings on decklists. Prevent near-duplicate lists,
reverse-seat versions of held-out pairs, and future metagame data from leaking
across splits. Use only the data available at the evaluation cutoff to construct
the prior. Report decklist pretraining exposure separately from gameplay
exposure and test stale as well as correctly matched priors.
Keep all games of a match in one split so earlier games and sideboarding labels
cannot reveal held-out later-game inventories.

## Implementation sequence and acceptance

1. **Context and corpus contract.** Add recipient-permitted format/pool and deck
   disclosure inputs, artifact identities, and replayable training records.
   Reuse `RecipientKnowledge` for hard facts. Gate: equivalent permitted
   histories produce identical context despite different actual hidden states;
   wrong content/pool bindings reject; exact-list behavior remains reproducible.

   Started. [`BotMatchContext`](../crates/vizier-magic/src/bot_search/context.rs)
   makes deck disclosure a type rather than an assumption: a seat is
   `Exact` or `Undisclosed`, and a consumer that needs every list must ask and
   handle the seat that has none. The match host now derives this context from
   immutable starting cards under a checkpoint-pinned private-default policy;
   it travels in the single recipient player view with the format-policy hash.
   The context pins the content and ruleset its dense card identities index
   and digests only what is permitted, so two matches whose disclosure agrees
   are one context however their concealed cards fall. Search and payment now
   accept a recipient-hypothesis source, with the exact-list sampler retained;
   the live kernel still refuses an unknown opponent because no prior is wired.
   The root can extract public physical-card counts and separate hand/library
   minimums. A physical card is not necessarily from the starting main deck:
   outside-game retrieval can hide its origin before it becomes visible.
   It can also reconstruct an outside-game inventory from an explicit
   hypothesis and the public count. Presented schema 5 carries starting
   sideboard disclosure separately from the main deck. Public-list search now
   puts the disclosed remaining inventory in each root when its count still
   equals the starting sideboard size. It refuses changed counts until the
   root can track cards brought into the game.
   A separate recipient-pool artifact retains the full pinned legality table,
   including unsupported legal cards;
   the recipient kernel validates its pack, eligibility and policy bindings
   once and prepares typed constraints and eligible-card sets. It can check
   complete candidate lists against those constraints; Meta's separate live
   admission still needs shared ownership and parity. A bounded population
   snapshot loader now pins source, collection window, sample counts, policy
   and pack, validates every observed main/sideboard list against that policy,
   and retains the weight of legal but unexecutable templates. The recipient
   kernel can prepare and identify the snapshot and condition its finite
   template mass on each recipient-permitted starting-list disclosure. It
   retains unsupported weight and reports zero template support as coverage
   failure, not an impossible opponent. This is cached by the permitted
   context digest; public physical cards with uncertain outside-game origin
   are not used as starting-main evidence. With a pool loaded, recipient-kernel
   view loading also checks exact disclosures against that policy and public
   section sizes without asking for hidden identities. The prepared definition
   map avoids a full legality-table scan per view. A reproducible broad
   generator now fills undisclosed sections under those constraints, with
   explicit full-format and pack-defined-match domains. The latter conditions
   on game-core creation admitting only definitions in its pinned pack; the
   former retains unsupported pool-eligible cards. The finite template
   component also has an explicit pack-defined ticket draw after admission,
   retaining the excluded sample mass in coverage. Every construction-legal
   card remains a proposal at a legal prefix, but deck-level support and
   calibration are not yet proven. It is not yet mixed with observed templates
   or conditioned on game observations. Still to do here: calibrate and
   combine the prior components, supply a replayable typed training record,
   and thread the resulting belief through search.
2. **Weighted composition belief.** Implement smoothed deck priors, constrained
   joint particles, observation updates, and explicit sampling integration.
   Gate: enumerate tiny pools to check posterior probabilities, copy counts,
   known positions, draws, and shuffles. Test unavailable/rare cards, biased
   play observations, support exhaustion, and exact disclosed lists. Report
   hidden-card log loss, Brier score, calibration, effective sample size, and
   unsupported mass against legal-pool and remaining-inventory baselines.
   Add multi-game checks for conserved registered copies, uncertain swaps,
   open-registration/hidden-allocation cases, fresh zone knowledge after setup,
   and Wish retrievals that reduce the remaining outside-game inventory.
3. **Offline representation pretraining.** Build semantic card and count-aware
   set encoders; start with mechanics and masked-deck objectives. Gate:
   held-out reconstruction/prediction improves over frequency and co-occurrence
   baselines; permutation and duplicate-count checks pass. Explicitly test
   same-mean/different-joint-belief examples and known/unknown order. This gate
   establishes representation utility, not bot strength.
   Require order-sensitive graveyard examples, exile visibility/access/link
   distinctions, and main/sideboard allocation examples with the same combined
   inventory but different available draws and retrievals.
4. **Conditioned value and policy experiments.** Compare the current evaluator,
   an additive-context control, an unpretrained conditioned model, frozen
   pretrained encoders, joint fine-tuning, and per-deck models. Hold search
   budgets and sampling policy fixed when isolating evaluator changes. Gate:
   improvements in within-matchup candidate ranking and paired play, not merely
   identifying the likely winner from the starting lists. Include fixtures
   where changing opponent composition or revealing an answer should change
   the decision; verify actual decisions rather than interpreting vector axes.
   Start these strength experiments after the
   [bot-view v1 milestone](player-view-unification.md#bot-view-v1-milestone-before-strength-work)
   fixes their input and action semantics, using its covered fixture domain.
   Broader play claims wait for recipient-search coverage. Card/deck pretraining
   in step 3 can proceed before that gate.
5. **Recipient search and browser integration.** Measure the complete system
   with posterior sampling, updated branch knowledge, and browser budgets.
   Gate: native/WASM parity, no hidden-information leakage, maintained current
   proof/puzzle coverage, bounded latency/memory, and paired arena improvement
   with confidence intervals. Omniscient-root results remain diagnostics.

Evaluation must separately cover unseen pairings of known decks, held-out
decks/families, cards unseen in gameplay, metagame shifts, unexpected legal
cards, and open/closed decklists with progressive reveals. Measure post-sideboard
belief calibration separately, including unfamiliar swaps and unavailable
outside-game targets. Include recursion, graveyard-order, exile-access, and
Wish-like decision cases where the production engine supports them. Report both
population-weighted results and balanced matchup slices so a common easy
opponent cannot hide a rare failure. Use paired seeds and swapped seats;
predeclare comparisons and report unfinished/faulted games and omissions.
Require the existing learning plan's completion-quality gate before strength
claims, then an interval above parity under equal deployed budgets. Choose
representation sizes and prior settings on validation data, not the final arena.

The first implementation milestone is the context/corpus contract followed by
weighted belief inference. Card pretraining can proceed alongside that work.
Representation or prior quality must earn a strength claim through the later
gates; this plan changes neither the current shipped policy nor engine coverage.

## Research basis

- [Deep Sets](https://arxiv.org/abs/1703.06114) provides the starting architecture
  for permutation-invariant composition encoding with learned aggregation.
- [Set Transformer](https://proceedings.mlr.press/v97/lee19d.html) supplies an
  attention-based alternative for interactions within a set.
- [FiLM](https://arxiv.org/abs/1709.07871) demonstrates feature conditioning;
  the low-rank composition-conditioned evaluator above is a Vizier proposal.
- [MTG-card2vec](https://github.com/afreefaw/MTG-card2vec) demonstrates card
  embeddings learned from decklist co-occurrence.
- [MTG text embeddings](https://github.com/minimaxir/mtg-embeddings) demonstrates
  offline encoding of card mechanics text. It does not establish play quality.
- [Attention Is All You Need](https://arxiv.org/html/1706.03762v7) distinguishes
  learned token embeddings from the tokenization and positional inputs.

These references motivate experiments. None establishes that the proposed
combination is optimal for Magic or meets Vizier's deployed search budget.
