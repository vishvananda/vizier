# Chosen land return foundation

Base: 8e016f9d7325ba8c6dc246e6896b98ed66167e6b.

The shared movement primitive now distinguishes moving all eligible objects
from one mandatory, nontargeting resolution choice. Magic compiles the source
land's entry return through the shared selector grammar into the canonical
typed program in `vizier-content-magic::land_entry_return`. Existing engine zone
movement and decision owners perform the return; no native operation or card
identity dispatch is added. The Arid Archway rider captures “another Desert”
before the move and surveils only after a successful return.

Recipient impact includes the resolution choice, the public pre-move snapshot
after a return to a private hand, and the subsequent inspected-library choice.
The announcement permission owner grants only the actual resolving ability's
canonical controlled-land selection and its public battlefield snapshot.
The chosen-movement prefix reconstructs the library request from that snapshot
and the successful-return outcome implied by the permitted pending request.
It never finds the returned card in an opponent's hidden hand, applies another
zone move, or reruns a mutation. Equivalence ignores only the two dead object
temporaries; live operands, the return outcome, branch/iteration cursor, work
and pending request must agree.

Both recipients export at the surveil boundary. The independent-root Rust test
samples two permitted worlds, re-exports the same graph, compares issued
answers and continues both surveil answers against the native reference.
Forged selection payloads and changed live operands/outcomes are rejected.

Paired compliance selection, using one compiled adapter and materialized corpus:

- `set.CMR.guildless-commons`
- `set.OTJ.arid-archway`
- `foundation.land_entry_return.self`
- `foundation.land_entry_return.owner`
- `foundation.land_entry_return.opponent_rejected`
- `foundation.land_entry_return.nonland_rejected`
- `foundation.land_entry_return.another_desert`
- `foundation.land_entry_return.self_desert`
- `foundation.land_entry_return.other_nondesert`
- `foundation.land_entry_return.source_left`
- `foundation.land_entry_return.no_lands`

Native and PlayerView each passed all 11 cases, including the illegal choices.
The PlayerView adapter exercises both recipients, serialized permitted-view
round trips, issued action/payment bindings and independent recipient roots.
The native suite retains checkpoint and replay reference checks. Final-tree
reports are `/tmp/vizier-098-native.json` and
`/tmp/vizier-098-player-view.json`; their source/adapter/case bindings are
recorded in `/tmp/vizier-098-paired-binding.json`. The supplemental runner is
`/tmp/vizier-098-paired.py`, using the job helper's corpus preparation, canonical
source preparation and exclusive check lock, then the runner's
`--json-report ... --also-player-view-report ...` paired execution.

The registry retains the assigned `template: none` classification and cites
all nine generic foundation cases; both exemplars link their relevant proof.
