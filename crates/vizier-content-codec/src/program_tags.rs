//! One-byte tags for the closed enums of the shared program IR.
use crate::CodecError;
use vizier_rules::{
    CaptureKind, DecisionKind, IntegerComparison, IntegerDivisionRounding, IterationAuthority,
    ProgramKind, ProposalKind, RestrictionKind, ScheduleBoundaryKind, SelectorKind, ValueType,
};

pub(crate) fn unknown<E: From<CodecError>>(kind: &'static str, tag: u8) -> E {
    CodecError::unknown_tag(kind, tag).into()
}

#[must_use]
pub const fn schedule_boundary_kind_tag(value: ScheduleBoundaryKind) -> u8 {
    value.tag()
}

/// # Errors
/// [`CodecError::UnknownTag`] for a tag no boundary uses.
pub fn decode_schedule_boundary_kind(tag: u8) -> Result<ScheduleBoundaryKind, CodecError> {
    ScheduleBoundaryKind::from_tag(tag).ok_or_else(|| unknown("schedule_boundary_kind", tag))
}

pub(crate) const fn capture_kind_tag(value: CaptureKind) -> u8 {
    match value {
        CaptureKind::SourceAtCreation => 1,
        CaptureKind::ControllerAtCreation => 2,
        CaptureKind::LockedTarget => 3,
        CaptureKind::LastKnownReference => 4,
        CaptureKind::ChosenValue => 5,
        CaptureKind::LinkedAbility => 6,
    }
}

pub(crate) fn decode_capture_kind(tag: u8) -> Result<CaptureKind, CodecError> {
    Ok(match tag {
        1 => CaptureKind::SourceAtCreation,
        2 => CaptureKind::ControllerAtCreation,
        3 => CaptureKind::LockedTarget,
        4 => CaptureKind::LastKnownReference,
        5 => CaptureKind::ChosenValue,
        6 => CaptureKind::LinkedAbility,
        _ => return Err(unknown("capture_kind", tag)),
    })
}

pub(crate) const fn decision_tag(value: DecisionKind) -> u8 {
    match value {
        DecisionKind::ChooseOne => 1,
        DecisionKind::ChooseMany => 2,
        DecisionKind::Order => 3,
        DecisionKind::Divide => 4,
        DecisionKind::NameValue => 5,
        DecisionKind::NameCard => 6,
        DecisionKind::Color => 7,
        DecisionKind::Boolean => 8,
        DecisionKind::BasicLandType => 9,
        DecisionKind::CreatureType => 10,
        DecisionKind::LandType => 11,
        DecisionKind::CounterKind => 12,
        DecisionKind::Branch => 13,
        DecisionKind::Player => 29,
        DecisionKind::PlayerAtRandom => 37,
        DecisionKind::CardType => 38,
    }
}

pub(crate) fn decode_decision(tag: u8) -> Result<DecisionKind, CodecError> {
    Ok(match tag {
        1 => DecisionKind::ChooseOne,
        2 => DecisionKind::ChooseMany,
        3 => DecisionKind::Order,
        4 => DecisionKind::Divide,
        5 => DecisionKind::NameValue,
        6 => DecisionKind::NameCard,
        7 => DecisionKind::Color,
        8 => DecisionKind::Boolean,
        9 => DecisionKind::BasicLandType,
        10 => DecisionKind::CreatureType,
        11 => DecisionKind::LandType,
        12 => DecisionKind::CounterKind,
        13 => DecisionKind::Branch,
        29 => DecisionKind::Player,
        37 => DecisionKind::PlayerAtRandom,
        38 => DecisionKind::CardType,
        _ => return Err(unknown("decision_kind", tag)),
    })
}

pub(crate) const fn iteration_authority_tag(value: IterationAuthority) -> u8 {
    match value {
        IterationAuthority::FiniteCollection => 1,
        IterationAuthority::MonotonicMeasure => 2,
        IterationAuthority::PlayerShortcut => 3,
        IterationAuthority::GameLoopResolver => 4,
    }
}

pub(crate) fn decode_iteration_authority(tag: u8) -> Result<IterationAuthority, CodecError> {
    Ok(match tag {
        1 => IterationAuthority::FiniteCollection,
        2 => IterationAuthority::MonotonicMeasure,
        3 => IterationAuthority::PlayerShortcut,
        4 => IterationAuthority::GameLoopResolver,
        _ => return Err(unknown("iteration_authority", tag)),
    })
}

pub(crate) const fn selector_tag(value: SelectorKind) -> u8 {
    value.tag()
}

pub(crate) fn decode_selector(tag: u8) -> Result<SelectorKind, CodecError> {
    SelectorKind::from_tag(tag).ok_or_else(|| unknown("selector_kind", tag))
}

