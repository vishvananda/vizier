use super::*;
use crate::{ReminderPolicy, RulesTextRenderer};

const CLAUSE: &str = "Whenever enchanted creature deals combat damage to a player, you may return target creature card from your graveyard to your hand.";

fn source(clause: &str) -> String {
    serde_json::json!({
        "oracle_id": "494895db-3da1-4a19-b7a5-ea47817f4e4f",
        "name": "Necromantic Thirst",
        "layout": "normal",
        "mana_cost": "{2}{B}{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": format!("Enchant creature\n{clause}"),
        "keywords": ["Enchant"],
    })
    .to_string()
}

#[test]
pub(crate) fn attached_combat_damage_optional_graveyard_return_compiles_and_renders() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source: crate::CardSource = serde_json::from_str(&source(CLAUSE)).unwrap();
    let (path, compiled) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &ruleset);
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let compiled = compiled.expect("aura trigger");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| ability.spec.trigger.is_some())
        .expect("triggered ability");
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(
        trigger.subject,
        TriggerSubject::AttachedCreatureCombatDamage
    );
    assert_eq!(trigger.object_filter, Some(TargetSpecPredicate::Player));
    assert_eq!(
        ability.spec.targets[0].predicate,
        TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types: vec![crate::PermanentType::Creature],
        }
    );
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::MayMoveObject,
            continuation_slot: Some(0),
            ..
        }
    )));
    assert_eq!(
        vizier_content_magic::trigger_controller_parameter(&ability.program),
        Some(ability.program.parameters[1])
    );

    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("typed decoding");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).expect("text"),
        format!("Enchant creature\n{CLAUSE}")
    );
}
