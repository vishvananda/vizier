//! Melee's resolution-time combat count and ordinary captured stat modifier.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

/// The source is bound by incarnation and the controller is the triggering player.
/// The count is evaluated once at resolution and captured for the effect's lifetime.
#[must_use]
pub fn resolution(kind: ProgramKind, duration: DurationKind) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let lifetime = Register::new(4, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source, ability, controller],
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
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
        ],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::PlayerOpponentsAttackedThisCombat,
                inputs: vec![controller],
            },
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Capture {
                capture_tag: 1,
                value: count,
            },
            Operation::Capture {
                capture_tag: 2,
                value: count,
            },
            Operation::ConstDuration {
                out: lifetime,
                value: duration,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, lifetime],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// Refuse keyword rendering unless both the attack trigger and its complete pump agree.
#[must_use]
pub fn is_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let trigger = TriggerDefinition {
        event: TriggerEventKind::AttackersDeclared,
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
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    let expected = resolution(ProgramKind::TriggerResolution, DurationKind::UntilEndOfTurn);
    let [continuous] = ability.programs.continuous.as_slice() else {
        return false;
    };
    let Some(continuous) = catalog.program(*continuous) else {
        return false;
    };
    crate::ability_contract::unstaged_metadata(ability)
        && ability.kind == AbilityKind::Triggered
        && ability.trigger.as_deref() == Some(&trigger)
        && ability.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
        && ability.targets.is_empty()
        && ability.static_contributions.is_empty()
        && ability.programs
            == (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(&expected)
        && ability.captures == expected.captures
        && continuous.captures == expected.captures
        && continuous.parameters.is_empty()
        && matches!(
            crate::decode_static_operation(continuous),
            Ok(crate::StaticOperation::ModifyCapturedPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            })
        )
}
