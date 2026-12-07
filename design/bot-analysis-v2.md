# Independent combat analysis V2

Status: implemented

This implements the first import/query milestone of the
[bot simulation engine plan](bot-simulation-engine-plan.md). The initial V1
observation remains unchanged and explicitly simulation-unavailable. V2 adds
an independently owned, query-only position and a portable binary boundary.

## Available operation

`ObservedCombatPosition::can_block` answers pairwise blocking eligibility on
the current observed board. It shares production blocker and flying/reach
predicates with the live engine. It does not decide whether a block declaration
is currently legal, satisfy mandatory assignments, predict combat damage,
advance priority or simulate future draws.

`PrintedCombatV1` admits a whole immutable cardpack of ordinary single-face
creatures with constant printed P/T and no abilities other than printed
Flying/Reach, plus ordinary basic mana lands. It pins the reviewed production
rules version, native registry and capabilities, and separately validates
canonical vocabulary descriptors. Card names and creature subtypes can vary
without changing this mechanics profile. Tokens, broader mechanics and
incompatible rulesets reject at import, regardless of the cards currently
visible. The full Revised pack is
therefore unavailable. Public nonstandard player topology or extensions export
an unsupported profile. Private decks/effects never determine admission.
The exported profile tag names the requested interpretation; only successful
whole-pack import establishes support. Consumers must not advertise capability
from that tag alone.

Hidden slots remain anonymous unknowns. Querying an unknown identity produces
`Indeterminate`, distinct from `Exact(false)`. Nothing constructs replacement
cards, copies a live checkpoint, imports an authoritative RNG or infers library
order. The importer validates content hashes, definitions, players, references,
handle uniqueness and bounded collections. Passing validation does not prove
that an arbitrary supplied board has a reachable game history.

## Ownership and transport

```text
trusted match host                    separate analysis instance
GameKernel                            AnalysisKernel
  observe_combat_for_analysis(viewer)    pin public cardpack once
        |                               import CombatObservation V2
        +-- permitted Protobuf bytes --> query(epoch, blocker, attacker)
                                        -> exact / indeterminate
```

The trusted host authenticates the viewer before requesting an export. Export
is read-only. `AnalysisKernel` accepts public cardpack and observation bytes;
it has no checkpoint-restore, live-command or canonical-object-ID interface.
Its immutable cardpack clone shares only definitions. Query caches/facts belong
to the imported root. Snapshot handles have no identity across observations.

Every attempted root replacement invalidates the old root, even if validation
fails. The context increments its own epoch; it never receives the match's
revision. Queries must carry the currently admitted epoch. Repinning definitions
also expires old roots. Epoch exhaustion is terminal. Epochs are local to one
context and may not be compared across instances.

The additive `vizier.analysis.v2` schema uses the existing typed V1 nested fact
messages. Normal browser messages, MTG checkpoint versions, the Game ABI and
the client WASM package stay unchanged. Optional analysis ABI 1 exports are
provided by the Game WASM artifact in dedicated buffers:

- `vizier_analysis_set_cardpack`, `load_observation`, `query`, `clear`;
- bounded input resize, output pointer/length, epoch and status accessors;
- trusted host export `vizier_game_observe_combat_for_analysis(viewer)`.

The analysis functions must be instantiated in a separate WASM instance from
the authoritative match. The trusted exporter forwards only its public output.
It clears checkpoint/event output buffers before returning. No new APIs are
given to custom BotPort 1 modules, and the deployed Adventure V4 policy is not
switched to this capability.

## Limits and validation

| Boundary | Enforced limit |
|---|---:|
| Public cardpack artifact | 16 MiB (the existing artifact loader limit) |
| Observation Protobuf | 1 MiB |
| Pair query Protobuf | 128 bytes |
| Players | 2 |
| Battlefield permanents | 256 |
| Zones | 16 |
| Total zone card slots | 4,096 |

These are input/work bounds for this query-only capability. They do not establish
the future search engine's 128 MiB memory target, search deadlines, hypothesis
count or branch limits. Those budgets require the later search implementation
and measurements with its actual workload.

Native tests cover live/imported query parity, permitted-information twins,
unknown facts and malformed profiles. Wire tests cover complete encoded twin
equality, schema/hash/enum/presence errors, size limits and distinct result
variants. Portable tests cover stale epochs and failed imports. The WASM test
compares exact native bytes, isolates two contexts and checks the public export
from a third authoritative instance.

Verified on 8 September 2026: all 900 MTG, wire and Game-kernel library tests
passed; workspace Clippy, structure, formatting, architecture and dependency
checks passed. The actual WASM comparison and existing Game ABI check passed.
The canonical client WASM source manifest remained valid. No released bundle
or deployed bot was changed.

```sh
CARGO_BUILD_JOBS=2 cargo test --locked -p vizier-magic -p vizier-magic-wire -p vizier-game-core --lib analysis
CARGO_BUILD_JOBS=2 cargo build --locked -p vizier-game-core --release --target wasm32-unknown-unknown
CARGO_BUILD_JOBS=2 cargo run --locked -p vizier-game-core --example analysis_fixture -- /tmp/vizier-analysis-fixture
node scripts/check-analysis-wasm.mjs target/wasm32-unknown-unknown/release/vizier_game_core.wasm /tmp/vizier-analysis-fixture
```

The retained fixture lives in `fixtures/analysis/`. It is generated through the
ordinary `cardpack evidence` and `cardpack build` commands from its checked-in
source, never through a runtime compiler dependency. Source and test modules
retain the repository's normal file/function limits; the query, profile,
projection, codec, portable ownership and tests have separate owners.

Canonical semantic descriptor hashing belongs to `vizier-content-magic`; both the
source compiler and profile validator use that owner. The hash algorithm and
existing artifact identities are unchanged by the extraction.

## Next execution milestone

V2 intentionally lacks turn/priority state, control-since history, stack and
ordered zone knowledge. It cannot materialize a playable root. The next step
must define those public dependencies and a separate explicit hypothesis for
the remaining unknowns, then validate a production state initializer. Forks
and commands must use the ordinary engine/reducer, report conditional results,
and give each simulated actor its own permitted observation. Search and browser
policy integration follow that proof; they cannot treat this pair query as a
complete hidden-information simulator.
