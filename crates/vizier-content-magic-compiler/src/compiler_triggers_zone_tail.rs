pub(crate) fn another_creature_enters_gain_life(
    scope: TriggerControllerScope,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        zone_change_trigger_ast(
            ZoneChangeTriggerParts {
                from_zone: None,
                to_zone: Some(AbilityZone::Battlefield),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                permanent_types: vec![PermanentType::Creature],
                controller_scope: scope,
                exclude_source: true,
                subject: TriggerSubject::Any,
            },
            None,
            TriggerEffect::GainLife {
                player: TriggerPlayer::AbilityController,
                amount,
            },
        ),
        "trigger.creature_enters_gain_life",
        "trigger.zone_entry_life",
    )
}

pub(super) fn source_dies_gain_life(amount: i64) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            event: crate::TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: Some(crate::AbilityZone::Battlefield),
            to_zone: Some(crate::AbilityZone::Graveyard),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ])),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::GainLife {
                player: TriggerPlayer::AbilityController,
                amount,
            },
        }],
        duration: None,
    }
}

pub(super) fn source_dies_schedule_token(
    effect: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        source_death_trigger_ast(EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            effect: crate::ScheduledPayload::Resolve(Box::new(effect)),
        }),
        "trigger.source_dies_schedule_effect",
        "turn.schedule_typed_effect",
    )
}
