use super::*;

fn pending_bolt_at_symmetric_bear(
    twin: bool,
    more_counters: bool,
) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(twin);
    if more_counters {
        extra_counters(&mut live);
    }
    let bears = live.pack.id_for_oracle(BEARS).unwrap();
    let cards = [ZoneKind::Hand, ZoneKind::Library]
        .into_iter()
        .flat_map(|kind| {
            live.objects_in(live.location(kind, Some(PlayerId(2))))
                .iter()
                .copied()
        })
        .filter(|card| live.card_definition(*card) == Some(bears))
        .take(2)
        .collect::<Vec<_>>();
    assert_eq!(cards.len(), 2);
    let mut targets = cards
        .into_iter()
        .map(|card| move_card(&mut live, card, ZoneKind::Battlefield))
        .collect::<Vec<_>>();
    targets.sort();
    // The two public vertices have identical facts. Permute their allocated
    // identities while retaining the same single distinguished target relation.
    let target = targets[usize::from(twin)];
    cast(&mut live, &decks, BOLT);
    let decision = live.pending_target_decision().unwrap();
    let command = decision
        .choose_single(crate::Target::Object(target))
        .unwrap();
    assert!(matches!(
        crate::game::analysis::simulation_stack_root::submit(&mut live, PlayerId(1), command)
            .unwrap(),
        MagicOutcome::SuspendedPayment(_)
    ));
    (live, decks)
}

fn assert_twins(left: &MagicEngine, right: &MagicEngine, decks: &[SimulationDecklist]) {
    assert_ne!(left.state.canonical_hash(), right.state.canonical_hash());
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            observation(left, decks, viewer),
            observation(right, decks, viewer)
        );
    }
}

#[test]
fn simulation_spell_payment_roles_ignore_symmetric_permanent_allocation() {
    let (mut left, decks) = pending_bolt_at_symmetric_bear(false, false);
    let (mut right, _) = pending_bolt_at_symmetric_bear(true, false);
    assert_twins(&left, &right, &decks);
    for live in [&mut left, &mut right] {
        let world = imported(live, &decks, PlayerId(1));
        assert_eq!(
            world.simulation_export(PlayerId(1)).unwrap().observation,
            observation(live, &decks, PlayerId(1))
        );
        pay(live, &decks, &[MOUNTAIN]);
    }
    assert_twins(&left, &right, &decks);
}

fn recursive_departed_bear_target(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = pending_bolt_at_symmetric_bear(twin, true);
    pay(&mut live, &decks, &[MOUNTAIN]);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 1);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 1);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    (live, decks)
}

#[test]
fn simulation_spell_recursive_past_roles_ignore_symmetric_permanent_allocation() {
    let (mut left, decks) = recursive_departed_bear_target(false);
    let (mut right, _) = recursive_departed_bear_target(true);
    assert_twins(&left, &right, &decks);
    let current = observation(&left, &decks, PlayerId(1));
    assert_eq!(current.stack.len(), 1);
    assert_eq!(current.past_spells.len(), 2);
    assert!(current.past_spells.iter().any(|past| matches!(
        past.targets.as_slice(),
        [SimulationStackTarget::PresentCard(_)]
    )));
    for live in [&mut left, &mut right] {
        imported(live, &decks, PlayerId(1));
        execute(live, &decks, SimulationActionKind::Pass);
        execute(live, &decks, SimulationActionKind::Pass);
        assert!(
            observation(live, &decks, PlayerId(1))
                .past_spells
                .is_empty()
        );
    }
    assert_twins(&left, &right, &decks);
}
