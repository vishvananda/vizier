use super::*;

#[test]
fn ring_recovers_removed_cards_before_or_after_the_child_returns() {
    for return_before_retrieval in [false, true] {
        let (mut engine, mut command, _, _) = setup();
        let root = engine.state.root_game;
        let child = engine.state.active_game_id();
        let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FOREST);
        let component = engine
            .state
            .objects()
            .get(card)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .components()[0];
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::retire(card)])
            .unwrap();
        commit_fixture_event(
            &mut engine,
            &mut command,
            MagicEventKind::ZoneChanged(batch),
        );
        assert_eq!(
            engine
                .state
                .components
                .get(component)
                .unwrap()
                .current_object,
            None
        );
        assert_eq!(
            engine.state.outside_component_pool(child, component),
            Some((root, PlayerId(1)))
        );
        let restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        if return_before_retrieval {
            submit(
                &mut engine,
                PlayerId(2),
                &mut command,
                MagicCommand::Concede,
            );
            assert_eq!(engine.state.active_game_id(), root);
            assert!(matches!(
                engine.state.instances.record(child).unwrap().status(),
                GameInstanceStatus::Retired { .. }
            ));
            assert_eq!(
                engine
                    .state
                    .components
                    .get(component)
                    .unwrap()
                    .current_object,
                None
            );
            assert_eq!(
                engine.state.outside_component_pool(root, component),
                Some((root, PlayerId(1)))
            );
            place_devices(&mut engine, &mut command);
        }
        activate(&mut engine, &mut command, RING);
        committed(&resolve(&mut engine, &mut command));
        activate(&mut engine, &mut command, DRAW);
        let MagicOutcome::SuspendedComponent(choice) = resolve(&mut engine, &mut command) else {
            panic!("outside card choice");
        };
        assert!(choice.candidates.contains(&component));
        assert!(engine.project(PlayerId(2)).component.is_none());
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .unwrap();
        let answer = choice.choose(component).unwrap();
        let meta = meta(&engine, PlayerId(1), command);
        let outcome = engine.submit(meta, answer.clone());
        committed(&outcome);
        assert_eq!(restored.submit(meta, answer.clone()), outcome);
        assert_eq!(restored.submit(meta, answer), outcome);
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let object = engine
            .state
            .components
            .get(component)
            .unwrap()
            .current_object
            .unwrap();
        assert_ne!(object, card);
        assert_eq!(engine.owner(object), Some(PlayerId(1)));
        assert_eq!(
            engine.state.objects().get(object).unwrap().game,
            engine.state.active_game_id()
        );
        assert_eq!(
            engine.state.objects().get(object).unwrap().location,
            engine.location(ZoneKind::Hand, Some(PlayerId(1)))
        );
        assert!(
            !engine.state.instances.get(root).unwrap().players[&PlayerId(1)]
                .outside_game
                .contains(&component)
        );
        if !return_before_retrieval {
            command += 1;
            submit(
                &mut engine,
                PlayerId(2),
                &mut command,
                MagicCommand::Concede,
            );
            assert_eq!(engine.state.active_game_id(), root);
            let returned = engine
                .state
                .components
                .get(component)
                .unwrap()
                .current_object
                .unwrap();
            assert_eq!(
                engine.state.objects().get(returned).unwrap().location,
                engine.location(ZoneKind::Library, Some(PlayerId(1)))
            );
        }
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}

fn place_devices(engine: &mut MagicEngine, command: &mut u64) {
    let requests = [RING, DRAW].map(|oracle| {
        ZoneChangeRequest::move_to(
            object_in(engine, Some(PlayerId(1)), ZoneKind::Library, oracle),
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
        )
    });
    let batch = engine.zone_batch(&requests).unwrap();
    commit_fixture_event(engine, command, MagicEventKind::ZoneChanged(batch));
}
