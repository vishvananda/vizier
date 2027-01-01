use crate::recipient_choice::{A, B, MOUNTAIN, cast, continue_both, with_walker};
use crate::{common, knight};
use vizier_magic_wire::MagicOutcome;
use vizier_magic_wire::state::ZoneKind;

#[test]
fn first_cast_on_other_turn_keeps_random_opponent_through_choice() {
    const VIAL: &str = "1b355139-4891-436c-9079-0ce17ecc2d65";
    const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
    let (mut game, mut id) = with_walker(
        include_str!("vial_smasher.jsonl"),
        &[(VIAL, B, ZoneKind::Battlefield), (SHOCK, B, ZoneKind::Hand)],
    );
    // A already cast Jace. B still has a first spell this turn.
    assert!(matches!(
        common::pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    knight::tap_mana(&mut game, &mut id, B, MOUNTAIN, 1);
    cast(&mut game, &mut id, B, SHOCK, Some(A));
    continue_both(&mut game, &mut id, true);
}
