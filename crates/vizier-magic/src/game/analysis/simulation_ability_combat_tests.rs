use super::*;

fn until_kind(live: &mut MagicEngine, decks: &[SimulationDecklist], attackers: bool) {
    for _ in 0..20 {
        let player = super::super::super::hypothetical::decision_actor(live);
        let world = imported(live, decks, player);
        if world
            .legal_actions(1024)
            .unwrap()
            .actions
            .iter()
            .any(|action| {
                if attackers {
                    matches!(action.kind, SimulationActionKind::Attack { .. })
                } else {
                    matches!(action.kind, SimulationActionKind::Block(_))
                }
            })
        {
            return;
        }
        execute(live, decks, SimulationActionKind::Pass);
    }
    panic!("declaration unavailable");
}

fn blocked() -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(false);
    until_kind(&mut live, &decks, true);
    let observed = observation(&live, &decks, PlayerId(1));
    let attacker = observed
        .battlefield
        .iter()
        .find(|card| card.facts.controller == PlayerId(1) && card.facts.power == Some(3))
        .unwrap()
        .handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::Attack {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
        },
    );
    until_kind(&mut live, &decks, false);
    let observed = observation(&live, &decks, PlayerId(2));
    let attacker = observed.combat.as_ref().unwrap().attackers[0].attacker;
    let blocker = observed
        .battlefield
        .iter()
        .find(|card| card.facts.controller == PlayerId(2) && card.facts.power == Some(1))
        .unwrap()
        .handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::Block(vec![(blocker, attacker)]),
    );
    (live, decks)
}

#[test]
fn simulation_ability_block_then_ping_retains_blocking_and_dies_in_real_combat() {
    let (mut live, decks) = blocked();
    execute(&mut live, &decks, SimulationActionKind::Pass);
    let observed = observation(&live, &decks, PlayerId(2));
    let source = observed.combat.as_ref().unwrap().blockers[0].0;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ActivateAbility { source, ordinal: 0 },
    );
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(1))),
    );
    let observed = observation(&live, &decks, PlayerId(1));
    let blocker = observed.combat.as_ref().unwrap().blockers[0].0;
    assert!(
        observed
            .battlefield
            .iter()
            .any(|card| card.handle == blocker && card.facts.tapped)
    );
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    let resolved = observation(&live, &decks, PlayerId(1));
    assert!(resolved.stack.is_empty());
    assert_eq!(
        resolved.combat.as_ref().unwrap().stage,
        crate::state::CombatStage::BlockersDeclared
    );
    let blocker = resolved.combat.as_ref().unwrap().blockers[0].0;
    assert!(
        resolved
            .battlefield
            .iter()
            .any(|card| card.handle == blocker && card.facts.tapped)
    );
    equal(&live, &decks, &imported(&live, &decks, PlayerId(1)));
    for _ in 0..8 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
        if live.active_flow().turn.step == Some(crate::state::StepKind::CombatDamage) {
            break;
        }
    }
    assert_eq!(live.player(PlayerId(1)).unwrap().life.get(), 19);
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 20);
    let observed = observation(&live, &decks, PlayerId(1));
    assert_eq!(
        observed.combat.as_ref().unwrap().attackers[0].block_status,
        SimulationBlockStatus::Blocked
    );
    assert!(observed.combat.as_ref().unwrap().blockers.is_empty());
    equal(&live, &decks, &imported(&live, &decks, PlayerId(1)));
}

#[test]
fn simulation_ability_killing_last_blocker_does_not_make_attacker_unblocked() {
    let (mut live, decks) = blocked();
    let world = imported(&live, &decks, PlayerId(1));
    execute(&mut live, &decks, activation(&world));
    let observed = observation(&live, &decks, PlayerId(1));
    let blocker = observed.combat.as_ref().unwrap().blockers[0].0;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(blocker)),
    );
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    let observed = observation(&live, &decks, PlayerId(1));
    assert_eq!(
        observed.combat.as_ref().unwrap().attackers[0].block_status,
        SimulationBlockStatus::Blocked
    );
    assert!(observed.combat.as_ref().unwrap().blockers.is_empty());
    equal(&live, &decks, &imported(&live, &decks, PlayerId(1)));
    for _ in 0..4 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
        if live.active_flow().turn.step == Some(crate::state::StepKind::CombatDamage) {
            break;
        }
    }
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 20);
}
