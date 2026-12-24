//! Match committed arrivals by zone and departures by last-known characteristics.
use super::{
    bindings::Scope,
    context::Lowering,
    objects::{self, Objects},
};
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_rules::{ObjectPredicate, Operation, ProgramKind, SelectorKind, ValueType};

fn matching(
    phase: ir::ObjectPhase,
    zone: ir::EventZone,
    filter: ir::ObjectFilter,
) -> ir::ObjectSet {
    ir::ObjectSet::Matching {
        objects: Box::new(ir::ObjectSet::InZone {
            objects: Box::new(ir::ObjectSet::Transition {
                result: ir::ResultId(7),
                phase,
            }),
            zone,
        }),
        filter,
    }
}
fn bound() -> Scope {
    let mut scope = Scope::default();
    let arrivals = scope.emitter.parameter(ValueType::ObjectSet);
    scope.transitions_after.insert(7, (arrivals, 4));
    scope
}

#[test]
fn filters_the_zone_checked_after_set_with_the_shared_predicate_owner() {
    for zone in [ir::EventZone::Exile, ir::EventZone::Battlefield] {
        let set = matching(
            ir::ObjectPhase::After,
            zone,
            ir::ObjectFilter::CardType(CardType::Creature),
        );
        let mut scope = bound();
        assert!(matches!(
            objects::lower_objects(&mut Lowering::default(), &mut scope, &set),
            Ok(Objects::Set(_, 4))
        ));
        let program = scope.emitter.finish(ProgramKind::Resolution);
        let [
            Operation::ResolveRegion { out: region, .. },
            Operation::Select {
                out: in_zone,
                selector: SelectorKind::ObjectsInSetInRegion,
                inputs,
                maximum: 4,
            },
            Operation::SelectMatching {
                objects,
                predicate: ObjectPredicate::CardTypes(_),
                maximum: 4,
                ..
            },
            Operation::Return,
        ] = program.operations.as_slice()
        else {
            panic!(
                "unexpected zone-then-filter program: {:?}",
                program.operations
            )
        };
        assert_eq!(inputs[1], *region);
        assert_eq!(*objects, *in_zone);
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
}

#[test]
fn refuses_unbound_before_unvisited_and_unsupported_predicates() {
    let after = matching(
        ir::ObjectPhase::After,
        ir::EventZone::Exile,
        ir::ObjectFilter::Any,
    );
    assert!(
        objects::lower_objects(&mut Lowering::default(), &mut Scope::default(), &after).is_err()
    );
    for set in [
        matching(
            ir::ObjectPhase::Before,
            ir::EventZone::Exile,
            ir::ObjectFilter::Any,
        ),
        matching(
            ir::ObjectPhase::After,
            ir::EventZone::Hand,
            ir::ObjectFilter::Any,
        ),
        matching(
            ir::ObjectPhase::After,
            ir::EventZone::Exile,
            ir::ObjectFilter::Modified,
        ),
        matching(
            ir::ObjectPhase::After,
            ir::EventZone::Exile,
            ir::ObjectFilter::Token,
        ),
        ir::ObjectSet::Matching {
            objects: Box::new(ir::ObjectSet::Transition {
                result: ir::ResultId(7),
                phase: ir::ObjectPhase::After,
            }),
            filter: ir::ObjectFilter::Any,
        },
    ] {
        assert!(objects::lower_objects(&mut Lowering::default(), &mut bound(), &set).is_err());
    }
}

#[test]
fn creature_subtype_uses_the_shared_typed_input() {
    let set = matching(
        ir::ObjectPhase::After,
        ir::EventZone::Exile,
        ir::ObjectFilter::Subtype(SubType::Human),
    );
    let mut scope = bound();
    objects::lower_objects(&mut Lowering::default(), &mut scope, &set).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::SelectMatching {
            predicate: ObjectPredicate::Subtype(_),
            ..
        }
    )));
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstSubtype { value, .. } if value == "Human")));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn destruction_counts_consume_the_committed_set_and_never_the_candidates() {
    use vizier_rules::{ProposalKind, QueryKind};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "Destroy all creatures. You gain 1 life for each creature destroyed this way.",
        "Destroy all creatures. You gain life equal to the number of creatures you controlled that were destroyed this way.",
        "Destroy all tapped creatures. You gain 2 life for each creature destroyed this way.",
        "Destroy all creatures. For each nontoken creature destroyed this way, you create a tapped Treasure token.",
    ] {
        let source = super::tests::probe_source("Sorcery", text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        let mut receipt = None;
        let mut matching = None;
        let mut counted = false;
        for op in &program.operations {
            if let Operation::ProposeEventWithResult {
                kind: ProposalKind::DestroyObjects,
                out,
                inputs,
            } = op
            {
                assert_ne!(inputs[0], *out);
                assert!(receipt.replace(*out).is_none());
            }
            if let Operation::SelectMatching { objects, out, .. } = op
                && Some(*objects) == receipt
            {
                assert!(matching.replace(*out).is_none());
            }
            if let Operation::Query {
                kind: QueryKind::ObjectSetSize,
                inputs,
                ..
            } = op
            {
                assert_eq!(inputs.as_slice(), &[matching.expect("filtered departures")]);
                counted = true;
            }
        }
        assert!(counted, "{text}: {program:?}");
        vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
}

#[test]
fn last_known_sets_require_the_right_producer_phase_and_read_only_slot() {
    let mut scope = Scope::default();
    let receipt = scope.emitter.parameter(ValueType::ObjectSet);
    scope.destroyed = Some(super::bindings::DestroyedSet {
        result: 3,
        objects: receipt,
        maximum: 6,
    });
    let set = |id, phase, filter| ir::ObjectSet::Matching {
        objects: Box::new(ir::ObjectSet::Transition {
            result: ir::ResultId(id),
            phase,
        }),
        filter,
    };
    let mut lowering = Lowering::default();
    let before = set(3, ir::ObjectPhase::Before, ir::ObjectFilter::Token);
    assert!(objects::lower_objects(&mut lowering, &mut scope, &before).is_err());
    for unsupported in [
        set(4, ir::ObjectPhase::Before, ir::ObjectFilter::Any),
        set(3, ir::ObjectPhase::After, ir::ObjectFilter::Any),
        set(
            3,
            ir::ObjectPhase::Before,
            ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Attacking)),
        ),
    ] {
        assert!(objects::counted_set(&mut lowering, &mut scope, &unsupported).is_err());
    }
    let filtered = objects::counted_set(&mut lowering, &mut scope, &before).unwrap();
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(matches!(program.operations.as_slice(), [
        Operation::SelectMatching { objects, predicate: ObjectPredicate::Token, maximum: 6, out, .. },
        Operation::Return,
    ] if *objects == receipt && *out == filtered));
}
