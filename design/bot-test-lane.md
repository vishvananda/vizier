# Independent bot test lane

Status: active

The owner authorized separating slow bot tests from normal backend build and
rollout on 30 September 2026. Search failures must remain visible and diagnosed
without forcing every card integration to wait for a bot experiment.

## Ownership

`policy/required-tests.json` retains the complete 3846-test canonical inventory
and fingerprint. Its exact `separate_lanes.bot` list assigns 194 tests to the
independent lane. These cover bot search and learning, decision planning,
transposition keys and node costs, search policies and combat horizons. This
is a committed identity list; runtime timing or a name filter cannot exclude
a newly slow test.

The normal backend owns 3636 primary tests plus sixteen required analysis
tests. PlayerView reconstruction, private-information boundaries, legal human
actions and payments, checkpoints, history recovery, wire validation and replay
remain in that gate, including slow root reconstruction audits. The two policy
search tests formerly in required analysis now belong to the bot list.

The runner rejects missing compiled bot tests, duplicate identities and lane
overlap. Backend verification checks its exact canonical subset. Integrator
preflight checks the union of all compiled partitions, so a test cannot vanish
by being moved. Ordinary card jobs may extend the full inventory but cannot
change the protected `separate_lanes` key.

## Commands and execution

Native all-feature compilation stays shared. Changing test execution ownership
does not remove bot code from the all-target build or lint. Run both lanes from
the same immutable compiled manifest when it is available:

```sh
python3 scripts/run-rust-tests.py --compile-only target/verify/rust-test-binaries.json
python3 scripts/run-rust-tests.py --run-only target/verify/rust-test-binaries.json --lane backend
python3 scripts/run-rust-tests.py --run-only target/verify/rust-test-binaries.json \
  --lane bot --report target/verify/bot-report.json
```

The standalone default is `backend`; `--lane all` explicitly executes primary,
required analysis and bot tests once. Package diagnostics intersect the declared
bot list with that package's compiled cases. No Rust test was removed or marked
ignored for this split, and scenarios, seeds, assertions and search budgets
are unchanged.

The bot command has its own 600-second execution allowance and 300-second
per-test ceiling. Its report records the source, policy hash, exact results and
timings. Missing, duplicate, canceled, ignored or failing results reject; a
diagnostic `--report-only` run cannot count as a passing receipt. Validate an
independent receipt with `rust_bot_test_lane.read_report`.

`.github/workflows/bot-tests.yml` runs this check independently for affected
pushes and pull requests, with manual dispatch available. It uploads the bot
report and has no dependency in backend verification or deployment. Existing
repository branch-protection settings are external to this change.

The first committed lane at `9c1b600c49` passed all 191 bot tests in 236.20
seconds on Ralph with two execution processes. Its complete 354-module clean
workflow suite also passed. The subsequent CI consolidation keeps compilation
and bot execution in one invocation, so step-specific environment values cannot
force a second full build. Four profiling counter/isolation regressions added
after that snapshot stay in the backend inventory.

## Optimization and handoff

Tests taking more than three seconds are optimization candidates, not newly
failing tests. Keep the measured inputs and correctness checks while sharing
only immutable fixture preparation. The
[handoff runtime audit](test-performance/plan.md)
records the retained workloads and outstanding candidates. A bot repair or
default-policy change should run the relevant bot regressions and this lane;
normal backend publication does not consume its receipt.
