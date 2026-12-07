use super::*;
use crate::{ReminderPolicy, RulesTextRenderer};

const CLAUSE: &str = "Whenever enchanted creature deals combat damage to a player, you may return target creature card from your graveyard to your hand.";

fn source(clause: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cd03",
        "name": "Generic Graveyard Thirst",
        "layout": "normal",
        "mana_cost": "{2}{B}{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": format!("Enchant creature\n{clause}"),
        "keywords": ["Enchant"],
    })
    .to_string()
}

pub(crate) fn attached_combat_damage_optional_graveyard_return_compiles_and_renders() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(&source(CLAUSE), &ruleset).expect("aura trigger");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| matches!(ability.ast, AbilityAst::TriggeredEffects { .. }))
        .expect("triggered ability");
    assert!(matches!(
        &ability.ast,
        AbilityAst::TriggeredEffects { trigger, targets, effects, .. }
            if trigger.subject == TriggerSubject::AttachedCreatureCombatDamage
                && trigger.object_filter == Some(TargetSpecPredicate::Player)
                && targets.len() == 1
                && targets[0].predicate == TargetSpecPredicate::SourceControllerZoneCards {
                    zone: crate::AbilityZone::Graveyard,
                    card_types: vec![crate::PermanentType::Creature],
                }
                && effects == &[EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                    crate::TargetMoveSpec {
                        destination: ZoneMoveDestination::OwnerHand,
                        granted: None,
                        optional: true,
                        exile_on_departure: false,
                    }
                ))]
    ));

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
