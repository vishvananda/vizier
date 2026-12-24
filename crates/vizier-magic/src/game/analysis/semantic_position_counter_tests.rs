use super::scalars::action;
use super::*;
use crate::SimulationActionKind;
use crate::state::{CounterBag, CounterKindId, ObjectReference};

fn sorcerer(engine: &MagicEngine) -> ObjectId {
    let definition = engine.pack.id_for_name("Prodigal Sorcerer").unwrap();
    *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .unwrap()
}

fn initialized(counters: &CounterBag, churn: bool) -> SemanticPosition {
    // Independently initialize the fixture inventory. Only the exported counter
    // bag enters from the historical source; this is not a complete root importer.
    let mut setup = super::references::setup_with_growth(churn, false);
    let object = sorcerer(setup.engine());
    let events = counters
        .iter()
        .map(|(kind, count)| MagicEventKind::ObjectCounterChanged {
            object,
            kind: *kind,
            before: 0.into(),
            after: *count,
            by: None,
        })
        .collect();
    setup.stage(events).unwrap();
    HypotheticalPosition::new(setup.finish().unwrap(), 104, BTreeMap::new())
        .into_semantic_position()
        .unwrap()
}

#[test]
fn semantic_counters_preserve_departed_values_and_construct_fresh_permanent() {
    let counters = CounterBag::from([(crate::game::PLUS_ONE_PLUS_ONE_COUNTER, 3.into())]);
    let initial = initialized(&counters, false);
    let position = super::references::bounce_from(&initial, false);
    let engine = &position.position.engine;
    let before = engine.serialization_record();
    let graph = position.references(PlayerId(1)).unwrap();
    assert_eq!(graph.snapshots.len(), 1);
    assert_eq!(graph.snapshots[0].counters, counters);
    assert_eq!(graph.snapshots[0].characteristics.power, Some(4.into()));
    assert_eq!(graph.snapshots[0].characteristics.toughness, Some(4.into()));
    let returned = hand(position.context(PlayerId(1)).unwrap())[0];
    let returned = position
        .context(PlayerId(1))
        .unwrap()
        .object(returned)
        .unwrap();
    assert!(
        engine
            .rules_query()
            .object(returned)
            .unwrap()
            .counters
            .is_empty()
    );
    assert_eq!(
        position.references(PlayerId(2)).unwrap().snapshots[0].counters,
        counters
    );

    let fresh = initialized(&graph.snapshots[0].counters, true);
    let local = sorcerer(&fresh.position.engine);
    assert_eq!(
        fresh
            .position
            .engine
            .rules_query()
            .object(local)
            .unwrap()
            .counters,
        counters
    );
    let characteristics = fresh
        .position
        .engine
        .rules_query()
        .current_characteristics(local)
        .unwrap();
    assert_eq!(
        characteristics.power,
        graph.snapshots[0].characteristics.power
    );
    assert_eq!(
        characteristics.toughness,
        graph.snapshots[0].characteristics.toughness
    );
    vizier_core::ValidateDomain::validate(&fresh.position.engine.state).unwrap();
    crate::state::validate_pinned_content(
        &fresh.position.engine.state,
        &fresh.position.engine.pack,
    )
    .unwrap();

    let resolved = action(
        &action(&position, SimulationActionKind::Pass),
        SimulationActionKind::Pass,
    );
    assert_eq!(
        resolved
            .position
            .engine
            .player(PlayerId(2))
            .unwrap()
            .life
            .get(),
        19
    );
    assert_eq!(engine.serialization_record(), before);
}

#[test]
fn semantic_counters_share_validation_and_enforce_bounds_before_copying() {
    use crate::game::analysis::semantic_counters::export;
    for amount in [0, -1] {
        let counters = CounterBag::from([(CounterKindId(1), amount.into())]);
        assert!(crate::state::validate_counter_bag(&counters).is_err());
        assert_eq!(export(&counters), Err(SimulationError::InvalidObservation));
    }
    assert_eq!(export(&CounterBag::new()).unwrap(), CounterBag::new());
    let mut counters = (1..=1024)
        .map(|kind| (CounterKindId(kind), 1.into()))
        .collect::<CounterBag>();
    assert_eq!(export(&counters).unwrap(), counters);
    counters.insert(CounterKindId(1025), (-1).into());
    assert_eq!(export(&counters), Err(SimulationError::WorkBudget));
}

#[test]
fn semantic_counters_reject_invalid_historical_bags_through_graph_export() {
    let position = super::references::bounced(false, false);
    let mut engine = (*position.position.engine).clone();
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(stack).unwrap().role
    else {
        panic!("ability");
    };
    let ObjectReference::LastKnown(id) = ability.source else {
        panic!("snapshot");
    };
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.object.counters.insert(CounterKindId(1), 0.into());
    });
    assert_eq!(
        engine.semantic_reference_graph(PlayerId(1)),
        Err(SimulationError::InvalidObservation)
    );
}
