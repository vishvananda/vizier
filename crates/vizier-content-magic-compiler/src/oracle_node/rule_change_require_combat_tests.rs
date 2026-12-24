use super::*;
use crate::oracle_node::CompilePath;
use crate::{StaticControllerScope, StaticObjectRelation, StaticOperation};

fn compile_fixture(
    value: serde_json::Value,
    expected: RestrictionKind,
    relation: StaticObjectRelation,
) {
    let input: crate::CardSource = serde_json::from_value(value).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&input, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(
                |op| matches!(op, Operation::EmitRestriction { kind, .. } if *kind == expected),
            )
        })
        .unwrap();
    assert!(ability.spec.effects.is_empty());
    let selector = ability.static_selector.as_ref().unwrap();
    assert_eq!(selector.object_relation, relation);
    assert_eq!(selector.controller, StaticControllerScope::Any);
    if expected == RestrictionKind::AttacksAttachedControllerEachCombatIfAble {
        assert_eq!(selector.permanent_types, vec![PermanentType::Creature]);
    } else {
        assert!(selector.permanent_types.is_empty());
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let operation = if expected == RestrictionKind::MustBeBlockedByAllFlying {
        StaticOperation::MustBeBlockedByAllFlying
    } else {
        StaticOperation::AttacksAttachedControllerEachCombatIfAble
    };
    assert!(
        catalog
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .any(
                |contribution| contribution.selector.object_relation == relation
                    && catalog
                        .static_operations(contribution.program)
                        .unwrap()
                        .contains(&operation)
            )
    );
}

#[test]
fn printed_combat_requirements_compile_to_selected_programs() {
    compile_fixture(
        serde_json::json!({"oracle_id":"c5f360dc-fe4e-4796-b5c1-468cbd0f6d24", "name":"Public Enemy", "layout":"normal", "mana_cost":"{2}{U}", "type_line":"Enchantment — Aura", "keywords":["Enchant"], "oracle_text":"Enchant creature\nAll creatures attack enchanted creature's controller each combat if able.\nWhen enchanted creature dies, draw a card."}),
        RestrictionKind::AttacksAttachedControllerEachCombatIfAble,
        StaticObjectRelation::Any,
    );
    compile_fixture(
        serde_json::json!({"oracle_id":"d18e60ed-ab6e-4b73-88f6-caa3f8e9c78e", "name":"Talruum Piper", "layout":"normal", "mana_cost":"{4}{R}", "type_line":"Creature — Minotaur", "power":"3", "toughness":"3", "oracle_text":"All creatures with flying able to block this creature do so."}),
        RestrictionKind::MustBeBlockedByAllFlying,
        StaticObjectRelation::Source,
    );
}

#[test]
fn requirement_operands_refuse_other_defenders_amounts_and_blockers() {
    use ir::{
        AttackDefenders, Expr, ObjectAction, ObjectFilter, ObjectRef, PlayerRef, PlayerSet,
        RequirementAmount,
    };
    let attached = PlayerSet::One(PlayerRef::ControllerOf(Box::new(ObjectRef::AttachedTo(
        Box::new(ObjectRef::Source),
    ))));
    for (action, amount) in [
        (
            ObjectAction::Attack(AttackDefenders::Players(PlayerSet::One(
                PlayerRef::AbilityController,
            ))),
            RequirementAmount::AtLeast(Expr::Constant(1)),
        ),
        (
            ObjectAction::Attack(AttackDefenders::Players(attached)),
            RequirementAmount::Each,
        ),
        (
            ObjectAction::BeBlocked(ObjectFilter::HasKeyword(ir::Keyword::Flying)),
            RequirementAmount::Each,
        ),
        (
            ObjectAction::BeBlocked(ObjectFilter::AllOf(vec![
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::HasKeyword(ir::Keyword::Flying),
            ])),
            RequirementAmount::AtLeast(Expr::Constant(1)),
        ),
        (
            ObjectAction::BeBlocked(ObjectFilter::AllOf(vec![
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::HasKeyword(ir::Keyword::Flying),
            ])),
            RequirementAmount::AtLeast(Expr::Constant(2)),
        ),
    ] {
        assert!(
            lower(
                &mut Lowering::default(),
                &ir::RuleChange::RequireCombat { action, amount }
            )
            .is_err()
        );
    }
    let reversed = ir::RuleChange::RequireCombat {
        action: ObjectAction::BeBlocked(ObjectFilter::AllOf(vec![
            ObjectFilter::HasKeyword(ir::Keyword::Flying),
            ObjectFilter::CardType(CardType::Creature),
        ])),
        amount: RequirementAmount::Each,
    };
    assert_eq!(
        lower(&mut Lowering::default(), &reversed).unwrap(),
        Rule::MustBeBlockedByAllFlying
    );
    assert!(temporary(&mut Lowering::default(), &reversed).is_err());
}
