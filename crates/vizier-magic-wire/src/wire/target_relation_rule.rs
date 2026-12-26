#![forbid(clippy::wildcard_enum_match_arm)]
//! The rule of a target relation, as every target group message writes it.

use super::{WireError, required};
use vizier_magic::{TargetGroupRelation, TargetGroupRule};
use vizier_protocol::vizier::mtg::v2::TargetRelationRule;

/// The rule, its limit and the other group that it names.
pub(super) fn encode(rule: TargetGroupRule) -> (i32, i64, u32) {
    let (rule, limit, other) = match rule {
        TargetGroupRule::Distinct => (TargetRelationRule::Distinct, 0, 0),
        TargetGroupRule::Shared => (TargetRelationRule::Shared, 0, 0),
        TargetGroupRule::OnePerKey => (TargetRelationRule::OnePerKey, 0, 0),
        TargetGroupRule::TotalAtMost(limit) => (TargetRelationRule::TotalAtMost, limit, 0),
        TargetGroupRule::OtherThanGroup(other) => (TargetRelationRule::OtherThanGroup, 0, other),
        TargetGroupRule::ControlledByChosenOf(other) => {
            (TargetRelationRule::ControlledByChosenOf, 0, other)
        }
        TargetGroupRule::AtMostChosenOf(other) => (TargetRelationRule::AtMostChosenOf, 0, other),
    };
    (rule.into(), limit, other)
}

/// Refuse an unknown rule and an operand that its rule does not read.
pub(super) fn decode(rule: i32, limit: i64, other: u32) -> Result<TargetGroupRule, WireError> {
    let unknown = || {
        WireError::new(
            super::WireErrorKind::InvalidDecision,
            "target_group.relation_rule",
        )
    };
    let rule = TargetRelationRule::try_from(rule).map_err(|_| unknown())?;
    let (decoded, reads_limit, reads_other) = match rule {
        TargetRelationRule::Unspecified => return Err(unknown()),
        TargetRelationRule::Distinct => (TargetGroupRule::Distinct, false, false),
        TargetRelationRule::Shared => (TargetGroupRule::Shared, false, false),
        TargetRelationRule::OnePerKey => (TargetGroupRule::OnePerKey, false, false),
        TargetRelationRule::TotalAtMost => (TargetGroupRule::TotalAtMost(limit), true, false),
        TargetRelationRule::OtherThanGroup => (TargetGroupRule::OtherThanGroup(other), false, true),
        TargetRelationRule::ControlledByChosenOf => {
            (TargetGroupRule::ControlledByChosenOf(other), false, true)
        }
        TargetRelationRule::AtMostChosenOf => (TargetGroupRule::AtMostChosenOf(other), false, true),
    };
    if (!reads_limit && limit != 0) || (!reads_other && other != 0) {
        return Err(unknown());
    }
    Ok(decoded)
}

/// A relation in the parts that each message holds: rule, limit, other group
/// and members.
pub(super) fn split<T, M, E>(
    relation: &TargetGroupRelation<T>,
    mut member: impl FnMut(&T, Vec<i64>) -> Result<M, E>,
) -> Result<(i32, i64, u32, Vec<M>), E> {
    let (rule, limit, other) = encode(relation.rule);
    let members = relation
        .members
        .iter()
        .map(|(target, values)| member(target, values.clone()))
        .collect::<Result<_, E>>()?;
    Ok((rule, limit, other, members))
}

/// The relation of the parts of one message. `member` reads one target with
/// its values.
pub(super) fn join<T, M>(
    (rule, limit, other): (i32, i64, u32),
    members: Vec<M>,
    member: impl FnMut(M) -> Result<(T, Vec<i64>), WireError>,
) -> Result<TargetGroupRelation<T>, WireError> {
    super::bounded(members.len(), "target_group.relation_members")?;
    Ok(TargetGroupRelation {
        rule: decode(rule, limit, other)?,
        members: members.into_iter().map(member).collect::<Result<_, _>>()?,
    })
}

/// The target of one member message, which must be present.
pub(super) fn present<T>(target: Option<T>) -> Result<T, WireError> {
    required(target, "target_group.relation_target")
}
