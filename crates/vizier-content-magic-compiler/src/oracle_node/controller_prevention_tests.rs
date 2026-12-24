use super::*;
#[test]
fn controller_prevention_and_selected_attack_normal_programs() {
    use crate::oracle_node::CompilePath;
    use crate::{
        StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient, StaticDamageSource,
        StaticRestriction,
    };
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = probe(
        "Land",
        "Cumulative upkeep—Pay 2 life.\nWhen this land enters, sacrifice a land.\nCreatures you control can't attack.\nPrevent all damage that would be dealt to you.",
    );
    source.mana_cost = Some(String::new());
    source.keywords = vec!["Cumulative upkeep".into()];
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let attack = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::decode_static_operation(&ability.program)
                == Ok(vizier_content_magic::StaticOperation::CantAttack)
        })
        .expect("attack restriction");
    let selector = attack
        .static_selector
        .as_ref()
        .expect("selected permanents");
    assert_eq!(
        selector.permanent_types,
        vec![crate::PermanentType::Creature]
    );
    assert_eq!(
        selector.controller,
        crate::StaticControllerScope::SourceController
    );
    assert!(card.abilities.iter().any(|ability| {
        crate::decode_static_restriction(&ability.program)
            == Ok(StaticRestriction::DamageInterception {
                source: StaticDamageSource::Any,
                recipient: StaticDamageRecipient::Controller,
                condition: StaticDamageCondition::Always,
                outcome: StaticDamageOutcome::Prevent,
            })
    }));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn controller_prevention_refuses_wrong_damage_subject() {
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"Replacement","args":{
        "active":"Battlefield",
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
        "body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}},"result":u32::MAX}}]}
    }});
    for subject in ["Recipient", "Source"] {
        let mut node = base.clone();
        node["args"]["event"]["Damage"]["subject"] = subject.into();
        let ability: ir::Ability = serde_json::from_value(node).unwrap();
        let result = crate::oracle_node::replacement::lower_replacement(
            &mut crate::oracle_node::context::Lowering::default(),
            &ability,
        );
        assert_eq!(result.is_ok(), subject == "Recipient");
    }
}
