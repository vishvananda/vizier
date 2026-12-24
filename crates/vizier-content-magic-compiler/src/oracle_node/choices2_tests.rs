//! Computed bounds of target predicates (rules 601.2c and 608.2b).

use oracle_ir_grammar::model::ir;

use super::CompilePath;
use super::bindings::Scope;
use super::context::{Lowering, NodeCapability};
use super::filter;
use super::tests::probe_source;
use crate::{TargetSpecPredicate, TargetSpecPredicateInput};

/// The card, if each of its abilities lowers, after the artifact admits it.
fn compiled(type_line: &str, mana_cost: &str, text: &str) -> crate::CompiledCard {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = probe_source(type_line, text);
    source.mana_cost = Some(mana_cost.to_owned());
    let (path, result) = grammar.compile_with_path(&source, &rules);
    let card = result.unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

/// The computed inputs that the card's targets read.
fn computed(card: &crate::CompiledCard) -> Vec<TargetSpecPredicateInput> {
    card.abilities
        .iter()
        .flat_map(|ability| &ability.spec.targets)
        .filter_map(|target| {
            if let TargetSpecPredicate::ObjectMatching { inputs, .. } = &target.predicate {
                Some(inputs)
            } else {
                None
            }
        })
        .flatten()
        .filter(|input| {
            matches!(
                input,
                TargetSpecPredicateInput::ChosenX | TargetSpecPredicateInput::Counted(_)
            )
        })
        .cloned()
        .collect()
}

fn refusals(type_line: &str, text: &str) -> Vec<NodeCapability> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    grammar
        .audit_nodes(&probe_source(type_line, text))
        .unwrap()
        .into_iter()
        .flat_map(|ability| ability.refusals)
        .map(|refusal| refusal.capability)
        .collect()
}

#[test]
fn a_target_reads_the_announced_x() {
    let card = compiled(
        "Creature \u{2014} Zombie",
        "{1}{B}",
        "{X}{X}{B}: Destroy target nonblack creature with mana value X.",
    );
    assert_eq!(computed(&card), [TargetSpecPredicateInput::ChosenX]);
}

#[test]
fn a_target_reads_a_count_of_the_source_or_its_controller() {
    for (type_line, cost, text) in [
        (
            "Creature \u{2014} Zombie",
            "{2}{B}{B}",
            "{B}, {T}: Destroy target creature with power less than this creature's power.",
        ),
        (
            "Sorcery",
            "{W}",
            "Exile target creature with mana value less than or equal to the number of Plains you control. Its controller gains 3 life.",
        ),
    ] {
        let card = compiled(type_line, cost, text);
        assert!(
            matches!(
                computed(&card).as_slice(),
                [TargetSpecPredicateInput::Counted(_)]
            ),
            "{text}"
        );
    }
}

#[test]
fn a_target_is_bounded_by_the_triggering_event() {
    let found = refusals(
        "Artifact Creature \u{2014} Construct",
        "Whenever another artifact you control is put into a graveyard from the battlefield, return to your hand target artifact card in your graveyard with lesser mana value.",
    );
    assert_eq!(found, []);
}

fn mana_value_at_most_x() -> ir::ObjectFilter {
    ir::ObjectFilter::Property {
        property: ir::Property::ManaValue,
        test: ir::NumberTest::compare(ir::Comparison::LessOrEqual, ir::Expr::AnnouncedX),
    }
}

fn refusal_of(scope: &mut Scope, filter: &ir::ObjectFilter) -> NodeCapability {
    let mut lowering = Lowering::default();
    let reads = filter::Reads {
        target: true,
        ..filter::Reads::default()
    };
    assert!(filter::lower_reading(&mut lowering, scope, reads, filter).is_err());
    lowering.into_refusals()[0].capability
}

#[test]
fn an_announced_bound_needs_an_announced_x_and_no_negation() {
    assert_eq!(
        refusal_of(&mut Scope::default(), &mana_value_at_most_x()),
        NodeCapability::Engine("target bound by an X that the ability does not announce"),
    );
    let mut announced = Scope {
        variable_x: true,
        ..Scope::default()
    };
    assert_eq!(
        refusal_of(
            &mut announced,
            &ir::ObjectFilter::Not(Box::new(mana_value_at_most_x())),
        ),
        NodeCapability::Engine("negated comparison with the announced X of a target"),
    );
}

