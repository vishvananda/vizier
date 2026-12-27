//! What the bound parts of one program can hold beside each other.

use oracle_ir_grammar::model::ir;

use super::Frame;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{group, next_spell, payment_input};

/// Refuse a program whose grant, scheduled part or cost object has no slot
/// beside the others.
pub(super) fn check_cost_bindings(
    lowering: &mut Lowering,
    frame: Frame,
    scope: &Scope,
    targets: &[crate::TargetSpec],
    program: &ir::Program,
) -> Lowered<()> {
    if scope.bindings.empty_creature_group.is_some() {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unused empty target group"),
        ));
    }
    if !scope.continuous_grants.is_empty()
        && (scope.land_return.is_some()
            || scope.keyword_actions.contains("Cloak")
            || scope
                .scheduled
                .as_ref()
                .is_some_and(|part| !matches!(part.role, group::PartRole::Scheduled)))
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Slot("distinct grant and scheduled companion"),
        ));
    }
    if !next_spell::granted_trigger_kept(scope) {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Slot("linked spell trigger"),
        ));
    }
    if scope.scheduled.is_some()
        && (scope.land_return.is_some() || scope.keyword_actions.contains("Cloak"))
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Slot("multiple internal abilities"),
        ));
    }
    let casting_mana = frame == Frame::Spell
        && targets.is_empty()
        && matches!(
            scope.payment_input,
            Some(payment_input::PaidObject::Casting | payment_input::PaidObject::CastingSacrifice)
        )
        && scope.mana_productions == 1
        && scope.number_choice.as_ref().is_none_or(|choice| {
            matches!(
                choice.maximum,
                crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
            )
        });
    let activation_mana = matches!(
        frame,
        Frame::Activated {
            payment_input: Some(payment_input::PaidObject::Activation(_)),
            ..
        }
    ) && targets.is_empty()
        && scope.mana_productions == 1
        && scope.number_choice.is_none();
    if scope.paid_object.is_some()
        && scope.mana_productions != 0
        && !casting_mana
        && !activation_mana
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("cost object in mana production"),
        ));
    }
    Ok(())
}
