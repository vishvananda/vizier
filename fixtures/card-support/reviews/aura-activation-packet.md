# Aura activation packet review

Base: `828cebd7f13e733bd7c8249f765d6308edd6ee68`.

The packet adds typed attached-object tap and continuous-effect actions, a
shared resolution-time binary modifier choice, a shared source-counter
placement cost, and a live attached-object color activation condition. Magic
binds attachment and color vocabulary; existing tap, counter, continuous
contribution, decision, payment and reducer owners perform the operations.
Existing action tags and cost encodings retain their values; the new action
and catalog cost tags are appended. Publication version constants are unchanged. The combat profile treats the two
new actions as explicit additive capabilities when comparing retained core
fingerprints; declared card admission continues through the existing pool gate.

The paid attachment is retained in the announcement's typed object references.
Its public cost permission is restricted to the declared attachment-tap cost;
resolution excludes that paid incarnation even after reattachment. Temporary
attached effects resolve through the Aura's live or last-known attachment and
lock the affected incarnation when created.

Recipient evidence is the seven proof helpers in
`crates/vizier-compliance/src/aura_activation_packet_tests.rs`. The retained adapter and cost tests call these helpers. They execute
the generic `foundation.effects.aura_packet_*` fixtures natively and through
`ExecutionPath::PlayerView`, comparing complete legal observations and requiring
rules rejection for negative fixtures. The production adapter exports and
wire-round-trips both recipients, reconstructs independent roots and binds
issued action/payment/decision handles throughout execution. The fixtures cover
initial views, public payment captures, reattachment, resolution choices,
checkpoint persistence, source departure, granted costs and cleanup expiration.
This is packet-scoped evidence, not a claim of product-wide recipient admission.

Exact Oracle compilation, artifact encoding/decoding and source-blind text
round trips are covered by
`compiler_activated::aura_intrinsics::tests::packet_oracles_round_trip`.
Per-card support shards select all corresponding generic foundation fixtures.
The canonical set cases instantiate the four catalog cards with their actual
mana costs. The job's check and exit gates are the authoritative acceptance
records for the final cumulative tree.
