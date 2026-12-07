# Subgame acceptance

These cases exercise compiled Shahrazad through the production command, event,
checkpoint and replay paths. The foundation cases cover setup and lifecycle;
`sets/ARN/shahrazad` covers the card's nonwinner aftermath. They assert ordinary
life, zones and characteristics without exposing engine continuations.

## Run

From the repository root:

```sh
cargo build -p vizier-compliance --bin vizier-compliance-adapter
python3 compliance/run.py test foundation \
  --adapter target/debug/vizier-compliance-adapter --filter 'foundation.subgames.*' \
  --transport batch --jobs 1
python3 compliance/run.py test set:ARN \
  --adapter target/debug/vizier-compliance-adapter --case set.ARN.shahrazad
```

Subgames use the reviewed ruleset and ordinary source/artifact admission.
The adapter loads Shahrazad from the published set candidates. There is no
staging feature, separate evaluator or shortcut for choosing a child result.

## Coverage

| Case | Evidence |
| --- | --- |
| `child-opening` | Fresh life and hands; parent battlefield absent |
| `short-library-a-loses` | A loses after opening; checkpoint during setup |
| `short-library-b-loses` | B loses; only B's parent life changes |
| `short-library-draw` | Both nonwinners lose rounded-up half life |
| `mulligan-bottom` | Restore and answer an ordered child bottom-card choice |
| `child-play-isolated` | Cast a creature without the parent's Crusade bonus |
| `exile-return` | Return a child-exiled creature; preserve parent permanent damage |
| `nested-return` | Restore two suspended parents and return through both |
| `parent-spell-removal` | Ring of Ma'rûf retrieves the suspended spell; its aftermath still runs |
| `deferred-parent-triggers` | Parent Animate Dead and Onulet triggers resolve after the nonwinner's half-life loss |
| `phased-out-return` | Return an Oubliette-phased creature as an untapped, unphased library card |
| `ante-owner-return` | Inherit ante setup; child winner gains the card before it returns to its new owner's library |
| `ante-empty-library` | Skip an impossible ante, record the failed draw and resolve a drawn child's aftermath |
| `controlled-parent-resolution` | Word of Command causes Shahrazad's cast without taking control of child-game choices |

The seeds pin the randomly selected first player. Keep declarations in that
player's order; do not have the adapter choose a winner or skip setup. Suite
policy supplies final checkpoint and command-replay checks. Explicit checkpoints
cover the named interior boundaries.

The ownership case also checks that the child result leaves the parent's ante
card and owner unchanged. The deferred-trigger case distinguishes the required
order by life total: halve 21 to 10, then gain 2, for a final 12. Reversing those
operations would leave 11.

The engine tests retain hidden-information, stale-answer, transaction rollback
and runtime-disposal coverage. Shared-team and nontraditional-card policies
remain open in the
[multiplayer follow-up](../../../../design/early-expansions/multiplayer-continuations.md).
