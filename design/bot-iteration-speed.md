# Iteration speed for the search work

Status: active

The search and engine work in [the search agent plan](bot-search-agent.md)
moves one change at a time through the same loop: edit, build, check,
measure, commit. On September 11 the loop was too slow, and most of the
wait was validation rather than the change itself. This records where the
time went and what to change so a small engine change costs a minute or
two to trust, not fifteen.

## Where the time went

One day of the work, measured from the session's logs, on a six-core
laptop:

| Step | Time each | Times run | Notes |
| --- | ---: | ---: | --- |
| Gate chain: fmt, workspace clippy on every target, architecture check, structure build, three library suites, test selection | 10-12 min | 6 | Serial, and every cargo step in it holds the build lock, so nothing else builds while it runs |
| Workspace clippy re-run after a lint | 5-8 min | 5 | One lint at a time: `too_many_lines` (forbidden above 200), `doc_markdown`, `option_option`, `cast_precision_loss`, `unnecessary_sort_by`, `single_match_else`, `large_enum_variant` |
| Three library suites after an engine change | 3-4 min | 8 | The 1,126-test `vizier-magic` binary recompiles from scratch after any library edit: the profiles set `incremental = false` |
| Release build of the bench or harness | 1-2 min | 15 | Same lock |
| Puzzle sweep, 24 puzzles at four jobs | 12-65 min | 4 | One unsolved puzzle at the harness's decision limit held a sweep for 65 minutes; two sweeps were killed |
| One hard puzzle alone | 1-4 min | 12 | Every decision burns its whole node budget when the line is not found |
| Node bench, one board | 3-5 s | 40 | The loop that worked; its numbers only mean something on an idle machine, and twice they had to be redone |
| Profile with `sample`, `rustfilt`, the tree script | 10-15 s | 12 | Fast and decisive |

About three and a half hours of a seven-hour session was waiting, most of
it for validation that answered a question a faster check could have. The
full suite caught two real defects (stale memo entries after a direct
mutation, and a swapped-in query state); a self-checking engine mode would
have caught both in seconds on the bench.

## The rule

Every check on the loop finishes in two minutes. A test that cannot is not
a loop test: it is a question for the node bench, or it belongs to the
gate tier that runs once per slice in the background. A puzzle that
grinds for ten minutes at its decision limit is the example to avoid.

## What to change

Validate in tiers with a time budget each, keep the slow tier off the
critical path, and make correctness checks that run in seconds where the
suite is the only check today. Everything below is in place except where
a step says otherwise; the measurements are from the day it landed.

1. **Incremental compilation for local work.** The `dev` and `test` profiles
   set `incremental = false`, so a one-line edit rebuilds `vizier-magic` and
   its test binary whole. `scripts/bot-dev-env.sh` exports
   `CARGO_INCREMENTAL=1` for the local loop and leaves the profiles as they
   are for CI. Measured after a one-line edit: the library rebuild 37
   seconds without, 9 seconds with; the test binary 11 seconds with, once
   its cache is warm (the first incremental build of it took 108 seconds).

2. **Two scripts, two tiers.** `scripts/bot-check.sh` is the loop check,
   budget two minutes: `cargo check`, `cargo clippy -p vizier-magic --lib
   --features compiler -- -D warnings`, `cargo fmt --check`, the tests of
   the modules named on the command line (by default the characteristics
   memo, the search, the transposition key and the decision enumeration),
   and the bench, best of three, on one board, with the load average
   printed beside it. `scripts/bot-gates.sh` is the gate chain, run once
   per slice before its commit and never in the foreground; each step
   prints its time and the last line says `GATES_OK` or `GATES_FAILED`.

3. **A gate worktree with its own target directory.**
   `scripts/bot-gate-worktree.sh` snapshots the working tree, tracked diff
   and untracked files alike, into a sibling worktree named after this
   directory with `-gates` appended, and runs the gate chain there, so the
   main tree's builds and benches never wait on it and a mid-chain edit
   cannot change what the chain is testing. Its last line is the log's
   path. One cold build there, then incremental.

