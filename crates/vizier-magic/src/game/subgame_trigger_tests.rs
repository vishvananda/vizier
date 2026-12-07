use super::*;

const ONULET: &str = "598f948b-bdd3-490f-b3e9-f0f9dc470522";
pub(super) const ONULET_SOURCE: &str = r#"{"oracle_id":"598f948b-bdd3-490f-b3e9-f0f9dc470522","name":"Onulet","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Construct","oracle_text":"When this creature dies, you gain 2 life.","power":"2","toughness":"2"}"#;

#[test]
fn child_opening_upkeep_does_not_trigger_parent_upkeep_abilities() {
    const TETRAVUS: &str = "85255c26-4e74-4cf0-91a6-78ddba5abdc6";
    let mut engine = engine_with_source(
        [4, 8],
        [TETRAVUS, TETRAVUS],
        include_str!("../../../../fixtures/cards/token-counter-conversion.jsonl"),
    );
    let permanents = [PlayerId(1), PlayerId(2)].map(|player| {
        let card = object_in(&engine, Some(player), ZoneKind::Library, TETRAVUS);
        super::super::instance_isolation::move_card(&mut engine, card, ZoneKind::Battlefield)
    });
    let parent = engine.state.active_flow_address();
    let mut command = 1;
    start(&mut engine, &mut command);
    keep_opening(&mut engine, &mut command);
    assert_eq!(engine.state.active_flow_address(), parent);
    assert!(engine.stack_objects().is_empty());
    assert!(engine.pending_trigger_order_decision().is_none());
    assert!(
        permanents
            .iter()
            .all(|permanent| engine.state.objects().get(*permanent).is_some())
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("opening turn isolation replay"),
        engine.state
    );
}

#[test]
fn parent_triggers_wait_for_aftermath_and_do_not_alias_child_zones() {
    for dies_in_parent in [true, false] {
        let mut engine = engine_with_cards([4, 7], [ONULET, FOREST]);
        let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Library, ONULET);
        let permanent =
            super::super::instance_isolation::move_card(&mut engine, card, ZoneKind::Battlefield);
        let parent = engine.state.active_flow_address();
        let mut command = 1;
        start(&mut engine, &mut command);
        let child = engine.state.active_flow_address();
        let destination = if dies_in_parent { parent } else { child };
        let context = engine.state.flow_context(destination).unwrap();
        let location = context
            .location(ZoneKind::Graveyard, Some(PlayerId(1)))
            .unwrap();
        // A canonical parent departure while the child is active. Ring's public
        // outside-game selection gets its own consumer test.
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                permanent,
                destination.game,
                location,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )])
            .unwrap();
        commit_fixture_event(
            &mut engine,
            &mut command,
            MagicEventKind::ZoneChanged(batch),
        );
        assert!(engine.stack_objects().is_empty());
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 20);
        let parent_queue = &engine
            .state
            .flow_context(parent)
            .unwrap()
            .flow()
            .pending_triggers;
        assert_eq!(parent_queue.len(), usize::from(dies_in_parent));
        assert!(
            parent_queue.iter().all(|trigger| matches!(
                trigger.origin.source(),
                Some(ObjectReference::LastKnown(_))
            ))
        );
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("restore deferred parent");
        let mut restored_command = command;
        keep_opening(&mut engine, &mut command);
        keep_opening(&mut restored, &mut restored_command);
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        assert_eq!(engine.state.active_flow_address(), parent);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 10);
        assert_eq!(engine.stack_objects().len(), usize::from(dies_in_parent));
        if dies_in_parent {
            for player in [PlayerId(1), PlayerId(2)] {
                pass(&mut engine, player, &mut command);
                pass(&mut restored, player, &mut restored_command);
            }
        }
        assert_eq!(
            engine.player(PlayerId(1)).unwrap().life.get(),
            if dies_in_parent { 12 } else { 10 }
        );
        assert!(engine.stack_objects().is_empty());
        assert_eq!(
            engine.serialization_record(),
            restored.serialization_record()
        );
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("parent trigger replay"),
            engine.state
        );
    }
}

#[test]
fn parent_observations_survive_a_yielded_child_result() {
    let mut ready = engine_with_cards([4, 7], [ONULET, FOREST]);
    let card = object_in(&ready, Some(PlayerId(1)), ZoneKind::Library, ONULET);
    let permanent =
        super::super::instance_isolation::move_card(&mut ready, card, ZoneKind::Battlefield);
    let parent = ready.state.active_flow_address();
    let mut command = 1;
    start(&mut ready, &mut command);
    let first = super::super::super::mulligan::next_player(&ready).unwrap();
    submit(
        &mut ready,
        first,
        &mut command,
        MagicCommand::KeepOpeningHand,
    );
    // Arrange a parent SBA for resumption. The actual last keep, child result,
    // return, parent death, trigger and checkpoint use the command boundary.
    let ObjectRole::Permanent(value) =
        &mut ready.state.objects_mut().get_mut(permanent).unwrap().role
    else {
        panic!("parent permanent")
    };
    value.damage.marked = 2_i64.into();
    ready.batches.clear();
    ready.idempotency.clear();
    ready.initial_state = crate::game::share_state(ready.state.clone());
    let last = super::super::super::mulligan::next_player(&ready).unwrap();
    let command_meta = meta(&ready, last, command);
    let mut expected = ready.clone();
    let expected_outcome = expected.submit(command_meta, MagicCommand::KeepOpeningHand);
    committed(&expected_outcome);
    assert_eq!(
        expected.stack_objects().len(),
        1,
        "resumed parent death trigger"
    );
    for mode in [
        crate::ExecutionMode::Checked,
        crate::ExecutionMode::Production,
    ] {
        let mut engine = ready.clone();
        engine.set_execution_mode(mode);
        engine.set_work_budget(1).unwrap();
        let mut outcome = engine
            .submit_tracked(command_meta, MagicCommand::KeepOpeningHand)
            .outcome;
        let mut observed_yields = 0;
        for _ in 0..10 {
            if !matches!(outcome, MagicOutcome::WorkYield(_)) {
                break;
            }
            assert_eq!(engine.state, ready.state);
            assert_eq!(engine.batches, ready.batches);
            let work = engine.boundary_work.as_ref().unwrap();
            observed_yields += usize::from(
                work.observed_triggers
                    .iter()
                    .any(|trigger| trigger.address == parent),
            );
            let mut restored = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .expect("restore scoped observation");
            restored.set_execution_mode(mode);
            let next = engine.resume_work_tracked().unwrap();
            assert_eq!(restored.resume_work_tracked(), Some(next.clone()));
            outcome = next.outcome;
        }
        assert!(
            observed_yields > 0,
            "missing yielded observation: {outcome:?}"
        );
        assert_eq!(outcome, expected_outcome);
        assert_eq!(engine.state, expected.state);
        assert_eq!(engine.state.active_flow_address(), parent);
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 10);
        assert_eq!(engine.stack_objects().len(), 1);
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .expect("yielded observation replay"),
            engine.state
        );
    }
}
