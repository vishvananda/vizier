//! A resolving Defender exception uses the existing target-scoped contribution.
use super::*;
use crate::oracle_node::CompilePath;
use vizier_rules::DurationKind;

#[test]
fn target_defender_exception_uses_existing_typed_contribution() {
    let source = serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cb91","name":"Defender Exception Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature can attack this turn as though it didn't have defender."})).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.effects.is_empty());
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&ability.continuous_programs[0]),
        Ok(vizier_content_magic::StaticOperation::CanAttackAsThoughNoDefenderForTarget { .. })
    ));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn other_attack_checks_and_directed_exceptions_remain_refused() {
    for rule in [
        ir::RuleChange::AttackException {
            ignore: ir::AttackCheck::SummoningSickness,
            defenders: ir::AttackDefenders::Any,
        },
        ir::RuleChange::AttackException {
            ignore: ir::AttackCheck::Defender,
            defenders: ir::AttackDefenders::Players(ir::PlayerSet::All),
        },
    ] {
        let mut lowering = Lowering::default();
        assert!(temporary(&mut lowering, &rule).is_err());
        assert_eq!(
            lowering.into_refusals()[0].capability,
            NodeCapability::Engine("this rule change for a duration")
        );
    }
    let mut lowering = Lowering::default();
    let rule = ir::RuleChange::AttackException {
        ignore: ir::AttackCheck::Defender,
        defenders: ir::AttackDefenders::Any,
    };
    assert!(lower(&mut lowering, &rule).is_ok());
}

#[test]
fn source_exception_does_not_use_unblockable_shortcut() {
    let source = serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cb96","name":"Source Defender Witness","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"4","oracle_text":"{0}: This creature can attack this turn as though it didn't have defender. You gain 1 life."})).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let operation =
        vizier_content_magic::decode_static_operation(&card.abilities[0].continuous_programs[0])
            .unwrap();
    assert!(matches!(
        operation,
        vizier_content_magic::StaticOperation::CanAttackAsThoughNoDefenderForTarget { .. }
    ));
}
