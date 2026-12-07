use crate::{
    AbilityAst, AbilityZone, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec,
    TriggerSubject,
};

/// Construct the same typed prowess trigger for Oracle and local keyword sources.
#[must_use]
pub fn prowess_keyword() -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: TriggerEventKind::SpellCast,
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
            object_filter: Some(TargetSpecPredicate::SpellNoncreature),
            controller_scope: TriggerControllerScope::SourceController,
            exclude_source: false,
            subject: TriggerSubject::Any,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::Pump {
            power: NumberExpr::Constant(1),
            toughness: NumberExpr::Constant(1),
            recipient: EffectRecipient::Source,
        }],
        duration: Some(EffectDuration::UntilEndOfTurn),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        CoverageStatus, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
        default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn prowess_compiles_from_plain_reminder_and_compound_oracle_text() {
        crate::rules_text_prowess_tests::duplicate_prowess_roundtrips_and_respects_reminder_policy(
        );
        crate::rules_text_prowess_tests::separate_prowess_clauses_preserve_ability_positions();
        crate::rules_text_prowess_tests::duplicate_prowess_refuses_changed_trigger_pump_and_duration();
        let ruleset = default_ruleset().expect("ruleset");
        for (oracle_text, keywords) in [
            ("Prowess", r#"["Prowess"]"#),
            ("Prowess", "[]"),
            (
                "Prowess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)",
                r#"["Prowess"]"#,
            ),
            ("Flying, prowess", r#"["Flying","Prowess"]"#),
        ] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000a108","name":"Generic Prowess Subject","layout":"normal","type_line":"Creature — Monk","oracle_text":"{oracle_text}","power":"1","toughness":"3","keywords":{keywords}}}"#,
            );
            let compiled = compile_json_line(&source, &ruleset).expect("prowess compiles");
            assert_eq!(compiled.coverage.status, CoverageStatus::Parsed);
            assert_eq!(compiled.abilities.len(), 1);
            let ruleset =
                ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("card ruleset");
            let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(
                report.plain_text(&catalog).expect("rules text"),
                if oracle_text.starts_with("Flying") {
                    "Flying, prowess"
                } else {
                    "Prowess"
                }
            );
        }
    }

    pub(crate) fn prowess_metadata_does_not_turn_near_miss_into_keyword() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a109","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Monk","oracle_text":"Prowessful","power":"1","toughness":"3","keywords":["Prowess"]}"#;
        assert!(compile_json_line(source, &ruleset).is_err());
    }
}
