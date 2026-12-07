use crate::{AbilityAst, EffectSpec, TriggerPlayer};

pub(crate) fn attack_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            source_attack_trigger(),
            vec![EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::AbilityController,
                count: 1,
            }],
        ),
        "trigger.source_attacks_draw_card",
        "trigger.source_attack_controller_draw",
    )
}

pub(crate) fn source_attack_trigger() -> crate::TriggerSpec {
    crate::TriggerSpec {
        event: crate::TriggerEventKind::AttackersDeclared,
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: crate::TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, TriggerEventKind, TriggerPlayer, TriggerSubject};

    pub(crate) fn source_attacks_draws_for_the_ability_controller() {
        let (ast, syntax, mechanic) = super::attack_draw();
        assert_eq!(syntax, "trigger.source_attacks_draw_card");
        assert_eq!(mechanic, "trigger.source_attack_controller_draw");
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("triggered ability");
        };
        assert_eq!(trigger.event, TriggerEventKind::AttackersDeclared);
        assert_eq!(trigger.subject, TriggerSubject::Source);
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::AbilityController,
                count: 1,
            }]
        ));
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f904",
            "name":"Generic Attacking Scholar", "layout":"normal",
            "mana_cost":"{U}", "type_line":"Creature — Human",
            "power":"1", "toughness":"1",
            "oracle_text":"Whenever this creature attacks, draw a card.",
            "keywords":[]
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &ruleset).expect("attack draw");
        let linked =
            crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            rendered.is_complete(),
            "{:?} catalog={catalog:?}",
            rendered.errors
        );
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            "Whenever this creature attacks, draw a card."
        );
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let exerted = source.replace(
            "Whenever this creature attacks, draw a card.",
            "You may exert this creature as it attacks. When you do, draw a card.",
        );
        let compiled = crate::compile_json_line(&exerted, &ruleset).expect("exert draw");
        assert!(matches!(&compiled.abilities[0].ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.event == TriggerEventKind::ExertedAsAttacker
                && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::Draw { .. })])));
        crate::compiler::assert_packet_artifact_round_trip(&exerted);
    }
}
