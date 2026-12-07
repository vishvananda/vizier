use super::*;

#[path = "simulation_target_player_tests.rs"]
mod targets;

fn counter_window(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(twin);
    extra_counters(&mut live);
    cast(&mut live, &decks, BOLT);
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Player(PlayerId(2)),
        &[MOUNTAIN],
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    (live, decks)
}

#[test]
fn simulation_cast_source_facts_keep_same_and_distinct_definitions_exact() {
    let (live, decks) = counter_window(false);
    let world = imported(&live, &decks, PlayerId(2));
    let before = world.transposition_key();
    let legal = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    let facts = world.cast_source_facts(&legal.actions).unwrap();
    let counter = live.pack.id_for_oracle(COUNTER).unwrap();
    let bolt = live.pack.id_for_oracle(BOLT).unwrap();
    let copies = facts
        .iter()
        .filter(|fact| fact.definition == counter)
        .collect::<Vec<_>>();
    assert_eq!(copies.len(), 2);
    assert_ne!(copies[0].action, copies[1].action);
    assert!(facts.iter().any(|fact| fact.definition == bolt));
    assert_eq!(
        facts.iter().map(|fact| &fact.action).collect::<Vec<_>>(),
        legal
            .actions
            .iter()
            .filter(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
            .collect::<Vec<_>>()
    );
    let root = live
        .simulation_root_with_profile(PlayerId(2), &decks, PROFILE)
        .unwrap();
    for fact in &facts {
        root.prepare_dispatch(&live, &fact.action, (ActorId(2), ClientCommandId(188_001)))
            .unwrap();
    }
    assert_eq!(world.transposition_key(), before);
    let after = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    assert_eq!(after.actions, legal.actions);
    assert_eq!(after.complete, legal.complete);
}

#[test]
fn simulation_cast_source_facts_preserve_prefix_order_and_hidden_twins() {
    let (left, decks) = counter_window(false);
    let (right, other_decks) = counter_window(true);
    let a = imported(&left, &decks, PlayerId(2));
    let b = imported(&right, &other_decks, PlayerId(2));
    assert_ne!(left.state.canonical_hash(), right.state.canonical_hash());
    assert_eq!(
        observation(&left, &decks, PlayerId(2)),
        observation(&right, &other_decks, PlayerId(2))
    );
    let legal = a.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions;
    assert_eq!(
        legal,
        b.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions
    );
    for length in 0..=legal.len() {
        let prefix = &legal[..length];
        let facts = a.cast_source_facts(prefix).unwrap();
        assert_eq!(facts, b.cast_source_facts(prefix).unwrap());
        let reversed = prefix.iter().rev().cloned().collect::<Vec<_>>();
        let reversed_facts = a.cast_source_facts(&reversed).unwrap();
        assert_eq!(reversed_facts, facts.into_iter().rev().collect::<Vec<_>>());
    }
}

#[test]
fn simulation_cast_source_facts_reject_stale_foreign_duplicate_and_oversized() {
    let (live, decks) = counter_window(false);
    let world = imported(&live, &decks, PlayerId(2));
    let legal = world.legal_actions(MAX_SIMULATION_ACTIONS).unwrap().actions;
    let valid = world.cast_source_facts(&legal).unwrap()[0].action.clone();
    let permanent = observation(&live, &decks, PlayerId(2)).battlefield[0].handle;
    for action in [
        SimulationAction {
            player: PlayerId(1),
            kind: valid.kind.clone(),
        },
        SimulationAction {
            player: PlayerId(2),
            kind: SimulationActionKind::Cast(crate::AnalysisHandle(u64::MAX)),
        },
        SimulationAction {
            player: PlayerId(2),
            kind: SimulationActionKind::Cast(permanent),
        },
    ] {
        assert_eq!(
            world.cast_source_facts(&[action]),
            Err(SimulationError::InvalidAction)
        );
    }
    for candidates in [
        vec![valid.clone(), valid.clone()],
        vec![valid.clone(); MAX_SIMULATION_ACTIONS + 1],
    ] {
        assert_eq!(
            world.cast_source_facts(&candidates),
            Err(SimulationError::InvalidAction)
        );
    }
    let pending = apply(&world, &valid);
    assert_eq!(
        pending.cast_source_facts(&[valid]),
        Err(SimulationError::InvalidAction)
    );
    let pending_legal = pending.legal_actions(MAX_SIMULATION_ACTIONS).unwrap();
    assert!(
        pending
            .cast_source_facts(&pending_legal.actions)
            .unwrap()
            .is_empty()
    );
}