#[must_use]
pub const fn program_kind_tag(value: ProgramKind) -> u8 {
    match value {
        ProgramKind::Resolution => 1,
        ProgramKind::ActivatedCost => 2,
        ProgramKind::TriggerCondition => 3,
        ProgramKind::TriggerResolution => 4,
        ProgramKind::Replacement => 5,
        ProgramKind::ContinuousContribution => 6,
        ProgramKind::StateBasedAction => 7,
        ProgramKind::ProjectionContribution => 8,
        ProgramKind::TriggerEventCondition => 9,
    }
}

/// # Errors
/// [`CodecError::UnknownTag`] for a tag no program kind uses.
pub fn decode_program_kind(tag: u8) -> Result<ProgramKind, CodecError> {
    Ok(match tag {
        1 => ProgramKind::Resolution,
        2 => ProgramKind::ActivatedCost,
        3 => ProgramKind::TriggerCondition,
        4 => ProgramKind::TriggerResolution,
        5 => ProgramKind::Replacement,
        6 => ProgramKind::ContinuousContribution,
        7 => ProgramKind::StateBasedAction,
        8 => ProgramKind::ProjectionContribution,
        9 => ProgramKind::TriggerEventCondition,
        _ => return Err(unknown("program_kind", tag)),
    })
}

#[must_use]
pub const fn proposal_kind_tag(value: ProposalKind) -> u8 {
    value.tag()
}

/// # Errors
/// [`CodecError::UnknownTag`] for a tag no proposal kind uses.
pub fn decode_proposal_kind(tag: u8) -> Result<ProposalKind, CodecError> {
    ProposalKind::from_tag(tag).ok_or_else(|| unknown("proposal_kind", tag))
}

#[must_use]
pub const fn value_type_tag(value: ValueType) -> u8 {
    match value {
        ValueType::Bool => 1,
        ValueType::Int => 2,
        ValueType::Player => 3,
        ValueType::Object => 4,
        ValueType::ObjectSet => 5,
        ValueType::Region => 6,
        ValueType::Definition => 7,
        ValueType::Ability => 8,
        ValueType::Target => 9,
        ValueType::TargetSet => 10,
        ValueType::Cost => 11,
        ValueType::Payment => 12,
        ValueType::Characteristics => 13,
        ValueType::Duration => 14,
        ValueType::ScheduleBoundary => 21,
        ValueType::Subtype => 22,
        ValueType::DamageResult => 23,
        ValueType::EntryValueDomain => 24,
        ValueType::VoteDomain => 30,
        ValueType::CapturedRule => 25,
        ValueType::CombatMembership => 26,
        ValueType::CardName => 27,
        ValueType::Color => 28,
        ValueType::BasicLandType => 29,
        ValueType::CounterKind => 31,
        ValueType::EventProposal => 15,
        ValueType::EventSet => 16,
        ValueType::DecisionOptionSet => 17,
        ValueType::Visibility => 18,
        ValueType::Unit => 19,
        ValueType::PlayerSet => 20,
    }
}

/// # Errors
/// [`CodecError::UnknownTag`] for a tag no value type uses.
pub fn decode_value_type(tag: u8) -> Result<ValueType, CodecError> {
    Ok(match tag {
        1 => ValueType::Bool,
        2 => ValueType::Int,
        3 => ValueType::Player,
        4 => ValueType::Object,
        5 => ValueType::ObjectSet,
        6 => ValueType::Region,
        7 => ValueType::Definition,
        8 => ValueType::Ability,
        9 => ValueType::Target,
        10 => ValueType::TargetSet,
        11 => ValueType::Cost,
        12 => ValueType::Payment,
        13 => ValueType::Characteristics,
        14 => ValueType::Duration,
        21 => ValueType::ScheduleBoundary,
        22 => ValueType::Subtype,
        23 => ValueType::DamageResult,
        24 => ValueType::EntryValueDomain,
        30 => ValueType::VoteDomain,
        25 => ValueType::CapturedRule,
        26 => ValueType::CombatMembership,
        27 => ValueType::CardName,
        28 => ValueType::Color,
        29 => ValueType::BasicLandType,
        31 => ValueType::CounterKind,
        15 => ValueType::EventProposal,
        16 => ValueType::EventSet,
        17 => ValueType::DecisionOptionSet,
        18 => ValueType::Visibility,
        19 => ValueType::Unit,
        20 => ValueType::PlayerSet,
        _ => return Err(unknown("value_type", tag)),
    })
}

pub(crate) fn decode_restriction_kind(tag: u8) -> Result<RestrictionKind, CodecError> {
    RestrictionKind::from_tag(tag).ok_or_else(|| unknown("restriction_kind", tag))
}

pub(crate) fn decode_integer_comparison(tag: u8) -> Result<IntegerComparison, CodecError> {
    IntegerComparison::from_tag(tag).ok_or_else(|| unknown("integer_comparison", tag))
}

pub(crate) fn decode_integer_division_rounding(
    tag: u8,
) -> Result<IntegerDivisionRounding, CodecError> {
    IntegerDivisionRounding::from_tag(tag).ok_or_else(|| unknown("integer_division_rounding", tag))
}
