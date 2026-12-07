# Sacrifice or generic mana additional cost

The damage/death-rider recognizer must consume and retain a leading additional
cost before recognizing the spell body. `SacrificePermanentOrPay` carries a
selection predicate and a generic mana operand. The compiler uses the shared
selection grammar with Magic dialect rows. Catalog encoding and hashing append
tag 35; existing tags and cardpack versions are unchanged. Rules text renders
the cost through the ordinary additional-cost prefix.

Magic's additional-cost owner supplies candidate eligibility and alternative
mana requirements. Sacrifice planning uses the existing kernel object-cost
procedure and ordinary zone changes. A printed sacrifice cannot also pay a
static sacrifice tax. Native commands and action offers share prospective cost
completion; committed payments retain the actual election.

Positive cases: `foundation.sacrifice-or-pay.creature`, `.enchantment`,
`.mana-with-permanent`, `.mana-without-permanent`, `.tax-sacrifice`, `.tax-mana`.
Negative cases: `.rejects-land`, `.rejects-opponent`, `.rejects-underpayment`.
The canonical Betrayer's Bargain case exercises all three printed payment
routes and exact damage. Existing damage-death-rider cases prove later death,
cleanup expiration and object incarnation boundaries.

Recipient impact: this adds a catalog cost shape, using the existing payment
prompt, sacrifice offers, mana requirements, selected-object capture and zone
change representations. The retained recipient payment-prefix test includes
initial offers, independent roots and payment planning for both mana and
sacrifice routes, checkpoint round trips, replay, both recipients' serialized PlayerViews before
announcement, during payment and after payment, and stale payment refusal. Duplicate picks are rejected. There
are no card-specific recipient adapters or new wire fields. Native evidence
and local recipient tests do not certify unified PlayerView admission: recipient
support remains unverified on the unified integration checkout until its exact
source-bound report covers these fixtures.
