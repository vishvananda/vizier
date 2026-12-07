use super::*;

fn attacking_bears() -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(false);
    // This is ordinary test setup, before any public observation is exported.
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    let object = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|object| live.card_definition(*object) == Some(bears))
        .unwrap();
    move_card(&mut live, object, ZoneKind::Battlefield);
    let address = live.state.active_flow_address();
    let timestamp = live.state.next_timestamp;
    {
        let turn = &mut live
            .state
            .instances
            .get_mut(address.game)
            .unwrap()
            .flows
            .get_mut(address.flow)
            .unwrap()
            .turn;
        turn.started_at = timestamp;
        turn.player_turn_starts = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| (player, timestamp))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into();
    }
    for _ in 0..12 {
        let player = super::super::super::hypothetical::decision_actor(&live);
        let world = imported(&live, &decks, player);
        let actions = world.legal_actions(1024).unwrap().actions;
        let attack = actions.into_iter().find(|action| {
            matches!(&action.kind, SimulationActionKind::Attack { attackers, .. } if attackers.len() == 1)
        });
        if let Some(action) = attack {
            execute(&mut live, &decks, action.kind);
            return (live, decks);
        }
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    panic!("fixture did not reach actual attacker declaration");
}

#[test]
fn simulation_spell_counterspell_window_preserves_declared_combat() {
    let (mut live, decks) = attacking_bears();
    execute(&mut live, &decks, SimulationActionKind::Pass);
    cast(&mut live, &decks, BOLT);
    let before = observation(&live, &decks, PlayerId(2));
    let attacker = before.combat.as_ref().unwrap().attackers[0].attacker;
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Card(attacker),
        &[MOUNTAIN],
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    let observation = observation(&live, &decks, PlayerId(1));
    assert!(observation.stack.is_empty());
    assert_eq!(observation.combat.as_ref().unwrap().attackers.len(), 1);
    assert_eq!(
        observation
            .battlefield
            .iter()
            .find(|card| card.handle == observation.combat.as_ref().unwrap().attackers[0].attacker)
            .unwrap()
            .facts
            .damage,
        0
    );
    imported(&live, &decks, PlayerId(1));
}

#[test]
fn simulation_spell_semantic_counter_retirement_does_not_invent_cards_or_damage() {
    let (mut live, decks) = fixture(false);
    cast(&mut live, &decks, BOLT);
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Player(PlayerId(2)),
        &[MOUNTAIN],
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    // Fixture-only clone captures the pre-retirement position for testing the
    // shared setup owner; this is never an input to the observation importer.
    let mut prefix = live.clone();
    let before = live
        .simulation_export_with_profile(PlayerId(1), &decks, PROFILE)
        .unwrap();
    let bolt = before.bindings[&before.observation.stack[0].handle];
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    let observed = observation(&live, &decks, PlayerId(1));
    let hypothesis = sample_hypothesis(&live.pack, &observed, &decks, [64; 32], 65).unwrap();
    let past = BTreeMap::from([(observed.past_spells[0].handle, bolt)]);
    let mut bindings = BTreeMap::new();
    let components = prefix.state.components.len();
    let batches = prefix.batches.len();
    super::super::super::simulation_past_spells_root::retire(
        &mut prefix,
        &observed,
        &hypothesis,
        &past,
        &mut bindings,
    )
    .unwrap();
    assert_eq!(prefix.state.components.len(), components);
    assert!(
        prefix.batches[batches..]
            .iter()
            .flat_map(|batch| &batch.events)
            .all(|event| !matches!(event.kind, crate::state::MagicEventKind::DamageDealt(_)))
    );
    let successor = bindings[&hypothesis.past_cards[0].current_card];
    assert_eq!(
        prefix.card_definition(successor),
        live.pack.id_for_oracle(BOLT)
    );
    assert!(
        prefix
            .objects_in(prefix.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .contains(&successor)
    );
}

fn departed_after_hidden_reallocation(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(twin);
    if twin {
        let hidden = live.objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))[0];
        move_card(&mut live, hidden, ZoneKind::Library);
    }
    cast(&mut live, &decks, BOLT);
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Player(PlayerId(2)),
        &[MOUNTAIN],
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    (live, decks)
}

