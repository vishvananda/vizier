//! "Whenever equipped creature deals combat damage to a player, you may
//! sacrifice it": a body that sacrifices the dealing creature needs a trigger
//! that keeps it (rules 603.10a and 608.2h). The plain observers of an
//! attached creature keep the damaged player alone.
use super::context::{Lowered, Lowering};
use super::trigger::{self, NodeTrigger, is_attached_host, is_source};
use oracle_ir_grammar::model::ir;

/// Lower the event of a triggered ability. Its watch keeps the dealer of each
/// hit where the body sacrifices that creature.
pub(super) fn lower_event(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    body: &ir::Program,
) -> Lowered<NodeTrigger> {
    let needed = names_attached_dealer(event) && sacrifices_subject(body);
    let outer = std::mem::replace(&mut lowering.keeps_dealer, needed);
    let trigger = lowering.field("event", |lowering| trigger::lower_event(lowering, event));
    lowering.keeps_dealer = outer;
    trigger
}

/// "This creature or equipped creature": an object is never attached to
/// itself (rule 301.5c), so no damage has both dealers, and the two watches
/// of one ability may see the same recipients (rule 603.2c).
pub(super) fn disjoint_dealers(ability: &ir::Ability) -> bool {
    let ir::Ability::Triggered {
        event: ir::EventSpec::AnyOf(events),
        ..
    } = ability
    else {
        return false;
    };
    let [ir::EventSpec::Damage(first), ir::EventSpec::Damage(second)] = events.as_slice() else {
        return false;
    };
    let pair = |attached: &ir::DamageEvent, source: &ir::DamageEvent| {
        is_attached_host(&attached.sources) && is_source(&source.sources)
    };
    pair(first, second) || pair(second, first)
}

fn names_attached_dealer(event: &ir::EventSpec) -> bool {
    if let ir::EventSpec::Damage(damage) = event {
        return is_attached_host(&damage.sources);
    }
    if let ir::EventSpec::AnyOf(events) = event {
        return events.iter().any(names_attached_dealer);
    }
    false
}

fn sacrifices_subject(body: &ir::Program) -> bool {
    body.instructions.iter().any(|instruction| {
        let ir::Instruction::Effect { operation, .. } = instruction else {
            return false;
        };
        let ir::Operation::PayCost { cost, .. } = operation else {
            return false;
        };
        cost.parts.iter().any(|part| {
            matches!(
                part,
                ir::CostPart::Sacrifice {
                    objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                    ..
                }
            )
        })
    })
}
