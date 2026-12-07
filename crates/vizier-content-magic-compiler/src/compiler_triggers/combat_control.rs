use crate::{
    AbilityAst, EffectDuration, EffectPlayer, EffectRecipient, EffectSpec, ObjectRelationKind,
    ObjectSetFilter, RelatedObjectSetSelector, SourceTapCondition, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerStep, TriggerSubject,
};

pub(crate) fn end_combat_blocker_control() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_duration(
            TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                additional_events: Vec::new(),
                step: Some(TriggerStep::EndOfCombat),
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::AcquireControlOfRelatedObjects {
                controller: EffectPlayer::AbilityController,
                selector: RelatedObjectSetSelector {
                    subject: EffectRecipient::Source,
                    relation: ObjectRelationKind::CombatOpponent,
                    filters: vec![ObjectSetFilter::BlockingThisCombat],
                },
            }],
            Some(EffectDuration::WhileConditions(vec![
                vizier_rules::DurationCondition::ObjectControlledBy {
                    object: vizier_rules::DurationObject::Source,
                    player: vizier_rules::DurationPlayer::EffectController,
                },
            ])),
        ),
        "trigger.end_combat_control_blockers",
        "continuous.gain_control_related_combat_objects_while_source",
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn related_combat_control_requires_the_current_source_controller() {
        let text = "At end of combat, gain control of all creatures blocking this creature for as long as you control this creature.";
        let expected = vec![vizier_rules::DurationCondition::ObjectControlledBy {
            object: vizier_rules::DurationObject::Source,
            player: vizier_rules::DurationPlayer::EffectController,
        }];
        let base = crate::default_ruleset().unwrap();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000ba74",
            "name": "Generic Combat Controller", "layout": "normal",
            "type_line": "Creature", "power": "2", "toughness": "5",
            "oracle_text": text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &base).unwrap();
        assert_eq!(
            compiled.abilities[0].spec.duration,
            Some(crate::EffectDuration::WhileConditions(expected.clone()))
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = loaded.catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete());
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let mut mutant = catalog.clone();
        let program_id = mutant.abilities[0].programs.resolution.unwrap();
        let program = &mut mutant.programs[usize::try_from(program_id.index()).unwrap()];
        let vizier_rules::Operation::ForEach { operations, .. } = &mut program.operations[3] else {
            panic!("related objects loop")
        };
        let vizier_rules::Operation::ConstDuration { value, .. } = &mut operations[4] else {
            panic!("control interval")
        };
        assert_eq!(
            *value,
            vizier_rules::DurationKind::WhileConditions(expected)
        );
        *value = vizier_rules::DurationKind::WhileSource;
        assert!(
            !crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
                .render_card(mutant.cards[0].id)
                .is_complete(),
            "an event deadline does not express a control condition"
        );
    }
}
