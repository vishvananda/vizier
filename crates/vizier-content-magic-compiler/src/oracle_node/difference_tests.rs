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
