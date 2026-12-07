# Bot-owned engine analysis

Status: active

The [implementation plan](bot-simulation-engine-plan.md) owns the proposed
interfaces, milestones, source layout, test gates and independent release path.

The Rust observation/export boundary and
[restricted combat analysis V2](bot-analysis-v2.md) are implemented. V2 imports
permitted facts into an independent query context and shares production blocking
predicates, with an optional WASM transport. Broad state reconstruction, worker
policy integration and simulation remain unimplemented; V4 continues using its
released heuristic.

The Adventure opponent should eventually use a separate instance of the same
production rules engine to evaluate lines. It must learn only what its player
is allowed to know. This is a distinct boundary from the authoritative engine
providing legal action offers for the action currently being chosen.

## Existing capabilities and gap

The no-import Game WASM can already be instantiated a second time. Each instance
has independent linear memory and resident state. `GameCoreHost.create` creates
an ordinary game from ordered decks and setup; `restore` imports a complete
trusted checkpoint. Neither accepts a public observation or partial state.

A checkpoint is **not** an analysis observation. It contains hidden hands and
library order, private random state, original state/history, private choices,
continuations and authoritative identities. Sending it to a bot and restricting
which queries the bot runs would not preserve the information boundary. Do not
clone, partially scrub, or hand this trusted serialization format to a bot.

The current `RenderModel` has visible definitions, controllers, P/T, damage,
tapped/phased state, counters, colors, attachments, visible zones, turn, combat,
legal offers and decisions. It is intentionally a presentation projection,
not a lossless public rules-state representation. In particular, reconstruction
cannot reliably recover all of these from the current model:

- Effective type/keyword and rule restrictions as typed mechanics; rendered
  rules text is display data and must not become a parser input.
- Copy values, face state, granted abilities, chosen colors/types/values,
  attachment relationships with their semantic roles and linked public choices.
- Public continuous effects, timestamps, durations, dependencies, replacement
  and prevention effects, and which information about their sources is known.
- Public stack choices/targets, turn history needed for attack/untap rules,
  action/flow context and public delayed triggers.
- Distinctions between unknown identities, publicly known cards in hidden zones,
  identity lost after shuffling, and facts known only to this bot player.

A board assembled from printed definitions and displayed P/T can be a useful
approximation. It cannot claim exact broad-Revised rules behavior: two public
positions with identical rendered cards may have different temporary effects.

## Proposed boundary

Introduce a dedicated, versioned rules observation contract owned by the engine,
separate from HTML rendering and trusted checkpoint serialization. It carries
state facts rather than precomputed tactical answers. The bot owns an analysis
session and asks its own production engine instance questions about those facts.

Conceptual lifecycle (names are proposals, not callable exports):

1. `createAnalysisSession(module, cardpack, viewer)` instantiates the pinned
   production Game module once in the bot worker. Reuse the compiled module
   when available; acquire the cardpack through the existing pinned asset path.
2. `loadObservation(observation)` validates schema, pack, player, revision,
   public object references and semantic completeness. It replaces only the
   bot's analysis state and returns supported query capabilities/unknowns.
3. `queryCombat(position, hypothesis)` invokes the production characteristic
   and combat queries locally. Results reference observation handles only.
4. A later `forkHypothesis`/`simulate` boundary applies legal commands to an
   explicitly sampled information-set completion. Rollouts have a deterministic
   bot-owned seed, a work budget and cancellation; they never mutate the match.
5. Close the analysis session with the bot worker. Saved bot continuation stores
   policy/belief identity, not authoritative state. Restore reconstructs from a
   new permitted observation and preserved public knowledge.

Keep import/query pure: no account, match journal, campaign inventory, network,
clock or live Game worker handle is available to the analysis instance. Actual
intentions still go through the normal authoritative command validation.

## Hidden information and incomplete semantics

Unknown cards are typed unknown slots with zone/count and permitted knowledge,
not real hidden definitions and not fabricated basic lands. Current-board
queries may proceed when the missing information cannot affect the requested
answer. If a relevant mechanic or source cannot be represented safely, return
an explicit indeterminate result/capability exclusion.

A rollout needs complete hypothetical identities for unknown slots. Sample them
from a declared belief model and legal pool using an independent seed; do not
use the real game RNG seed or hidden deck order. Mark hypothesis-dependent
results as such. A single determinization is not a solved hidden-information
strategy and can produce strategy-fusion errors; future self-play work owns
belief aggregation and policy quality.

Export only allowlisted public semantic state, including legitimately revealed
private facts for the authorized viewer. Do not serialize private effects and
then remove their apparent card names: choices, target references, timings,
last-known snapshots and record payloads can also disclose secrets. Unknown
sources/effects need explicit opaque representations and dependency handling.

## Bounded implementation sequence

First define the observation/import contract and privacy tests. Implement a
narrow, advertised board-query subset using the existing production engine,
with indeterminate results outside its semantic coverage. Printed creatures,
lands and ordinary public counters are a possible first domain; attachments,
copies and temporary effects require their actual typed semantics before the
domain widens. Absence of visible text is not proof that no such effect exists.

Then add complete public effects and knowledge lifetime, followed by safe
hypothesis completion and bounded command simulation. Do not infer support for
all Revised cards merely because they compile into the same cardpack. Normal
clients need not receive analysis data; an optional bot analysis channel can
carry permitted facts while retaining the normal projection contract.

## Required acceptance

- Two authoritative games differing only in hidden identities/order/private RNG
  produce identical permitted observations and deterministic current-board
  answers for the same public position.
