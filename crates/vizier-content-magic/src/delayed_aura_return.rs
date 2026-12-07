//! Return a creature now and its source Aura attached at the next end step.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, Operation, Program, ProgramKind, QueryKind,
    Register, ValueType,
};

const HOST_CAPTURE: u16 = 0;

#[must_use]
pub fn primary_program() -> Program {
    let mut program = crate::attached_creature_return::program(
        crate::attached_creature_return::Destination::OwnerBattlefield,
        false,
    );
    let host = program.parameters[0];
    let current = Register::new(7, ValueType::Object);
    let battlefield = Register::new(8, ValueType::Region);
    let returned = Register::new(9, ValueType::Bool);
    program.captures = captures();
    // If the return fails, retain the graveyard incarnation. The payload can
    // never mistake a later unrelated return for this instruction's result.
    program.operations.insert(
        0,
        Operation::Capture {
            capture_tag: HOST_CAPTURE,
            value: host,
        },
    );
    let Operation::If {
        then_operations, ..
    } = &mut program.operations[4]
    else {
        unreachable!("canonical graveyard return");
    };
    then_operations.extend([
        Operation::Query {
            out: current,
            kind: QueryKind::CurrentObject,
            inputs: vec![host],
        },
        Operation::ResolveRegion {
            out: battlefield,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::Query {
            out: returned,
            kind: QueryKind::ObjectInRegion,
            inputs: vec![current, battlefield],
        },
        Operation::If {
            condition: returned,
            then_operations: vec![Operation::Capture {
                capture_tag: HOST_CAPTURE,
                value: current,
            }],
            else_operations: Vec::new(),
        },
    ]);
    program.operations.pop();
    let ability = Register::new(10, ValueType::Ability);
    let boundary = Register::new(11, ValueType::ScheduleBoundary);
    program.parameters.push(ability);
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::ScheduleProgram));
    program.operations.extend([
        Operation::ConstScheduleBoundary {
            out: boundary,
            value: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: vec![ability, boundary],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    program
}

fn captures() -> Vec<CaptureSpec> {
    vec![CaptureSpec {
        tag: HOST_CAPTURE,
        kind: CaptureKind::LastKnownReference,
        value_type: ValueType::Object,
    }]
}

#[must_use]
pub fn delayed_return_program() -> Program {
    let host = Register::new(0, ValueType::Object);
    let action = ActionKind::AuraReturn;
    let policy = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![host],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(action),
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: policy,
                value: vizier_rules::AttachedAuraReturnKind::SourceAuraToBattlefieldAttached.tag(),
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![host, policy],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn is_primary(program: &Program) -> bool {
    static PRIMARY: std::sync::OnceLock<Program> = std::sync::OnceLock::new();
    program == PRIMARY.get_or_init(primary_program)
}

/// The delayed text and retained reference are admitted only with their exact
/// producer and next-end-step payload, including timing and ownership axes.
#[must_use]
pub fn valid_pair(catalog: &crate::DefinitionCatalog, primary: &crate::AbilityDefinition) -> bool {
    use crate::{
        AbilityKind, AbilityLinkRole, AbilityZone, TriggerControllerScope, TriggerEventKind,
        TriggerStep, TriggerSubject,
    };
    let Some(link) = primary
        .link
        .filter(|link| link.role == AbilityLinkRole::LinkedReference)
    else {
        return false;
    };
    let Some(payload) = catalog
        .linked_ability_pair(primary.id)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    let Some(trigger) = payload.trigger.as_ref() else {
        return false;
    };
    primary.kind == AbilityKind::Triggered
        && primary
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(is_primary)
        && payload.owner == primary.owner
        && payload
            .link
            .is_some_and(|other| other.group == link.group && other.role == AbilityLinkRole::Pair)
        && payload.kind == AbilityKind::Triggered
        && payload.active_zones.zones == [AbilityZone::Battlefield]
        && payload.activation.is_none()
        && payload.mode_choice.is_none()
        && payload.targets.is_empty()
        && payload.programs.condition.is_none()
        && payload.resolution_payment.is_none()
        && payload.resolution_sacrifice.is_none()
        && payload.resolution_object_choice.is_none()
        && payload.resolution_number_choice.is_none()
        && payload.resolution_subgame.is_none()
        && payload
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| *program == delayed_return_program())
        && trigger.event == TriggerEventKind::StepOrPhase
        && trigger.step == Some(TriggerStep::End)
        && trigger.subject == TriggerSubject::Any
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.object_filter.is_none()
        && !trigger.exclude_source
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.observation_condition.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty()
}
