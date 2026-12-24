use super::{Rule, lower, source_effects};
use crate::oracle_node::context::Lowering;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

#[test]
fn minimum_blockers_requires_the_complete_typed_pair() {
    let group = |participants, comparison, amount| ir::RuleChange::CombatGroup {
        role: ir::CombatRole::BlockedAttacker,
        participants,
        others_only: false,
        comparison,
        amount,
    };
    let creature = ir::ObjectFilter::CardType(CardType::Creature);
    let valid = group(
        creature.clone(),
        ir::Comparison::GreaterOrEqual,
        ir::Expr::Constant(3),
    );
    let minimum = lower(&mut Lowering::default(), &valid).unwrap();
    assert_eq!(minimum, Rule::AtLeastThreeBlockers);
    let selector = crate::compiler_static::land_selector(Vec::new(), false);
    for rules in [
        vec![Rule::BlockersMustBeCreatures, minimum],
        vec![minimum, Rule::BlockersMustBeCreatures],
    ] {
        assert!(source_effects(&rules, &selector, &selector).is_some());
    }
    for rules in [
        vec![minimum],
        vec![Rule::BlockersMustBeCreatures],
        vec![
            Rule::BlockersMustBeCreatures,
            Rule::CantBeBlockedByMoreThanOne,
        ],
    ] {
        assert!(source_effects(&rules, &selector, &selector).is_none());
    }
    for invalid in [
        group(
            creature.clone(),
            ir::Comparison::GreaterOrEqual,
            ir::Expr::Constant(2),
        ),
        group(creature, ir::Comparison::Greater, ir::Expr::Constant(3)),
        group(
            ir::ObjectFilter::Any,
            ir::Comparison::GreaterOrEqual,
            ir::Expr::Constant(3),
        ),
    ] {
        assert!(lower(&mut Lowering::default(), &invalid).is_err());
    }
}

#[test]
fn conflicting_blocker_rules_compile_through_nodes() {
    let source = crate::oracle_node::tests::probe_source(
        "Creature",
        "This creature can't be blocked except by three or more creatures.\nThis creature can't be blocked by more than one creature.\nAll creatures able to block this creature do so.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    for restriction in [
        vizier_rules::RestrictionKind::CantBeBlockedExceptByThreeOrMore,
        vizier_rules::RestrictionKind::CantBeBlockedByMoreThanOne,
        vizier_rules::RestrictionKind::MustBeBlockedByAllAble,
    ] {
        assert!(card.abilities.iter().any(|ability| {
            ability.program.operations.iter().any(|operation| {
                matches!(operation, vizier_rules::Operation::EmitRestriction { kind, .. } if *kind == restriction)
            })
        }));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
