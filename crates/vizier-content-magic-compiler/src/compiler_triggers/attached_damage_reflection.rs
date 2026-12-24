//! Damage dealt by an enchanted creature can be reflected to that creature.

#[cfg(test)]
use crate::{AbilityAst, EffectSpec, TriggerEffect, TriggerSubject};

#[cfg(test)]
pub(crate) fn reflect() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_triggers::damage_trigger_ast(
            TriggerSubject::AttachedObject,
            None,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageEqualToCapturedDamageToAttachedObject,
            },
        ),
        "trigger.attached_creature_damage_reflected_to_it",
        "trigger.attached_damage_reflection",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn guilty_conscience_oracle_compiles_and_renders_damage_reflection() {
        let source = serde_json::json!({
            "oracle_id": "a1439ace-5880-4fb8-a321-ec8063e7ed0e",
            "name": "Guilty Conscience",
            "layout": "normal",
            "mana_cost": "{W}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhenever enchanted creature deals damage, this Aura deals that much damage to that creature.",
        })
        .to_string();
        let rules = crate::default_ruleset().expect("default ruleset");
        let card = crate::compile_json_line(&source, &rules).expect("Guilty Conscience Oracle");
        assert_eq!(
            card.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            card.coverage
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card))
            .expect("linked Guilty Conscience ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Guilty Conscience catalog");
        crate::catalog_ability_shapes(&catalog).expect("Guilty Conscience ability shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered
                .plain_text(&catalog)
                .expect("rendered Guilty Conscience"),
            "Enchant creature\nWhenever enchanted creature deals damage, this Aura deals that much damage to that creature."
        );
    }

    pub(crate) fn attached_creature_damage_reflection_is_typed() {
        let (ast, syntax, mechanic) = reflect();
        assert_eq!(syntax, "trigger.attached_creature_damage_reflected_to_it");
        assert_eq!(mechanic, "trigger.attached_damage_reflection");
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("expected triggered ability");
        };
        assert_eq!(trigger.event, crate::TriggerEventKind::Damage);
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamageEqualToCapturedDamageToAttachedObject
            }]
        ));
    }
}
