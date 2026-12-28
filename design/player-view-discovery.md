# PlayerView discovery and separate repair intake

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Live worker configuration is not repinned by this change.

Discover recipient gaps without maintaining decks or running bot search. The
bounded, seeded runner samples the supported catalog as data, drives normal
engine commands through issued PlayerView actions, and saves the position
before each failure. The separate intake can automatically attach findings to
integration batches. It supplements paired compliance; it grants no admission
or backend-gate credit.

## Discovery runner

`crates/vizier-magic/examples/player_view_discovery.rs` loads the compiled pack
once. Each player gets seven sampled cards and a forty-card library. The
`rich` profile starts with one of each ordinary basic land and, if available,
Urza's Tower. These are real mana producers: normal costs, colors, timing,
targets and additional payments still apply. The `normal` profile starts
without resources in play and samples 40% basics. Up to seven `--focus`
subjects can be put into each hand; no authored deck is needed.
The pool excludes ante-required cards because settled puzzles have no Ante
zone; this respects native starting-deck admission instead of reporting setup
refusals as bugs. An ante topology remains a future profile.

At each reached command boundary the runner:

1. Exports both recipients through persistent viewer projections and the real
   PlayerView encode/decode path.
2. Builds independent roots without search, using both a diagnostic truth
   hypothesis and a sampled legal hidden world. The truth root must re-export
   the same graph with the same handles. An explicit private wait still
   exports its view but does not pretend to offer an executable root.
3. Samples bounded native legal actions as a coverage oracle. Each selected
   command must bind to an issued recipient action, round-trip and dispatch
   through PlayerView. There is no native fallback for a missing mapping.
4. Uses the recipient payment planner for whole payments and continues the
   selected action through the independent truth root. Legal cancellation
   does not count as an engine fault.

This finds export, admission, action binding, continuation and native fault
failures. It does not compare every resulting hidden-world semantic fact or
prove complete rules correctness. Rich setups bypass opening/mulligan behavior
and do not cover every resource restriction. Including a card is not proof
that its behavior ran. Events report selected action families and truncated
enumerations; terminal, deadline and step-limit endings are distinct. Work and
payment planning are bounded, with an outer process deadline for native loops.

Build on Alpha from an exact clean committed source:

```sh
python3 scripts/player-view-discovery.py build --root "$PWD"
python3 scripts/player-view-discovery.py run \
  --root "$PWD" --runner target/debug/examples/player_view_discovery \
  --pack fixtures/cardpacks/supported-playtest \
  --output target/discovery/discovery-RUN \
  --intake target/discovery-intake --seed 1 --games 8 --game-ms 2000
```

The wrapper refuses dirty or mismatched sources, records binary and pack
hashes, keeps logs, and ingests captured cases even when a run fails. Use fresh
output paths. Build once per source and pass packs/seeds/focus as data. Larger
sweeps belong in the independent lane, outside normal builds and rollout;
small reduced regressions from repaired findings belong in the normal gate.

## Reproducers and replay

Each case records source SHA, canonical pack hash, seed, step, stage, player,
native continuation, available decision source and diagnostic subject. It saves
the checkpoint before the failed operation. Command failures also retain the
native command and available recipient view/action. The private diagnostic
command codec carries exact object IDs; never accept these as public handles.

`--replay CASE.json` repeats the captured boundary, rather than starting another
random game from that position. Root transition replay uses the original view
and action. Native command replay tests the same intent through newly issued
handles. Verdicts are `passed`, `failure`, `budget` or `stale`. Pack mismatch,
checkpoint version refusal and stages without an exact codec stay unresolved.
Payment replay reruns the sweep's whole-payment plan from the recorded actor
view. Enumeration defects need a reduced regression, not replay of a different
random choice. Captured positions avoid replaying a full game
prefix. Automated semantic shrinking remains follow-up work.

The separate SQLite intake stores content-addressed runner, pack and case
artifacts. Families group routing hints, not assumed identical causes.
Duplicates are idempotent and distinct occurrences remain retained. Budget
findings stay outside correctness fix batches.

```sh
python3 scripts/player-view-discovery.py batch \
  --intake target/discovery-intake --base EXACT_TARGET_SHA \
  --batch-id BATCH --max-fixes 4 --output target/discovery/BATCH.json
python3 scripts/player-view-discovery.py replay-batch \
  --root "$PWD" --runner target/debug/examples/player_view_discovery \
  --pack fixtures/cardpacks/supported-playtest \
  --manifest target/discovery/BATCH.json \
  --output target/discovery/BATCH-replay \
  --resolve-intake target/discovery-intake
```

Reservation is atomic: one batch owns a family, and resumes get the same
manifest. Selecting on a changed base requires explicit release and a new
batch ID; old pins are not rewritten. An integration continuation on newer
main keeps its existing evidence selection and names both its original base
and current repair target. Resolution requires executable replay of every frozen
occurrence on the repaired clean source. Later occurrences stay pending even
when the original selection passes. Model verdicts and timeouts cannot resolve
findings. If formats changed, port a small current regression and retain the
stale original evidence; this version does not accept a human claim as an
automatic resolution of that port.

## Card worker attachment

The trusted integrator has optional `discovery_intake` (absolute local path)
and `discovery_max_fixes` (default four) configuration. Once enabled on its
deployed runtime, it automatically reserves pending families at batch startup,
prints the count/path immediately, and supplies `TASK.discovery_intake` before
model work. Its separate manifest preserves the frozen packet manifest and
validation authority.

Workers reproduce/classify the cases, fix shared defects within their existing
integration scope, and add small native/recipient regressions. Batch slow checks
after these repairs. A serialized boundary needing a new foundation claim still
follows normal admission. The replay helper reports each verdict in the same
turn and owns resolution; the model never writes resolution rows. Interrupted
or out-of-scope batches can explicitly `release` their reservation. Claims have
no automatic expiry or stealing.

This capability is opt-in. Landing the files does not restart workers, alter
live services, repin runtimes or enable a background sweep.

## October 4 Shandalar repair

Ralph's October 3 report counted two Shandalar failures, but they were the same
checkpoint, `11-b4e70d72-390`, with the seats reversed. Uthden Troll activated
regeneration. A later Circle of Protection: Artifacts source choice offered
the resolved stack ability retained as the shield's bookkeeping provenance.
PlayerView tried to export that occurrence as a retained card and refused
`IncompleteKnowledge`.

The shared engine repair maps that effect provenance to the actual ability
source in damage-source candidates, preserving exact departed incarnations
and other captured sources. This can affect Adventure; it is not a deck or bot
policy defect. Its regression covers both recipients, independent-root export
and all offered source answers. Adjacent live and departed spell-source tests
remain required. The old checkpoint was diagnosed on its exact bot build;
current main rejects its older snapshot format, so a fresh reduced setup proves
the repair.

Other bot-reported failures are discovery inputs, not silently repaired here.
The prototype's seed-one `InvalidObservation` refusal was corroborated by
current main's existing `bot_learn profile-position` diagnostic.