#[test]
fn a_cast_or_copy_trigger_tests_the_observed_spell() {
    compiled(
        "Creature \u{2014} Human Shaman",
        "{1}{U}{R}",
        "Magecraft \u{2014} Whenever you cast or copy an instant or sorcery spell, this creature gets +1/+0 until end of turn. If that spell has mana value 5 or greater, put a +1/+1 counter on this creature.",
    );
}

#[test]
fn a_cast_or_copy_trigger_reads_no_payment_of_the_spell() {
    // A copy was not cast, so the event holds no payment for it.
    let found = refusals(
        "Creature \u{2014} Human Shaman",
        "Magecraft \u{2014} Whenever you cast or copy an instant or sorcery spell, if five or more mana was spent to cast that spell, put a +1/+1 counter on this creature.",
    );
    assert!(!found.is_empty());
}

#[test]
fn a_sacrificed_permanent_is_tested_as_it_last_existed() {
    compiled(
        "Sorcery",
        "{G}",
        "Sacrifice a land. If you sacrifice a Forest this way, draw two cards.",
    );
}

#[test]
fn a_destroyed_permanent_is_read_as_the_target() {
    let found = refusals(
        "Instant",
        "Destroy up to one target artifact. If you controlled that permanent, draw a card.",
    );
    assert_eq!(found, []);
}

#[test]
fn a_resolution_choice_branch_keeps_its_own_continuous_effect() {
    let card = compiled(
        "Creature \u{2014} Human Wizard",
        "{1}{U}",
        "{T}: Until end of turn, target creature has base power 1 or base toughness 1.",
    );
    let modes = &card.abilities[0].modes;
    assert_eq!(modes.len(), 2);
    assert!(
        modes
            .iter()
            .all(|mode| !mode.continuous_programs.is_empty())
    );
}

/// The life payments of the card's abilities, with whether each can be declined.
fn life_payments(card: &crate::CompiledCard) -> Vec<bool> {
    card.abilities
        .iter()
        .filter_map(|ability| ability.spec.resolution_payment.as_ref())
        .filter_map(|payment| {
            if let crate::ResolutionPaymentCostSpec::AnyLife { optional } = payment.cost {
                Some(optional)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn an_offered_payment_of_any_amount_of_life_is_read_by_its_consequence() {
    let card = compiled(
        "Enchantment",
        "{B}{B}{B}",
        "At the beginning of your end step, you may pay any amount of life. If you do, draw that many cards.",
    );
    assert_eq!(life_payments(&card), [true]);
}

#[test]
fn a_mandatory_payment_of_any_amount_of_life_cannot_be_declined() {
    let card = compiled(
        "Creature \u{2014} Cleric",
        "{B}",
        "When this creature enters, pay any amount of life. You gain that much life.",
    );
    assert_eq!(life_payments(&card), [false]);
}

/// Rules 119.4 and 608.2d: a spell, or an instruction after another one, asks
/// for the number through the general payment of an amount.
#[test]
fn a_payment_of_any_amount_of_life_can_follow_another_instruction() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Pay any amount of life. You gain that much life.",
        ),
        (
            "Creature \u{2014} Cleric",
            "When this creature enters, draw a card. Then pay any amount of life. You gain that much life.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), [], "{text}");
    }
}

#[test]
fn a_filter_takes_one_of_several_printed_numbers() {
    compiled(
        "Instant",
        "{1}{B}",
        "Destroy target creature with mana value 2 or 3.",
    );
}

#[test]
fn a_resolution_choice_branch_can_name_a_keyword() {
    let card = compiled(
        "Creature \u{2014} Human Scout",
        "{G}{U}",
        "{T}: Put your choice of a reach, menace, trample, or haste counter on target Dinosaur. Activate only as a sorcery.",
    );
    assert_eq!(card.abilities[0].modes.len(), 4);
}
