//! Last-counter triggers that destroy an enchanted permanent and damage its controller.

#[cfg(test)]
use crate::{AbilityAst, SourceTapCondition, TriggerSpec};
use crate::{
    EffectRecipient, EffectSpec, TriggerControllerScope, TriggerEffect, TriggerEventKind,
    TriggerPlayer, TriggerSubject,
};

#[cfg(test)]
pub(crate) fn destroy_attached_and_damage(
    counter: crate::CounterKind,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::LastCounterRemoved(counter),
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
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::AttachedObject,
                    regeneration_allowed: true,
                },
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::SubjectController,
                        amount,
                    },
                },
            ],
        ),
        "trigger.last_source_counter_removed_destroy_attached_damage_controller",
        "trigger.last_source_counter_removed_attached_destroy_damage",
    )
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let trigger = spec.trigger.as_ref()?;
    let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::AttachedObject,
            regeneration_allowed: true,
        },
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::SubjectController,
                    amount,
                },
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Triggered
        || !matches!(trigger.event, TriggerEventKind::LastCounterRemoved(_))
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || !trigger.additional_events.is_empty()
        || *amount <= 0
    {
        return None;
    }

    Some(vizier_content_magic::attached_destroy_damage_program::build(*amount, false))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn last_named_counter_removal_destroys_attached_land_and_damages_its_controller() {
        let parsed = destroy_attached_and_damage(crate::CounterKind::Ore, 2);
        let spec = crate::AbilitySpec::from_ast(&parsed.0);
        let program = lower(&spec).expect("typed attached destruction and damage");
        assert_eq!(
            spec.trigger.as_ref().unwrap().event,
            TriggerEventKind::LastCounterRemoved(crate::CounterKind::Ore)
        );
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|value| value.value_type)
                .collect::<Vec<_>>(),
            [vizier_rules::ValueType::Object,]
        );
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::Controller,
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                ..
            }
        )));
        let charge = destroy_attached_and_damage(crate::CounterKind::Charge, 2);
        assert_eq!(
            crate::AbilitySpec::from_ast(&charge.0)
                .trigger
                .unwrap()
                .event,
            TriggerEventKind::LastCounterRemoved(crate::CounterKind::Charge)
        );
    }

    pub(crate) fn orcish_mine_oracle_text_compiles_without_identity_dispatch() {
        let source = serde_json::json!({
            "oracle_id": "a6bfa03e-6317-4550-960b-fbd2a30e521f",
            "name": "Orcish Mine",
            "layout": "normal",
            "mana_cost": "{1}{R}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant land\nThis Aura enters with three ore counters on it.\nAt the beginning of your upkeep and whenever enchanted land becomes tapped, remove an ore counter from this Aura.\nWhen the last ore counter is removed from this Aura, destroy enchanted land and this Aura deals 2 damage to that land's controller.",
            "set": "HML",
            "collector_number": "78",
            "keywords": ["Enchant"]
        });
        let ruleset = crate::default_ruleset().expect("reviewed ruleset");
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
            .expect("canonical Orcish Mine Oracle text compiles");
        assert_eq!(
            compiled.coverage.status,
            crate::CoverageStatus::Parsed,
            "{:#?}",
            compiled.coverage
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked Orcish Mine ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("Orcish Mine catalog");
        crate::catalog_ability_shapes(&catalog).expect("valid typed ability shapes");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:#?}", report.errors);
    }
}
