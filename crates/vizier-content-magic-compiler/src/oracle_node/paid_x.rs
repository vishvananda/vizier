//! An X that no text of a triggered ability defines is the X of the keyword
//! cost that made it trigger: the morph or disguise cost that turned the
//! permanent face up (rule 702.37f), or the cycling cost that discarded the
//! card (rule 702.29c). The engine keeps that number with the source.

use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::values::object_property;
use crate::oracle_node::bindings::Scope;
use vizier_rules::Register;

/// The ability at `ordinal` triggers on its own source, and the face prints
/// the matching keyword cost with X.
pub(super) fn binds(ordinal: usize, abilities: &[ir::Ability]) -> bool {
    let Some(event) = abilities.get(ordinal).and_then(event) else {
        return false;
    };
    let turns_up = matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::TurnsFaceUp,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        }
    );
    let cycled = matches!(
        event,
        ir::EventSpec::Discard {
            kind: ir::DiscardKind::Cycling,
            source_only: true,
            ..
        }
    );
    turns_up && abilities.iter().any(turns_up_for_x) || cycled && abilities.iter().any(cycles_for_x)
}

/// The number that an announced X, or the X of an activation that an event
/// names, reads here.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    // The X of a cast trigger is the X of the cast spell (rule 107.3a). A
    // keyword cost that was not paid gives zero (rules 702.37f and 107.3f).
    let of = if scope.variable_x {
        None
    } else if lowering.paid_x {
        Some(ir::ObjectRef::Source)
    } else if scope.subject_role == super::event_subject::Role::OwnCast {
        Some(ir::ObjectRef::EventSubject)
    } else {
        None
    };
    if let Some(object) = of {
        return object_property::lower(lowering, scope, expr, &object, &ir::Property::SpellX);
    }
    scope.announced_x().ok_or_else(|| {
        lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("an X that this program does not hold"),
        )
    })
}

fn unwrapped(ability: &ir::Ability) -> &ir::Ability {
    if let ir::Ability::WithPresentation { ability: inner, .. }
    | ir::Ability::Scoped { ability: inner, .. } = ability
    {
        unwrapped(inner)
    } else {
        ability
    }
}

fn event(ability: &ir::Ability) -> Option<&ir::EventSpec> {
    let ir::Ability::Triggered { event, .. } = unwrapped(ability) else {
        return None;
    };
    Some(event)
}

fn turns_up_for_x(ability: &ir::Ability) -> bool {
    matches!(
        unwrapped(ability),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Morph | ir::Mechanic::Megamorph | ir::Mechanic::Disguise,
            cost: Some(cost),
            ..
        } if has_x(cost)
    )
}

fn cycles_for_x(ability: &ir::Ability) -> bool {
    matches!(
        unwrapped(ability),
        ir::Ability::Activated {
            origin: ir::ActivationOrigin::Cycling { .. },
            cost,
            ..
        } if has_x(cost)
    )
}

fn has_x(cost: &ir::Cost) -> bool {
    cost.parts.iter().any(|part| {
        matches!(part, ir::CostPart::Mana(symbols)
            if symbols.iter().any(|symbol| matches!(symbol, ir::ManaSymbol::X)))
    })
}
