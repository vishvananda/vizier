//! A rule change that a resolving spell or ability creates for a duration
//! (rule 611.2a).
//!
//! The rule is the value that the static ability lowers. The engine puts its
//! restriction on a captured object. A rule that the engine cannot keep for a
//! duration is refused with the missing part.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ProhibitedAct, RestrictionKind};

use super::{Rule, lower};
use crate::oracle_node::context::Lowering;

/// The act of a static prohibition that the engine also keeps on one object
/// for a duration. Each place that asks the static rule asks the timed one.
pub(in crate::oracle_node) fn prohibited_act(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
) -> Option<ProhibitedAct> {
    let lowered = lowering.trial(|lowering| lower(lowering, rule))?;
    let Rule::Prohibit(act) = lowered else {
        return None;
    };
    matches!(
        act,
        ProhibitedAct::Change(_)
            | ProhibitedAct::ReceiveCounters(_)
            | ProhibitedAct::KeepsCounters(_)
    )
    .then_some(act)
}

/// The restriction of a static rule that the engine keeps on one object for
/// a duration, with the constants it reads. `None` for each other rule.
pub(in crate::oracle_node) fn restriction(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
) -> Option<(RestrictionKind, Vec<i64>)> {
    if let ir::RuleChange::Prohibit(action) = rule {
        if matches!(action, ir::ObjectAction::PhaseIn) {
            return Some((RestrictionKind::CantPhaseIn, Vec::new()));
        }
        if matches!(action, ir::ObjectAction::PhaseOut) {
            return Some((RestrictionKind::CantPhaseOut, Vec::new()));
        }
    }
    let lowered = lowering.trial(|lowering| lower(lowering, rule))?;
    if !matches!(
        lowered,
        Rule::AdditionalBlockCapacity(..)
            | Rule::UnlimitedBlockCapacity
            | Rule::CombatDamageUsingToughness
            | Rule::MayAssignAsUnblocked
            | Rule::CantBeBlockedByMoreThanOne
            | Rule::CantActivateAbilities
    ) {
        return None;
    }
    lowered.restrictions().pop()
}
