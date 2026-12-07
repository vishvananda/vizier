use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation,
    Program, ProgramKind, Register, ScheduleBoundaryKind, ValueType,
};

use crate::{
    AbilityKind, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, PermanentType,
    TargetSpecPredicate,
};

use super::{
    DelayedTiming, SCHEDULED_OBJECT_CAPTURE, ScheduledAction, ScheduledLink, plan::ScheduledPlan,
};

pub(super) fn scheduled_rule_program(boundary_value: ScheduleBoundaryKind) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let boundary = Register::new(2, ValueType::ScheduleBoundary);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, ability],
        captures: vec![CaptureSpec {
            tag: SCHEDULED_OBJECT_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ProgramForObjectControllerSchedule,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: SCHEDULED_OBJECT_CAPTURE,
                value: subject,
            },
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: boundary_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::ProgramForObjectControllerSchedule,
                inputs: vec![ability, boundary, subject],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn combat_block_rule_action(scheduled: &ScheduledLink) -> bool {
    matches!(
        (&scheduled.timing, &scheduled.action),
        (
            DelayedTiming::CombatBlock,
            ScheduledAction::Effect(EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::CantAttack,
                recipient: EffectRecipient::Target,
                duration: EffectDuration::UntilEndOfTurn,
            })
        )
    )
}

pub(super) fn combat_block_rule_schedule(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Triggered
        || spec.activation.is_some()
        || spec.duration.is_some()
        || !spec.targets.is_empty()
    {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != crate::TriggerEventKind::CombatBlock
        || trigger.subject != crate::TriggerSubject::CombatBlocker
        || trigger.object_filter
            != Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))
    {
        return None;
    }
    let [
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !matches!(
        effect.as_ref(),
        EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::CantAttack,
            recipient: EffectRecipient::Target,
            duration: EffectDuration::UntilEndOfTurn,
        }
    ) {
        return None;
    }
    Some(ScheduledPlan::new(
        scheduled_rule_program(*boundary),
        DelayedTiming::CombatBlock,
        ScheduledAction::Effect(effect.as_ref().clone()),
    ))
}

pub(super) fn linked_object_filter(
    scheduled: &ScheduledLink,
    combat_block_rule: bool,
) -> Option<TargetSpecPredicate> {
    match &scheduled.timing {
        DelayedTiming::SpellCast { object_filter, .. } => Some(object_filter.as_ref().clone()),
        DelayedTiming::CombatBlock if combat_block_rule => {
            Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))
        }
        DelayedTiming::Boundary(_)
        | DelayedTiming::ZoneChange { .. }
        | DelayedTiming::SourceRelease { .. }
        | DelayedTiming::ControllerChange
        | DelayedTiming::Damage
        | DelayedTiming::CombatBlock => None,
        DelayedTiming::AttackerUnblocked | DelayedTiming::TargetAttackerUnblocked => {
            Some(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))
        }
    }
}

pub(super) fn linked_rule_effect_program(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::CreateRuleEffect {
        rule,
        recipient: EffectRecipient::Target,
        duration,
    } = effect
    else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let duration_register = Register::new(1, ValueType::Duration);
    let rule_register = Register::new(2, ValueType::CapturedRule);
    let lowered = crate::compiler_rule_effect::lower(
        *rule,
        target,
        duration_register,
        rule_register,
        crate::compiler_continuous_effect::duration_kind(duration.clone()),
    )?;
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([lowered.capability]),
        operations: lowered
            .operations
            .into_iter()
            .chain([Operation::Return])
            .collect(),
    })
}
