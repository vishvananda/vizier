use super::*;
use crate::state::{PhaseKind, StepKind};

fn empty_action(live: &MagicEngine) -> SimulationAction {
    // This wrapper is test-only and deliberately owns a complete engine. It
    // supplies legal pass/declaration commands for reaching parity fixtures.
    let world = HypotheticalPosition::new(live.clone(), 71, BTreeMap::new());
    world.legal_actions(128).unwrap().actions.into_iter().find(|action| {
        action.kind == SimulationActionKind::Pass
            || matches!(&action.kind, SimulationActionKind::Attack { attackers, .. } if attackers.is_empty())
    }).unwrap_or_else(|| {
        world.legal_actions(128).unwrap().actions.into_iter().find(|action| {
            matches!(&action.kind, SimulationActionKind::Block(blocks) if blocks.is_empty())
        }).expect("empty declaration or pass")
    })
}

fn progress(live: &mut MagicEngine) {
    let world = HypotheticalPosition::new(live.clone(), 71, BTreeMap::new());
    let action = empty_action(live);
    let command = super::super::simulation_actions::command(&world, &action).unwrap();
    assert!(matches!(
        super::super::simulation_stack_root::submit(live, action.player, command).unwrap(),
        MagicOutcome::Committed(_)
    ));
}

pub(super) fn reach(
    live: &mut MagicEngine,
    ordinal: u64,
    phase: PhaseKind,
    step: Option<StepKind>,
) {
    for _ in 0..100 {
        let current = &live.active_flow().turn;
        if current.ordinal == ordinal && current.phase == phase && current.step == step {
            return;
        }
        progress(live);
    }
    panic!("did not reach {ordinal} {phase:?}/{step:?}");
}

fn imported(live: &MagicEngine, viewer: PlayerId) -> HypotheticalPosition {
    let observation = live.observe_for_simulation(viewer).unwrap();
    ObservedSimulationPosition::import(live.pack.clone(), observation)
        .unwrap()
        .materialize(&true_hypothesis(live, viewer, 73))
        .unwrap()
}

fn parity_after_pass(live: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let world = imported(live, viewer);
        let mut next = live.clone();
        let action = SimulationAction {
            player: world.actor(),
            kind: SimulationActionKind::Pass,
        };
        assert!(matches!(
            super::super::simulation_stack_root::submit(
                &mut next,
                action.player,
                MagicCommand::PassPriority
            )
            .unwrap(),
            MagicOutcome::Committed(_)
        ));
        let child = apply(&world, &action);
        for observer in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                child.engine.observe_for_simulation(observer).unwrap(),
                next.observe_for_simulation(observer).unwrap()
            );
        }
    }
}

#[test]
fn simulation_timing_imports_ordinary_parts_without_repeating_draws() {
    let mut live = engine(false);
    for (ordinal, phase, step) in [
        (1, PhaseKind::PrecombatMain, None),
        (1, PhaseKind::PostcombatMain, None),
        (1, PhaseKind::Ending, Some(StepKind::End)),
        (2, PhaseKind::Beginning, Some(StepKind::Upkeep)),
        (2, PhaseKind::Beginning, Some(StepKind::Draw)),
        (2, PhaseKind::PrecombatMain, None),
    ] {
        reach(&mut live, ordinal, phase, step);
        parity_after_pass(&live);
        progress(&mut live);
        parity_after_pass(&live);
        if step == Some(StepKind::Draw) {
            let before = live.project(PlayerId(2)).players[1].hand_size;
            let world = imported(&live, PlayerId(2));
            let action = SimulationAction {
                player: world.actor(),
                kind: SimulationActionKind::Pass,
            };
            let child = apply(&world, &action);
            assert_eq!(child.observe(PlayerId(2)).players[1].hand_size, before);
            assert_eq!(
                child.observe(PlayerId(2)).turn.phase,
                PhaseKind::PrecombatMain
            );
        }
    }
}

fn damaged_survivor() -> MagicEngine {
    let pack = crate::game::test_support::oracle_fixture_pack(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/combat-tactics.jsonl"
    )));
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let defender = pack
        .id_for_oracle("00000000-0000-0000-0000-000000000135")
        .unwrap();
    let mut one = vec![forest; 8];
    one.push(bears);
    let mut two = vec![forest; 8];
    two.push(defender);
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([61; 16]),
        [19; 32],
        pack,
        [(PlayerId(1), one), (PlayerId(2), two)],
        1,
    )
    .unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let object = live.objects_in(live.location(ZoneKind::Hand, Some(player)))[0];
        move_card(&mut live, object, ZoneKind::Battlefield);
    }
    let address = live.state.active_flow_address();
    let started = live.state.next_timestamp;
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
        turn.started_at = started;
        turn.player_turn_starts = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| (player, started))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into();
    }
    let mut world = position(&live);
    for _ in 0..30 {
        if world.observe(PlayerId(1)).turn.phase == PhaseKind::PostcombatMain {
            assert!(
                world
                    .observe(PlayerId(1))
                    .battlefield
                    .iter()
                    .any(|card| card.damage == 2)
            );
            return *world.engine;
        }
        let actions = world.legal_actions(128).unwrap();
        let action = actions
            .actions
            .iter()
            .max_by_key(|action| match &action.kind {
                SimulationActionKind::Attack { attackers, .. } => 100 + attackers.len(),
                SimulationActionKind::Block(blocks) => 90 + blocks.len(),
                SimulationActionKind::Pass => 80,
                _ => 0,
            })
            .unwrap();
        world = apply(&world, action);
    }
    panic!("combat did not finish");
}

#[test]
fn simulation_timing_retains_combat_damage_until_real_cleanup_and_untap() {
    let mut live = damaged_survivor();
    parity_after_pass(&live);
    reach(&mut live, 1, PhaseKind::Ending, Some(StepKind::End));
    parity_after_pass(&live);
    progress(&mut live);
    parity_after_pass(&live);
    let world = imported(&live, PlayerId(1));
    let action = SimulationAction {
        player: world.actor(),
        kind: SimulationActionKind::Pass,
    };
    let child = apply(&world, &action);
    assert_eq!(child.observe(PlayerId(1)).turn.ordinal, 2);
    assert_eq!(child.observe(PlayerId(1)).turn.step, Some(StepKind::Upkeep));
    assert!(
        child
            .observe(PlayerId(1))
            .battlefield
            .iter()
            .all(|card| card.damage == 0 && !card.tapped)
    );
}
