use super::*;
use crate::state::{CombatStage, PhaseKind, StepKind};

fn battle() -> (MagicEngine, [vizier_core::ObjectId; 2]) {
    let mut live = engine(false);
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    let mut creatures = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        let cards = live
            .objects_in(live.location(ZoneKind::Hand, Some(player)))
            .to_vec();
        for card in cards {
            let creature = live.card_definition(card) == Some(bears);
            let object = move_card(
                &mut live,
                card,
                if creature {
                    ZoneKind::Battlefield
                } else {
                    ZoneKind::Graveyard
                },
            );
            if creature {
                creatures.push(object);
            }
        }
    }
    let address = live.state.active_flow_address();
    let started_at = live.state.next_timestamp;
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
        turn.started_at = started_at;
        turn.player_turn_starts = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| (player, started_at))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into();
    }
    (live, creatures.try_into().unwrap())
}

fn commit(live: &mut MagicEngine, player: PlayerId, command: MagicCommand) {
    let meta = MagicCommandMeta {
        match_id: live.match_id(),
        command_id: ClientCommandId(live.state.revision.0 + 10_000),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: live.state.revision,
        origin: CommandOrigin::Player,
    };
    let outcome = live.submit(meta, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn pass_window(live: &mut MagicEngine) {
    for _ in 0..2 {
        let player = live
            .observe_for_simulation(PlayerId(1))
            .unwrap()
            .timing
            .priority_holder
            .unwrap();
        commit(live, player, MagicCommand::PassPriority);
    }
}

fn parity(live: &MagicEngine) {
    let imported = position(live);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            imported.engine.observe_for_simulation(viewer).unwrap(),
            live.observe_for_simulation(viewer).unwrap()
        );
    }
}

#[test]
fn simulation_imports_attack_and_block_roots_via_real_declarations() {
    let (mut live, [attacker, blocker]) = battle();
    pass_window(&mut live);
    assert_eq!(live.active_flow().turn.phase, PhaseKind::Combat);
    parity(&live);
    pass_window(&mut live);
    assert_eq!(
        live.active_flow().turn.step,
        Some(StepKind::DeclareAttackers)
    );
    parity(&live);
    commit(
        &mut live,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    parity(&live);
    pass_window(&mut live);
    parity(&live);
    commit(
        &mut live,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment { blocker, attacker }],
        },
    );
    parity(&live);
    let mut imported = position(&live);
    pass_window(&mut live);
    for _ in 0..2 {
        let pass = imported
            .legal_actions(64)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| action.kind == SimulationActionKind::Pass)
            .unwrap();
        imported = apply(&imported, &pass);
    }
    assert_eq!(
        imported.engine.observe_for_simulation(PlayerId(1)).unwrap(),
        live.observe_for_simulation(PlayerId(1)).unwrap()
    );
    assert!(
        live.observe_for_simulation(PlayerId(1))
            .unwrap()
            .battlefield
            .is_empty()
    );
}

#[test]
fn simulation_rejects_illegal_assumed_block_through_production() {
    let (mut live, [attacker, _]) = battle();
    pass_window(&mut live);
    pass_window(&mut live);
    commit(
        &mut live,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    pass_window(&mut live);
    let mut observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    let blocker = observation
        .battlefield
        .iter_mut()
        .find(|card| card.facts.controller == PlayerId(2))
        .unwrap();
    blocker.facts.tapped = true;
    let handle = blocker.handle;
    let combat = observation.combat.as_mut().unwrap();
    combat.stage = CombatStage::BlockersDeclared;
    combat.blockers.push((handle, combat.attackers[0].attacker));
    observation.timing.priority_holder = Some(PlayerId(1));
    let root = ObservedSimulationPosition::import(live.pack.clone(), observation).unwrap();
    assert!(matches!(
        root.materialize(&true_hypothesis(&live, PlayerId(1), 23)),
        Err(SimulationError::Construction)
    ));
}

#[test]
fn simulation_small_action_budget_retains_real_all_attack_and_spread_block() {
    let (mut live, _) = battle();
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let cards = live
            .objects_in(live.location(ZoneKind::Library, Some(player)))
            .to_vec();
        for card in cards {
            if live.card_definition(card) == Some(bears) {
                move_card(&mut live, card, ZoneKind::Battlefield);
            }
        }
    }
    let address = live.state.active_flow_address();
    let started_at = live.state.next_timestamp;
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
        turn.started_at = started_at;
        turn.player_turn_starts = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| (player, started_at))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into();
    }
    pass_window(&mut live);
    pass_window(&mut live);
    let root = live.simulation_root(PlayerId(1)).unwrap();
    let world = position(&live);
    let actions = world.legal_actions(3).unwrap();
    assert!(!actions.complete);
    let attack = actions
        .actions
        .iter()
        .find(|action| {
            matches!(&action.kind,
        SimulationActionKind::Attack { attackers, .. } if attackers.len() == 4)
        })
        .unwrap();
    let command = root.command(&live, attack).unwrap();
    commit(&mut live, PlayerId(1), command);
    pass_window(&mut live);
    let root = live.simulation_root(PlayerId(2)).unwrap();
    let observation = root.observation().clone();
    let world = ObservedSimulationPosition::import(live.pack.clone(), observation)
        .unwrap()
        .materialize(&true_hypothesis(&live, PlayerId(2), 47))
        .unwrap();
    let actions = world.legal_actions(3).unwrap();
    assert!(!actions.complete);
    let block = actions
        .actions
        .iter()
        .find(|action| {
            matches!(&action.kind,
        SimulationActionKind::Block(blocks) if blocks.len() == 4)
        })
        .unwrap();
    let command = root.command(&live, block).unwrap();
    commit(&mut live, PlayerId(2), command);
    assert_eq!(
        live.active_flow().combat.as_ref().unwrap().blockers.len(),
        4
    );
}

#[path = "semantic_materialize_combat_tests.rs"]
mod starting_resources;

/// A combat still names the creatures that died in it. The reference graph,
/// and so a recipient checkpoint, exports at the damage-step priority after
/// a trade, where the browser host takes the search opponent's checkpoints.
#[test]
fn reference_graph_exports_a_combat_after_a_trade() {
    let (mut live, [attacker, blocker]) = battle();
    pass_window(&mut live);
    pass_window(&mut live);
    assert_eq!(
        live.active_flow().turn.step,
        Some(StepKind::DeclareAttackers)
    );
    commit(
        &mut live,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    pass_window(&mut live);
    commit(
        &mut live,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment { blocker, attacker }],
        },
    );
    pass_window(&mut live);
    assert!(
        live.observe_for_simulation(PlayerId(1))
            .unwrap()
            .battlefield
            .is_empty(),
        "both bears died"
    );
    assert!(
        live.active_flow().combat.is_some(),
        "the combat outlives its combatants"
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = live
            .semantic_reference_graph(viewer)
            .expect("graph at the damage-step priority after a trade");
        assert!(graph.combat.is_some());
        assert!(!graph.pending);
    }
}
