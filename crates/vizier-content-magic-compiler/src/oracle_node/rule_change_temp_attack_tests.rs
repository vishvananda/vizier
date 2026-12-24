//! A temporary undirected attack requirement uses the existing captured rule.
use super::*;
use crate::oracle_node::CompilePath;
use vizier_rules::{ActionKind, CapturedRuleKind};

#[test]
fn attack_if_able_uses_targeted_captured_rule() {
    let source = serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cb81","name":"Attack Requirement Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature attacks this turn if able."})).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.effects.is_empty());
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstCapturedRule {
            value: CapturedRuleKind::AttackIfAble,
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            item_bound: 1,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn different_counts_defenders_and_block_amounts_remain_refused() {
    let attacks = "attack requirement with these defenders for a duration";
    for (action, amount, gap) in [
        (
            ir::ObjectAction::Attack(ir::AttackDefenders::Any),
            ir::RequirementAmount::AtLeast(ir::Expr::Constant(2)),
            attacks,
        ),
        (
            ir::ObjectAction::Attack(ir::AttackDefenders::Any),
            ir::RequirementAmount::Each,
            attacks,
        ),
        (
            ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::All)),
            ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
            attacks,
        ),
        (
            ir::ObjectAction::Block(ir::ObjectFilter::Any),
            ir::RequirementAmount::Each,
            "block requirement with these attackers for a duration",
        ),
    ] {
        let mut lowering = Lowering::default();
        let rule = ir::RuleChange::RequireCombat { action, amount };
        assert!(temporary(&mut lowering, &rule).is_err());
        assert_eq!(
            lowering.into_refusals()[0].capability,
            NodeCapability::Engine(gap)
        );
    }
}

#[test]
fn temporary_prohibitions_preserve_action_and_filter() {
    use oracle_ir_grammar::model::mtg_types::SubType;
    for (action, expected) in [
        (ir::ObjectAction::Regenerate, Temporary::CantRegenerate),
        (
            ir::ObjectAction::Attack(ir::AttackDefenders::Any),
            Temporary::CantAttack,
        ),
        (
            ir::ObjectAction::BeBlocked(ir::ObjectFilter::Subtype(SubType::Wall)),
            Temporary::UnblockableByWalls,
        ),
    ] {
        assert!(
            temporary(&mut Lowering::default(), &ir::RuleChange::Prohibit(action)).unwrap()
                == expected
        );
    }
    for action in [
        ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::All)),
        ir::ObjectAction::BeBlocked(ir::ObjectFilter::CardType(CardType::Creature)),
        ir::ObjectAction::Sacrifice,
    ] {
        assert!(temporary(&mut Lowering::default(), &ir::RuleChange::Prohibit(action)).is_err());
    }
}
