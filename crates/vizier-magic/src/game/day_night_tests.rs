use super::test_support::{CARDS, Driver, setup_battlefield};
use super::{MagicOutcome, day_night};
use crate::state::{
    DayNight, FaceOrientation, MagicEventKind, ObjectRole, PhaseKind, StepKind, TargetRef, ZoneKind,
};
use vizier_core::{MatchId, PlayerId};

const BOUND: &str = "00000000-0000-4000-8000-00000000f411";
const TRANSFORMER: &str = "00000000-0000-4000-8000-00000000f412";
const UNBOUND: &str = "00000000-0000-4000-8000-00000000f413";
const NIGHT: &str = "00000000-0000-4000-8000-00000000f415";
const SOURCES: &str = include_str!("../../../../fixtures/cards/foundation-day-night.jsonl");

fn setup(
    first: &[&'static str],
    second: &[&'static str],
) -> (
    super::MagicEngine,
    Driver,
    Vec<vizier_core::ObjectId>,
    Vec<vizier_core::ObjectId>,
) {
    let (engine, _, driver, a, b) = setup_battlefield(
        MatchId([78; 16]),
        &format!("{CARDS}\n{SOURCES}"),
        first,
        second,
    );
    (engine, driver, a, b)
}

fn thresholds_and_previous_active_player_control_the_designation() {
    let (mut engine, _, _, _) = setup(&[BOUND], &[]);
    assert_eq!(engine.active_game().day_night, DayNight::Day);
    let root = engine.state.root_game;
    let turn_id = engine.active_flow().turn.turn;
    let mut keys = Vec::new();
    for designation in [DayNight::Neither, DayNight::Day, DayNight::Night] {
        engine.state.instances.get_mut(root).unwrap().day_night = designation;
        keys.push(engine.state.rules_key());
    }
    assert_ne!(keys[0], keys[1]);
    assert_ne!(keys[1], keys[2]);
    assert_ne!(keys[0], keys[2]);
    for designation in [DayNight::Neither, DayNight::Day, DayNight::Night] {
        for active_spells in 0..=3 {
            let game = engine.state.instances.get_mut(root).unwrap();
            game.day_night = designation;
            for (player, spells) in [(PlayerId(1), active_spells), (PlayerId(2), 3)] {
                let usage = &mut game.players.get_mut(&player).unwrap().turn_usage;
                usage.turn = turn_id;
                usage.spells_cast = spells.into();
            }
            let events =
                day_night::turn_start(&engine.state, &engine.pack, &engine.characteristic_rules)
                    .unwrap();
            let expected = match (designation, active_spells) {
                (DayNight::Day, 0) => DayNight::Night,
                (DayNight::Night, 2..) => DayNight::Day,
                _ => designation,
            };
            if expected == designation {
                assert!(events.is_empty());
            } else {
                assert!(
                    matches!(events.as_slice(), [MagicEventKind::DayNightChanged { before, after, .. }] if *before == designation && *after == expected)
                );
            }
        }
    }
}

fn day_precedes_night_and_bound_faces_align_without_ordinary_transform() {
    let (mut engine, _, subjects, _) = setup(&[TRANSFORMER, UNBOUND], &[]);
    let subject = subjects[0];
    let unbound = subjects[1];
    let mut events = Vec::new();
    super::transform::push_mutation(
        engine.rules_query(),
        &TargetRef::Object(subject),
        &mut events,
    )
    .unwrap();
    assert!(events.is_empty());
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .day_night = DayNight::Night;
    let mutations =
        day_night::synchronize(&engine.state, &engine.pack, &engine.characteristic_rules).unwrap();
    assert!(
        matches!(mutations.as_slice(), [MagicEventKind::FaceStateChanged { object, after, .. }] if *object == subject && after.orientation == FaceOrientation::Transformed)
    );
    assert_ne!(subject, unbound);
    let (engine, _, _, _) = setup(&[BOUND], &[NIGHT]);
    assert_eq!(engine.active_game().day_night, DayNight::Day);
    let (engine, _, _, _) = setup(&[NIGHT], &[]);
    assert_eq!(engine.active_game().day_night, DayNight::Night);
}

fn turn_change_transforms_before_untap_and_persists_without_sources() {
    let (mut engine, mut driver, subjects, _) = setup(&[BOUND], &[]);
    let root = engine.state.root_game;
    let flow = engine.state.scheduler.active.flow;
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.phase = PhaseKind::Ending;
    after.step = Some(StepKind::End);
    let meta = super::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(800),
        actor: vizier_core::ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    let outcome = engine.commit(
        meta,
        crate::state::RulesSource::Rule(crate::state::RuleTag(730)),
        vec![MagicEventKind::TurnChanged {
            game: root,
            flow,
            before,
            after,
        }],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for _ in 0..2 {
        let outcome = driver.pass_holder(&mut engine);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert_eq!(engine.active_game().day_night, DayNight::Night);
    let events = &engine.batches().last().unwrap().events;
    let transform = events.iter().position(|event| matches!(event.kind, MagicEventKind::FaceStateChanged { object, .. } if object == subjects[0])).unwrap();
    let untap = events.iter().position(|event| matches!(&event.kind, MagicEventKind::TurnChanged { after, .. } if after.step == Some(StepKind::Untap))).unwrap();
    assert!(transform < untap);
    let bound = engine.state.objects().get(subjects[0]).unwrap();
    assert!(matches!(bound.role, ObjectRole::Permanent(_)));
    assert_eq!(engine.location(ZoneKind::Battlefield, None), bound.location);
    super::test_support::move_to_zone(
        &mut engine,
        subjects[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        801,
    );
    assert_eq!(engine.active_game().day_night, DayNight::Night);
    assert!(
        day_night::synchronize(&engine.state, &engine.pack, &engine.characteristic_rules)
            .unwrap()
            .is_empty()
    );
    driver.checkpoint(&engine);
}

fn back_face_participates_in_combat_after_the_turn_changes() {
    let (mut engine, mut driver, _, subjects) = setup(&[], &[BOUND]);
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.phase = PhaseKind::Ending;
    after.step = Some(StepKind::End);
    let meta = super::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(900),
        actor: vizier_core::ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    let event = MagicEventKind::TurnChanged {
        game: engine.state.root_game,
        flow: engine.active_flow_id(),
        before,
        after,
    };
    assert!(matches!(
        engine.commit(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(730)),
            vec![event]
        ),
        MagicOutcome::Committed(_)
    ));
    driver.pass_window(&mut engine);
    assert_eq!(engine.active_game().day_night, DayNight::Night);
    driver.pass_window(&mut engine);
    driver.pass_window(&mut engine);
    super::test_support::declare_attack(&mut engine, &mut driver, subjects[0]);
    super::test_support::resolve_unblocked_combat(&mut engine, &mut driver);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 15);
}

#[test]
fn designation_thresholds_transform_faces_and_combat() {
    super::day_night_abilities::tests::assertions();
    super::flip::tests::flip_is_one_way_and_preserves_incarnation_permanent_state_and_mana();
    super::flip::tests::ordinary_permanent_flips_status_without_inventing_an_alternative_face();
    super::flip::tests::flip_does_not_affect_a_phased_out_or_nonbattlefield_source();
    super::upkeep_transform_tests::previous_turn_conditions_count_each_player_and_ignore_current_turn();
    thresholds_and_previous_active_player_control_the_designation();
    day_precedes_night_and_bound_faces_align_without_ordinary_transform();
    turn_change_transforms_before_untap_and_persists_without_sources();
    back_face_participates_in_combat_after_the_turn_changes();
}

#[test]
fn repeated_designations_align_concurrent_and_reentered_objects() {
    let (mut engine, _, first, second) = setup(&[BOUND], &[BOUND]);
    let mut objects = vec![first[0], second[0]];
    let root = engine.state.root_game;
    for (index, after) in [DayNight::Night, DayNight::Day, DayNight::Night]
        .into_iter()
        .enumerate()
    {
        let before = engine.active_game().day_night;
        let outcome = engine.commit(
            super::MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: vizier_core::ClientCommandId(1200 + index as u64),
                actor: vizier_core::ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::System,
            },
            crate::state::RulesSource::Rule(crate::state::RuleTag(730)),
            vec![MagicEventKind::DayNightChanged {
                game: root,
                before,
                after,
            }],
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        for object in &objects {
            let face = &engine
                .state
                .objects()
                .get(*object)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .face;
            assert_eq!(
                face.orientation,
                if after == DayNight::Night {
                    FaceOrientation::Transformed
                } else {
                    FaceOrientation::Normal
                }
            );
        }
    }
    let departed = objects[0];
    let definition = engine
        .state
        .objects()
        .get(departed)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .card_definition();
    let permanent = engine.state.objects().get(departed).unwrap().role.clone();
    super::test_support::move_to_zone(
        &mut engine,
        departed,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1210,
    );
    let grave = engine
        .rules_query()
        .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    super::test_support::move_to_zone(
        &mut engine,
        grave,
        ZoneKind::Battlefield,
        None,
        permanent,
        1211,
    );
    objects = engine
        .rules_query()
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| {
            engine
                .state
                .objects()
                .get(*id)
                .unwrap()
                .representation
                .card_like()
                .is_some_and(|card| card.card_definition() == definition)
        })
        .collect();
    assert!(!objects.contains(&departed));
    assert!(!objects.contains(&grave));
    assert_eq!(objects.len(), 2);
    for object in objects {
        assert_eq!(
            engine
                .state
                .objects()
                .get(object)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .face
                .orientation,
            FaceOrientation::Transformed
        );
    }
}
