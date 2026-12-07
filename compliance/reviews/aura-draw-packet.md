# Aura draw packet review

Base: `2e244ccfa78eac2691bc4b3266828468f42f137b`.
Cards: Curator's Ward, Public Enemy, Take Flight, Righteous Authority.

Oracle clauses compile into typed attachment selectors, draw proposals, granted
abilities and characteristic counts. Historic adds a catalog target predicate
and uses the filtered attached-object subject against last-known characteristics.
Public Enemy adds a stable restriction tag and feeds the existing directed-attack
requirement scorer, preserving independent requirements, goad and the actual
player/planeswalker declaration. Exert retains its established draw lowering.
Attachment introspection includes filtered subjects and the directed restriction.

The canonical set pairs cover the complete printed clauses together with the
linked generic foundations. Additional foundations cover all three historic
categories, nonhistoric departures, Aura removal, opposing hexproof targeting,
mandatory/optional attacks, intrinsic requirements, nondeath movement, ground
blockers, modifier/ability removal, changed host control, independent grants and
drawing for the host controller rather than the Aura controller. The multiple
grant case explicitly answers the trigger-order decision.

Recipient impact: new Historic catalog predicate and directed static restriction;
existing attachment, last-known observation, count query, draw and granted-trigger
representations. `vizier-compliance::aura_draw_packet_tests` runs every linked
foundation in native and PlayerView modes, checking both recipients through the
adapter's wire round trip and independent recipient-root audit at initial state,
announcement/payment, trigger ordering, departure and resolution boundaries.
Positive and negative case IDs are recorded in the four support shards. No
PlayerView mapping, wire schema or native snapshot layout is changed. Publication
admission remains unverified without an exact source-bound report from the unified
integration checkout; these local paired tests do not certify publication.
