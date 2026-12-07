use super::*;
use crate::game::tests::instance_isolation::move_card;

#[test]
fn retrieving_parent_oubliette_releases_its_phased_creature_in_the_parent() {
    let (mut engine, _) = parent_engine(OUBLIETTE);
    let parent = engine.state.active_flow_address();
    let onulet = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, ONULET);
    let onulet = move_card(&mut engine, onulet, ZoneKind::Battlefield);
    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, OUBLIETTE);
    let source = move_card(&mut engine, source, ZoneKind::Hand);
    let mut command = 1;
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    committed(&resolve(&mut engine, &mut command));
    let choice = engine
        .pending_target_decision()
        .expect("phasing trigger target");
    let origin = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    let answer_meta = meta(&engine, PlayerId(1), origin);
    committed(&engine.submit(
        answer_meta,
        choice.choose_single(Target::Object(onulet)).unwrap(),
    ));
    committed(&resolve(&mut engine, &mut command));
    let source = object_in(&engine, None, ZoneKind::Battlefield, OUBLIETTE);
    let component = engine
        .state
        .objects()
        .get(source)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    assert!(permanent(&engine, onulet).phased_out);
    child_with_ring(&mut engine, &mut command);
    assert!(permanent(&engine, onulet).phased_out);
    let child = engine.state.active_flow_address();
    activate(&mut engine, &mut command, RING);
    committed(&resolve(&mut engine, &mut command));
    activate(&mut engine, &mut command, DRAW);
    let MagicOutcome::SuspendedComponent(choice) = resolve(&mut engine, &mut command) else {
        panic!("outside card choice");
    };
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    let answer = choice.choose(component).unwrap();
    let meta = meta(&engine, PlayerId(1), command);
    let outcome = engine.submit(meta, answer.clone());
    committed(&outcome);
    assert_eq!(restored.submit(meta, answer), outcome);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert_eq!(engine.state.active_flow_address(), child);
    assert!(!permanent(&engine, onulet).phased_out);
    assert!(permanent(&engine, onulet).tapped);
    assert_eq!(
        engine.state.objects().get(onulet).unwrap().game,
        parent.game
    );
    assert!(
        engine
            .state
            .flow_context(parent)
            .unwrap()
            .flow()
            .pending_triggers
            .is_empty()
    );
    assert!(engine.stack_objects().is_empty());
    assert!(
        engine
            .state
            .effects()
            .iter()
            .all(|(_, effect)| effect.game != parent.game)
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

fn permanent(engine: &MagicEngine, object: ObjectId) -> &crate::state::PermanentState {
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(object).unwrap().role else {
        panic!("permanent");
    };
    permanent
}
