use super::super::test_support::{CARDS, move_to_zone, setup_battlefield};
use super::*;

const SUBJECT: &str = "00000000-0000-4000-8000-000000000991";
const RELIC: &str = "00000000-0000-4000-8000-000000000992";
const SOURCES: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000991","name":"Generic Metalcraft Construct","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","oracle_text":"Metalcraft — This creature gets +1/+3 as long as you control three or more artifacts.\nMetalcraft — This creature has flying as long as you control three or more artifacts.","keywords":["Metalcraft"],"power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000000992","name":"Generic Metalcraft Relic","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","power":"1","toughness":"3"}"#;

pub(super) fn artifact_threshold_counts_source_and_tracks_control_phasing_and_departure() {
    let cards = format!("{CARDS}\n{SOURCES}");
    let (mut engine, _, _, first, second) = setup_battlefield(
        MatchId(*b"metalcraft-test-"),
        &cards,
        &[SUBJECT, RELIC, RELIC],
        &[SUBJECT, RELIC],
    );
    let flying = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    let stats = |engine: &MagicEngine, object| {
        let current = engine.current_characteristics(object).unwrap();
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get(),
            current.keywords.contains(&flying),
        )
    };
    assert!(stats(&engine, first[0]).2);
    assert!(
        !stats(&engine, second[0]).2,
        "opponent's artifacts do not count"
    );
    assert_eq!(stats(&engine, first[0]).0, 3);
    assert_eq!(stats(&engine, first[0]).1, 5);
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(first[2]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = true;
    assert!(
        !stats(&engine, first[0]).2,
        "phased-out artifacts do not count"
    );
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(first[2]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = false;
    permanent.base_controller = PlayerId(2);
    assert_eq!(stats(&engine, first[0]).0, 2);
    assert_eq!(
        stats(&engine, second[0]).0,
        3,
        "current control counts, not ownership"
    );
    move_to_zone(
        &mut engine,
        first[2],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1,
    );
    assert!(
        !stats(&engine, second[0]).2,
        "departing artifacts remove flying"
    );
    assert_eq!(stats(&engine, second[0]).1, 2);
}
