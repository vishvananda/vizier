use crate::{
    AbilityAst, AbilityZone, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

/// Construct the same typed exalted trigger for Oracle and local keyword sources.
#[must_use]
pub fn exalted_keyword() -> AbilityAst {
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
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::LoneAttacker,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::Pump {
            power: NumberExpr::Constant(1),
            toughness: NumberExpr::Constant(1),
            recipient: EffectRecipient::ResolutionObject { index: 0 },
        }],
        duration: Some(EffectDuration::UntilEndOfTurn),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::*;

    pub(crate) fn assert_exalted_contract() {
        exalted_plain_reminder_compound_and_repeated_instances_compile_and_render();
        exalted_near_miss_does_not_compile_from_metadata();
        exalted_trigger_subject_and_pump_round_trip_in_artifact();
        exalted_decoder_requires_its_complete_typed_trigger_and_pump();
    }

    fn source(text: &str, creature: bool) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000e083",
            "name": "Generic Exalted Permanent", "layout": "normal",
            "type_line": if creature { "Creature" } else { "Enchantment" },
            "oracle_text": text, "keywords": ["Exalted"],
            "power": if creature { Some("2") } else { None },
            "toughness": if creature { Some("3") } else { None }
        })
        .to_string()
    }

    fn exalted_plain_reminder_compound_and_repeated_instances_compile_and_render() {
        let ruleset = default_ruleset().unwrap();
        for (text, count, creature) in [
            ("Exalted", 1, true),
            (
                "Exalted (Whenever a creature you control attacks alone, that creature gets +1/+1 until end of turn.)",
                1,
                true,
            ),
            ("Exalted", 1, false),
            ("Exalted\nExalted", 2, true),
            ("Exalted, exalted", 2, true),
        ] {
            let compiled = compile_json_line(&source(text, creature), &ruleset).unwrap();
            assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
            assert_eq!(compiled.abilities.len(), count);
            for ability in &compiled.abilities {
                let trigger = ability.spec.trigger.as_ref().unwrap();
                assert_eq!(trigger.subject, TriggerSubject::LoneAttacker);
                assert_eq!(
                    trigger.controller_scope,
                    TriggerControllerScope::SourceController
                );
                assert!(trigger.intervening_condition.is_none());
                assert!(ability.spec.targets.is_empty());
            }
            let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            let text = rendered.plain_text(&catalog).unwrap();
            assert_eq!(text.matches("Exalted").count(), count);
            assert!(text.contains("attacks alone"));
        }
    }

    fn exalted_near_miss_does_not_compile_from_metadata() {
        let ruleset = default_ruleset().unwrap();
        for text in [
            "Exaltedness",
            "Exalted 2",
            "Whenever a creature you control attacks, it gets +1/+1 until end of turn.",
        ] {
            assert!(compile_json_line(&source(text, true), &ruleset).is_err());
        }
    }

    fn exalted_trigger_subject_and_pump_round_trip_in_artifact() {
        let source = source("Exalted", true);
        let ruleset = default_ruleset().unwrap();
        let compiled = compile_json_line(&source, &ruleset).unwrap();
        let evidence = draft_evidence(&[compiled]).unwrap();
        let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&bytes).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
        assert_eq!(
            loaded.catalog.abilities[0]
                .trigger
                .as_ref()
                .unwrap()
                .subject,
            TriggerSubject::LoneAttacker
        );
    }

    fn exalted_decoder_requires_its_complete_typed_trigger_and_pump() {
        let ruleset = default_ruleset().unwrap();
        let compiled = compile_json_line(&source("Exalted", true), &ruleset).unwrap();
        let ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let mut catalog = build_catalog(vec![compiled], &ruleset).unwrap();
        let ability = catalog.abilities[0].clone();
        assert!(is_exalted_keyword(&catalog, &ability));
        for subject in [TriggerSubject::Source, TriggerSubject::Any] {
            let mut changed = ability.clone();
            changed.trigger.as_mut().unwrap().subject = subject;
            assert!(!is_exalted_keyword(&catalog, &changed));
        }
        let mut changed = ability.clone();
        changed.trigger.as_mut().unwrap().controller_scope = TriggerControllerScope::Any;
        assert!(!is_exalted_keyword(&catalog, &changed));
        let mut changed = ability.clone();
        changed.programs.continuous.clear();
        assert!(!is_exalted_keyword(&catalog, &changed));
        let index = usize::try_from(ability.programs.resolution.unwrap().index()).unwrap();
        let program = &mut catalog.programs[index];
        if let vizier_rules::Operation::ConstInt { value, .. } = &mut program.operations[2] {
            *value = 2;
        }
        assert!(!is_exalted_keyword(&catalog, &ability));
    }
}
