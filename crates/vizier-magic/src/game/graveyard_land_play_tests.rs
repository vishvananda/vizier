use super::test_support::{CARDS, FOREST, move_to_zone, setup_battlefield};
use super::*;
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000007732";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007732","name":"Generic Graveyard Land Permission","layout":"normal","type_line":"Artifact","oracle_text":"You may play lands from your graveyard."}"#;

pub(super) fn permission_follows_control_phasing_departure_and_land_usage() {
    let (mut engine, _, mut driver, first, second) = setup_battlefield(
        MatchId([73; 16]),
        &format!("{CARDS}\n{SOURCE}"),
        &[SUBJECT, FOREST, FOREST],
        &[FOREST],
    );
    let a = PlayerId(1);
    let b = PlayerId(2);
    for (object, player, timestamp) in [(first[1], a, 100), (first[2], a, 101), (second[0], b, 102)]
    {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Graveyard,
            Some(player),
            ObjectRole::ZoneCard,
            timestamp,
        );
    }
    let lands = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
        .to_vec();
    let other = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(b)))[0];
    assert!(graveyard_land_play::allows(&engine, a, lands[0]));
    assert!(!graveyard_land_play::allows(&engine, a, other));
    for (controller, phased, expected_a, expected_b) in [
        (a, true, false, false),
        (b, false, false, true),
        (a, false, true, false),
    ] {
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(first[0]).unwrap().role
        else {
            panic!("permanent")
        };
        permanent.base_controller = controller;
        permanent.phased_out = phased;
        assert_eq!(
            graveyard_land_play::allows(&engine, a, lands[0]),
            expected_a
        );
        assert_eq!(graveyard_land_play::allows(&engine, b, other), expected_b);
    }
    driver.checkpoint(&engine);
    driver.commit(&mut engine, a, MagicCommand::PlayLand { object: lands[0] });
    driver.rejected(
        &mut engine,
        a,
        MagicCommand::PlayLand { object: lands[1] },
        CommandRejection::LandLimit,
    );
    move_to_zone(
        &mut engine,
        first[0],
        ZoneKind::Graveyard,
        Some(a),
        ObjectRole::ZoneCard,
        200,
    );
    assert!(!graveyard_land_play::allows(&engine, a, lands[1]));
}

pub(super) fn issued_graveyard_land_play_roundtrips_both_recipients_and_independent_roots() {
    super::graveyard_land_play_wire_tests::issued_land_play();
}
