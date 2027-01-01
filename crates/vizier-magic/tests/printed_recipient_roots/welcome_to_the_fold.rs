use crate::knight::object_in;
use crate::madness_cast::{A, B, BEAR, Cast, exercise};
use vizier_magic_wire::state::ZoneKind;

#[test]
fn welcome_retains_madness_x_for_control() {
    for (x, mana, larger_bear, controller) in [
        (None, 4, false, A),
        (None, 4, true, B),
        (Some(3), 5, true, A),
        (Some(0), 2, false, B),
    ] {
        let case = Cast {
            source: include_str!("welcome_to_the_fold.jsonl"),
            spell: "b8647f54-f50b-4bc6-bd44-fda25ef189fa",
            land: "b2c6aa39-2d2a-459c-a555-fb48ba993373",
            mana,
            x,
            larger_bear,
            shares: &[],
        };
        exercise(&case, |game| {
            let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
            let current = game.current_characteristics(bear).unwrap();
            assert_eq!(game.object_owner(bear), Some(B));
            assert_eq!(current.controller, Some(controller));
            assert_eq!(
                current.toughness.unwrap().get(),
                if larger_bear { 3 } else { 2 }
            );
        });
    }
}
