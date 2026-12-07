use super::*;

fn ping(live: &mut MagicEngine, decks: &[SimulationDecklist], target: SimulationTarget) {
    let player = super::super::super::hypothetical::decision_actor(live);
    let world = imported(live, decks, player);
    execute(live, decks, activation(&world));
    execute(live, decks, SimulationActionKind::ChooseTarget(target));
}

fn source_handle(
    live: &MagicEngine,
    decks: &[SimulationDecklist],
    player: PlayerId,
    tapped: bool,
) -> AnalysisHandle {
    observation(live,decks,player).battlefield.iter().find(|card| {
        card.facts.controller==player && card.facts.tapped==tapped
            && matches!(card.facts.identity,AnalysisIdentity::Card(id) if live.pack.id_for_oracle(PINGER)==Some(id))
    }).unwrap().handle
}

#[test]
fn simulation_ability_departed_source_still_resolves_with_conserved_inventory() {
    let (mut live, decks) = fixture(false);
    ping(&mut live, &decks, SimulationTarget::Player(PlayerId(2)));
    execute(&mut live, &decks, SimulationActionKind::Pass);
    let source = source_handle(&live, &decks, PlayerId(1), true);
    ping(&mut live, &decks, SimulationTarget::Card(source));
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    let observed = observation(&live, &decks, PlayerId(1));
    assert_eq!(observed.stack.len(), 1);
    assert_eq!(observed.past_permanents.len(), 1);
    assert!(matches!(
        observed.stack[0].kind,
        SimulationStackKind::ActivatedAbility {
            source: SimulationSourceRef::Departed(_),
            ..
        }
    ));
    let world = imported(
        &live,
        &decks,
        super::super::super::hypothetical::decision_actor(&live),
    );
    equal(&live, &decks, &world);
    let physical = observed.battlefield.len()
        + observed
            .zones
            .iter()
            .map(|zone| zone.count as usize)
            .sum::<usize>();
    assert_eq!(
        physical,
        decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
    );
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 19);
}

#[test]
fn simulation_ability_departed_target_fizzles_without_retargeting_same_definition() {
    let (mut live, decks) = fixture(false);
    let target = source_handle(&live, &decks, PlayerId(2), false);
    ping(&mut live, &decks, SimulationTarget::Card(target));
    execute(&mut live, &decks, SimulationActionKind::Pass);
    // Preserve the selected target's public identity after canonical handles
    // incorporate its new role in the first announced ability.
    let observed = observation(&live, &decks, PlayerId(2));
    let SimulationStackTarget::PresentCard(target) = observed.stack[0].kind.targets()[0] else {
        panic!("target");
    };
    let source=observed.battlefield.iter().find(|card| card.facts.controller==PlayerId(2)
        && card.handle!=target && matches!(card.facts.identity,AnalysisIdentity::Card(id) if live.pack.id_for_oracle(PINGER)==Some(id))).unwrap().handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ActivateAbility { source, ordinal: 0 },
    );
    let observed = observation(&live, &decks, PlayerId(2));
    let SimulationStackTarget::PresentCard(target) = observed.stack[0].kind.targets()[0] else {
        panic!("target");
    };
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(target)),
    );
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    let observed = observation(&live, &decks, PlayerId(2));
    assert!(matches!(
        observed.stack[0].kind.targets()[0],
        SimulationStackTarget::DepartedCard(_)
    ));
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    assert!(live.stack_objects().is_empty());
    assert!(
        live.project(PlayerId(2))
            .battlefield
            .iter()
            .any(|card| card.owner == PlayerId(2) && card.power == Some(1) && card.damage == 0)
    );
    assert_eq!(live.player(PlayerId(1)).unwrap().life.get(), 20);
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 20);
}
