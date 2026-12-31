use super::*;

fn ping(live: &mut MagicEngine, decks: &[SimulationDecklist], target: SimulationTarget) {
    let player = super::super::super::hypothetical::decision_actor(live);
    let world = imported(live, decks, player);
    execute(live, decks, activation(&world));
    execute(live, decks, SimulationActionKind::ChooseTarget(target));
}

fn announced_source(live: &MagicEngine, decks: &[SimulationDecklist]) -> AnalysisHandle {
    let observed = observation(live, decks, PlayerId(1));
    let SimulationStackKind::ActivatedAbility {
        source: SimulationSourceRef::Present(source),
        ..
    } = observed.stack[0].kind
    else {
        panic!("present source");
    };
    source
}

fn kill_source(live: &mut MagicEngine, decks: &[SimulationDecklist]) {
    execute(live, decks, SimulationActionKind::Pass);
    let source = announced_source(live, decks);
    ping(live, decks, SimulationTarget::Card(source));
    for _ in 0..2 {
        execute(live, decks, SimulationActionKind::Pass);
    }
}

fn departed(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(twin);
    if twin {
        let hidden = live.objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))[0];
        let previous = live.state.last_known.len();
        move_card(&mut live, hidden, ZoneKind::Library);
        assert!(live.state.last_known.len() > previous);
    }
    ping(&mut live, &decks, SimulationTarget::Player(PlayerId(2)));
    kill_source(&mut live, &decks);
    (live, decks)
}

#[test]
fn simulation_ability_departed_hidden_twins_ignore_private_allocations_and_history() {
    let (left, decks) = departed(false);
    let (right, _) = departed(true);
    assert_ne!(left.state.last_known.len(), right.state.last_known.len());
    assert_ne!(left.state.revision, right.state.revision);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let a = observation(&left, &decks, viewer);
        let b = observation(&right, &decks, viewer);
        assert_eq!(a, b);
        assert_eq!(a.past_permanents.len(), 1);
        equal(&left, &decks, &imported(&left, &decks, viewer));
        equal(&right, &decks, &imported(&right, &decks, viewer));
    }
}

#[test]
fn simulation_ability_rejects_orphan_nonlethal_and_repeated_past_sources() {
    let (live, decks) = departed(false);
    let original = observation(&live, &decks, PlayerId(1));
    for variation in 0..5 {
        let mut observed = original.clone();
        match variation {
            0 => observed.past_permanents[0].facts.damage = 0,
            1 => observed.past_permanents[0].facts.owner = PlayerId(2),
            2 => {
                observed
                    .past_permanents
                    .push(observed.past_permanents[0].clone());
                observed.past_permanents[1].handle = SimulationPastHandle(2);
            }
            3 => {
                let mut duplicate = observed.stack[0].clone();
                duplicate.handle = AnalysisHandle(10_000);
                observed.stack.push(duplicate);
                observed.timing.stack_count += 1;
            }
            _ => observed.past_permanents.clear(),
        }
        assert!(ObservedSimulationPosition::import(live.pack.clone(), observed).is_err());
    }
}

#[test]
fn simulation_ability_past_witnesses_reject_missing_duplicate_and_non_grave_cards() {
    let (live, decks) = departed(false);
    let observed = observation(&live, &decks, PlayerId(1));
    let assumed = sample_hypothesis(&live.pack, &observed, &decks, [71; 32], 72).unwrap();
    let position = ObservedSimulationPosition::import(live.pack.clone(), observed.clone()).unwrap();
    for variation in 0..4 {
        let mut malformed = assumed.clone();
        match variation {
            0 => malformed.past_cards.clear(),
            1 => malformed.past_cards.push(malformed.past_cards[0].clone()),
            2 => malformed.past_cards[0].current_card = observed.battlefield[0].handle,
            _ => malformed.past_cards[0].past = SimulationPastHandle(99),
        }
        assert!(matches!(
            position.materialize(&malformed),
            Err(SimulationError::InvalidHypothesis)
        ));
    }
}

