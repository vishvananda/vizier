# Printed cards in Magic compliance

Status: active

Every card in an executable Magic compliance case resolves to a published
Oracle identity. This applies to authored cases and expanded template
instances. Tokens, copies, emblems and other rules objects retain their
portable setup and observation forms. Narrow Rust tests can construct the
fixtures needed to prove an engine, compiler or encoding invariant.

## Card identity at the adapter boundary

Use a readable canonical name when the pinned index resolves it uniquely.
Use an explicit Oracle ID for ambiguous names. Face selection is separate
from Oracle identity. Resolve card references after template expansion and
preserve setup aliases and observation identities across adapters. Vizier
can load a verified definition or compile the same pinned canonical Oracle
source while preparing a case.

The [corpus configuration](../compliance/corpus.conf) pins the inputs to the
prepared selection. Its [ID index](../compliance/catalog/oracle-ids.txt) and
[name index](../compliance/catalog/oracle-names.tsv) retain published card
identity.

## Foundation and set coverage

Foundation cases express Comprehensive Rules behavior through real cards.
Give each case a rule or shared engine obligation, a setup that distinguishes
the possible outcomes and an assertion that would fail if the behavior
regressed. Set cases prove the selected card's Oracle clauses and meaningful
combinations. Reuse a foundation rule through a template instance where the
same obligations and fixture assumptions apply.

A foundation case proves a rule or a lowered form. It does not verify the
card it uses. A card enters the verified pack only with card-specific
coverage: set cases or template instances that bind its Oracle ID and
exercise each of its abilities. A card that serves as a foundation witness
needs those cases as well before promotion. Promotion also requires a
review of the card's pinned AST against its printed Oracle text and
rulings. The [second pass](oracle-lowering-reset.md#second-pass-card-verification)
of the lowering reset does this work.

Choose cards by semantic preconditions, including type, timing, mana
payment, controller, target constraints and linked references. An Oracle
text match can miss any of these. Keep independent setup objects and verify
that incidental printed abilities cannot account for the asserted outcome.

## Template bindings and verification

Bind source facts such as cost, amount, target constraints and printed
ability position from a reviewed AST shape or the pinned card index.
Author expected results independently. Assert near misses, decline and
failure paths, timing, expiry or private-information boundaries where the
rule requires them. Use handwritten cases for meaningful interactions a
template cannot express. Keep existing case IDs when revising a case's
binding or setup.

Run the affected case or template family in native and serialized
PlayerView modes. For new recipient shapes, verify independent
reconstruction and the resulting action or continuation. The
[compliance contract](rules-compliance-tests.md) defines the portable
cases, while the [test lanes](test-lanes.md) describe the broader gate.
The [packet manifest](real-card-compliance-packets.jsonl) supplies case
ownership and selection data to the packet runner and private proof checks.
