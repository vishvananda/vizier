//! Rules 608.2c and 614.12. A program that selects cards in a graveyard, hand,
//! library or exile and moves them as one group runs through the cursor when
//! the order of its effects or an entry matters:
//! - cards that enter the battlefield can ask a question as they enter;
//! - the whole-program planner shuffles a spell's library before its ordinary
//!   moves and after an ability's draws;
//! - a later instruction reads the zones that the move changed.
//!
//! Work: a constant number of passes over the operations of one program.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{Capability, Operation, Program, ProposalKind, RegionKind, SelectorKind};

use crate::game::program_action::any;

pub(super) fn requires_staging(program: &Program) -> bool {
    // A program with a decision keeps its own owner.
    if program
        .required_capabilities
        .contains(&Capability::PlayerDecision)
    {
        return false;
    }
    let operations = program.operations.as_slice();
    let hidden = selects_cards(operations, &[RegionKind::Hand, RegionKind::Library])
        || any(operations, &|operation| {
            matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::ObjectsInHandsOfPlayers,
                    ..
                }
            )
        });
    // Exile is public, as a graveyard is.
    let graveyards = selects_cards(operations, &[RegionKind::Graveyard, RegionKind::Exile])
        || any(operations, &|operation| {
            matches!(
                operation,
                Operation::Select {
                    selector: SelectorKind::ObjectsInGraveyardsOfPlayers,
                    ..
                }
            )
        });
    if !hidden && !graveyards {
        return false;
    }
    let mut moved = false;
    for operation in operations {
        let alone = std::slice::from_ref(operation);
        if moved && reads_or_draws(alone, hidden) {
            return true;
        }
        let group = matches!(
            operation,
            Operation::ForEach { .. } | Operation::Simultaneous { .. }
        ) && any(alone, &|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        });
        if group {
            if moves_into(
                operations,
                alone,
                &[RegionKind::Battlefield, RegionKind::Library],
            ) {
                return true;
            }
            moved = true;
        }
    }
    false
}

/// Whether the program selects the objects of one of these regions.
fn selects_cards(operations: &[Operation], kinds: &[RegionKind]) -> bool {
    any(operations, &|operation| {
        matches!(operation, Operation::Select {
            selector: SelectorKind::ObjectsInRegion,
            inputs,
            ..
        } if inputs.first().is_some_and(|region| {
            any(operations, &|operation| {
                matches!(operation, Operation::ResolveRegion { out, kind, .. }
                    if out == region && kinds.contains(kind))
            })
        }))
    })
}

/// Whether a move in `moves` has a destination of one of these kinds.
fn moves_into(program: &[Operation], moves: &[Operation], kinds: &[RegionKind]) -> bool {
    any(moves, &|operation| {
        matches!(operation, Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        } if inputs.get(1).is_some_and(|region| {
            any(program, &|operation| {
                matches!(operation, Operation::ResolveRegion { out, kind, .. }
                    if out == region && kinds.contains(kind))
            })
        }))
    })
}

fn reads_or_draws(operations: &[Operation], hidden: bool) -> bool {
    any(operations, &|operation| {
        matches!(
            operation,
            Operation::SelectMatching { .. }
                | Operation::CountMoves { .. }
                | Operation::AggregateObjects { .. }
                | Operation::Select {
                    selector: SelectorKind::ObjectsInRegion
                        | SelectorKind::ObjectsInGraveyardsOfPlayers
                        | SelectorKind::ObjectsInHandsOfPlayers,
                    ..
                }
        ) || (hidden
            && matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            ))
    })
}
