use super::*;
use crate::game::test_support::{Driver, engine_with_cardpack_and_opening, object_in};

const LAND: &str = "00000000-0000-4000-8000-000000000918";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000918","name":"Generic Charged Land","layout":"normal","type_line":"Land","oracle_text":"This land enters with a charge counter on it.\n{T}, Remove a charge counter from this land: Add {G}.","produced_mana":["G"]}"#;

pub(super) fn assert_playing_a_land_applies_its_typed_entry_counter_replacement() {
    let pack = CardPack::from_json_lines(SOURCE).expect("charged land cardpack");
    let mut engine = engine_with_cardpack_and_opening(MatchId([18; 16]), pack, &[LAND], &[LAND], 1);
    let player = PlayerId(1);
    let in_hand = object_in(&engine, Some(player), ZoneKind::Hand, LAND);

    Driver::new().commit(
        &mut engine,
        player,
        MagicCommand::PlayLand { object: in_hand },
    );

    let entered = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    assert_ne!(entered, in_hand, "entry creates a new object incarnation");
    assert_eq!(
        engine
            .state
            .objects()
            .get(entered)
            .expect("land")
            .counters
            .get(&super::super::CHARGE_COUNTER)
            .map_or(0, |count| count.get()),
        1,
    );
}
