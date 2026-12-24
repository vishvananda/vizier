//! Typed source block capacity does not imply a temporary or selected rule.
use super::*;
use crate::oracle_node::CompilePath;

fn source(text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cb71","name":"Block Capacity Witness","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"4","oracle_text":text})).unwrap()
}

#[test]
fn source_additional_capacity_uses_typed_restriction_without_bridge() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "This creature can block an additional creature each combat.";
    let (path, card) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    assert!(card.abilities[0].spec.effects.is_empty());
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&card.abilities[0].program),
        Ok(vizier_content_magic::StaticRestriction::AdditionalBlockCapacity { additional: 1 })
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = &catalog.abilities[0];
    assert!(ability.static_contributions.is_empty());
    assert_eq!(ability.programs.continuous.len(), 1);
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn typed_additional_count_above_one_uses_the_same_restriction() {
    let mut lowering = Lowering::default();
    let rule = ir::RuleChange::BlockCapacity(ir::BlockCapacity::Additional(ir::Expr::Constant(2)));
    let rule = lower(&mut lowering, &rule).unwrap();
    let mut emitter = Emitter::default();
    rule.emit(&mut emitter);
    let program = emitter.finish(ProgramKind::ContinuousContribution);
    assert_eq!(
        vizier_content_magic::decode_static_restriction(&program),
        Ok(vizier_content_magic::StaticRestriction::AdditionalBlockCapacity { additional: 2 })
    );
}

#[test]
fn capacity_refuses_invalid_amounts_and_temporary_use() {
    for capacity in [
        ir::BlockCapacity::Additional(ir::Expr::Constant(0)),
        ir::BlockCapacity::Additional(ir::Expr::Constant(-1)),
        ir::BlockCapacity::Additional(ir::Expr::Constant(i64::from(u16::MAX) + 1)),
        ir::BlockCapacity::Additional(ir::Expr::AnnouncedX),
    ] {
        let mut lowering = Lowering::default();
        assert!(lower(&mut lowering, &ir::RuleChange::BlockCapacity(capacity)).is_err());
    }
    let mut lowering = Lowering::default();
    let unlimited = ir::RuleChange::BlockCapacity(ir::BlockCapacity::Unlimited);
    assert!(temporary(&mut lowering, &unlimited).is_err());
    let mut lowering = Lowering::default();
    let rule = ir::RuleChange::BlockCapacity(ir::BlockCapacity::Additional(ir::Expr::Constant(1)));
    assert!(temporary(&mut lowering, &rule).is_err());
    assert_eq!(
        lowering.into_refusals()[0].capability,
        NodeCapability::Engine("this rule change for a duration")
    );
}

/// Each printed line adds one to the capacity (rule 509.1b), so the two
/// changes of one static node are two restrictions of the source.
#[test]
fn multiple_capacity_changes_in_one_static_node_add_up() {
    let text = "This creature can block an additional creature each combat.\nThis creature can block an additional creature each combat.";
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let restrictions: Vec<_> = card
        .abilities
        .iter()
        .map(|ability| vizier_content_magic::decode_static_restriction(&ability.program))
        .collect();
    let one =
        Ok(vizier_content_magic::StaticRestriction::AdditionalBlockCapacity { additional: 1 });
    assert_eq!(restrictions, [one.clone(), one]);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    // A counted change beside a fixed one refuses the whole node.
    let text = "This creature can block an additional creature each combat.\nThis creature can block an additional creature each combat for each Aura attached to it.";
    let audits = grammar.audit_nodes(&source(text)).unwrap();
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.form == "RuleChange::BlockCapacity"
                && refusal.capability == NodeCapability::Engine("counted block capacity"))
    );
}

#[test]
fn selected_creatures_hold_capacity_as_their_own_contribution() {
    let text = "Other creatures you control can block an additional creature each combat.";
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = grammar.compile_with_path(&source(text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let ability = &catalog.abilities[0];
    let [contribution] = ability.static_contributions.as_slice() else {
        panic!("{ability:?}");
    };
    assert_eq!(
        contribution.selector.object_relation,
        vizier_content_magic::StaticObjectRelation::OtherThanSource
    );
    assert_eq!(
        vizier_content_magic::decode_static_operations(
            catalog.program(contribution.program).unwrap()
        ),
        Ok(vec![
            vizier_content_magic::StaticOperation::AdditionalBlockCapacity { additional: 1 }
        ])
    );
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
