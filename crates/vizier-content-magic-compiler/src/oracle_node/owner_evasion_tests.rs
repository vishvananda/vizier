//! Attached control and owner-bound evasion retain independent operands.
use super::CompilePath;
use oracle_ir_grammar::model::ir;

#[test]
fn noncommander_aura_lowers_to_typed_programs_and_catalog() {
    let source = super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant noncommander creature\nYou control enchanted creature.\nEnchanted creature gets +2/+2 and can't be blocked unless it's attacking its owner or a permanent its owner controls.",
    );
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability
            .spec
            .targets
            .iter()
            .any(|target| target.predicate == crate::TargetSpecPredicate::NonCommanderCreature)
    }));
    for expected in [
        crate::StaticOperation::SetControllerToSourceController,
        crate::StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
    ] {
        assert!(
            card.abilities.iter().any(|ability| {
                crate::decode_static_operation(&ability.program) == Ok(expected.clone())
                    && ability.static_selector.as_ref().is_some_and(|selector| {
                        selector.object_relation == crate::StaticObjectRelation::AttachedToSource
                            && selector.permanent_types == [crate::PermanentType::Creature]
                    })
            }),
            "{expected:?}"
        );
    }
    assert!(card.abilities.iter().any(|ability| {
        crate::decode_static_operations(&ability.program).is_ok_and(|operations| {
            operations.iter().any(|op| {
                matches!(
                    op,
                    crate::StaticOperation::ModifyPowerToughness {
                        power: 2,
                        toughness: 2,
                        ..
                    }
                )
            })
        })
    }));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn owner_evasion_requires_both_defenders_and_the_same_attached_owner() {
    let attached = serde_json::json!({"kind":"AttachedTo","args":{"kind":"Source"}});
    let owner = serde_json::json!({"kind":"OwnerOf","args":attached});
    let players = serde_json::json!({"Players":{"kind":"One","args":owner}});
    let permanents =
        serde_json::json!({"Objects":{"kind":"ControlledBy","args":{"kind":"One","args":owner}}});
    let condition = |parts| -> ir::Condition {
        serde_json::from_value(serde_json::json!({
            "kind":"Not","args":{"kind":"ObjectMatches","args":{
                "object":attached,"filter":{"kind":"AnyOf","args":parts}}}
        }))
        .unwrap()
    };
    let defender = |value| serde_json::json!({"kind":"AttackingDefender","args":value});
    assert!(super::scoped::owner_evasion_condition(&condition(vec![
        defender(players.clone()),
        defender(permanents.clone())
    ])));
    assert!(!super::scoped::owner_evasion_condition(&condition(vec![
        defender(players.clone())
    ])));
    let wrong = serde_json::json!({"Players":{"kind":"One","args":{"kind":"AbilityController"}}});
    assert!(!super::scoped::owner_evasion_condition(&condition(vec![
        defender(wrong),
        defender(permanents)
    ])));
    let filter: ir::ObjectFilter = serde_json::from_value(serde_json::json!({"kind":"AllOf","args":[
        {"kind":"CardType","args":"Creature"}, {"kind":"Not","args":{"kind":"State","args":"Commander"}}
    ]})).unwrap();
    assert!(super::targets::noncommander_creature(&filter));
    assert!(!super::targets::noncommander_creature(
        &ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
    ));
}
