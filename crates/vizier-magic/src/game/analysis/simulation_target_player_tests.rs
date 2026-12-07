use super::*;

fn bolt_targets(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(twin);
    let definition = live.pack.id_for_oracle(BEARS).unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let card = live
            .objects_in(live.location(ZoneKind::Hand, Some(player)))
            .iter()
            .copied()
            .find(|card| live.card_definition(*card) == Some(definition))
            .unwrap();
        move_card(&mut live, card, ZoneKind::Battlefield);
    }
    cast(&mut live, &decks, BOLT);
    (live, decks)
}

fn check_facts(
    live: &MagicEngine,
    decks: &[SimulationDecklist],
    player: PlayerId,
) -> (HypotheticalPosition, Vec<crate::SimulationTargetPlayer>) {
    let world = imported(live, decks, player);
    let before = world.transposition_key();
    let legal = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    let facts = world.target_player_facts(&legal.actions).unwrap();
    assert_eq!(
        facts.iter().map(|fact| &fact.action).collect::<Vec<_>>(),
        legal
            .actions
            .iter()
            .filter(|action| matches!(action.kind, SimulationActionKind::ChooseTarget(_)))
            .collect::<Vec<_>>()
    );
    let root = live
        .simulation_root_with_profile(player, decks, PROFILE)
        .unwrap();
    for fact in &facts {
        root.prepare_dispatch(live, &fact.action, (ActorId(1), ClientCommandId(188_002)))
            .unwrap();
    }
    assert_eq!(world.transposition_key(), before);
    let after = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    assert_eq!(after.actions, legal.actions);
    assert_eq!(after.complete, legal.complete);
    (world, facts)
}

#[test]
fn simulation_target_player_facts_cover_players_and_present_creatures() {
    let (live, decks) = bolt_targets(false);
    let (_, facts) = check_facts(&live, &decks, PlayerId(1));
    assert_eq!(facts.len(), 4);
    let current = observation(&live, &decks, PlayerId(1));
    for fact in facts {
        let expected = match fact.action.kind {
            SimulationActionKind::ChooseTarget(SimulationTarget::Player(player)) => player,
            SimulationActionKind::ChooseTarget(SimulationTarget::Card(handle)) => {
                current
                    .battlefield
                    .iter()
                    .find(|card| card.handle == handle)
                    .unwrap()
                    .facts
                    .controller
            }
            _ => panic!("target choice"),
        };
        assert_eq!(fact.player, expected);
    }
}

#[test]
fn simulation_target_player_facts_cover_own_and_opposing_spell_controllers() {
    let (mut live, decks) = counter_window(false);
    target_stack(&mut live, &decks, 0);
    cast(&mut live, &decks, COUNTER);
    let (_, facts) = check_facts(&live, &decks, PlayerId(2));
    let current = observation(&live, &decks, PlayerId(2));
    assert_eq!(facts.len(), 2);
    assert!(facts.iter().any(|fact| fact.player == PlayerId(1)));
    assert!(facts.iter().any(|fact| fact.player == PlayerId(2)));
    for fact in facts {
        let SimulationActionKind::ChooseTarget(SimulationTarget::Card(handle)) = fact.action.kind
        else {
            panic!("spell target")
        };
        assert_eq!(
            fact.player,
            current
                .stack
                .iter()
                .find(|spell| spell.handle == handle)
                .unwrap()
                .controller
        );
    }
}

#[test]
fn simulation_target_player_facts_keep_prefix_order_and_hidden_twins() {
    let (left, decks) = bolt_targets(false);
    let (right, other_decks) = bolt_targets(true);
    let a = imported(&left, &decks, PlayerId(1));
    let b = imported(&right, &other_decks, PlayerId(1));
    assert_ne!(left.state.canonical_hash(), right.state.canonical_hash());
    assert_eq!(
        observation(&left, &decks, PlayerId(1)),
        observation(&right, &other_decks, PlayerId(1))
    );
    let actions = a.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions;
    assert_eq!(
        actions,
        b.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions
    );
    for length in 0..=actions.len() {
        let prefix = &actions[..length];
        let facts = a.target_player_facts(prefix).unwrap();
        assert_eq!(facts, b.target_player_facts(prefix).unwrap());
        assert_eq!(
            a.target_player_facts(&prefix.iter().rev().cloned().collect::<Vec<_>>())
                .unwrap(),
            facts.into_iter().rev().collect::<Vec<_>>()
        );
    }
}

#[test]
fn simulation_target_player_facts_reject_hidden_invalid_and_stale_targets() {
    let (live, decks) = bolt_targets(false);
    let (world, facts) = check_facts(&live, &decks, PlayerId(1));
    let valid = facts[0].action.clone();
    let own_hand = observation(&live, &decks, PlayerId(1))
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .unwrap()
        .known[0]
        .handle;
    let invalid = [
        SimulationAction {
            player: PlayerId(2),
            kind: valid.kind.clone(),
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::ChooseTarget(SimulationTarget::Card(own_hand)),
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::ChooseTarget(SimulationTarget::Card(
                crate::AnalysisHandle(u64::MAX),
            )),
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(3))),
        },
        SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::Pass,
        },
    ];
    for action in invalid {
        assert_eq!(
            world.target_player_facts(&[valid.clone(), action]),
            Err(SimulationError::InvalidAction)
        );
    }
    for candidates in [
        vec![valid.clone(), valid.clone()],
        vec![valid.clone(); MAX_SIMULATION_ACTIONS + 1],
    ] {
        assert_eq!(
            world.target_player_facts(&candidates),
            Err(SimulationError::InvalidAction)
        );
    }
    let payment = apply(&world, &valid);
    assert_eq!(
        payment.target_player_facts(&[valid]),
        Err(SimulationError::InvalidAction)
    );
    assert!(
        payment
            .target_player_facts(
                &payment
                    .legal_actions(MAX_SIMULATION_ACTIONS)
                    .unwrap()
                    .actions
            )
            .unwrap()
            .is_empty()
    );
}

#[test]
fn simulation_target_player_facts_reject_retained_now_hidden_hand_handles() {
    let (live, decks) = counter_window(false);
    let world = imported(&live, &decks, PlayerId(2));
    let held = observation(&live, &decks, PlayerId(2))
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(2)))
        .unwrap()
        .known[0]
        .handle;
    let next = apply(
        &world,
        &SimulationAction {
            player: PlayerId(2),
            kind: SimulationActionKind::Pass,
        },
    );
    assert_eq!(next.actor(), PlayerId(1));
    assert!(next.root_bindings.contains_key(&held));
    let context =
        crate::game::analysis::simulation_actions::Context::new(&next, PlayerId(1)).unwrap();
    assert_eq!(context.object(held), Err(SimulationError::InvalidAction));
    let sorcery = live.pack.id_for_oracle(SORCERY).unwrap();
    let cast = next
        .cast_source_facts(&next.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions)
        .unwrap()
        .into_iter()
        .find(|fact| fact.definition == sorcery)
        .unwrap()
        .action;
    let pending = apply(&next, &cast);
    assert!(pending.observe(PlayerId(1)).decision.is_some());
    assert_eq!(
        pending.target_player_facts(&[SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::ChooseTarget(SimulationTarget::Card(held)),
        }]),
        Err(SimulationError::InvalidAction)
    );
}
