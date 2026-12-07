use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    RegionKind, Register, ScheduleBoundaryKind, ScheduleStep, ValueType,
};

use super::{DelayedTiming, ScheduledAction, ScheduledPlan};
use crate::{
    AbilityKind, AbilitySpec, AbilityZone, ActivationTiming, EffectRecipient, EffectSpec,
    GrantedKeyword, ZoneMoveDestination, ZoneMovePlacement,
};

pub(super) fn analyze(spec: &AbilitySpec) -> Option<ScheduledPlan> {
    let exile = ZoneMoveDestination::SharedRegion {
        region: RegionKind::Exile,
        placement: ZoneMovePlacement::Top,
    };
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::End);
    if spec.kind != AbilityKind::Activated
        || spec.active_zones != [AbilityZone::Graveyard]
        || !spec.targets.is_empty()
        || spec.activation.as_ref()?.timing != ActivationTiming::Sorcery
        || spec.effects
            != [
                EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                    object: vizier_content_text::effect::SourceMovementObject::Source,
                    optional: false,
                    followup: None,
                    destination: ZoneMoveDestination::SourceControllerBattlefield,
                })),
                EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Haste,
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::ScheduleEffect {
                    boundary,
                    unless_paid: None,
                    effect: crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Source,
                        action: crate::ScheduledObjectAction::Move(exile),
                    },
                },
            ]
    {
        return None;
    }

    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let battlefield = Register::new(3, ValueType::Region);
    let primary = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::Unearth),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ApplyAction {
                kind: ActionKind::Unearth,
                inputs: vec![source, battlefield, controller, ability],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    Some(ScheduledPlan::new(
        primary,
        DelayedTiming::Boundary(boundary),
        ScheduledAction::MoveSource(exile),
    ))
}
