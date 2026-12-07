use super::*;
use crate::game::test_support::{CARDS, FOREST, engine_with_cardpack_and_opening, object_in};
use crate::state::{LOYALTY_COUNTER, ZoneDestination};
use vizier_core::{CheckedI64, MatchId, PlayerId};

const WALKER: &str = "00000000-0000-4000-8000-00000000a139";
const WALKER_JSON: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a139","name":"Test Walker","layout":"normal","type_line":"Legendary Planeswalker — Jace","oracle_text":"+1: You gain 1 life.","loyalty":"3","keywords":[]}"#;

pub(crate) fn temporary_exile_return_sets_initial_planeswalker_loyalty() {
    let pack =
        CardPack::from_json_lines(&format!("{CARDS}\n{WALKER_JSON}")).expect("walker card pack");
    let engine = engine_with_cardpack_and_opening(
        MatchId(*b"linked-exile-pw1"),
        pack,
        &[WALKER, FOREST, FOREST],
        &[FOREST, FOREST, FOREST],
        3,
    );
    let walker = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, WALKER);
    for (noted, expected_loyalty, tapped) in [
        (None, 3, false),
        (
            Some([(LOYALTY_COUNTER, CheckedI64::new(2))].into()),
            5,
            true,
        ),
    ] {
        let request = super::return_request(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            walker,
            PlayerId(1),
            noted,
        )
        .expect("planeswalker return request")
        .expect("permitted return");
        let ZoneDestination::Move { counters, role, .. } = request.destination else {
            panic!("return request should move the planeswalker");
        };
        assert_eq!(
            counters.get(&LOYALTY_COUNTER),
            Some(&CheckedI64::new(expected_loyalty))
        );
        let ObjectRole::Permanent(permanent) = *role else {
            panic!("returned permanent");
        };
        assert_eq!(permanent.tapped, tapped);
    }
}
