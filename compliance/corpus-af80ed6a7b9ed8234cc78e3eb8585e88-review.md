# Entry clash and first-strike packet review

Base: `50ff38607f81c821b899df6c65c6dedf14098695`.

The eight cards compose existing typed compiler and engine shapes. No new IR,
wire tag, continuation, cost representation, designation or zone-visibility
shape is introduced. The production change belongs to
`vizier-content-magic/src/rules_text/render_keyword_order.rs`: color protection's
static ability follows its supplied keyword position relative to intrinsic
first strike. Both catalog rendering and current-characteristic rendering use
that owner. The compiler regression checks white and red, both printed orders,
None/Standard reminder policies, artifact encode/decode, current rendering and
recompilation to identical typed programs.

Nath's Elite's set case checks its entry counter, independent library placements,
every able blocker and an omitted tapped blocker, and explicitly assigns combat
damage. `foundation.combat.oracle_entry_clasher_requires_all_able` supplies the
negative direct-source counterpart. Bog Hoodlums's set case rejects blocking.
`foundation.effects.clash_entry_with_combat_restrictions` checks the complete
Oracle composition for generic cannot-block and all-able-block creatures,
including repeated entry triggers and counters confined to the triggering source.
Paperfin Rascal's set case wins, ties and loses successive clashes with separate
instances; only the winner receives a counter. The selected existing clash
foundations additionally cover empty libraries and bottom placements.

Blood Knight, Silver Knight and Narwhal each prevent their protected color's
non-targeted damage, then kill an unprotected blocker before return damage.
The blocker has three toughness so preliminary damage alone cannot make
first strike redundant. Selected protection foundations exercise matching-color
blocking and targeting refusals, damage prevention and an illegal Aura's removal.
The typed color parser's existing all-color coverage complements the card cases.

Keldon Halberdier's set case pays the red suspend cost and advances through four
owner upkeeps before the optional free cast, then attacks immediately and kills
its blocker with first strike. The selected final-counter decline foundation
covers the negative optional-cast branch. Fire-Field Ogre's set case pays the
three-color unearth cost, attacks immediately and survives first-strike combat.
Selected unearth foundations cover non-main-phase activation refusal, departure
replacement and exile at the next end step.

Recipient impact: the shared rules-text order changes for an existing typed
color-protection static program. Clash entry uses existing reveal/placement
continuations; suspend uses its existing exile/upkeep/optional-cast boundary;
unearth uses its existing graveyard activation, haste, departure and delayed
exile owners. The positive set IDs are `set.LRW.nath-s-elite`,
`set.LRW.paperfin-rascal`, `set.PLC.blood-knight`, `set.SCG.silver-knight`,
`set.HML.narwhal`, `set.TSP.keldon-halberdier` and `set.ALA.fire-field-ogre`;
`set.LRW.bog-hoodlums` is negative. Additional positive and negative IDs are
recorded in each support shard's foundation cases. Native cases cover initial
setup, issued choices, zone changes and resolution. **PlayerView recipient
support remains unverified**: this old-base packet has no exact unified-checkout
report for both recipients, serialized views and independent recipient roots.
These native results do not claim PlayerView admission.
