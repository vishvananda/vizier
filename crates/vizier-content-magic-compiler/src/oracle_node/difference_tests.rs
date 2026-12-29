//! Difference uses exact identity and requires a bound singleton exclusion.
use super::{
    bindings::{Bindings, Extent, Scope},
    context::Lowering,
    objects::{self, Objects},
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{ObjectPredicate, Operation, ProgramKind, QueryKind, SelectorKind, ValueType};

fn difference(excluded: ir::ObjectSet, zone: ir::EventZone) -> ir::ObjectSet {
    ir::ObjectSet::Difference {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(zone),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::CardType(CardType::Creature),
        }),
        excluding: Box::new(excluded),
    }
}

#[test]
fn source_and_event_subject_exclude_exactly_one_bound_object() {
    for event in [false, true] {
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        let excluded = if event {
            scope.event_subject = Some(scope.emitter.parameter(ValueType::Target));
            ir::ObjectRef::EventSubject
        } else {
            ir::ObjectRef::Source
        };
        let set = difference(ir::ObjectSet::One(excluded), ir::EventZone::Battlefield);
        assert!(matches!(
            objects::lower_objects(&mut Lowering::default(), &mut scope, &set),
            Ok(Objects::Set(_, _))
        ));
        assert_eq!(scope.event_subject_read, event);
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(
            !program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ValidateTarget { .. }))
        );
        assert_eq!(
            program.operations.iter().any(|op| matches!(
                op,
                Operation::Query {
                    kind: QueryKind::TargetObject,
                    ..
                }
            )),
            event
        );
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: SelectorKind::ObjectsInRegion,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(op, Operation::SelectMatching { predicate: ObjectPredicate::Not(p), inputs, .. } if **p == ObjectPredicate::SameObject(0) && inputs.len() == 1 && inputs[0].value_type == ValueType::Object)));
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
}

#[test]
fn departed_source_is_an_identity_operand_not_a_live_target() {
    let mut scope = Scope {
        bindings: Bindings::with_departed_source(),
        ..Scope::default()
    };
    let set = difference(
        ir::ObjectSet::One(ir::ObjectRef::Source),
        ir::EventZone::Battlefield,
    );
    assert!(matches!(
        objects::lower_objects(&mut Lowering::default(), &mut scope, &set),
        Ok(Objects::Set(_, _))
    ));
    assert!(scope.source_object().is_none());
    assert!(scope.source().is_none());
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert_eq!(program.parameters.len(), 1);
    let source = program.parameters[0];
    assert_eq!(source.value_type, ValueType::Object);
    assert!(
        !program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ValidateTarget { .. }))
    );
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::SelectMatching { predicate: ObjectPredicate::Not(p), inputs, .. }
            if **p == ObjectPredicate::SameObject(0) && inputs.as_slice() == [source]
    )));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn other_creature_filter_and_difference_share_the_identity_operand() {
    let filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::SameObject(
            ir::ObjectRef::Source,
        ))),
    ]);
    let filtered = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    };
    let difference = difference(
        ir::ObjectSet::One(ir::ObjectRef::Source),
        ir::EventZone::Battlefield,
    );
    for bindings in [Bindings::with_source(), Bindings::with_departed_source()] {
        let mut scope = Scope {
            bindings,
            ..Scope::default()
        };
        objects::lower_objects(&mut Lowering::default(), &mut scope, &filtered).unwrap();
        let source = scope.source_identity().unwrap();
        objects::lower_objects(&mut Lowering::default(), &mut scope, &difference).unwrap();
        assert_eq!(scope.source_identity(), Some(source));
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert_eq!(program.parameters, vec![source]);
        let selections: Vec<_> = program
            .operations
            .iter()
            .filter_map(|op| {
                let Operation::SelectMatching {
                    predicate, inputs, ..
                } = op
                else {
                    return None;
                };
                (inputs.as_slice() == [source]).then_some(predicate)
            })
            .collect();
        assert_eq!(selections.len(), 2);
        assert!(matches!(selections[0], ObjectPredicate::All(parts)
            if parts.iter().any(|part| matches!(part, ObjectPredicate::Not(inner)
                if **inner == ObjectPredicate::SameObject(0)))));
        assert!(matches!(selections[1], ObjectPredicate::Not(inner)
            if **inner == ObjectPredicate::SameObject(0)));
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
    assert!(
        objects::lower_objects(&mut Lowering::default(), &mut Scope::default(), &filtered).is_err()
    );
}

#[test]
fn rejects_missing_bindings_private_zones_and_non_singleton_exclusions() {
    let source = difference(
        ir::ObjectSet::One(ir::ObjectRef::Source),
        ir::EventZone::Battlefield,
    );
    assert!(
        objects::lower_objects(&mut Lowering::default(), &mut Scope::default(), &source).is_err()
    );
    let subject = difference(
        ir::ObjectSet::One(ir::ObjectRef::EventSubject),
        ir::EventZone::Battlefield,
    );
    assert!(
        objects::lower_objects(&mut Lowering::default(), &mut Scope::default(), &subject).is_err()
    );
    let mut step = Scope {
        extent: Extent::Step,
        ..Scope::default()
    };
    step.event_subject = Some(step.emitter.parameter(ValueType::Target));
    assert!(objects::lower_objects(&mut Lowering::default(), &mut step, &subject).is_err());
    let mut bound = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let private = difference(
        ir::ObjectSet::One(ir::ObjectRef::Source),
        ir::EventZone::Graveyard,
    );
    assert!(objects::lower_objects(&mut Lowering::default(), &mut bound, &private).is_err());
    let other_set = difference(
        ir::ObjectSet::Targets(ir::TargetSlot(0)),
        ir::EventZone::Battlefield,
    );
    assert!(objects::lower_objects(&mut Lowering::default(), &mut bound, &other_set).is_err());
}

#[test]
fn identity_only_binding_does_not_make_source_a_live_operand() {
    let mut scope = Scope {
        bindings: Bindings::with_source_identity(),
        ..Scope::default()
    };
    let identity = scope.source_identity().unwrap();
    assert_eq!(scope.source_identity(), Some(identity));
    assert!(scope.source_object().is_none());
    assert!(scope.source().is_none());
    assert!(scope.source_information_target().is_none());
}

#[test]
fn identity_only_does_not_admit_source_characteristic_filters() {
    let filter = ir::ObjectFilter::SharesNameWith(ir::ObjectRef::Source);
    let set = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    };
    let mut scope = Scope {
        bindings: Bindings::with_source_identity(),
        ..Scope::default()
    };
    assert!(objects::lower_objects(&mut Lowering::default(), &mut scope, &set).is_err());
}