4. **A self-checking mode for the memos.** `MemoVerification` compares
   answers on its thread with fresh derivations and panics on a difference.
   Characteristics and controllers are verified once per mutation epoch.
   The payable range of `X`, mana units, pools, payable abilities, static
   cost sources, spend permissions and structural abilities are verified
   on each hit. A checked engine holds the guard
   while it executes a command or projects, the node bench holds it under
   `VIZIER_VERIFY_MEMOS=1`, and the key tests hold it while exploring a
   board through forks and mutations. A cache change is trusted in seconds
   on the bench and the suite confirms it once before the commit.

5. **Puzzle checks that fit the question.** The hosted service's `bot-quick-sweep.sh`
   runs the nineteen puzzles that solve or fail in seconds, sixty seconds
   and forty decisions each at most, and prints only what failed and the
   solved count; it is the regression check and takes under a minute
   after the harness builds. Its first run took 815 seconds, because the
   harness's release build shared the machine with a cold gate build at a
   load average of 150: two cold builds at once is the other thing to
   avoid. The four hard ones, T21, T23, T25 and T26, are questions
   for the bench's `prove` mode or a single harness run with a budget
   chosen for the question. The sweep script now takes `PUZZLE_ONLY`,
   `PUZZLE_SKIP`, `PUZZLE_DECISIONS` (sixty by default, where four hundred
   let one puzzle grind for an hour) and `PUZZLE_TIMEOUT` (two minutes by
   default), and the full sweep runs only in the gate worktree.

6. **Lint before the gate, not in it.** Clippy on the `vizier-magic` library
   alone takes about a minute and finds nearly every lint the workspace
   pass finds; run it after each batch of edits. The lints this work hit
   are listed above; new code that respects them keeps the workspace
   pass to one run per slice.

7. **Bench hygiene.** The check script prints the load average beside the
   bench's best of three; a number taken under a build or a sweep is not
   a number.

8. **Faster suite execution, measured.** `cargo nextest` (one process
   per test) ran the 1,127-test `vizier-magic` suite in 91 seconds against
   105 for `cargo test`, both on the loaded laptop; a small saving, because
   the suite's wall time is its tail, not its scheduling. The tests sum to
   1,045 CPU-seconds, 18 of them take over ten seconds each and the
   longest (`simulation_spell_recursive_past_roles_ignore_symmetric_permanent_allocation`)
   takes 61 seconds alone, so twelve threads cannot finish under ninety
   seconds whatever runs them. The gate keeps `cargo test`, and the
   test selection script reads its output. Shortening the tail is a
   change to those tests, not to the runner; the remote runner below makes
   it a non-issue for the gate tier.

9. **A remote gate runner.** `scripts/bot-remote-gates.sh` runs the gate
   chain on Ralph (32 cores, load average one to five while this laptop
   sits at a hundred): it commits the working tree through a temporary
   index, pushes that snapshot over ssh to a `refs/gates/` name in a
   dedicated checkout on the host, checks it out there and runs
   `scripts/bot-gates.sh`, streaming the output back and into
   `target/bot-remote-gates.log`; the policy file the selection step
   rewrites comes back when it changed, and `--sweep` copies the puzzle
   file and card pack over and runs the full sweep too. Measured on
   September 11: the first run, with a cold target directory, took six
   minutes and forty seconds for the chain; the second, warm, took two
   minutes for the chain (formatting 19 seconds, workspace clippy 5, the
   three suites 73, selection 10) and four minutes ten with the full
   sweep, whose floor is the two-minute timeout of the one puzzle that
   grinds. The host keeps its target directory and builds incrementally,
   so a slice's gates are mostly test time. It is the gate tier from
   here on; the sibling worktree stays for when the host is unreachable.

## The loop

Edit; rebuild in nine seconds; `bot-check.sh` in a minute or two, with
the verified bench as the first word on a cache change; `bot-quick-sweep`
when the search changed; `bot-remote-gates.sh` in the background while
the next change starts, once per slice, with the sweep when the search
changed. The critical path per change is the check script, and the slow
tier only ever confirms, on another machine.
