//! A recorded choice shares its selection's captured object identities.
use super::{
    bindings::Scope,
    context::Lowering,
    objects::{self, Objects},
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, ProgramKind, ValueType};

#[test]
fn recorded_choice_reuses_the_bounded_selection_on_every_read() {
    let mut scope = Scope::default();
    let captured = scope.emitter.parameter(ValueType::ObjectSet);
    scope.selections.insert(7, (captured, 3));
    for object_set in [
        ir::ObjectSet::Selected(ir::ResultId(7)),
        ir::ObjectSet::Recorded(ir::ResultId(7)),
        ir::ObjectSet::Recorded(ir::ResultId(7)),
    ] {
        let Objects::Set(register, bound) =
            objects::lower_objects(&mut Lowering::default(), &mut scope, &object_set).unwrap()
        else {
            panic!("captured selection")
        };
        assert_eq!((register, bound), (captured, 3));
    }
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert_eq!(program.operations, vec![Operation::Return]);
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn recorded_other_results_and_missing_selections_remain_refused() {
    let mut scope = Scope::default();
    let arrivals = scope.emitter.parameter(ValueType::ObjectSet);
    scope.transitions_after.insert(7, (arrivals, 1));
    for id in [7, 8] {
        let mut lowering = Lowering::default();
        let result = objects::lower_objects(
            &mut lowering,
            &mut scope,
            &ir::ObjectSet::Recorded(ir::ResultId(id)),
        );
        assert!(result.is_err());
        assert_eq!(lowering.into_refusals()[0].form, "ObjectSet::Recorded");
    }
}

#[test]
fn a_real_choice_producer_supplies_the_recorded_result() {
    use super::{bindings::Resolution, choose};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let player = ir::PlayerRef::AbilityController;
    let domain = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::CardType(CardType::Creature),
    };
    let count = ir::Count::Exactly(ir::Expr::Constant(1));
    let operation = ir::Operation::ChooseObjects {
        player: player.clone(),
        objects: domain.clone(),
        count: count.clone(),
        constraints: vec![],
    };
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        result: Some(7),
        ..Scope::default()
    };
    let mut lowering = Lowering::default();
    choose::lower(
        &mut lowering,
        &mut scope,
        &operation,
        &choose::Choice {
            player: &player,
            objects: &domain,
            count: &count,
            constraints: &[],
        },
    )
    .unwrap();
    let expected = scope.selections[&7];
    let Objects::Set(actual, maximum) = objects::lower_objects(
        &mut lowering,
        &mut scope,
        &ir::ObjectSet::Recorded(ir::ResultId(7)),
    )
    .unwrap() else {
        panic!("recorded choice")
    };
    assert_eq!((actual, maximum), expected);
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::LoadCapture { out, .. } if *out == actual))
    );
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
}

#[test]
fn affected_objects_reuse_the_set_that_received_the_change() {
    let source = super::tests::probe_source(
        "Instant",
        "Creatures you control get +1/+1 until end of turn. Untap them.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &crate::default_ruleset().unwrap());
    assert_eq!(path, super::CompilePath::Node);
    let card = card.unwrap();
    let ops = &card.abilities[0].program.operations;
    let (subjects, bound) = ops
        .iter()
        .find_map(|op| {
            let Operation::ForEach {
                collection,
                maximum,
                ..
            } = op
            else {
                return None;
            };
            Some((*collection, *maximum))
        })
        .expect("set receiving the bonus");
    assert!(ops.iter().any(|op| matches!(op, Operation::ApplyAction {
        kind: vizier_rules::ActionKind::SetObjectTapped, inputs, item_bound, ..
    } if inputs.first() == Some(&subjects) && *item_bound == bound)));
}

#[test]
fn a_selection_and_an_affected_set_cannot_supply_each_other() {
    let mut scope = Scope::default();
    let set = scope.emitter.parameter(ValueType::ObjectSet);
    scope.selections.insert(7, (set, 1));
    scope.affected_sets.insert(8, (set, 1));
    for objects in [
        ir::ObjectSet::Affected(ir::ResultId(7)),
        ir::ObjectSet::Selected(ir::ResultId(8)),
    ] {
        assert!(objects::lower_objects(&mut Lowering::default(), &mut scope, &objects).is_err());
    }
    // "Those permanents" names what an effect took (rules 608.2c and 611.2c).
    let recorded = ir::ObjectSet::Recorded(ir::ResultId(8));
    objects::lower_objects(&mut Lowering::default(), &mut scope, &recorded).unwrap();
}

#[test]
fn a_filter_narrows_a_chosen_set_without_reading_a_zone() {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let mut scope = Scope::default();
    let captured = scope.emitter.parameter(ValueType::ObjectSet);
    scope.selections.insert(7, (captured, 3));
    let creatures = ir::ObjectSet::Matching {
        objects: Box::new(ir::ObjectSet::Selected(ir::ResultId(7))),
        filter: ir::ObjectFilter::CardType(CardType::Creature),
    };
    let Objects::Set(register, bound) =
        objects::lower_objects(&mut Lowering::default(), &mut scope, &creatures).unwrap()
    else {
        panic!("narrowed selection")
    };
    assert_ne!(register, captured);
    assert_eq!(bound, 3);
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(matches!(
        program.operations.as_slice(),
        [Operation::SelectMatching { objects, maximum: 3, .. }, Operation::Return]
            if *objects == captured
    ));
}

/// The cards of a choice outside the battlefield hold no permanent state
/// (rule 110.5), so a filter that reads it is refused.
#[test]
fn a_chosen_card_has_no_permanent_state() {
    let mut scope = Scope::default();
    let captured = scope.emitter.parameter(ValueType::ObjectSet);
    scope.selections.insert(7, (captured, 1));
    let tapped = ir::ObjectSet::Matching {
        objects: Box::new(ir::ObjectSet::Selected(ir::ResultId(7))),
        filter: ir::ObjectFilter::Tapped,
    };
    let mut lowering = Lowering::default();
    assert!(objects::lower_objects(&mut lowering, &mut scope, &tapped).is_err());
}