- Reveal, shuffle, copy, aura, temporary grant/restriction, continuous effects,
  linked choices, prevention and delayed-trigger cases either round-trip their
  permitted semantics or return an explicit unsupported/unknown result.
- Reconstructed queries match production queries for declared supported cases,
  including flying/reach, landwalk/protection, block capacities and restrictions.
- Hypotheses contain no true hidden-state input; unsupported hidden-dependent
  mechanics cannot accidentally return an exact answer.
- Analysis forks cannot change the live journal, state hash or campaign receipt.
  Cancellation/reload and bounded memory/work survive worker scheduling.

## Measured feasibility

On the retained local Game artifact, the module is 10,035,324 bytes. A local Node
probe compiled it in 29 ms, instantiated it in 1 ms, and observed 1,245,184 bytes
of initial memory with zero imports. Memory grows with cardpack/state; these
figures are an initial-instance observation, not a browser memory or search
benchmark. There is no existing public-state import/analysis export.

The runtime cost is manageable. A safe broad-Revised semantic import is the
substantial work: it should be developed as a dedicated engine feature with the
privacy and parity gates above, rather than attached to a small tactical patch.

## Implemented first boundary

`MagicEngine::observe_for_analysis(PlayerId)` returns an
`AnalysisObservation` or `InvalidAnalysisViewer`. Only a player in the selected
active game is accepted; zero, unrelated IDs and an absent player are rejected.
The method uses the production visibility owner and characteristic projection;
it does not build action offers or tactical previews and never copies a trusted
checkpoint. It is a read-only native Rust boundary, with no Game WASM export or
live bot integration yet.

`vizier_magic_wire::encode_analysis_observation` writes the separate
`vizier.analysis.v1.Observation` Protobuf message. It is not carried by normal
Browser-Game frames and cannot be imported as a trusted checkpoint. No existing
schema version, client model, renderer or replay format changes. The serialization
adapter depends only on the observation value; it cannot access engine state.

The allowlist includes the pack hash, viewer, public turn ordinal/phase/step,
player life totals, visible battlefield identity/current owner/controller,
tap/phase/face state, P/T, damage, semantic counter IDs and effective colors.
It also includes loose-card counts and currently permitted known identities in
hand, library, graveyard, exile and ante. Team/flow regions, nested containers,
stack contents, attachments, copies/effect semantics, mana/payment details,
turn history and knowledge provenance are omitted. Counts follow the ordinary
public loose-card count; they do not pretend to describe nested containers.

All card collections are unordered multisets, even normally ordered zones.
Visible facts are sorted before fresh sequential `AnalysisHandle` values are
assigned. Handles have meaning only inside one observation: they are not action
handles, library positions, lineage or identity across snapshots/viewers. Equal
facts therefore get equal canonical output despite different allocation IDs.
There are no edges between cards in V1; that omission is deliberate rather than
an implication that no attachment/copy/stack relationship exists.

Knowledge queries may expose legitimately revealed identities in otherwise
hidden zones. Those identities join the unordered known multiset, without their
actual positions. Every remaining slot is `AnalysisCardSlot::Unknown`, carrying
no definition, identity, current owner or original-component provenance. A zone
owner is the public zone owner, not the inferred owner of each unknown card.
Face-down zone identities are uniformly omitted, even when their owner knows
them. Face-down battlefield identities follow the ordinary viewer projection.

No authoritative revision, event sequence, match ID, private RNG or history is
exported. A future caller can attach its own observation sequence. In particular,
a private reducer history cannot alter an observation cursor or admission reason.
`simulation_admission()` always returns `PublicSemanticsIncomplete`, including
on an apparently empty/simple board; the same reason is encoded on the wire.
There is no successful simulation admission that a consumer can misinterpret.

## Validation of the first boundary

Focused native tests cover allocation/private-history twins, visible counters,
read-only export, viewer-scoped reveals and loss of knowledge, unknown owner and
component provenance, face-down zone identities, and uniformly unavailable
simulation for simple and unsupported positions. A multi-card library test
moves two distinct revealed cards among three unknown slots and requires the
complete observation to remain identical. Wire tests compare entire encoded
messages across hidden twins with different private definitions, RNG, match
identity and known-hand allocation order, including all handles/counts/reasons.
Executed verification: six native privacy tests and two complete wire-envelope
tests pass with `CARGO_BUILD_JOBS=2 cargo test --locked -p vizier-magic
-p vizier-magic-wire --lib analysis`. The required
`CARGO_BUILD_JOBS=2 cargo clippy --workspace --all-targets -- -D warnings` passes,
including the workspace structure check. Formatting, whitespace and the
canonical client WASM source-manifest check pass. No WASM bundle was rebuilt,
no browser or production behavior was changed, and no rollout was performed.

## Next import slice

A future engine import must not consume V1 as if it were complete state. Define
a separate semantic observation/admission contract for typed public effects,
copy values, attachments and links, public timing/history, flow context and
knowledge lifetime. Admission reasons themselves must be information-set safe;
reading private records to explain why a position is unsupported can leak facts.

Start with a precisely admitted printed-creature/basic-land domain and a
bot-owned engine instance whose hidden slots remain unknown. Add a bounded
current-board production query only when its permitted inputs are complete.
Prove parity and hidden-twin equality before exposing that query through WASM.
Positions outside the domain return indeterminate, with the released heuristic
as the fallback. Then admit additional public semantics and explicit sampled
hidden completions for bounded command rollouts. No simulation-ready import,
query, rollout or worker capability is claimed by this observation commit.
