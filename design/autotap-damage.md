# Avoid damage when choosing mana sources

Status: implemented

Automatic mana payments previously treated lands with tap-triggered damage as
equivalent to safe lands. The search also stopped at the first payable source
count, so a damaging source producing two mana could beat two safe lands.

The payment search now minimizes estimated damage and negative life changes to
the paying player before minimizing source count and applying the existing
resource and follow-up spell/ability preferences. This also avoids a lethal
payment whenever a lower-damage, nonlethal payment is available. Required mana
colors, restrictions, activation costs, and explicitly selected sources remain
binding. Unavoidable damage does not make an otherwise legal payment illegal.

The estimate uses the production permanent-tap and mana-activation trigger
matchers, captured player identities, and verified stack-program evaluator.
There are no card-name rules. Psychic Venom, City of Brass, multiple attached
damage triggers, and activation-triggered damage all use these owners. Source
equivalence includes the estimated life cost, so the optimized search cannot
discard the safe member of an otherwise identical pair. All three search
paths compare damage across source counts and prune branches that cannot
improve the best completed payment.

This is a read-only, current-state, pre-prevention estimate of direct trigger
effects. It does not resolve the stack, forecast opponents' choices, assume
optional life gain, or reuse a finite prevention shield across hypothetical
taps. A life-affecting trigger that cannot be evaluated with the available
typed inputs leaves automatic payment unavailable, retaining manual selection.
It does not add new card mechanics: mana abilities that the engine cannot
execute are outside this change. Explicit life-paid mana permissions such as
Channel remain manual actions.

The existing 32-source admission and 4,096-node limit per source-count search
remain unchanged. Trigger estimates are shared by source and tap-cost shape
within one query; ordinary boards without these trigger subscriptions skip
effect evaluation. Search or arithmetic exhaustion keeps the existing manual
fallback. No authoritative objects, triggers, events, or decisions are allocated
by scoring.

Focused regressions cover safe equivalent lands, life ahead of blue spells and
abilities, more safe sources versus fewer painful sources, unavoidable combined
damage, lethal boundaries, exact mana colors, multiple Venoms, manual overrides,
cast/AutoPay commitment, immutable suggestions, replay, and agreement between
optimized and exhaustive search.

This changes automatic choices in a new pinned backend build. It adds no wire
fields and needs no frontend release. Existing games retain their engine;
publish it through the next coordinated backend deployment with retained hosts.

Validation on 2026-09-07: all 22 focused autotap tests passed, including 11 new
damage regressions. Workspace Clippy passed with default and all features.
`VIZIER_RUST_TEST_JOBS=2 scripts/verify.sh` passed all 1,722 canonical Rust tests,
the release compliance corpus, WASM checks, web checks, and Chrome tests. Test
execution took 99.73 seconds against the unchanged 120-second limit; all
per-test limits passed. The initial higher-concurrency run passed correctness
but exceeded several per-test timing limits. The canonical inventory also now
includes the two already-committed browser mulligan regressions that were absent
from its prior fingerprint.