#[test]
fn simulation_spell_bounds_reject_oversized_native_dependency_inputs() {
    let (live, decks) = departed_after_hidden_reallocation(false);
    let observed = observation(&live, &decks, PlayerId(1));
    imported(&live, &decks, PlayerId(1));
    for corruption in 0..4 {
        let mut bad = observed.clone();
        match corruption {
            0 => bad
                .stack
                .resize(MAX_SIMULATION_STACK_ENTRIES + 1, bad.stack[0].clone()),
            1 => bad
                .past_spells
                .resize(MAX_SIMULATION_PAST_OBJECTS + 1, bad.past_spells[0].clone()),
            2 => {
                let SimulationStackKind::Spell { targets, .. } = &mut bad.stack[0].kind else {
                    panic!("spell fixture")
                };
                targets.resize(
                    MAX_SIMULATION_TARGETS + 1,
                    SimulationStackTarget::Player(PlayerId(1)),
                );
            }
            3 => bad.past_spells[0].targets.resize(
                MAX_SIMULATION_TARGETS + 1,
                SimulationStackTarget::Player(PlayerId(1)),
            ),
            _ => unreachable!(),
        }
        assert!(
            matches!(
                ObservedSimulationPosition::import(live.pack.clone(), bad),
                Err(SimulationError::InvalidObservation)
            ),
            "oversized native input {corruption}"
        );
    }
}
#[test]
fn simulation_spell_departed_reference_handles_ignore_private_lki_and_event_history() {
    let (left, decks) = departed_after_hidden_reallocation(false);
    let (right, _) = departed_after_hidden_reallocation(true);
    assert_ne!(left.state.last_known.len(), right.state.last_known.len());
    assert_ne!(left.state.revision, right.state.revision);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            observation(&left, &decks, viewer),
            observation(&right, &decks, viewer)
        );
        assert_eq!(
            imported(&left, &decks, viewer)
                .simulation_export(viewer)
                .unwrap()
                .observation,
            imported(&right, &decks, viewer)
                .simulation_export(viewer)
                .unwrap()
                .observation
        );
    }
}

fn mixed_fixture() -> (MagicEngine, Vec<SimulationDecklist>) {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/targeted-spells.vzc"
    )))
    .unwrap();
    let pinger = pack
        .id_for_oracle("5e961d15-5972-4e4b-9385-1cd7cd7c6bbe")
        .unwrap();
    let treefolk = pack
        .id_for_oracle("b7c0bb85-fb87-4c73-bc1b-7b4dc763c7e8")
        .unwrap();
    let island = pack.id_for_oracle(ISLAND).unwrap();
    let mountain = pack.id_for_oracle(MOUNTAIN).unwrap();
    let bolt = pack.id_for_oracle(BOLT).unwrap();
    let counter = pack.id_for_oracle(COUNTER).unwrap();
    let deck = [island, mountain, pinger, treefolk, bolt, counter].repeat(5);
    let decks = [PlayerId(1), PlayerId(2)]
        .map(|player| SimulationDecklist {
            player,
            definitions: deck.clone(),
        })
        .to_vec();
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([61; 16]),
        [62; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        6,
    )
    .unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        for (definition, count) in [(island, 2), (mountain, 1), (pinger, 1), (treefolk, 1)] {
            let objects = [ZoneKind::Hand, ZoneKind::Library]
                .into_iter()
                .flat_map(|kind| {
                    live.objects_in(live.location(kind, Some(player)))
                        .iter()
                        .copied()
                })
                .filter(|object| live.card_definition(*object) == Some(definition))
                .take(count)
                .collect::<Vec<_>>();
            for object in objects {
                move_card(&mut live, object, ZoneKind::Battlefield);
            }
        }
    }
    let address = live.state.active_flow_address();
    let timestamp = live.state.next_timestamp;
    {
        let turn = &mut live
            .state
            .instances
            .get_mut(address.game)
            .unwrap()
            .flows
            .get_mut(address.flow)
            .unwrap()
            .turn;
        turn.started_at = timestamp;
        turn.player_turn_starts = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| (player, timestamp))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into();
    }
    (live, decks)
}
#[test]
fn simulation_spell_mixed_ability_stack_retains_marked_damage() {
    let (mut live, decks) = mixed_fixture();
    let world = imported(&live, &decks, PlayerId(1));
    let ability = world
        .legal_actions(1024)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::ActivateAbility { .. }))
        .unwrap();
    execute(&mut live, &decks, ability.kind);
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    );
    cast(&mut live, &decks, BOLT);
    let treefolk = live
        .pack
        .id_for_oracle("b7c0bb85-fb87-4c73-bc1b-7b4dc763c7e8")
        .unwrap();
    let target = observation(&live, &decks, PlayerId(1))
        .battlefield
        .iter()
        .find(|card| {
            card.facts.owner == PlayerId(2)
                && card.facts.identity == crate::AnalysisIdentity::Card(treefolk)
        })
        .unwrap()
        .handle;
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Card(target),
        &[MOUNTAIN],
    );
    assert_eq!(observation(&live, &decks, PlayerId(1)).stack.len(), 2);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    assert!(
        observation(&live, &decks, PlayerId(1))
            .battlefield
            .iter()
            .any(|card| card.facts.damage == 3)
    );
    imported(&live, &decks, PlayerId(1));
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 19);
}
