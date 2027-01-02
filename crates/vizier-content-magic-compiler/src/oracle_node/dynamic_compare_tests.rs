//! A comparison of a characteristic with a value that the program computes.

use oracle_ir_grammar::model::ir;
use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate, ValueType};

use super::CompilePath;
use super::bindings::Scope;
use super::context::{Lowering, NodeCapability};
use super::filter::{self, Input};
use super::tests::probe_source;

fn mana_value_at_most(value: ir::Expr) -> ir::ObjectFilter {
    ir::ObjectFilter::Property {
        property: ir::Property::ManaValue,
        test: ir::NumberTest::compare(ir::Comparison::LessOrEqual, value),
    }
}

fn announced() -> Scope {
    Scope {
        variable_x: true,
        ..Scope::default()
    }
}

/// The card, if each of its abilities lowers, after the artifact admits it.
fn compiled(type_line: &str, mana_cost: &str, text: &str) -> Option<crate::CompiledCard> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = probe_source(type_line, text);
    source.mana_cost = Some(mana_cost.to_owned());
    let (path, result) = grammar.compile_with_path(&source, &rules);
    let card = result.ok()?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Some(card)
}

#[test]
fn a_performed_filter_reads_the_announced_value_as_an_input() {
    let mut scope = announced();
    let lowered = filter::lower_performed(
        &mut Lowering::default(),
        &mut scope,
        &mana_value_at_most(ir::Expr::AnnouncedX),
    )
    .unwrap();
    assert_eq!(
        lowered.predicate,
        Some(ObjectPredicate::CompareInput {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::LessThanOrEqual,
            input: 0,
        })
    );
    assert!(matches!(
        lowered.inputs.as_slice(),
        [Input::Register(value)] if value.value_type == ValueType::Int
    ));

    let printed = filter::lower_performed(
        &mut Lowering::default(),
        &mut Scope::default(),
        &mana_value_at_most(ir::Expr::Constant(3)),
    )
    .unwrap();
    assert_eq!(
        printed.predicate,
        Some(ObjectPredicate::Compare {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::LessThanOrEqual,
            value: 3,
        })
    );
    assert!(printed.inputs.is_empty());

    // Without a variable cost there is no announced value to read.
    assert!(
        filter::lower_performed(
            &mut Lowering::default(),
            &mut Scope::default(),
            &mana_value_at_most(ir::Expr::AnnouncedX),
        )
        .is_err()
    );
}

#[test]
fn a_frame_that_does_not_perform_the_predicate_refuses_the_bound_by_name() {
    let mut lowering = Lowering::default();
    assert!(
        filter::lower_filter(
            &mut lowering,
            &mut announced(),
            &mana_value_at_most(ir::Expr::AnnouncedX),
        )
        .is_err()
    );
    let refusals = lowering.into_refusals();
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].form, "NumberTest::Compare");
    assert_eq!(
        refusals[0].capability,
        NodeCapability::Engine("computed bound in a filter that the engine evaluates alone")
    );
}

#[test]
fn a_bound_of_the_candidate_is_not_a_value_of_the_instruction() {
    for object in [
        ir::ObjectRef::Candidate,
        ir::ObjectRef::Affected,
        ir::ObjectRef::Scoped,
    ] {
        let value = ir::Expr::Add(
            Box::new(ir::Expr::ObjectProperty {
                object,
                property: ir::Property::Power,
                information: ir::Information::CurrentOrLastKnown,
            }),
            Box::new(ir::Expr::Constant(1)),
        );
        let mut lowering = Lowering::default();
        assert!(
            filter::lower_performed(
                &mut lowering,
                &mut Scope::default(),
                &mana_value_at_most(value),
            )
            .is_err()
        );
        let refusals = lowering.into_refusals();
        assert_eq!(refusals.len(), 1);
        assert_eq!(
            refusals[0].capability,
            NodeCapability::Engine("no comparison of two numbers of one candidate")
        );
    }
}

#[test]
fn resolution_selections_and_conditions_admit_a_computed_bound() {
    for (type_line, cost, text) in [
        (
            "Sorcery",
            "{X}{B}{B}{G}",
            "Destroy each nonland permanent with mana value X or less.",
        ),
        (
            "Artifact",
            "{2}",
            "{T}, Sacrifice this artifact: Destroy each nonland permanent with mana value equal to the number of charge counters on this artifact.",
        ),
        (
            "Sorcery",
            "{4}{U}{U}",
            "Return to their owners' hands all creatures with toughness less than or equal to the number of Islands you control.",
        ),
        (
            "Sorcery",
            "{4}{W}",
            "Choose target creature you control. Destroy all creatures with power less than that creature's power.",
        ),
        (
            "Enchantment",
            "{2}{G}",
            "At the beginning of your upkeep, draw a card if you control the creature with the greatest power or tied for the greatest power.",
        ),
    ] {
        let card = compiled(type_line, cost, text).expect(text);
        let program = format!("{:?}", card.abilities);
        assert!(program.contains("CompareInput"), "{text}: {program}");
    }
}

#[test]
fn other_frames_refuse_a_computed_bound() {
    // A target predicate reads a count of the source and the controller as
    // one computed input (rules 601.2c and 608.2b).
    let card = compiled(
        "Instant",
        "{2}{W}",
        "Exile target creature with mana value less than or equal to the number of Plains you control.",
    )
    .unwrap();
    let [ability] = card.abilities.as_slice() else {
        panic!("{:?}", card.abilities);
    };
    let [target] = ability.spec.targets.as_slice() else {
        panic!("{:?}", ability.spec.targets);
    };
    assert!(
        matches!(
            &target.predicate,
            crate::TargetSpecPredicate::ObjectMatching { inputs, .. }
                if matches!(inputs.as_slice(), [crate::TargetSpecPredicateInput::Counted(_)])
        ),
        "{:?}",
        target.predicate
    );
    // Static attack restrictions now lower counted bounds.
    assert!(
        compiled(
            "Enchantment",
            "{2}{W}",
            "Creatures with power greater than the number of cards in your hand can't attack.",
        )
        .is_some()
    );
    // The graveyard of the candidate's controller is a fact of the target.
    assert!(
        compiled(
            "Instant",
            "{1}{B}",
            "Destroy target creature with mana value less than or equal to the number of cards in its controller's graveyard.",
        )
        .is_some()
    );
    for (type_line, cost, text) in [
        // The target holds no such number of the hand of that player.
        (
            "Instant",
            "{1}{B}",
            "Destroy target creature with mana value less than or equal to the number of cards in its controller's hand.",
        ),
        // A trigger subject is tested as the event happens.
        (
            "Enchantment",
            "{2}{U}",
            "Whenever a creature with power greater than the number of cards in your hand enters, draw a card.",
        ),
        // A static guard is read while characteristics are derived.
        (
            "Creature — Wizard",
            "{2}{U}",
            "This creature gets +1/+1 as long as you control a creature with mana value greater than the number of cards in your hand.",
        ),
    ] {
        assert!(compiled(type_line, cost, text).is_none(), "{text}");
    }
}
