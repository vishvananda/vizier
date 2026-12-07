//! CR 702.154: the enlisted creature's power is read by the reflexive trigger,
//! rather than locked when the nonattacking creature is tapped.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerCapture,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, ContributionKind, DurationKind, Operation,
    Program, ProgramKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn enlist_trigger() -> TriggerDefinition {
    TriggerDefinition {
        event: TriggerEventKind::EnlistedAsAttacker,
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
        captures: vec![TriggerCapture::EnlistedCreature],
        observation_condition: None,
    }
}

fn captures() -> Vec<CaptureSpec> {
    vec![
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
    ]
}

#[must_use]
pub fn enlist_resolution() -> Program {
    let source = Register::new(0, ValueType::Object);
    let enlisted = Register::new(1, ValueType::Object);
    let ability = Register::new(2, ValueType::Ability);
    let power = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let duration = Register::new(5, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, enlisted, ability],
        captures: captures(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::Query {
                out: power,
                kind: QueryKind::ObjectPower,
                inputs: vec![enlisted],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Capture {
                capture_tag: 1,
                value: power,
            },
            Operation::Capture {
                capture_tag: 2,
                value: zero,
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

#[must_use]
pub fn enlist_contribution() -> Program {
    let power = Register::new(0, ValueType::Int);
    let toughness = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: captures(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: power,
                capture_tag: 1,
            },
            Operation::LoadCapture {
                out: toughness,
                capture_tag: 2,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![power, toughness],
            },
            Operation::Return,
        ],
    }
}

/// Recognition is structural, including the entire trigger and both programs.
#[must_use]
pub fn is_enlist_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    crate::ability_contract::unstaged_metadata(ability)
        && ability.kind == AbilityKind::Triggered
        && ability.trigger.as_deref() == Some(&enlist_trigger())
        && ability.active_zones.zones == [AbilityZone::Battlefield]
        && ability.targets.is_empty()
        && ability.traits == BTreeSet::from([crate::AbilityTrait::TriggeredAbility])
        && ability.captures == captures()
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
            == Some(&enlist_resolution())
        && matches!(ability.programs.continuous.as_slice(), [id]
            if catalog.program(*id) == Some(&enlist_contribution()))
}
