//! Per-creature attack observations reuse the subject-controller life-change effect.
use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEffect,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject, ZoneChangeReasonFilter,
};

pub(crate) fn attacker_loses_life(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::AttackersDeclared,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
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
                subject: TriggerSubject::AttackerAgainstController,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::LoseLife {
                    player: TriggerPlayer::SubjectController,
                    amount,
                },
            }],
            duration: None,
        },
        "trigger.attacked_controller_life_loss",
        "trigger.attacked_controller_life_loss",
    )
}

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn attacked_controller_compiles_and_roundtrips() {
        let rules = crate::default_ruleset().unwrap();
        for amount in [1, 2, 7] {
            let text = format!(
                "When this enchantment enters, you become the monarch.\nWhenever a creature attacks you or a planeswalker you control, that creature's controller loses {amount} life."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000001b93", "name": "Generic Attack Observer",
                "layout": "normal", "type_line": "Enchantment", "oracle_text": text,
            }).to_string();
            let card = crate::compile_oracle_fixture(&source, &rules).unwrap();
            assert_eq!(card.coverage.status, crate::CoverageStatus::Parsed);
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
        }
    }
}
