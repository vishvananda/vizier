use super::*;

#[test]
fn child_combat_loss_keeps_combat_and_blocking_restrictions_out_of_the_parent() {
    let (mut engine, _, mut driver, attackers, blockers) =
        setup_battlefield(match_id_for(false), &cards(false), &[BEARS], &[YDWEN]);
    let components = [attackers[0], blockers[0]].map(|object| {
        engine
            .state
            .objects()
            .get(object)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .components()[0]
    });
    let parent = engine.state.active_flow_address();
    let child = crate::game::tests::instance_isolation::select_child(&mut engine);
    let requests = engine
        .state
        .objects_in_game(parent.game)
        .map(|(object, value)| {
            let region = engine
                .state
                .instances
                .get(parent.game)
                .unwrap()
                .regions
                .get(value.location.region)
                .unwrap();
            let owner = match region.scope {
                crate::state::RegionScope::Player(player) => Some(player),
                crate::state::RegionScope::Shared => None,
                _ => panic!("fixture region"),
            };
            ZoneChangeRequest::move_to(
                object,
                child.game,
                engine.location(region.kind, owner),
                RegionPlacement::Top,
                value.role.clone(),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).unwrap();
    let event = crate::state::CommittedEvent {
        sequence: engine.state.next_event,
        provenance: crate::state::EventProvenance {
            source: RulesSource::Rule(RuleTag(729)),
            cause: crate::state::CauseRef::Rule(RuleTag(729)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: crate::state::VisibilityScope::Private,
        kind: MagicEventKind::ZoneChanged(batch),
    };
    crate::state::apply_committed_event(&mut engine.state, &event).unwrap();
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    let frozen_parent = engine.state.instances.get(parent.game).unwrap().clone();
    let [attacker, blocker] = components.map(|component| {
        engine
            .state
            .components
            .get(component)
            .unwrap()
            .current_object
            .unwrap()
    });
    declare_blocks(&mut engine, &mut driver, &[attacker], &[blocker]);
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    let mut replay_driver = Driver {
        next_command: driver.next_command,
        ..Driver::new()
    };
    for (driver, engine) in [
        (&mut driver, &mut engine),
        (&mut replay_driver, &mut restored),
    ] {
        driver.pass_window(engine);
        driver.call_heads(engine);
    }
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let combat = engine.active_flow().combat.as_ref().unwrap();
    assert!(combat.blockers.is_empty());
    assert_eq!(
        combat.attackers[0].block_status,
        crate::state::BlockStatus::Unblocked
    );
    assert!(!engine.can_block(blocker, PlayerId(2)));
    assert_eq!(
        engine.state.instances.get(parent.game).unwrap(),
        &frozen_parent
    );
    assert!(
        engine
            .state
            .effects()
            .iter()
            .all(|(_, effect)| effect.game == child.game)
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}
