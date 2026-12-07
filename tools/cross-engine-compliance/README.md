# Cross-engine Magic tests

Run the original test inputs and their assertions on the other engine. The
tool is a separate Cargo workspace, with the same sibling Cantrip checkout
convention as the engine benchmark. Keep a `cantrip-rs` checkout or symlink
beside the Vizier checkout. This version was tested with Cantrip
`bf480c7c269f840d7e98f2c9ee647dfc342c0f83` and Vizier's compliance rules
`mcr-2026-08-07` and Oracle snapshot `oracle-2026-08-22`.

From the Vizier checkout:

```sh
cargo build --locked --manifest-path tools/cross-engine-compliance/Cargo.toml --bins
bin=tools/cross-engine-compliance/target/debug
```

## Cantrip scenarios on Vizier

```sh
python3 tools/cross-engine-compliance/run_cantrip_scenarios.py ../cantrip-rs/scenarios \
  --adapter "$bin/vizier-cantrip-scenarios" --jobs 24 --json-report cantrip-results.json
```

Cantrip's parser reads the ordered decks and scripts. Each case creates a fresh
rules-started Vizier game. The fixture configures the starting player, then
the scripted seats mulligan, keep, and select actions from their own decoded
PlayerViews. Target selection, announcements, payment, and priority passes
use the existing recipient
binding and dispatch. The adapter checks the original assertions against
Vizier's observations, including checks between two actions.

The adapter handles ordered decks for two to four players, private sideboards
for scenarios with implicit opening keeps, starting life, phase waits, ordinary
casts and activations, land plays, priority passes, combat declarations, and
explicit damage assignments. It checks refused
actions against the acting player's offers. A separate rules fork with mana
to spare distinguishes affordability from other restrictions.

Scripted decisions include target groups, divided targets, modes, alternate
casting costs, X, named objects, trigger order, optional choices, library
ordering, and text changes. An `Arrange` step specifies the ordered
destinations for the inspected cards. When Vizier separates placement from
ordering within a resolution, the adapter binds each answer to the matching
PlayerView prompt before continuing the script. For a counter-or-destroy spell
represented by a single spell-or-permanent selector, the adapter checks the
named mode against the target's zone before sending the target answer. Payment
can use named floating mana, effects such as convoke and waterbend, or a named
sacrifice. The recipient planner checks that scripted resources match the
eventual payment.

Assertions read public information, including phased-out permanents, from
PlayerView. The assertion audit reads the ordered library, hidden card
characteristics, active delayed triggers, and selected journal facts from
Vizier. Both bots choose and submit actions through their own decoded
PlayerViews. For scenarios with prescribed
dice, the Cantrip replay supplies the domains and natural results of the
draws. The adapter selects a compatible Vizier seed and checks the actual
draws in Vizier’s journal.

Unsupported scenario input, decisions, and observations each produce a
`SKIP` with a diagnostic. A difference in an observed offer or state value
produces a `FAIL`. The replay command treats both as unsuccessful by default. The `--allow-skips` flag keeps all unsupported results visible
during coverage runs.

Pass individual files, directories, or a `--manifest` with one path per
line relative to that manifest. The [expected differences](cantrip-expected-differences.json)
pin each fixture’s digest, exact diagnostic, and reason. A matching failure is
`XFAIL`; an unexpected pass, changed fixture, or different failure fails the
run. `--expected-differences PATH` selects another registry.

The Python replay tool can be tested without a Cantrip checkout or a Rust build.

```sh
python3 -m unittest discover -s tools/cross-engine-compliance
```

The replay command prepares the common card pack once per run. To invoke
the adapter directly, pass individual scenario paths. Parallel direct
invocations can also share a prepared card pack. Run
`"$bin/vizier-cantrip-scenarios" --prepare-base PATH` once, then set
`VIZIER_COMPLIANCE_PREPARED_BASE=PATH` for each worker using that same binary.

For a direct replay against an Oracle Grammar candidate pack, use
`--oracle-pack PACK` with the scenario paths. The adapter checks the compiler
pin and artifact admission before running scenarios.

## Vizier fixtures on Cantrip

```sh
python3 tools/cross-engine-compliance/run-vizier-cases.py \
  --adapter "$bin/cantrip-compliance-adapter" \
  compliance/cases/foundation/01-life/bolt-damages-player.mtg \
  compliance/cases/foundation/02-casting/bolt-targets-controller.mtg \
  compliance/cases/sets/2ED/bolt-kills-bear.mtg
```

The adapter uses the compliance parser and default elaborator to read the
fixture and resolve its printed cards. Cantrip installs that fixture at a
priority boundary, then executes the actions with its native rules and card
table. The Vizier comparator reads the resulting typed observation and
checks the original adjacent `.check` file.

The supported subset covers two seats, standard zones, precombat-main setup,
land plays and ordinary casts with up to one target, floating mana, and
priority passes. Language 3 accepts names admitted by both catalogs. Language 5
resolves pinned Oracle IDs through the published name index and Cantrip's own
card table; ambiguous names and cards missing from Cantrip are unsupported.
When mana is inferred, only a single repeated colored or colorless symbol is
currently supported. Supply explicit mana for other costs. Fixture definitions,
explicit choices, payment requiring additional sources, and replay directives
are unsupported. This command runs authored cases without
the suite's optional checkpoint and replay policy. The adapter also exposes
the standard `capabilities`, `run`, and `batch` commands. The legacy catalog
loads on the first language-3 request in a worker; language-5 execution does not
load it. Use `--timeout` if catalog preparation needs more than the default 180
seconds.

Both commands report each fixture as `PASS`, `FAIL`, or `SKIP`. An
unsupported feature or missing card is a skip. A supported assertion
mismatch is a failure. Exit status 1 means at least one failure, 3 means
everything was skipped, and 0 means at least one case passed with no failures.
