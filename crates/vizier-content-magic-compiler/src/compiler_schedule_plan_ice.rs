use vizier_rules::{
    ActionKind, Capability, Operation, Register, ScheduleBoundaryKind, ScheduleStep, ValueType,
};

use super::{DelayedTiming, ScheduledAction, ScheduledLink, ScheduledPlan};
use crate::{
    AbilityKind, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, ZoneMoveDestination,
};

pub(super) fn targeted_snow_landwalk_return(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    if spec.kind != AbilityKind::Activated
        || spec.activation.is_none()
        || spec.trigger.is_some()
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || spec.targets.len() != 1
    {
        return None;
    }
    let [
        EffectSpec::ScalarValueChoice(choice),
        EffectSpec::GiveAbility {
            recipient: EffectRecipient::Target,
            granted,
            ..
        },
        EffectSpec::ScheduleEffect {
            unless_paid: None,
            boundary,
            effect: crate::ScheduledPayload::Resolve(effect),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if *choice != crate::compiler_value_choice::target_land_type()
        || !crate::compiler_value_choice::is_snow_landwalk_grant(granted)
        || *boundary != ScheduleBoundaryKind::any(ScheduleStep::End)
        || !matches!(
            effect.as_ref(),
            EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(crate::TargetMoveSpec {
                destination: ZoneMoveDestination::OwnerHand,
                granted: None,
                optional: false,
                exile_on_departure: false,
            }))
        )
    {
        return None;
    }

    let ability = Register::new(2, ValueType::Ability);
    let boundary_register = Register::new(6, ValueType::ScheduleBoundary);
    let mut primary =
        crate::compiler_value_choice::lower_target_snow_land_type_ability_with_captures(
            super::DELAYED_TARGET_CAPTURE,
            0,
        );
    let Some(Operation::Return) = primary.operations.pop() else {
        return None;
    };
    primary
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::ScheduleProgram));
    primary.operations.extend([
        Operation::ConstScheduleBoundary {
            out: boundary_register,
            value: *boundary,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: vec![ability, boundary_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(ScheduledPlan {
        primary,
        linked: ScheduledLink {
            timing: DelayedTiming::Boundary(*boundary),
            // A later zone change creates a different object from the chosen permanent.
            action: ScheduledAction::MoveLockedObject(ZoneMoveDestination::OwnerHand),
            followup: None,
        },
        continuous_programs: vec![
            crate::compiler_static::ice::captured_snow_land_type_landwalk_program_with_captures(
                super::DELAYED_TARGET_CAPTURE,
                0,
            ),
        ],
    })
}
