use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerSpec, TriggerSubject,
};

pub(crate) fn opponent_draws() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::DrawCard,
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
                controller_scope: TriggerControllerScope::AttachedController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::PlayerMayDraw {
                player: TriggerPlayer::AbilityController,
                count: 1,
            }],
        ),
        "trigger.enchanted_opponent_draws_you_may_draw",
        "draw.enchanted_opponent_may_draw",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectSpec, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
        TriggerSubject,
    };

    pub(crate) fn enchanted_opponent_draw_trigger_is_typed_and_optional_for_its_controller() {
        let (ast, _, _) = super::opponent_draws();
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("expected triggered effects");
        };
        assert_eq!(trigger.event, TriggerEventKind::DrawCard);
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::AttachedController
        );
        assert_eq!(trigger.subject, TriggerSubject::Any);
        assert_eq!(
            effects,
            [EffectSpec::PlayerMayDraw {
                player: TriggerPlayer::AbilityController,
                count: 1,
            }]
        );
    }

    pub(crate) fn psychic_possession_compiles_all_three_oracle_abilities() {
        let source = r#"{"oracle_id":"d2458d63-c627-4e75-8bda-23bca38cae93","name":"Psychic Possession","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant opponent\nSkip your draw step.\nWhenever enchanted opponent draws a card, you may draw a card.","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Psychic Possession");
        assert_eq!(compiled.abilities.len(), 3);
        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::StaticEffects { effects, .. }
                if effects == &[EffectSpec::OmitDrawStep { optional: false, life_gain: None }]
        )));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let input: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            input["oracle_text"].as_str().unwrap()
        );
        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.event == TriggerEventKind::DrawCard
                    && trigger.controller_scope == TriggerControllerScope::AttachedController
                    && effects == &[EffectSpec::PlayerMayDraw {
                        player: TriggerPlayer::AbilityController,
                        count: 1,
                    }]
        )));
    }
}
