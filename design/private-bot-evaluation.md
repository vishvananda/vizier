# Evaluated play with private decklists

Status: active

Implemented and validated with native and browser fixtures, 11 October 2026;
packaged publication remains.

Private decklists must change the bot's information, not replace its search
with a first-legal-choice policy. The reported Editor match exposed that
replacement: the private bot always chose minimum X, the first target and any
affordable spell. Exact cost planning did not evaluate whether a play helped.

## Recorded-position comparison

The saved match replays all 379 recorded commands byte-for-byte under its
embedded runtime. Fifteen decision points were searched with that same engine,
cardpack and recipient-search artifact, changing only starting-list disclosure
to Adventure's public-list setting. Seed 41, one world, depth four, 4,000 nodes,
160,000 rules-work units and the browser's three-second deadline were held fixed.
This isolates Adventure's configuration; it is not a comparison of separately
released Adventure and Editor binaries.

| Recorded decision | Public-list search |
| --- | --- |
| Fireball with one Mountain | Pass instead of announcing X=0 |
| Disintegrate with one Mountain | Pass instead of announcing X=0 targeting itself |
| Earthquake with one Mountain | Pass instead of announcing X=0 |
| Control Magic with only its own Merfolk available | Pass |
| Control Magic with an opposing Ironclaw Orcs available | Cast, targeting that Orcs |
| Counterspell with its own Control Magic on the stack | Pass |
| Late Control Magic while already threatening lethal | Pass |

Already-announced target/variable prompts are a separate case. Search can pick
an opposing target when one exists, but its current complete-decision enumerator
does not compare cancellation from those roots. Preventing the bad announcement
is therefore part of the regression, not just improving the subsequent target.
The original private bundle stays outside Git in `target/bot-repro-20261011/`.

## Shared decision owner

Both disclosure modes use native complete-decision enumeration, production
rules transitions, the existing material evaluator and the same browser search
limits. X, modes, targets and payment are evaluated together before casting.
Private worlds come from `CandidateRootSource` and the immutable public
recipient pool, not the host's registered opponent list, private checkpoint,
actual hand, order or RNG. Exact payment continues using its facts-only owner.

The initial private world policy is an explicitly **uncalibrated broad proposal
baseline**, not the weighted population posterior in the composition-learning
plan. It retains disclosed sections, public construction rules, ante admission,
known-copy constraints and native joint hidden-zone allocation. At most eight
composition proposals are attempted per root world. Independent native-root
admission remains mandatory. Exhaustion or unsupported reconstruction must stop
the bot with a diagnostic; it must not choose a minimum-X/first-target fallback.

This permits tactical evaluation now without claiming that random broad decks
model a competitive metagame. Proposal retries and ambiguous outside-game
provenance can bias the sampled distribution. They do not justify probability,
calibration or complete-support claims. The weighted belief and provenance work
remains necessary for those claims. No sampled definition becomes a disclosure,
and no recipient fact may be weakened to admit a candidate.

The browser passes the pack-bound public `deck/recipient-pool.json` to the bot.
Native capability 3 means private rollout; 1 retains disclosed rollout and 2
retains current-view-only admission for old/no-pool consumers. The shared bot
refuses mode 2 instead of silently adopting the previous policy. Public authored
scenarios retain their existing path without requiring a format pool. A private
custom pack needs a matching pool; the official pool must not be relabeled to
make it pass. Historical runtime bundles retain their original bot and native
artifacts. The bundle identity pins the executable proposal policy.

## Acceptance evidence

Native regressions currently pass for all three zero-X spells, Control Magic
on its own creature, profitable Control Magic and Fireball, and equal decisions
across unseen-deck twins at three seeds. Both public and private roots are
covered. Browser unit tests verify that the private capability submits native
search output instead of an affordability-based choice.

Actual Chrome workers completed private vanilla games with Adventure v1/v2 and
with the shared evaluated bot, plus a private Beta Mono-Red / Beta Mono-Blue game
with both seats using the shared bot. All four ended normally by life total;
all cast spells and resumed successfully after cold restart during payment.
The shared vanilla and Beta runs recorded 170 and 115 commands respectively.
Exact creation seeds, histories and models remain in the private browser evidence
folder; no opponent state was supplied to the recipient search.

The optional real native/client/recipient WASM suite passes 34 tests, with one
pre-existing tap-cost artifact fixture unavailable. Its deterministic private
Bears game completes with 144 human-driver commands and 153 bot actions; it
also covers three-mana floating payment, cleanup receipts, mulligan identity
replacement, public authored scenarios and cold recovery. The fresh full game
exposed a search guard that rejected ordered library choices outside mulligans.
The existing bounded permutation enumerator now handles those choices; a native
three-card regression checks all six outcomes against production dispatch and
checks truncation at a smaller action budget.

The focused 36-test native recipient-search set, ordered-library regression,
strict workspace Clippy and browser typecheck pass. Browser policy tests assert
native search in both modes and refuse the old private current-view fallback.
A pass-only bot fails the profitable-play regressions. Recheck the final packaged
runtime's browser contract before publication.

Later strength work should compare paired private/public matches under equal
budgets, across multiple seeds and swapped seats, and measure unseen decks,
progressive reveals and sideboard movement. The current regression results
establish specific repairs; they do not establish overall competitive strength.
