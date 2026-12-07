//! Damage received by an enchanted creature can trigger life or damage effects.

use crate::{AbilityAst, EffectSpec, TriggerEffect, TriggerPlayer, TriggerSubject};

pub(crate) fn received_damage_life_gain() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_triggers::damage_trigger_ast(
            TriggerSubject::DamageRecipientAttachedObject,
            None,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLifeEqualToCapturedDamage {
                    player: TriggerPlayer::AbilityController,
                },
            },
        ),
        "trigger.attached_creature_is_dealt_damage_gain_life",
        "trigger.attached_damage_received_life_gain",
    )
}

pub(crate) fn received_damage_to_controller(
    host_deals: bool,
) -> (AbilityAst, &'static str, &'static str) {
    // The enchanted creature or the Aura itself is the damage source.
    let (effect, syntax) = if host_deals {
        (
            TriggerEffect::DealDamageEqualToCapturedDamageToSubjectController,
            "trigger.attached_creature_is_dealt_damage_deals_to_controller",
        )
    } else {
        (
            TriggerEffect::DealDamageEqualToReceivedDamageToAttachedController,
            "trigger.attached_creature_is_dealt_damage_aura_backfire",
        )
    };
    (
        crate::compiler_triggers::damage_trigger_ast(
            TriggerSubject::DamageRecipientAttachedObject,
            None,
            EffectSpec::TriggerPlayerChange { effect },
        ),
        syntax,
        "trigger.attached_damage_subject_controller_damage",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn soul_link_oracle_compiles_as_two_damage_triggers() {
        let source = serde_json::json!({
            "oracle_id": "bb81aa50-49db-4743-85fc-6b4d9ed29bc6",
            "name": "Soul Link",
            "layout": "normal",
            "mana_cost": "{1}{W}{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhenever enchanted creature deals damage, you gain that much life.\nWhenever enchanted creature is dealt damage, you gain that much life.",
        })
        .to_string();
        let rules = crate::default_ruleset().expect("default ruleset");
        let card = crate::compile_json_line(&source, &rules).expect("Soul Link Oracle");
        assert_eq!(
            card.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            card.coverage
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card))
            .expect("linked Soul Link ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Soul Link catalog");
        crate::catalog_ability_shapes(&catalog).expect("Soul Link ability shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered Soul Link"),
            "Enchant creature\nWhenever enchanted creature deals damage, you gain that much life.\nWhenever enchanted creature is dealt damage, you gain that much life."
        );
    }

    pub(crate) fn spiteful_shadows_oracle_compiles_and_renders_received_damage() {
        let source = serde_json::json!({
            "oracle_id": "bc1c2203-4cc6-4131-9d3c-6f3da88b97ce",
            "name": "Spiteful Shadows",
            "layout": "normal",
            "mana_cost": "{1}{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhenever enchanted creature is dealt damage, it deals that much damage to its controller.",
        })
        .to_string();
        let rules = crate::default_ruleset().expect("default ruleset");
        let card = crate::compile_json_line(&source, &rules).expect("Spiteful Shadows Oracle");
        assert_eq!(
            card.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            card.coverage
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card))
            .expect("linked Spiteful Shadows ruleset");
        let mut catalog =
            crate::build_catalog(vec![card], &linked).expect("Spiteful Shadows catalog");
        crate::catalog_ability_shapes(&catalog).expect("Spiteful Shadows ability shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered
                .plain_text(&catalog)
                .expect("rendered Spiteful Shadows"),
            "Enchant creature\nWhenever enchanted creature is dealt damage, it deals that much damage to its controller."
        );
        let resolution = catalog
            .abilities
            .iter()
            .find(|ability| ability.trigger.is_some())
            .and_then(|ability| ability.programs.resolution)
            .unwrap();
        catalog.programs[usize::try_from(resolution.index()).unwrap()]
            .captures
            .clear();
        let rejected = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            !rejected.is_complete(),
            "damage without its observed source must not render"
        );
    }

    pub(crate) fn received_damage_life_gain_uses_attached_damage_capture() {
        let (ast, syntax, _) = received_damage_life_gain();
        assert_eq!(
            syntax,
            "trigger.attached_creature_is_dealt_damage_gain_life"
        );
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("expected triggered ability");
        };
        assert_eq!(trigger.event, crate::TriggerEventKind::Damage);
        assert_eq!(
            trigger.subject,
            TriggerSubject::DamageRecipientAttachedObject
        );
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLifeEqualToCapturedDamage {
                    player: TriggerPlayer::AbilityController,
                }
            }]
        ));
    }

    pub(crate) fn received_damage_controller_damage_is_typed() {
        let (ast, _, _) = received_damage_to_controller(true);
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("expected triggered ability");
        };
        assert_eq!(
            trigger.subject,
            TriggerSubject::DamageRecipientAttachedObject
        );
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageEqualToCapturedDamageToSubjectController
            }]
        ));
    }

    pub(crate) fn binding_agony_uses_received_damage_and_the_subjects_controller() {
        let (ast, syntax, mechanic) = received_damage_to_controller(false);
        assert_eq!(
            syntax,
            "trigger.attached_creature_is_dealt_damage_aura_backfire"
        );
        assert_eq!(
            mechanic,
            "trigger.attached_damage_subject_controller_damage"
        );
        let spec = crate::AbilitySpec::from_ast(&ast);
        let trigger = spec.trigger.expect("trigger specification");
        assert_eq!(trigger.event, crate::TriggerEventKind::Damage);
        assert_eq!(
            trigger.subject,
            TriggerSubject::DamageRecipientAttachedObject
        );
        assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
        assert_eq!(trigger.object_filter, None);
        assert!(matches!(
            spec.effects.as_slice(),
            [EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageEqualToReceivedDamageToAttachedController,
            }]
        ));

        let source = r#"{"oracle_id":"dcd41ed1-4a12-416b-8ba0-51a9c0927ddb","name":"Binding Agony","layout":"normal","mana_cost":"{1}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature is dealt damage, this Aura deals that much damage to that creature's controller.","colors":["B"],"keywords":["Enchant"]}"#;
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let compiled = crate::compile_json_line(source, &ruleset)
            .expect("Binding Agony compiles from Oracle text");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("link Binding Agony ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered text"),
            "Enchant creature\nWhenever enchanted creature is dealt damage, this Aura deals that much damage to that creature's controller."
        );
    }
}
