//! A resolving instant or sorcery that one of its own instructions moves
//! (CR 608.2n). The spell is the object on the stack, never a target or a paid
//! object. The program carries one typed action, and the finisher of the spell
//! applies it in place of the graveyard move.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir::counter::CounterKind as OracleCounter;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, CounterKind, SpellExitZone};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::operation::apply;
use super::vocabulary;

/// Lower the last instruction of a spell that moves that spell. A move before
/// the last instruction, in a mode, in a branch or with a condition is refused.
/// `None` leaves every other reference to the source with the object bindings.
pub(super) fn move_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> Option<Lowered<()>> {
    let ir::ObjectSet::One(ir::ObjectRef::Source) = objects else {
        return None;
    };
    if scope.resolution != Resolution::Spell {
        return None;
    }
    // A move in a branch of the last instruction is the last thing that the
    // spell does, so the engine makes it when the branch runs.
    if !lowering.follows
        && scope.extent == Extent::Branch
        && !scope.final_step
        && !scope.spell_mode
        && scope.loop_player.is_none()
        && qualifiers.is_empty()
    {
        return Some(lowering.field("destination", |lowering| {
            branch_exit(lowering, scope, destination)
        }));
    }
    if scope.spell_mode || !scope.final_step || !qualifiers.is_empty() {
        // The object bindings hold the spell only where it is its own
        // implicit target. Elsewhere the finisher of the spell would have to
        // learn which instruction ran, which no exit action records.
        if scope.whole_spell_form && !scope.bindings.announces() {
            return None;
        }
        return Some(Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("move of a resolving spell before the end of its resolution"),
        )));
    }
    Some(lowering.field("destination", |lowering| exit(lowering, scope, destination)))
}

/// The move of the spell by a branch of its last instruction.
fn branch_exit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    let destination = match destination {
        ir::MovementDestination::OwnersHand(arrival)
        | ir::MovementDestination::Hand { arrival, .. }
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            SpellExitZone::OwnersHand
        }
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => SpellExitZone::Exile,
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Bottom,
            order: _,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            SpellExitZone::LibraryBottom
        }
        ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::OwnersHand(_)
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::OwnersGraveyard(_)
        | ir::MovementDestination::CommandZone(_)
        | ir::MovementDestination::Ante(_)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => {
            return Err(lowering.refuse(
                "MovementDestination",
                destination,
                NodeCapability::Engine("resolving spell destination"),
            ));
        }
    };
    let destination = scope.emitter.constant(destination.tag());
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::MoveResolvingSpell));
    apply(scope, ActionKind::MoveResolvingSpell, vec![destination], 1);
    Ok(())
}

fn exit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    match destination {
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.states.is_empty() => {
            let counters = time_counters(lowering, destination, &arrival.counters)?;
            let count = scope.emitter.constant(counters);
            apply(scope, ActionKind::ExileResolvingSpell, vec![count], 1);
            Ok(())
        }
        // One card has one order.
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Bottom,
            order: _,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            apply(
                scope,
                ActionKind::PutResolvingSpellOnLibraryBottom,
                Vec::new(),
                1,
            );
            Ok(())
        }
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Shuffled,
            order: _,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            apply(
                scope,
                ActionKind::ShuffleResolvingSpellIntoLibrary,
                Vec::new(),
                1,
            );
            Ok(())
        }
        ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::OwnersHand(_)
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::OwnersGraveyard(_)
        | ir::MovementDestination::CommandZone(_)
        | ir::MovementDestination::Ante(_)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => Err(lowering.refuse(
            "MovementDestination",
            destination,
            NodeCapability::Engine("resolving spell destination"),
        )),
    }
}

/// No counter, or a fixed positive number of time counters. A time counter
/// gives the card suspend only if the card prints it (CR 702.62b).
fn time_counters(
    lowering: &mut Lowering,
    destination: &ir::MovementDestination,
    counters: &[(OracleCounter, ir::Expr)],
) -> Lowered<i64> {
    let refuse = |lowering: &mut Lowering| {
        Err(lowering.refuse(
            "MovementDestination",
            destination,
            NodeCapability::Engine("resolving spell exile counters"),
        ))
    };
    match counters {
        [] => Ok(0),
        [(kind, ir::Expr::Constant(count))] => {
            let kind = vocabulary::counter_kind(lowering, kind)?;
            match u32::try_from(*count) {
                Ok(count) if count > 0 && kind == CounterKind::Time => Ok(i64::from(count)),
                Ok(_) | Err(_) => refuse(lowering),
            }
        }
        _ => refuse(lowering),
    }
}
