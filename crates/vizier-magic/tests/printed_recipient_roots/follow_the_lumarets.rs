//! Infusion reads the turn event when the spell resolves.
use crate::common::region;
use crate::knight::object_in;
use crate::observed_selection::{A, BEAR, Case, FOREST, MEMNITE, SHOCK};
use vizier_magic_wire::state::ZoneKind;

const BASE: Case = Case {
    source: include_str!("follow_the_lumarets.jsonl"),
    spell: "5bb38d08-582e-43aa-9507-7c20759978ec",
    mana: 2,
    gain: None,
    window: &[MEMNITE, FOREST, SHOCK, BEAR],
    cap: 1,
};

#[test]
fn ordinary_limit_with_hidden_fifth_card() {
    BASE.exercise(&[BEAR], |game| {
        assert_eq!(
            region(game, A, ZoneKind::Hand),
            vec![object_in(game, Some(A), ZoneKind::Hand, BEAR)]
        );
    });
}

#[test]
fn gained_life_allows_two_reveals_from_both_roots() {
    let gained = Case {
        gain: Some("15d2176b-ab3d-4738-bcbc-bcebf891d16e"),
        mana: 3,
        cap: 2,
        ..BASE
    };
    gained.exercise(&[BEAR, FOREST], |game| {
        assert_eq!(region(game, A, ZoneKind::Hand).len(), 2);
        for name in [BEAR, FOREST] {
            object_in(game, Some(A), ZoneKind::Hand, name);
        }
    });
}
