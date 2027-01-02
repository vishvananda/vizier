//! "Attacks and isn't blocked" (rule 509.3g). The attackers and the defenders
//! have the descriptions of a declared attack. The observer tests them on the
//! attackers that the declaration of blockers leaves unblocked.

use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::trigger::NodeTrigger;
use super::{event_attack, event_defender, group_trigger};
use crate::{TargetSpecPredicate, TriggerEventKind};

/// "This creature attacks a player and isn't blocked" for each attacker, and
/// "one or more creatures attack you and aren't blocked" for each group of
/// one defender.
pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    attackers: &ir::ObjectFilter,
    defenders: &ir::AttackDefenders,
    count: Option<&(ir::Comparison, ir::Expr)>,
) -> Lowered<NodeTrigger> {
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("unblocked attacker observer outside the battlefield"),
        ));
    }
    let mut trigger = if count.is_some() {
        let Some(minimum) = event_attack::minimum_attackers(count)
            .and_then(|minimum| u16::try_from(minimum).ok())
            .filter(|minimum| *minimum > 0)
        else {
            return Err(lowering.refuse(
                "EventSpec",
                event,
                NodeCapability::Engine("this count of unblocked attackers"),
            ));
        };
        event_attack::defender_groups(lowering, attackers, None, defenders, minimum, false)?
    } else {
        event_defender::per_attacker(lowering, attackers, defenders)?
    };
    // The blocks are not in the state when the observer tests the filter.
    if matches!(&trigger.spec.object_filter,
        Some(TargetSpecPredicate::ObjectMatching { predicate, .. })
            if group_trigger::reads_block_state(predicate))
    {
        return Err(lowering.refuse(
            "ObjectFilter",
            attackers,
            NodeCapability::Engine("block state during the declaration"),
        ));
    }
    trigger.spec.event = TriggerEventKind::AttackerUnblocked;
    Ok(trigger)
}
