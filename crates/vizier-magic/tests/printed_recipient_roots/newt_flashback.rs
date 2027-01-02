//! CR 702.171, 510.3 and 702.34. Rebind each elected cost from public facts.
use crate::{flashback_support::*, knight};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Graveyard, Stack};
use vizier_magic_wire::{AbilityActivation, MagicCommand};

const SOURCE: &str = include_str!("newt_flashback.jsonl");
const NEWT: &str = "75ffebc4-8db9-4de6-a330-e3f41cdccecc";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const LOOTING: &str = "3d6fa57a-aa53-4b5c-b8af-a7612c823117";

#[test]
fn newt_selects_own_mana_or_zero_from_saddle() {
    for saddled in [false, true] {
        let mut game = puzzle(
            SOURCE,
            &[
                (NEWT, Battlefield, 0),
                (BEAR, Battlefield, 1),
                (RED, Battlefield, 0),
                (BOLT, Graveyard, 0),
            ],
        );
        let mut id = 1;
        roots(&game);
        let newt = knight::object_in(&game, None, Battlefield, NEWT);
        let rider = knight::object_in(&game, None, Battlefield, BEAR);
        if saddled {
            issue(
                &mut game,
                &mut id,
                A,
                &MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source: newt,
                        ability_ordinal: 1,
                    },
                },
            );
            let local = pending(&game);
            let offered = local.pending_payment().unwrap();
            assert!(offered.sacrifices.contains(&knight::object_in(
                &local,
                None,
                Battlefield,
                BEAR
            )));
            assert!(!offered.sacrifices.contains(&knight::object_in(
                &local,
                None,
                Battlefield,
                NEWT
            )));
            payment(&mut game, &mut id, &[rider]);
            assert!(tapped(&game, rider));
            passes(&mut game, &mut id);
            roots(&game);
        }
        attack(&mut game, &mut id, NEWT);
        unblocked(&mut game, &mut id);
        assert_eq!(life(&game), 18);
        grant(&mut game, &mut id, BOLT);
        let lands = usize::from(!saddled);
        for mut local in roots(&game) {
            let mut local_id = id;
            cast_bolt(&mut local, &mut local_id, lands);
        }
        cast_bolt(&mut game, &mut id, lands);
        assert_eq!(tapped(&game, rider), saddled);
    }
}

#[test]
fn newt_keeps_printed_and_granted_flashback_distinct() {
    let mut game = puzzle(
        SOURCE,
        &[
            (NEWT, Battlefield, 0),
            (RED, Battlefield, 0),
            (RED, Battlefield, 0),
            (RED, Battlefield, 0),
            (LOOTING, Graveyard, 0),
        ],
    );
    let mut id = 1;
    attack(&mut game, &mut id, NEWT);
    unblocked(&mut game, &mut id);
    grant(&mut game, &mut id, LOOTING);
    // Advance from combat damage through end of combat to the second main.
    passes(&mut game, &mut id);
    passes(&mut game, &mut id);
    let card = knight::object_in(&game, Some(A), Graveyard, LOOTING);
    issue(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: card },
    );
    let local = pending(&game);
    let modes = local.pending_mode_decision().unwrap();
    assert_eq!(modes.modes.len(), 2);
    for (index, cost) in [(0, 3), (1, 1)] {
        let mut branch = local.clone();
        let mut next = id;
        let choose = modes.choose_one(modes.modes[index]).unwrap();
        issue(&mut branch, &mut next, A, &choose);
        payment(&mut branch, &mut next, &[]);
        let tapped_count = zone(&branch, Battlefield)
            .into_iter()
            .filter(|&object| tapped(&branch, object))
            .count();
        assert_eq!(tapped_count, 1 + cost);
        knight::object_in(&branch, None, Stack, LOOTING);
        roots(&branch);
    }
}
