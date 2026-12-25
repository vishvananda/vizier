//! Typed continuous contributions that govern untap steps.

use std::collections::BTreeSet;

use crate::{PermanentType, SourceTapCondition};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, Register,
    RestrictionKind, ValueType,
};

pub(crate) fn static_untap_restriction_program(subject: crate::UntapRestrictionSubject) -> Program {
    match subject {
        crate::UntapRestrictionSubject::SourceIfCounter { counter } => {
            return counter_conditioned_untap_program(counter, RestrictionKind::DoesNotUntapSource);
        }
        crate::UntapRestrictionSubject::AttachedObjectIfSourceCounter { counter } => {
            return counter_conditioned_untap_program(
                counter,
                RestrictionKind::DoesNotUntapAttachedObject,
            );
        }
        _ => {}
    }
    let (kind, values) = match subject {
        crate::UntapRestrictionSubject::Source => (RestrictionKind::DoesNotUntapSource, Vec::new()),
        crate::UntapRestrictionSubject::AttachedObject => {
            (RestrictionKind::DoesNotUntapAttachedObject, Vec::new())
        }
        crate::UntapRestrictionSubject::CreaturePowerAtLeast { minimum_power } => (
            RestrictionKind::DoesNotUntapCreaturePowerAtLeast,
            vec![minimum_power],
        ),
        crate::UntapRestrictionSubject::PermanentTypeAndColor {
            permanent_type,
            color,
        } => (
            RestrictionKind::DoesNotUntapPermanentTypeAndColor,
            vec![
                i64::from(permanent_type.runtime_bit()),
                i64::from(color.runtime_bit()),
            ],
        ),
        crate::UntapRestrictionSubject::PermanentTypeAndBasicLandType {
            permanent_type,
            land_type,
        } => (
            RestrictionKind::DoesNotUntapPermanentTypeAndBasicLandType,
            vec![
                i64::from(permanent_type.runtime_bit()),
                i64::from(land_type.runtime_bit()),
            ],
        ),
        crate::UntapRestrictionSubject::CreatureWithoutKeyword { keyword } => (
            RestrictionKind::DoesNotUntapCreatureWithoutKeyword,
            vec![
                i64::from(PermanentType::Creature.runtime_bit()),
                keyword.runtime_tag(),
            ],
        ),
        crate::UntapRestrictionSubject::PermanentTypeAndKeyword {
            permanent_type,
            keyword,
        } => (
            RestrictionKind::DoesNotUntapPermanentTypeAndKeyword,
            vec![
                i64::from(permanent_type.runtime_bit()),
                keyword.runtime_tag(),
            ],
        ),
        crate::UntapRestrictionSubject::SourceIfCounter { .. }
        | crate::UntapRestrictionSubject::AttachedObjectIfSourceCounter { .. } => {
            unreachable!("counter-conditioned untap restriction lowers its own program")
        }
        crate::UntapRestrictionSubject::PermanentsWithCounter { counter } => (
            RestrictionKind::ReplaceUntapWithCounterRemoval,
            vec![counter.runtime_tag()],
        ),
        crate::UntapRestrictionSubject::SourceIfAttackedDuringControllersLastTurn => (
            RestrictionKind::DoesNotUntapIfAttackedDuringControllersLastTurn,
            vec![1],
        ),
        crate::UntapRestrictionSubject::AttachedObjectIfAttackedDuringControllersLastTurn => (
            RestrictionKind::DoesNotUntapIfAttackedDuringControllersLastTurn,
            vec![2],
        ),
    };
    crate::compiler_effects::constant_restriction_program(values, kind)
}

/// Lowers "doesn't untap during your untap step if it has a COUNTER on it".
///
/// The condition is part of the program rather than a restriction operand, so
/// the prohibition reuses the plain source restriction that the untap step
/// already understands instead of adding a rules-IR meaning per counter.
fn counter_conditioned_untap_program(
    counter: crate::CounterKind,
    restriction: RestrictionKind,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let subject = Register::new(1, ValueType::Target);
    let counter_kind = Register::new(2, ValueType::Int);
    let count = Register::new(3, ValueType::Int);
    let none = Register::new(4, ValueType::Int);
    let present = Register::new(5, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::AsTarget {
                out: subject,
                input: source,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: count,
                kind: vizier_rules::QueryKind::ObjectCounterCount,
                inputs: vec![subject, counter_kind],
            },
            Operation::ConstInt {
                out: none,
                value: 0,
            },
            Operation::CompareInt {
                out: present,
                left: count,
                right: none,
                comparison: vizier_rules::IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: present,
                then_operations: vec![Operation::EmitRestriction {
                    kind: restriction,
                    inputs: Vec::new(),
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn static_optional_source_untap_program() -> Program {
    crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        RestrictionKind::MayChooseNotToUntapSource,
    )
}

pub(crate) fn static_untap_maximum_program(
    permanent_type: PermanentType,
    maximum: u16,
    source_tap_condition: SourceTapCondition,
) -> Program {
    crate::compiler_effects::constant_restriction_program(
        vec![
            i64::from(permanent_type.runtime_bit()),
            i64::from(maximum),
            source_tap_condition_tag(source_tap_condition),
        ],
        RestrictionKind::UntapMaximum,
    )
}

const fn source_tap_condition_tag(condition: SourceTapCondition) -> i64 {
    match condition {
        SourceTapCondition::Any => 1,
        SourceTapCondition::Tapped => 2,
        SourceTapCondition::Untapped => 3,
    }
}

/// The older form states one permanent of one type for each player. Each
/// other limit states its permanents and its players.
pub(crate) fn untap_limit_program(
    permanents: vizier_content_magic::UntapLimited,
    players: vizier_content_magic::StaticPlayerReference,
    maximum: u16,
    source_tap_condition: SourceTapCondition,
) -> Program {
    match permanents.permanent_type {
        Some(permanent_type)
            if !permanents.nonbasic
                && maximum == 1
                && players == vizier_content_magic::StaticPlayerReference::EachPlayer =>
        {
            static_untap_maximum_program(permanent_type, maximum, source_tap_condition)
        }
        permanent_type => crate::compiler_effects::constant_restriction_program(
            vec![
                permanent_type.map_or(0, |kind| i64::from(kind.runtime_bit())),
                i64::from(permanents.nonbasic),
                players.runtime_tag(),
                i64::from(maximum),
                source_tap_condition_tag(source_tap_condition),
            ],
            RestrictionKind::UntapMaximumOf,
        ),
    }
}

pub(crate) fn static_players_skip_untap_steps_program() -> Program {
    crate::compiler_effects::constant_restriction_program(
        Vec::new(),
        RestrictionKind::PlayersSkipUntapSteps,
    )
}
