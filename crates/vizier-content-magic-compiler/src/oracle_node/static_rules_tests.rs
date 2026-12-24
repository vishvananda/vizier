//! Rules on a described group (rules 508.1, 509.1 and 611.3a) and the two
//! block requirements a resolved effect can place (rule 509.1c).
use super::CompilePath;
use super::context::NodeCapability;
use crate::gather::Gather as _;
use vizier_content_magic::{
    GrantedKeyword, ManaColor, StaticControllerScope, StaticObjectRelation, StaticOperation,
    StaticTargetingOrigin,
};
use vizier_rules::{CapturedRuleKind, Operation};

fn source(type_line: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000c5a1","name":"Restraint Witness","layout":"normal","mana_cost":"{1}","type_line":type_line,"oracle_text":text})).unwrap()
}

/// The selector relation, controller and operations of each contribution.
fn contributions(
    text: &str,
) -> Vec<(
    StaticObjectRelation,
    StaticControllerScope,
    Vec<StaticOperation>,
)> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let input = source("Enchantment", text);
    let (path, card) = grammar.compile_with_path(&input, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        grammar.audit_nodes(&input)
    );
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .map(|contribution| {
            (
                contribution.selector.object_relation,
                contribution.selector.controller,
                vizier_content_magic::decode_static_operations(
                    catalog.program(contribution.program).unwrap(),
                )
                .unwrap(),
            )
        })
        .gather()
}

#[track_caller]
fn refuses_gap(type_line: &str, text: &str, gap: &'static str) {
    let audits = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source(type_line, text))
        .unwrap();
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == NodeCapability::Engine(gap)),
        "{text}: {audits:?}"
    );
}

#[test]
fn a_group_holds_each_rule_as_its_own_contribution() {
    let any = StaticObjectRelation::Any;
    assert_eq!(
        contributions("Creatures your opponents control attack each combat if able."),
        [(
            any,
            StaticControllerScope::OpponentOfSourceController,
            vec![StaticOperation::AttacksEachCombatIfAble]
        )]
    );
    assert_eq!(
        contributions("Creatures you control have haste and attack each combat if able."),
        [
            (
                any,
                StaticControllerScope::SourceController,
                vec![StaticOperation::GrantSelectedKeyword(GrantedKeyword::Haste)]
            ),
            (
                any,
                StaticControllerScope::SourceController,
                vec![StaticOperation::AttacksEachCombatIfAble]
            ),
        ]
    );
    assert_eq!(
        contributions("Black creatures can't attack or block."),
        [
            (
                any,
                StaticControllerScope::Any,
                vec![StaticOperation::CantAttack]
            ),
            (
                any,
                StaticControllerScope::Any,
                vec![StaticOperation::CantBlock]
            ),
        ]
    );
    assert_eq!(
        contributions("Creatures you control can't be blocked."),
        [(
            any,
            StaticControllerScope::SourceController,
            vec![StaticOperation::CantBeBlockedByBlockerPowerAtLeast {
                minimum_power: i64::MIN
            }]
        )]
    );
    assert_eq!(
        contributions("Each creature you control can block an additional creature each combat."),
        [(
            any,
            StaticControllerScope::SourceController,
            vec![StaticOperation::AdditionalBlockCapacity { additional: 1 }]
        )]
    );
    assert_eq!(
        contributions("Creatures can't attack you."),
        [(
            any,
            StaticControllerScope::Any,
            vec![StaticOperation::CantAttackSourceController]
        )]
    );
    assert_eq!(
        contributions("Activated abilities of artifacts can't be activated."),
        [(
            any,
            StaticControllerScope::Any,
            vec![StaticOperation::CantActivateAbilities]
        )]
    );
    assert_eq!(
        contributions("Creatures can't be the targets of spells."),
        [(
            any,
            StaticControllerScope::Any,
            vec![StaticOperation::CantBeTargetedByPermanentTypes {
                origin: StaticTargetingOrigin::Spell,
                permanent_types: Vec::new()
            }]
        )]
    );
    assert_eq!(
        contributions(
            "Creatures you control can't be the targets of blue spells or abilities from blue sources."
        ),
        [
            (
                any,
                StaticControllerScope::SourceController,
                vec![StaticOperation::CantBeTargetedByColor {
                    origin: StaticTargetingOrigin::Spell,
                    color: ManaColor::Blue
                }]
            ),
            (
                any,
                StaticControllerScope::SourceController,
                vec![StaticOperation::CantBeTargetedByColor {
                    origin: StaticTargetingOrigin::Ability,
                    color: ManaColor::Blue
                }]
            ),
        ]
    );
}

#[test]
fn rules_without_a_group_reader_remain_refused() {
    // The combat check asks each attacker for a minimum of three blockers.
    assert_eq!(
        contributions("Creatures you control can't be blocked except by three or more creatures."),
        [(
            StaticObjectRelation::Any,
            StaticControllerScope::SourceController,
            vec![StaticOperation::CantBeBlockedExceptByThreeOrMore]
        )]
    );
    // No reader asks another minimum.
    refuses_gap(
        "Enchantment",
        "Creatures you control can't be blocked except by four or more creatures.",
        "blocker count limit of this number",
    );
    // A block restriction over described blockers has a group reader.
    for text in [
        "Creatures you control can't be blocked by Walls.",
        "Creatures you control can't be blocked by creatures with defender.",
    ] {
        assert!(
            contributions(text)
                .iter()
                .any(|(_, _, operations)| matches!(
                    operations.as_slice(),
                    [StaticOperation::CantBeBlockedByDescribed { .. }]
                )),
            "{text}"
        );
    }
}

/// A rule applies after every layer (rule 613.11), so its group can test a
/// keyword that a static ability gives.
#[test]
fn a_block_rule_on_creatures_with_a_keyword_reads_them_after_the_layers() {
    assert_eq!(
        contributions("Creatures with flying can't block."),
        [(
            StaticObjectRelation::Any,
            StaticControllerScope::Any,
            vec![StaticOperation::CantBlock]
        )]
    );
}

#[test]
fn a_resolved_effect_captures_one_creature_for_a_block_requirement() {
    for (text, expected) in [
        (
            "Target creature must be blocked this turn if able.",
            CapturedRuleKind::MustBeBlockedIfAble,
        ),
        (
            "All creatures able to block target creature this turn do so.",
            CapturedRuleKind::MustBeBlockedByAllAble,
        ),
    ] {
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let input = source("Sorcery", text);
        let (path, card) = grammar.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            grammar.audit_nodes(&input)
        );
        let card = card.unwrap();
        let captured = card.abilities[0]
            .program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ConstCapturedRule { value, .. } = operation {
                    Some(*value)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(captured, [expected], "{text}");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
