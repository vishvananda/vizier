fn targeted_unblocked_counter_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Activated
        || spec.activation.is_none()
        || spec.trigger.is_some()
        || spec.targets.len() != 1
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
    {
        return None;
    }
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.minimum != 1
        || target.maximum != 1
        || target.predicate
            != crate::TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                crate::PermanentType::Creature,
            ])
    {
        return None;
    }
    crate::compiler_combat_partition::delayed_source_counter(&spec.effects)?;
    Some(ScheduledPlan::new(
        crate::compiler_combat_partition::targeted_unblocked_program(),
        DelayedTiming::AttackerUnblocked,
        ScheduledAction::Effects(spec.effects.clone()),
    ))
}

fn target_delayed_effect_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Spell
        || spec.activation.is_some()
        || spec.trigger.is_some()
        || spec.targets.len() != 1
    {
        return None;
    }
    let [
        immediate,
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let duration = spec.duration.as_ref()?;
    let (immediate, continuous_programs) = match immediate {
        EffectSpec::CreateRuleEffect {
            rule,
            recipient: EffectRecipient::Target,
            duration: rule_duration,
        } if rule_duration == duration => (Immediate::Rule(*rule), Vec::new()),
        EffectSpec::CantBeRegeneratedUntilEndOfTurn
            if *duration == EffectDuration::UntilEndOfTurn =>
        {
            let mut immediate_spec = spec.clone();
            immediate_spec.effects = vec![immediate.clone()];
            (
                Immediate::Continuous {
                    capture_target_power: false,
                    controller_capture: None,
                },
                crate::compiler_continuous_effect::contributions(&immediate_spec),
            )
        }
        _ => return None,
    };
    super::capture_free_payload(std::slice::from_ref(effect.as_ref()))?;
    Some(ScheduledPlan {
        primary: resolution::lower(
            Recipient::Target,
            immediate,
            Registration::Boundary {
                boundary: *boundary,
                activation_threshold: None,
            },
            duration_kind(duration.clone()),
        )?,
        linked: ScheduledLink {
            timing: DelayedTiming::Boundary(*boundary),
            action: ScheduledAction::Effect(effect.as_ref().clone()),
            followup: None,
        },
        continuous_programs,
    })
}
