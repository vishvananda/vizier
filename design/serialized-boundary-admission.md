# Serialized boundary admission

Status: active

Assign one owner for each serialized boundary before parallel changes. Reserve
new tags with that owner, keep existing tags and fields stable where the
boundary requires it, and review version and migration obligations together.
The retired card scheduler no longer grants boundary claims or runs its
packet-specific admission checks.

The [boundary policy](../policy/serialized-boundaries.json) describes the
owned paths, required and optional compatibility versions, migration policy,
and reader compatibility for each boundary. The
[compatibility ledger](../policy/compatibility-versions.json) names the version
constants. The [migration records](../policy/version-migrations.json) document
version transitions. Consult the boundary's row and the ledger for every
change, including a change shared by multiple parallel contributions.

While the [Oracle lowering reset](oracle-lowering-reset.md#reset-rules) is
open, move each affected boundary's version once per integration batch.
Reject pre-reset artifacts. During the reset, intermediate moves need no
individual migration record or predecessor compatibility test. Record one
entry per boundary when the reset closes. Preserve the reset's
fail-closed readers, deterministic replay and PlayerView obligations. Outside
the reset, apply the migration and backward-compatibility rules in the
boundary's row and ledger, including additive protocol fields and enum values.
Keep existing ledger entries and append the required migration record for each
moved constant, with a compatibility test that exists in the tree.

The repository verifier runs the card-scale architecture check, which validates
the compatibility ledger and migration chain under the reset rules. Review
each diff for compliance with the boundary obligations previously checked
by the packet scheduler.
Run the relevant codec, wire, replay and recipient tests alongside the full
repository verification, and refresh affected artifacts from their sources.
