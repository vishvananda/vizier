//! "Creatures with power less than this creature's power can't block
//! creatures you control." A ban between two described sets states the same
//! rule from either side (rule 509.1b). The rule of a contribution names one
//! side by a selector, which reads no number of the source. When the blockers
//! are such a set, the ban is stated from the side of the attackers.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use crate::oracle_node::context::{Lowered, Lowering};

/// The same ban as a rule of the attackers, or `None` when the written form
/// has an affected set that a selector describes.
pub(super) fn rewrite(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
    describes: impl Fn(&mut Lowering, &ir::EffectSubjects, &[ir::Change]) -> Lowered<()>,
) -> Option<(ir::EffectSubjects, Vec<ir::Change>)> {
    let [ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Block(attackers)))] = changes
    else {
        return None;
    };
    if matches!(attackers, ir::ObjectFilter::Any) {
        return None;
    }
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: kind @ (ir::ObjectKind::Permanent | ir::ObjectKind::Any),
        filter: blockers,
    }) = affected
    else {
        return None;
    };
    // The selector slot for a lower power states only a ban on a block of
    // the source.
    let other_attackers = super::filter::creature_power_below_source(blockers)
        && !matches!(
            attackers,
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
        );
    if !other_attackers
        && lowering
            .trial(|lowering| describes(lowering, affected, changes))
            .is_some()
    {
        return None;
    }
    let mirrored = ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: kind.clone(),
        filter: attackers.clone(),
    });
    let ban = ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(
        blockers.clone(),
    )));
    Some((mirrored, vec![ban]))
}
