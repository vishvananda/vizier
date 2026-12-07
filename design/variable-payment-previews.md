# Variable payment previews

Status: active

30 September 2026 · Shared runtime repair for Adventure

An announcement preview chooses the minimum X while forecasting costs. Comparing
that preview with the payment after an explicit X=1 choice can therefore ask
for a redundant confirmation, including Power Sink with one Island and one
Plains. The selected variable value needs its own displayed payment preview.

Host API 1.8.1 adds optional `prepareVariablePayment` and
`preparedVariablePayment` session ports. They quote a complete set of current
variable assignments against the same accepted recipient root, through the
production payment planner. The preparation prefix admits exactly one
`ChooseVariables` action only at a variable decision. This query does not advance
the game or send a command. Subsequent targets use the existing provisional
preview path; a target-dependent cost change still changes the comparison key.

The host bounds the cache to sixteen choices, validates ranges and receipt scope,
coalesces superseded queued work, and rejects incomplete, truncated or unknown
comparisons. Quotes contain no command token. Changing the accepted view or
connection invalidates them. An old host or unavailable quote retains manual
payment confirmation.

The frontend displays the quote's highlighted sources with the X chooser.
Confirming that value records only its non-null comparison key. Payment is
automatic only when the actual, independently prepared payment has the same key
in the same session. A changed plan still requires confirmation. This adds no
rules interpretation to the renderer.


## Card-lane integration evidence

Imported into the unified handoff as `29a91e31c9` from supplied Adventure
commit `1ec3ced718`. On clean `58f349ebb1`, both new quote tests and nine
nearby Rust regressions pass, as do 27 focused web cache/session tests and
web typecheck. Optional ports preserve manual confirmation for older hosts.
Broader validation and publication follow the
[batched handoff cadence](player-view-card-lane-handoff.md#repair-and-validation-cadence).
