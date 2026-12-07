# Attached token trigger packet

Reviewed on base `1cba9fe805af5c4ea04b9726306ed5c8214706f6`.
Parasitic Implant, Sleep with the Fishes, Verdant Embrace and Animal Friend
parse their full Oracle text into typed IR. Their assigned set cases instantiate
catalog cards; the paired foundation subjects use renamed parsed Oracle text.
No production branch selects a card name or Oracle identity.

Recipient impact includes a new typed action (stable tag 254), a captured granting
Aura incarnation, an attachment-information designation with explicit snapshot
references, and composed rules-text shapes. Existing public designation, capture
and snapshot representations carry these facts without a wire schema change.
`attachment_counter_token`, the typed action contract, trigger capture admission,
`attachment_information`, and the exhaustive semantic designation exporters and
root binders own the representation. Current relation export uses semantic endpoint order
so reconstruction arena slots do not change graph equality; historical vectors
retain their recorded order and repeated occurrences. Retained roots stand
all related card or token incarnations before restoring snapshot links.

The packet's `attached_token_packet_tests` executes the following foundation cases
natively and through PlayerView. That path serializes both permitted views and
uses recipient-issued action/payment handles at each action boundary, including
initial admission, Aura targeting, trigger ordering, removal and resolution.

- `foundation.attached-token-parasitic-implant`, `-host-leaves`, and
  `-opponent-upkeep`: sacrifice by the enchanted creature's controller, token
  ownership, independent token creation after departure, and upkeep restriction.
- `foundation.attached-token-sleep-with-the-fishes`, `-aura-leaves`, and
  `-rejects-block`: entry tap, untap suppression, independent token creation,
  and legal attacks paired with rejected blocks against the Fish.
- `foundation.attached-token-verdant-embrace` and `-two-grants`: both players'
  upkeeps, opponent-controlled enchanted creature, +3/+3 per Aura, and independent
  instances of identical granted abilities. `vizier-engine::trigger` owns the
  neutral instance expansion with contract-kit tests; Magic supplies grant counts.
- `foundation.attached-token-animal-friend`, `-alone`, and `-host-leaves`:
  current Aura/Equipment counts, exclusion of only the granting incarnation,
  two simultaneous grants, and last-known information after host departure.
- `foundation.effects.aura_enchant_creature_rejects_artifact` rejects an illegal
  enchant target for the shared Aura targeting owner.

`token_attachment_counters::runtime_tests` additionally reconstructs independent
roots for both recipients while triggers wait on the stack and resolves them.
Checkpoint replay covers two granting Auras with Equipment, removal of one grant,
departure of physical and token hosts, host-group phasing, and independently phased
Equipment (which must not count). The compiler tests retain artifact codec and
rules-text round trips for all four Oracle sources, plus rejected clause forms.

This is worktree-local paired and independent-root evidence. Unified integration
recipient certification remains **unverified** until an exact report from the
integration checkout covers this packet; no running lane pin is changed here.

## Checkpoint journal proof

Attachment information capture and the resulting zone changes now form one
continuous event chain. `command_zone_changes` carries the final capture event's
sequence into the next staging call as both parent and event cause. The retained
wire envelope validator remains unchanged.

The departed-host root test checks every committed batch's command root,
contiguous sequence, immediate parent/cause links, and transaction identity.
That assertion failed on the restored draft and passes with the repair. The
renamed two-grant Animal Friend foundation includes an explicit binary checkpoint
after host removal, and passes through native and PlayerView execution.
