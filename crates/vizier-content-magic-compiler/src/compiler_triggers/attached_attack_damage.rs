//! An enchanted creature can trigger fixed damage to a chosen target when it attacks.

use crate::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, NumberExpr, SourceTapCondition,
    TargetChooser, TargetSpec, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
};

pub(crate) fn attack_damage(
    amount: i64,
    target: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: vec![TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: target,
                distinct: true,
                chooser: TargetChooser::AbilityController,
            }],
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::AttachedObjectDamage {
                    amount: NumberExpr::Constant(amount),
                    recipient: EffectRecipient::Target,
                },
            )],
            duration: None,
        },
        "trigger.attached_creature_attack_deals_damage_to_any_target",
        "trigger.attached_attack_damage_target",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn extra_arms_oracle_compiles_and_renders_the_attack_trigger() {
        let source = serde_json::json!({
            "oracle_id": "1470f614-88eb-4d3c-bc4f-270dfb512b6c",
            "name": "Extra Arms",
            "layout": "normal",
            "mana_cost": "{4}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nWhenever enchanted creature attacks, it deals 2 damage to any target.",
        })
        .to_string();
        let rules = crate::default_ruleset().expect("default ruleset");
        let card = crate::compile_json_line(&source, &rules).expect("Extra Arms Oracle");
        let ability = &card.abilities[1];
        assert_eq!(
            ability.syntax_form,
            "trigger.attached_creature_attack_deals_damage_to_any_target"
        );
        assert_eq!(ability.mechanic_id, "trigger.attached_attack_damage_target");
        let AbilityAst::TriggeredEffects {
            trigger,
            targets,
            effects,
            ..
        } = &ability.ast
        else {
            panic!("expected triggered ability");
        };
        assert_eq!(trigger.event, TriggerEventKind::AttackersDeclared);
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert!(trigger.object_filter.is_none());
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].predicate, TargetSpecPredicate::Any);
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::AttachedObjectDamage {
                    amount: NumberExpr::Constant(2),
                    recipient: EffectRecipient::Target,
                    ..
                }
            )]
        ));
        assert_eq!(
            card.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:?}",
            card.coverage
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card))
            .expect("linked Extra Arms ruleset");
        let mut catalog = crate::build_catalog(vec![card], &linked).expect("Extra Arms catalog");
        crate::catalog_ability_shapes(&catalog).expect("Extra Arms ability shapes");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered Extra Arms"),
            "Enchant creature\nWhenever enchanted creature attacks, it deals 2 damage to any target."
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
}
