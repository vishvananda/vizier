//! The public day/night designation survives without a bound permanent.
use super::*;
use crate::state::DayNight;

#[test]
fn day_night_without_bound_permanents_survives_each_recipient_root() {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#,
    ).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([84; 16]),
        [84; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![forest; 2]),
            (PlayerId(2), vec![forest; 2]),
        ],
        1,
    )
    .unwrap();
    for designation in [DayNight::Neither, DayNight::Day, DayNight::Night] {
        let game = engine.state.active_game_id();
        engine.state.instances.get_mut(game).unwrap().day_night = designation;
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            assert_eq!(graph.day_night, designation);
            let root = MagicEngine::from_semantic_graph(
                MatchId([85; 16]),
                [85; 32],
                pack.clone(),
                &graph,
                &truth(&engine, &graph),
            )
            .unwrap();
            assert_eq!(root.state.active_instance().day_night, designation);
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        }
    }
}
