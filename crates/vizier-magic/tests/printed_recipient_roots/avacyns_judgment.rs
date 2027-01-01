use crate::knight::object_in;
use crate::madness_cast::{A, B, BEAR, Cast, exercise};
use vizier_magic_wire::state::ZoneKind;

#[test]
fn judgment_retains_madness_x_and_positive_shares() {
    for (x, mana, shares) in [(None, 2, &[1, 1]), (Some(3), 4, &[2, 1])] {
        let case = Cast {
            source: include_str!("avacyns_judgment.jsonl"),
            spell: "f3ae58ed-8ef7-4e0a-945f-1f622157236b",
            land: "a3fb7228-e76b-4e96-a40e-20b5fed75685",
            mana,
            x,
            larger_bear: false,
            shares,
        };
        exercise(&case, |game| {
            if x.is_some() {
                object_in(game, Some(B), ZoneKind::Graveyard, BEAR);
            } else {
                object_in(game, None, ZoneKind::Battlefield, BEAR);
            }
            let view = game.project(A);
            assert_eq!(view.players.iter().find(|p| p.id == B).unwrap().life, 19);
        });
    }
}
