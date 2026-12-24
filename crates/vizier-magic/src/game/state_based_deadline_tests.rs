use crate::state::{
    AffectedSetPolicy, CauseRef, CharacteristicEffectOperation, ContinuousEffect, ContinuousLayer,
    Duration, EffectKind, EffectKindId, EffectState, EventTransaction, LayerPart, MagicEventKind,
    ObjectReference, ObjectRole, PowerToughnessLayer, RulesSource, TypedValue,
    derive_characteristics_shared,
};
use vizier_core::EventSeq;

#[test]
fn expiring_toughness_runs_state_based_actions_and_rolls_back() {
    let pack = crate::bench_boards::pack();
    let mut engine = crate::bench_boards::engine(&pack, "wide");
    let object = engine
        .state
        .active_objects()
        .find_map(|(id, object)| {
            let ObjectRole::Permanent(_) = object.role else {
                return None;
            };
            derive_characteristics_shared(
                &engine.state,
                pack.catalog(),
                &engine.characteristic_rules,
                id,
            )
            .unwrap()
            .toughness
            .map(|_| id)
        })
        .unwrap();
    let current = derive_characteristics_shared(
        &engine.state,
        pack.catalog(),
        &engine.characteristic_rules,
        object,
    )
    .unwrap();
    let toughness = current.toughness.unwrap();
    let operation = EffectKindId(60_732);
    std::sync::Arc::make_mut(&mut engine.characteristic_rules)
        .register_effect_operation(
            operation,
            CharacteristicEffectOperation::AddPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            },
        )
        .unwrap();
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(object).unwrap().role else {
        unreachable!()
    };
    let before_damage = permanent.damage.clone();
    let mut after_damage = before_damage.clone();
    after_damage.marked = toughness;
    let timestamp = engine.state.next_timestamp;
    let effect = EffectState {
        id: engine.state.effects().next_ids(1).unwrap()[0],
        game: engine.state.active_game_id(),
        flow: None,
        source: RulesSource::Rule(super::STATE_BASED_RULE),
        controller: current.controller,
        created_at: timestamp,
        duration: Duration::UntilEvent(EventSeq(engine.state.next_event.0 + 2)),
        program: vizier_content_magic::ProgramId::from_index(0),
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(object)]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
                operation,
                capture_range: 0..3,
                timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(object)),
            TypedValue::Integer(0_i64.into()),
            TypedValue::Integer(1_i64.into()),
        ],
    };
    let mut setup = EventTransaction::new_production(&mut engine.state, 32);
    for kind in [
        MagicEventKind::EffectCreated(Box::new(effect)),
        MagicEventKind::DamageChanged {
            object,
            before: before_damage,
            after: after_damage,
        },
    ] {
        let event = super::super::command::boundary_event(
            setup.state(),
            RulesSource::Rule(super::STATE_BASED_RULE),
            CauseRef::Rule(super::STATE_BASED_RULE),
            None,
            kind,
        );
        setup.stage(&event).unwrap();
    }
    setup.commit().unwrap();
    let queries = super::RulesEnvironment::new(&pack, &engine.characteristic_rules, None);
    assert!(
        super::mutations(&engine.state, queries, false)
            .unwrap()
            .is_empty()
    );
    let before = engine.state.clone();
    let mut transaction = EventTransaction::new_production(&mut engine.state, 32);
    let priority = transaction
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .priority
        .clone();
    let event = super::super::command::boundary_event(
        transaction.state(),
        RulesSource::Rule(super::STATE_BASED_RULE),
        CauseRef::Rule(super::STATE_BASED_RULE),
        None,
        MagicEventKind::PriorityChanged {
            game: transaction.state().active_game_id(),
            flow: transaction.state().active_flow_address().flow,
            before: priority.clone(),
            after: priority,
        },
    );
    transaction.stage(&event).unwrap();
    assert!(!transaction.preserves_state_based_inputs());
    let mutations = super::mutations_after(&transaction, queries, false).unwrap();
    assert!(
        mutations
            .iter()
            .any(|kind| matches!(kind, MagicEventKind::ZoneChanged(batch)
        if batch.transitions.iter().any(|transition| transition.old_object == object)))
    );
    drop(transaction);
    assert_eq!(engine.state, before);
    assert_eq!(engine.state.canonical_hash(), before.canonical_hash());
    assert_eq!(
        derive_characteristics_shared(
            &engine.state,
            pack.catalog(),
            &engine.characteristic_rules,
            object
        )
        .unwrap()
        .toughness
        .unwrap()
        .get(),
        toughness.get() + 1
    );
}
