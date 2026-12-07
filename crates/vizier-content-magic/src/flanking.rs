//! CR 702.25: each creature without flanking blocking the source gets -1/-1.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    SourceTapCondition, StaticOperation, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerSubject, ZoneChangeReasonFilter, decode_static_operation,
};

pub const REMINDER: &str = "Whenever a creature without flanking blocks this creature, the blocking creature gets -1/-1 until end of turn.";

/// A temporary stat change to the object captured by a combat-pair trigger.
/// This is an untargeted effect: shroud and protection do not stop it.
#[must_use]
pub fn combat_subject_pump_program(power: i64, toughness: i64) -> Program {
    let subject = Register::new(5, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let target = Register::new(0, ValueType::Target);
    let power_register = Register::new(2, ValueType::Int);
    let toughness_register = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, ability],
        captures: pump_captures(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: subject,
            },
            Operation::ConstInt {
                out: power_register,
                value: power,
            },
            Operation::ConstInt {
                out: toughness_register,
                value: toughness,
            },
            Operation::Capture {
                capture_tag: 0,
                value: target,
            },
            Operation::Capture {
                capture_tag: 1,
                value: power_register,
            },
            Operation::Capture {
                capture_tag: 2,
                value: toughness_register,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn pump_captures() -> Vec<vizier_rules::CaptureSpec> {
    use vizier_rules::{CaptureKind, CaptureSpec};
    vec![
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
        CaptureSpec {
            tag: 2,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ]
}

/// Validate the entire typed keyword graph, independent of its presentation ID.
#[must_use]
pub fn is_flanking(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(creature) = catalog.registries.card_types.id_for("Creature") else {
        return false;
    };
    let Some(keyword) = catalog.registries.keywords.id_for("Flanking") else {
        return false;
    };
    let trigger = TriggerDefinition {
        event: TriggerEventKind::CreatureBlocks,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetPredicate::PermanentWithoutKeyword {
            required_types: vec![creature],
            keyword,
        }),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::CombatAttacker,
        captures: Vec::new(),
        observation_condition: None,
    };
    let (Some(resolution), [continuous]) = (
        ability.programs.resolution,
        ability.programs.continuous.as_slice(),
    ) else {
        return false;
    };
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.trigger.as_deref() != Some(&trigger)
        || !ability.targets.is_empty()
        || ability.traits != BTreeSet::from([AbilityTrait::TriggeredAbility])
        || !ability.static_contributions.is_empty()
        || ability.captures != pump_captures()
        || ability.programs
            != (AbilityPrograms {
                resolution: Some(resolution),
                continuous: vec![*continuous],
                ..AbilityPrograms::default()
            })
        || catalog.program(resolution) != Some(&combat_subject_pump_program(-1, -1))
    {
        return false;
    }
    let Some(program) = catalog.program(*continuous) else {
        return false;
    };
    program.version == IR_VERSION
        && program.continuation_version == CONTINUATION_VERSION
        && program.kind == ProgramKind::ContinuousContribution
        && program.parameters.is_empty()
        && program.captures == pump_captures()
        && program.required_capabilities.is_empty()
        && decode_static_operation(program).ok()
            == Some(StaticOperation::ModifyCapturedPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            })
}
