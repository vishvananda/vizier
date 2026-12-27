use super::super::test_support::{move_to_zone, object_in, setup_battlefield};
use crate::state::{
    CopyState, ObjectReference, ObjectRole, TargetRef, ZoneDestination, ZoneKind,
    derive_copiable_values,
};
use vizier_core::{MatchId, PlayerId};

const MAZE: &str = "00000000-0000-4000-8000-000000000292";
const ARTIFACT: &str = "00000000-0000-4000-8000-000000000293";
const LAND: &str = "00000000-0000-4000-8000-000000000294";
const CREATURE: &str = "00000000-0000-4000-8000-000000000295";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000292","name":"Generic Entry Maze","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"Artifacts and lands enter tapped."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000293","name":"Generic Entry Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"This artifact enters tapped."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000294","name":"Generic Entry Land","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"This land enters tapped unless a player has 13 or less life.\n{T}: Add {G}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000295","name":"Generic Entry Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
);

pub(in crate::game) fn assert_global_entry_tap_matches_both_controllers_and_only_named_types() {
    let (mut engine, _, _, _, _) = setup_battlefield(
        MatchId([92; 16]),
        CARDS,
        &[MAZE, ARTIFACT],
        &[MAZE, LAND, CREATURE],
    );
    let artifact = object_in(&engine, None, ZoneKind::Battlefield, ARTIFACT);
    let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    let creature = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    let query = engine.rules_query();
    assert!(
        query
            .permanent_types_enter_tapped(artifact, PlayerId(1), None)
            .expect("artifact rule")
    );
    assert!(
        query
            .permanent_types_enter_tapped(land, PlayerId(2), None)
            .expect("land rule")
    );
    assert!(
        !query
            .permanent_types_enter_tapped(creature, PlayerId(2), None)
            .expect("creature rule")
    );
    let artifact_copy = CopyState {
        copiable: derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            artifact,
        )
        .expect("artifact values"),
        copied_from: ObjectReference::Live(artifact),
        creator: None,
        established_at: engine.state.next_timestamp,
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    };
    assert!(
        query
            .permanent_types_enter_tapped(creature, PlayerId(2), Some(&artifact_copy))
            .expect("entering as an artifact copy")
    );

    let request = super::super::zone_move::plan_with_tapped(
        engine.rules_query(),
        &TargetRef::Object(artifact),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(1),
        false,
    )
    .expect("entry plan")
    .expect("entry request");
    assert!(matches!(
        request.destination,
        ZoneDestination::Move { role, .. }
            if matches!(*role, ObjectRole::Permanent(ref permanent) if permanent.tapped)
    ));

    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .life = 13.into();
    let land_request = super::super::zone_move::plan_with_tapped(
        engine.rules_query(),
        &TargetRef::Object(land),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(2),
        false,
    )
    .expect("land entry plan")
    .expect("land entry request");
    assert!(matches!(
        land_request.destination,
        ZoneDestination::Move { role, .. }
            if matches!(*role, ObjectRole::Permanent(ref permanent) if permanent.tapped)
    ));

    let maze = object_in(&engine, None, ZoneKind::Battlefield, MAZE);
    let other_maze = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            *object != maze && engine.card_definition(*object) == engine.pack.id_for_oracle(MAZE)
        })
        .expect("second maze");
    move_to_zone(
        &mut engine,
        maze,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        93,
    );
    assert!(
        engine
            .rules_query()
            .permanent_types_enter_tapped(artifact, PlayerId(2), None)
            .expect("second source remains")
    );
    move_to_zone(
        &mut engine,
        other_maze,
        ZoneKind::Graveyard,
        Some(PlayerId(2)),
        ObjectRole::ZoneCard,
        94,
    );
    assert!(
        !engine
            .rules_query()
            .permanent_types_enter_tapped(artifact, PlayerId(2), None)
            .expect("departed source")
    );
    let land_request = super::super::zone_move::plan_with_tapped(
        engine.rules_query(),
        &TargetRef::Object(land),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(2),
        false,
    )
    .expect("unrestricted land entry plan")
    .expect("unrestricted land entry request");
    assert!(matches!(
        land_request.destination,
        ZoneDestination::Move { role, .. }
            if matches!(*role, ObjectRole::Permanent(ref permanent) if !permanent.tapped)
    ));
    let old_maze = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, MAZE);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        old_maze,
        ZoneKind::Battlefield,
        None,
        super::super::actions::permanent(PlayerId(1), timestamp, false),
        95,
    );
    let returned_maze = object_in(&engine, None, ZoneKind::Battlefield, MAZE);
    assert_ne!(returned_maze, maze);
    assert!(
        engine
            .rules_query()
            .permanent_types_enter_tapped(artifact, PlayerId(2), None)
            .expect("new incarnation applies")
    );
}
