//! A restriction that a resolving spell or ability puts on one object for a
//! duration (rule 611.2a).
//!
//! The contribution program holds the same operations as the static ability
//! that states the rule, beside one capture that names the object. The engine
//! reads the restriction where it reads the object's static restrictions.

use vizier_rules::{ObjectPredicate, Program, ProgramKind, ProhibitedAct};

use crate::{RuleOperand, StaticOperation, StaticRestriction, decode_static_restriction};

/// The capture tag and the restriction of a timed object rule. Only the
/// restrictions that the engine reads through an object's restriction list
/// are timed object rules. Each other program is not one.
#[must_use]
pub fn decode_timed_object_rule(program: &Program) -> Option<(u16, StaticRestriction)> {
    let [capture] = program.captures.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !crate::static_program::valid_object_capture(*capture)
    {
        return None;
    }
    let mut stated = program.clone();
    stated.captures.clear();
    let restriction = decode_static_restriction(&stated).ok()?;
    matches!(
        restriction,
        StaticRestriction::AdditionalBlockCapacity { .. }
            | StaticRestriction::CanBlockAnyNumber
            | StaticRestriction::AssignCombatDamageUsingToughness
            | StaticRestriction::MayAssignCombatDamageAsUnblocked
            | StaticRestriction::CantBeBlockedByMoreThanOne
            | StaticRestriction::CantBeBlockedByGreaterPower
            | StaticRestriction::CantActivateAbilities
            | StaticRestriction::CantPhaseIn
            | StaticRestriction::CantPhaseOut
            | StaticRestriction::Prohibition {
                act: ProhibitedAct::Change(_)
                    | ProhibitedAct::ReceiveCounters(_)
                    | ProhibitedAct::KeepsCounters(_),
                predicate: None,
                ..
            }
    )
    .then_some((capture.tag, restriction))
}

/// "All creatures that match block the captured creature if able" for a
/// duration. The engine keeps the predicate, so a creature that matches as
/// blocks are declared is required (rules 509.1c and 611.2c).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimedBlockRequirement {
    pub target_capture: u16,
    /// Each matching creature is its own requirement. Else one matching
    /// blocker meets it.
    pub each: bool,
    pub blockers: ObjectPredicate,
    pub operands: Vec<RuleOperand>,
}

/// The requirement that a contribution with one captured object states. Each
/// other program is not one.
#[must_use]
pub fn decode_timed_block_requirement(program: &Program) -> Option<TimedBlockRequirement> {
    let [capture] = program.captures.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !crate::static_program::valid_object_capture(*capture)
    {
        return None;
    }
    let mut stated = program.clone();
    stated.captures.clear();
    let Some(StaticOperation::RequiredBlockers {
        each,
        blockers,
        operands,
    }) = crate::static_block_rule::decode(&stated)
    else {
        return None;
    };
    Some(TimedBlockRequirement {
        target_capture: capture.tag,
        each,
        blockers,
        operands,
    })
}
