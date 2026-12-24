//! An ability's own change to its activation cost: one generic amount times
//! a read-only count, or one amount under a condition.
use oracle_ir_grammar::model::ir;

use super::CompilePath;
use super::context::Lowering;
use super::limits::{NodeLimits, lower_limits};
use crate::{ActivationCostCount, ActivationCostDirection};

const OTHER_ARTIFACTS: &str = "{4}, {T}: Draw a card. This ability costs {1} less to activate for each other artifact you control.";
const LEGENDARY: &str = "{3}, {T}: Draw a card. This ability costs {2} less to activate if you control a legendary creature.";

fn artifact(text: &str) -> crate::CompiledCard {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000006012", "name":"Counting Relic",
        "layout":"normal", "mana_cost":"{2}", "type_line":"Artifact", "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    result.unwrap()
}

#[test]
fn a_counted_reduction_reaches_the_catalog_with_its_program() {
    let card = artifact(OTHER_ARTIFACTS);
    let adjustment = card.abilities[0]
        .activation_cost_adjustment
        .clone()
        .expect("counted reduction");
    assert_eq!(adjustment.direction, ActivationCostDirection::Reduction);
    assert_eq!(adjustment.per, 1);
    assert!(matches!(adjustment.count, ActivationCostCount::Register(_)));

    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let linked_adjustment = catalog
        .abilities
        .iter()
        .find_map(|ability| ability.activation.as_ref()?.cost_adjustment)
        .expect("catalog keeps the reduction");
    assert_eq!(
        catalog.program(linked_adjustment.program),
        Some(&adjustment.program)
    );
}

#[test]
fn a_conditional_reduction_counts_one_amount() {
    let card = artifact(LEGENDARY);
    let adjustment = card.abilities[0]
        .activation_cost_adjustment
        .as_ref()
        .expect("conditional reduction");
    assert_eq!(adjustment.count, ActivationCostCount::Condition);
    assert_eq!(adjustment.per, 2);
}

fn reduction(color: Option<ir::ManaColor>, amount: ir::Expr) -> ir::SpellCostModifier {
    ir::SpellCostModifier::Reduce {
        reductions: vec![ir::ManaReduction { color, amount }],
        spill_into_generic: true,
    }
}

fn party() -> ir::Expr {
    ir::Expr::PartySize(ir::PlayerRef::AbilityController)
}

fn cost_rule(modifier: ir::SpellCostModifier, condition: Option<ir::Condition>) -> ir::Change {
    ir::Change::ActivationRule(ir::ActivationRule::Cost {
        modifier,
        condition,
    })
}

fn lowered(activators: Option<ir::PlayerSet>, modifiers: Vec<ir::Change>) -> Option<NodeLimits> {
    let mut limits = ir::ActivationLimits::unrestricted();
    limits.activators = activators;
    limits.modifiers = modifiers;
    lower_limits(&mut Lowering::default(), &limits).ok()
}

#[test]
fn only_an_exact_generic_change_lowers() {
    let twice = ir::Expr::Multiply(Box::new(ir::Expr::Constant(2)), Box::new(party()));
    let accepted = lowered(None, vec![cost_rule(reduction(None, twice), None)])
        .and_then(|limits| limits.cost_adjustment)
        .expect("counted party reduction");
    assert_eq!(accepted.per, 2);
    // The source and the player.
    assert_eq!(accepted.program.parameters.len(), 2);

    let upkeep = ir::Condition::PlayerState {
        player: ir::PlayerRef::AbilityController,
        state: ir::PlayerState::InTheirUpkeep,
    };
    for refused in [
        // A colored reduction is not a generic one (rule 118.7b).
        cost_rule(reduction(Some(ir::ManaColor::Black), party()), None),
        // A floor on the total cost is not a change to the printed cost.
        cost_rule(ir::SpellCostModifier::Minimum(ir::Expr::Constant(1)), None),
        // A condition and a count are two programs.
        cost_rule(reduction(None, party()), Some(upkeep)),
        // A fixed change needs a condition.
        cost_rule(reduction(None, ir::Expr::Constant(1)), None),
    ] {
        assert!(lowered(None, vec![refused]).is_none());
    }
    // "You" is the activator, so another player cannot activate it.
    assert!(
        lowered(
            Some(ir::PlayerSet::All),
            vec![cost_rule(reduction(None, party()), None)]
        )
        .is_none()
    );
    // Two cost rules are not one.
    assert!(
        lowered(
            None,
            vec![
                cost_rule(reduction(None, party()), None),
                cost_rule(reduction(None, party()), None),
            ]
        )
        .is_none()
    );
}