#[test]
fn simulation_ability_same_departed_source_and_target_reuses_one_physical_card() {
    let (mut live, decks) = fixture(false);
    let world = imported(&live, &decks, PlayerId(1));
    let targeting = execute(&mut live, &decks, activation(&world));
    // Compare the direct choices with the projected actions while both
    // copies are still on the battlefield and the source is untapped.
    {
        let _verify = crate::state::MemoVerification::enter();
        targeting.legal_actions(1024).unwrap();
    }
    let own = observation(&live, &decks, PlayerId(1))
        .target_choice
        .unwrap()
        .announcement
        .source();
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(own)),
    );
    kill_source(&mut live, &decks);
    let observed = observation(&live, &decks, PlayerId(1));
    assert_eq!(observed.past_permanents.len(), 1);
    let SimulationStackKind::ActivatedAbility {
        source: SimulationSourceRef::Departed(source),
        ..
    } = observed.stack[0].kind
    else {
        panic!("departed source and target");
    };
    let SimulationStackTarget::DepartedCard(target) = observed.stack[0].kind.targets()[0] else {
        panic!("departed target");
    };
    assert_eq!(source, target);
    let world = imported(&live, &decks, PlayerId(1));
    equal(&live, &decks, &world);
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    assert!(live.stack_objects().is_empty());
    assert_eq!(live.player(PlayerId(1)).unwrap().life.get(), 20);
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 20);
}

#[test]
fn simulation_ability_retirement_uses_sba_without_inventing_damage_or_inventory() {
    let (mut prefix, decks) = fixture(false);
    ping(&mut prefix, &decks, SimulationTarget::Player(PlayerId(2)));
    let export = prefix
        .simulation_export_with_profile(PlayerId(1), &decks, PROFILE)
        .unwrap();
    let old_object = export.bindings[&announced_source(&prefix, &decks)];
    // This clone is a test comparator only. The runtime constructor never accepts it.
    let mut actual = prefix.clone();
    kill_source(&mut actual, &decks);
    let observed = observation(&actual, &decks, PlayerId(1));
    let assumed = sample_hypothesis(&actual.pack, &observed, &decks, [74; 32], 75).unwrap();
    let witness = &assumed.past_cards[0];
    let mut bindings = BTreeMap::from([(witness.current_card, old_object)]);
    let past = BTreeMap::from([(witness.past, old_object)]);
    let before_batches = prefix.batches.len();
    let before_cards = prefix.state.components.len();
    super::super::super::simulation_past_root::retire(
        &mut prefix,
        &observed,
        &assumed,
        &past,
        &mut bindings,
    )
    .unwrap();
    let events = prefix.batches[before_batches..]
        .iter()
        .flat_map(|batch| &batch.events)
        .collect::<Vec<_>>();
    assert!(events.iter().any(|event| matches!(
        event.kind,
        crate::state::MagicEventKind::PermanentChanged { .. }
    )));
    assert!(
        events
            .iter()
            .any(|event| matches!(event.kind, crate::state::MagicEventKind::ZoneChanged(_)))
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event.kind, crate::state::MagicEventKind::DamageDealt(_)))
    );
    assert_eq!(prefix.state.components.len(), before_cards);
    assert!(prefix.rules_query().object(old_object).is_none());
    assert_ne!(bindings[&witness.current_card], old_object);
}

#[test]
fn simulation_ability_target_root_rejections_and_budget_do_not_consume_continuation() {
    let (mut live, decks) = fixture(false);
    let world = imported(&live, &decks, PlayerId(1));
    let pending = execute(&mut live, &decks, activation(&world));
    let before = pending.transposition_key();
    let action = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    };
    assert!(matches!(
        pending.fork_after(&action, 0).unwrap(),
        SimulationTransition::WorkLimit { work_used: 0 }
    ));
    let invalid = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::ChooseTarget(SimulationTarget::Card(AnalysisHandle(99_999))),
    };
    assert!(matches!(
        pending.fork_after(&invalid, 1000),
        Err(SimulationError::InvalidAction)
    ));
    let wrong_player = SimulationAction {
        player: PlayerId(2),
        ..action.clone()
    };
    assert!(matches!(
        pending.fork_after(&wrong_player, 1000),
        Err(SimulationError::InvalidAction)
    ));
    assert_eq!(pending.transposition_key(), before);
    let root = live
        .simulation_root_with_profile(PlayerId(1), &decks, PROFILE)
        .unwrap();
    execute(&mut live, &decks, SimulationActionKind::CancelTarget);
    assert!(
        root.prepare_dispatch(&live, &action, (ActorId(1), ClientCommandId(1_000_000)))
            .is_err()
    );
    let resolved = apply(&pending, &action);
    assert_eq!(
        resolved
            .simulation_export(PlayerId(1))
            .unwrap()
            .observation
            .stack
            .len(),
        1
    );
}
