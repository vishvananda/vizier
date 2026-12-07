use super::*;
use crate::{ReminderPolicy, RulesTextRenderer};
use vizier_rules::{ActionKind, Operation, ProgramKind, Register, ValueType};

pub(crate) fn attached_opponent_combat_damage_may_draw_compiles_and_renders() {
    let text = "Enchant creature\nWhenever enchanted creature deals combat damage to an opponent, you may draw a card.";
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cd02",
        "name": "Generic Enchanted Combat Scholar",
        "layout": "normal",
        "mana_cost": "{U}{B}",
        "type_line": "Enchantment — Aura",
        "oracle_text": text,
        "keywords": ["Enchant"],
    })
    .to_string();
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("attached combat draw");
    let ability = compiled
        .abilities
        .iter()
        .find(|ability| matches!(ability.ast, AbilityAst::TriggeredEffects { .. }))
        .expect("triggered ability");
    assert!(matches!(
        &ability.ast,
        AbilityAst::TriggeredEffects { trigger, effects, .. }
            if trigger.subject == TriggerSubject::AttachedCreatureCombatDamage
                && trigger.object_filter == Some(TargetSpecPredicate::OpponentPlayer)
                && effects == &[EffectSpec::OptionalDraw {
                    count: 1,
                    recipient: crate::EffectRecipient::AbilityController,
                }]
    ));
    assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
    assert!(
        ability
            .program
            .operations
            .contains(&Operation::ApplyAction {
                kind: ActionKind::MayDrawCards,
                inputs: vec![
                    Register::new(0, ValueType::Player),
                    Register::new(1, ValueType::Int)
                ],
                continuation_slot: Some(0),
                item_bound: 1,
            })
    );

    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("typed decoding");
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
}
