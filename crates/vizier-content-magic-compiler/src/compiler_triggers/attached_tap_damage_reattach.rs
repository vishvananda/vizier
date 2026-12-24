//! Attached-land tap triggers that destroy, damage, and reattach their Aura.

#[cfg(test)]
use crate::{
    AbilityAst, PermanentType, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerSpec,
};
use crate::{
    EffectRecipient, EffectSpec, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSubject,
};

#[cfg(test)]
pub(crate) fn destroy_damage_reattach(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::PermanentTapped,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Land,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::TriggerEventObject,
                    regeneration_allowed: true,
                },
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::SubjectController,
                        amount,
                    },
                },
                EffectSpec::AttachSourceToTarget { optional: false },
            ],
        ),
        "trigger.attached_land_tap_destroy_damage_reattach",
        "trigger.attached_land_tap_damage_reattach",
    )
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != crate::AbilityKind::Triggered
        || trigger.event != TriggerEventKind::PermanentTapped
        || trigger.subject != TriggerSubject::AttachedObject
    {
        return None;
    }
    if matches!(
        spec.effects.as_slice(),
        [EffectSpec::DestroyObject {
            recipient: EffectRecipient::TriggerEventObject,
            regeneration_allowed: true,
        }, EffectSpec::MayAttachObject {
            player: TriggerPlayer::SubjectController,
            source: EffectRecipient::Source,
            selector,
        }] if *selector == crate::compiler_ordered_zones::reattachment_land_selector()
    ) {
        return Some(
            vizier_content_magic::attached_destroy_damage_program::destroy_then_optional_reattach(),
        );
    }
    let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::TriggerEventObject,
            regeneration_allowed: true,
            ..
        },
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    amount,
                    player: TriggerPlayer::SubjectController,
                },
        },
        EffectSpec::AttachSourceToTarget { optional: false },
    ] = spec.effects.as_slice()
    else {
        return None;
    };

    Some(vizier_content_magic::attached_destroy_damage_program::build(*amount, true))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_land_tap_destroys_damages_and_requires_a_new_land_choice() {
        let parsed = destroy_damage_reattach(1);
        let spec = crate::AbilitySpec::from_ast(&parsed.0);
        assert!(spec.resolution_object_choice.is_none());
        let program = lower(&spec).expect("ordered destruction, damage, and attachment");
        assert_eq!(program.parameters.len(), 2);
        assert!(
            vizier_content_magic::attached_destroy_damage_program::decode(&program, true).is_some()
        );
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| match operation {
            vizier_rules::Operation::ForEach { operations, .. } =>
                operations.iter().any(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::AttachSourceToTarget,
                        ..
                    }
                ),),
            _ => false,
        }));
    }

    pub(crate) fn steam_vines_oracle_text_compiles_without_identity_dispatch() {
        let source = serde_json::json!({
            "oracle_id": "1e687c04-b573-425d-b2d1-0e0cbe02bb52",
            "name": "Steam Vines",
            "layout": "normal",
            "mana_cost": "{1}{R}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant land\nWhen enchanted land becomes tapped, destroy it and this Aura deals 1 damage to that land's controller. That player attaches this Aura to a land of their choice.",
            "set": "ODY",
            "collector_number": "223",
            "keywords": ["Enchant"]
        });
        let ruleset = crate::default_ruleset().expect("reviewed ruleset");
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
            .expect("canonical Steam Vines Oracle text compiles");
        assert_eq!(
            compiled.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:#?}",
            compiled.coverage
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked Steam Vines ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("Steam Vines catalog");
        crate::catalog_ability_shapes(&catalog).expect("valid typed ability shapes");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:#?}", report.errors);
    }
}
