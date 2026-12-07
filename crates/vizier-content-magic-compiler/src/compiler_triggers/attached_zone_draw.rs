use crate::{
    AbilityAst, AbilityZone, EffectSpec, SourceTapCondition, TargetSpecPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
    ZoneChangeReasonFilter,
};

pub(crate) fn historic_departure_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: None,
                zone_change_reason: ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::Historic),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObjectMatching,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::AbilityController,
                count: 2,
            }],
        ),
        "trigger.attached_historic_departure_draw",
        "trigger.attached_historic_departure_draw",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, AbilityZone, EffectSpec, TargetSpecPredicate, TriggerControllerScope,
        TriggerEventKind, TriggerPlayer, TriggerSubject, ZoneChangeReasonFilter,
    };

    pub(crate) fn attached_historic_leave_draw_uses_last_known_historic_filter() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "permanent",
            "When enchanted permanent leaves the battlefield, if it was historic, draw two cards.",
        );
        let ast = ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.event == TriggerEventKind::ZoneChange
                    && trigger.from_zone == Some(AbilityZone::Battlefield)
                    && trigger.to_zone.is_none()
                    && trigger.zone_change_reason == ZoneChangeReasonFilter::Any
                    && trigger.object_filter == Some(TargetSpecPredicate::Historic)
                    && trigger.subject == TriggerSubject::AttachedObjectMatching
                    && trigger.controller_scope == TriggerControllerScope::Any
                    && effects == [EffectSpec::TriggerPlayerDraw {
                        player: TriggerPlayer::AbilityController,
                        count: 2,
                    }]
        ));
    }

    pub(crate) fn attached_creature_death_draw_requires_the_graveyard_transition() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When enchanted creature dies, draw a card.",
        );
        assert_eq!(ability.mechanic_id, "trigger.attached_creature_dies_draw");
        let ast = ability.ast;
        assert!(matches!(
            ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.from_zone == Some(AbilityZone::Battlefield)
                    && trigger.to_zone == Some(AbilityZone::Graveyard)
                    && trigger.zone_change_reason == ZoneChangeReasonFilter::Any
                    && trigger.object_filter == Some(TargetSpecPredicate::PermanentTypes(vec![
                        crate::PermanentType::Creature
                    ]))
                    && trigger.subject == TriggerSubject::AttachedObject
                    && effects == [EffectSpec::TriggerPlayerDraw {
                        player: TriggerPlayer::AbilityController,
                        count: 1,
                    }]
        ));
    }
}

#[cfg(test)]
pub(crate) mod roundtrip_tests {
    pub(crate) fn attached_zone_draw_contracts_round_trip_and_render() {
        for text in [
            "Enchant permanent\nEnchanted permanent has hexproof.\nWhen enchanted permanent leaves the battlefield, if it was historic, draw two cards.",
            "Enchant creature\nAll creatures attack enchanted creature's controller each combat if able.\nWhen enchanted creature dies, draw a card.",
        ] {
            let source = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000f905",
                "name":"Generic Departure Aura", "layout":"normal",
                "mana_cost":"{U}", "type_line":"Enchantment — Aura",
                "oracle_text":text, "keywords":["Enchant"]
            })
            .to_string();
            crate::compiler::assert_packet_artifact_round_trip(&source);
            let ruleset = crate::default_ruleset().expect("ruleset");
            let compiled = crate::compile_json_line(&source, &ruleset).expect("Aura");
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
        }
    }
}
