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

/// Whether no instruction after `position` names the exile zone or the spell.
/// An exile of the spell can then happen as its resolution ends. Only a move
/// of the spell asks, so the work is linear in the instructions after it.
pub(super) fn exit_unobserved(instructions: &[ir::Instruction], position: usize) -> bool {
    let moves_source = matches!(
        instructions.get(position),
        Some(ir::Instruction::Effect {
            operation: ir::Operation::Move {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                destination: ir::MovementDestination::Exile { .. },
                ..
            },
            ..
        })
    );
    moves_source
        && instructions.get(position + 1..).is_some_and(|rest| {
            serde_json::to_string(rest).is_ok_and(|rest| {
                !rest.contains("Exile") && !rest.contains(r#""One","args":{"kind":"Source"}"#)
            })
        })
}

/// Lower an instruction of a spell that moves that spell: the last one, or an
/// exile that the later instructions cannot observe (rule 608.2c). Another
/// move before the end, in a mode, in a branch or with a condition is refused.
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
    // spell does, so the engine makes it when the branch runs. A branch can
    // group it with the instructions before it.
    let in_branch =
        scope.extent == Extent::Branch || scope.extent == Extent::Step && scope.emitter.depth() > 0;
    if !lowering.follows
        && in_branch
        && scope.loop_object.is_none()
        && !scope.final_step
        && !scope.spell_mode
        && scope.loop_player.is_none()
        && qualifiers.is_empty()
    {
        return Some(lowering.field("destination", |lowering| {
            branch_exit(lowering, scope, destination)
        }));
    }
    // The finisher reads an exit only among the operations of the program.
    let waits =
        lowering.exit_unobserved && scope.emitter.depth() == 0 && scope.loop_player.is_none();
    if scope.spell_mode || !(scope.final_step || waits) || !qualifiers.is_empty() {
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
    instruct(scope, destination);
    Ok(())
}

/// Move the resolving spell as this step runs. The finisher makes no second
/// move (rule 608.2n).
pub(super) fn instruct(scope: &mut Scope, destination: SpellExitZone) {
    let destination = scope.emitter.constant(destination.tag());
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::MoveResolvingSpell));
    apply(scope, ActionKind::MoveResolvingSpell, vec![destination], 1);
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
            let (counters, kind) = exit_counters(lowering, destination, &arrival.counters)?;
            let count = scope.emitter.constant(counters);
            if let Some(kind) = kind {
                let tag = scope.emitter.constant(kind.runtime_tag());
                scope.emitter.require(Capability::CoreAction(
                    ActionKind::ExileResolvingSpellWithCounters,
                ));
                apply(
                    scope,
                    ActionKind::ExileResolvingSpellWithCounters,
                    vec![count, tag],
                    1,
                );
            } else {
                apply(scope, ActionKind::ExileResolvingSpell, vec![count], 1);
            }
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

/// No counter, or a fixed positive number of counters of one kind, which is
/// `None` for time. A time counter gives the card suspend only if the card
/// prints it (CR 702.62b).
fn exit_counters(
    lowering: &mut Lowering,
    destination: &ir::MovementDestination,
    counters: &[(OracleCounter, ir::Expr)],
) -> Lowered<(i64, Option<CounterKind>)> {
    let refuse = |lowering: &mut Lowering| {
        Err(lowering.refuse(
            "MovementDestination",
            destination,
            NodeCapability::Engine("resolving spell exile counters"),
        ))
    };
    match counters {
        [] => Ok((0, None)),
        [(kind, ir::Expr::Constant(count))] => {
            let kind = vocabulary::counter_kind(lowering, kind)?;
            match u32::try_from(*count) {
                Ok(count) if count > 0 => Ok((
                    i64::from(count),
                    (kind != CounterKind::Time).then_some(kind),
                )),
                Ok(_) | Err(_) => refuse(lowering),
            }
        }
        _ => refuse(lowering),
    }
}
