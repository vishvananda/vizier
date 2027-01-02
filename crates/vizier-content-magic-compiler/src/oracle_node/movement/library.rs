//! Owner of the library positions that need more than one edge: a shuffle
//! into the owner's library, a fixed depth from the top and the choice of the
//! top or bottom.
//!
//! The work is one move of one object, plus one shuffle of one library.
//!
//! The engine plans library edits apart from zone moves. Each shape below is
//! therefore admitted only where that planning keeps the instruction order
//! (rule 608.2c).

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, DecisionKind, Operation, Program, ProposalKind, QueryKind, RegionKind,
    Register, SelectorKind, ValueType, choice_prefix,
};

use super::super::bindings::{EventBinding, Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::{TYPE, plain_card_arrival, resolve_region};

/// "This creature's owner shuffles it into their library". The library is
/// shuffled also when the source has left the zone it was in (rule 701.24c),
/// so the source is read without a validation that would end the resolution.
/// Earlier instructions may move announced targets only: after a move of the
/// source, this instruction would have to find it again (rule 400.7j).
pub(in super::super) fn shuffled_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Library {
        position: ir::LibraryPosition::Shuffled,
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } = destination
    else {
        return None;
    };
    if !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        || scope.resolution == Resolution::Spell
        || !scope.emitter.moves_only(&scope.bindings.target_registers())
    {
        return None;
    }
    // A departed source has no binding here; the general path refuses it.
    let source = scope.source_object()?;
    Some((|| {
        plain_card_arrival(lowering, arrival)?;
        let owner = super::super::players::query_player(
            scope,
            QueryKind::ObjectOwner,
            Capability::OwnerQuery,
            source,
        );
        let target = super::super::objects::as_target(scope, source);
        shuffle(scope, target, owner);
        Ok(())
    })())
}

/// A search and the shuffle after it leave as many cards in the library as
/// before, so the depth that the move reads is still the printed one (rule
/// 701.24b). The work is linear in the program.
fn only_searched(scope: &Scope) -> bool {
    scope.emitter.effects().all(|operation| {
        !matches!(operation, Operation::ProposeEvent { .. })
            && !matches!(operation, Operation::ApplyAction { kind, .. }
                if !matches!(kind, ActionKind::SearchRegion
                    | ActionKind::BindLibrarySelection
                    | ActionKind::ShuffleLibrary))
    })
}

/// Lower one object's move to a library position. `None` leaves the plain
/// top and bottom placements, and the refused positions, to the caller.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    destination: &ir::MovementDestination,
    batch: bool,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Library {
        position,
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } = destination
    else {
        return None;
    };
    if batch {
        return None;
    }
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse(TYPE, destination, NodeCapability::Engine(gap)))
    };
    // An announced target, or the card an event put into a graveyard.
    let announced = scope.bindings.is_target(object)
        || matches!(
            scope.graveyard_successor,
            EventBinding::Read { target, .. } if target == object
        );
    match position {
        ir::LibraryPosition::Top
        | ir::LibraryPosition::Bottom
        | ir::LibraryPosition::BottomRandom => None,
        ir::LibraryPosition::Shuffled => Some((|| {
            plain_card_arrival(lowering, arrival)?;
            let owner = owner_of(scope, object);
            // Another reference can name a departed object, which would
            // shuffle the library without the card that is now elsewhere.
            // The card of the event is followed by its zone test.
            let followed = scope.emitter.changes_nothing_yet()
                && super::super::event_successor::shuffle_when_absent(scope, object, owner);
            // An announced permanent or source that no earlier instruction
            // moved is held. The card of the event could have left its zone,
            // so without its zone test it must be moved first.
            let held = scope.bindings.is_target(object) && !scope.emitter.departed(object);
            if !followed && !held && (!announced || !scope.emitter.body_is_empty()) {
                return refuse(lowering, "shuffle of a card that another effect moved");
            }
            shuffle(scope, object, owner);
            Ok(())
        })()),
        ir::LibraryPosition::FromTop(depth) => Some((|| {
            plain_card_arrival(lowering, arrival)?;
            // The depth is measured when the move is planned. An earlier
            // draw or move in the same program could change the library.
            if !scope.emitter.changes_nothing_yet() && !only_searched(scope) {
                return refuse(lowering, "library position after another effect");
            }
            // The engine takes a depth of one or more. "Just beneath the top
            // X cards" is X and one, so a computed depth states that one.
            let constant = if let ir::Expr::Constant(depth) = depth {
                Some(*depth)
            } else {
                None
            };
            let positive = match constant {
                Some(depth) => depth > 0 && u32::try_from(depth).is_ok(),
                None => matches!(depth, ir::Expr::Add(_, one)
                    if matches!(one.as_ref(), ir::Expr::Constant(1..))),
            };
            if !positive {
                return refuse(lowering, "library depth that can be zero");
            }
            let owner = owner_of(scope, object);
            let library = resolve_region(scope, RegionKind::Library, Some(owner));
            let controller = scope.controller();
            let depth = match constant {
                Some(depth) => scope.emitter.constant(depth),
                None => lowering.field("position", |lowering| {
                    super::super::values::nonnegative(lowering, scope, depth)
                })?,
            };
            scope.emitter.require(Capability::ZoneMoveProposal);
            scope.emitter.mark_departure(object);
            super::super::operation::apply(
                scope,
                ActionKind::PlaceTargetInLibraryFromTop,
                vec![object, library, controller, depth],
                1,
            );
            Ok(())
        })()),
        ir::LibraryPosition::TopOrBottom { chooser } => Some((|| {
            plain_card_arrival(lowering, arrival)?;
            // A departed target moves nowhere (rule 400.7). Another
            // reference could name a card that is now elsewhere.
            if !announced {
                return refuse(lowering, "library position choice for a moved card");
            }
            top_or_bottom(lowering, scope, object, destination, chooser)
        })()),
    }
}

/// One announced target or one card chosen during this resolution goes to a
/// library position that needs more than a plain move. The card is where the
/// reference left it, or it has departed and does not move (rule 400.7); its
/// library is shuffled in both cases (rule 701.24c). `None` is another
/// destination.
pub(super) fn lower_held(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Library {
        position,
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } = destination
    else {
        return None;
    };
    match position {
        ir::LibraryPosition::Top
        | ir::LibraryPosition::Bottom
        | ir::LibraryPosition::BottomRandom
        | ir::LibraryPosition::FromTop(..) => None,
        ir::LibraryPosition::Shuffled => Some(plain_card_arrival(lowering, arrival).map(|()| {
            let owner = owner_of(scope, object);
            shuffle(scope, object, owner);
        })),
        ir::LibraryPosition::TopOrBottom { chooser } => Some(
            plain_card_arrival(lowering, arrival)
                .and_then(|()| top_or_bottom(lowering, scope, object, destination, chooser)),
        ),
    }
}

/// "Its owner puts it on their choice of the top or bottom" (rule 401.4).
fn top_or_bottom(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    destination: &ir::MovementDestination,
    chooser: &ir::LibraryChooser,
) -> Lowered<()> {
    let owner_chooses = match chooser {
        ir::LibraryChooser::Owners => true,
        ir::LibraryChooser::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)) => false,
        ir::LibraryChooser::Players(_) => {
            return Err(lowering.refuse(
                TYPE,
                destination,
                NodeCapability::Engine("library position chosen by another player"),
            ));
        }
    };
    let owner = owner_of(scope, object);
    let chooser = if owner_chooses {
        owner
    } else {
        scope.controller()
    };
    choose_edge(scope, object, owner, chooser);
    Ok(())
}

/// The engine gap that keeps a set of cards out of a library. A player
/// orders the cards that reach one library together (rule 401.4), and no
/// decision here follows the move that names them.
pub(super) fn set_gap(position: &ir::LibraryPosition, order: &ir::MovementOrder) -> NodeCapability {
    let random = matches!(order, ir::MovementOrder::Random);
    NodeCapability::Engine(match position {
        ir::LibraryPosition::Top | ir::LibraryPosition::Bottom if !random => {
            "chosen library order for a moved set"
        }
        ir::LibraryPosition::Top
        | ir::LibraryPosition::Bottom
        | ir::LibraryPosition::BottomRandom => "random library order for a moved set",
        ir::LibraryPosition::Shuffled => "shuffle of a moved set",
        // Their owners order cards that reach one position (rule 401.4).
        ir::LibraryPosition::FromTop(..) => "order of several cards at one library depth",
        ir::LibraryPosition::TopOrBottom { .. } => "library position choice for a moved set",
    })
}

fn owner_of(scope: &mut Scope, object: Register) -> Register {
    if let EventBinding::Read { target, owner } = scope.graveyard_successor
        && target == object
    {
        return owner;
    }
    super::super::players::query_player(scope, QueryKind::Owner, Capability::OwnerQuery, object)
}

/// The card goes to the bottom and the library is then shuffled, so no
/// player knows its position (rule 701.24a).
fn shuffle(scope: &mut Scope, target: Register, owner: Register) {
    let library = resolve_region(scope, RegionKind::Library, Some(owner));
    let controller = scope.controller();
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.mark_departure(target);
    super::super::operation::apply(
        scope,
        ActionKind::PlaceTargetAtLibraryBottom,
        vec![target, library, controller],
        1,
    );
    super::super::operation::apply(scope, ActionKind::ShuffleLibrary, vec![owner], 1);
}

/// One yes-or-no answer from `chooser`: yes is the top, no is the bottom.
fn choose_edge(scope: &mut Scope, object: Register, owner: Register, chooser: Register) {
    let library = resolve_region(scope, RegionKind::Library, Some(owner));
    let controller = scope.controller();
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let top = scope.emitter.register(ValueType::Bool);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::BooleanOptions,
        inputs: Vec::new(),
        maximum: 2,
    });
    scope.emitter.push(Operation::Choose {
        out: top,
        player: chooser,
        options,
        kind: DecisionKind::Boolean,
        continuation_slot,
        maximum: 1,
    });
    scope.emitter.mark_departure(object);
    scope.emitter.open_block();
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![object, library, controller],
    });
    let then_operations = scope.emitter.close_block();
    scope.emitter.open_block();
    super::super::operation::apply(
        scope,
        ActionKind::PlaceTargetAtLibraryBottom,
        vec![object, library, controller],
        1,
    );
    let else_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: top,
        then_operations,
        else_operations,
    });
}

/// An instruction that changes nothing.
fn reads_only(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ValidateTarget { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::AsTarget { .. }
    )
}

/// The zone moves and the shuffles of one instruction.
#[derive(Clone, Copy, Default)]
struct Edits {
    moves: bool,
    shuffles: bool,
}

/// The moves and shuffles of an instruction that does nothing else but read.
fn edits(operation: &Operation) -> Option<Edits> {
    let blocks = if let Operation::ForEach { operations, .. }
    | Operation::Simultaneous { operations, .. } = operation
    {
        [operations.as_slice(), &[]]
    } else if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        [then_operations.as_slice(), else_operations.as_slice()]
    } else {
        // A conjure puts new cards into a zone, and it commits as a move
        // does, before the library edits.
        let moves = matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            } | Operation::ApplyAction {
                kind: ActionKind::ConjureCards | ActionKind::ConjureDuplicate,
                ..
            }
        );
        let shuffles = matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                ..
            }
        );
        return (moves || shuffles || choice_prefix::read_only(operation))
            .then_some(Edits { moves, shuffles });
    };
    blocks
        .into_iter()
        .flatten()
        .try_fold(Edits::default(), |all, inner| {
            let inner = edits(inner)?;
            Some(Edits {
                moves: all.moves || inner.moves,
                shuffles: all.shuffles || inner.shuffles,
            })
        })
}

/// Whether the instruction cursor commits each instruction before the next one
/// reads (rule 608.2c), so a shuffle keeps its printed place. A move with a
/// result, a batch of several players among other effects or a filtered walk
/// after a shuffle puts a program on the cursor.
/// Programs with decisions must pass the staged rules instead.
pub(in super::super) fn commits_in_order(program: &Program) -> bool {
    if choice_prefix::walk_after_shuffle(program) {
        return true;
    }
    !program
        .required_capabilities
        .contains(&Capability::PlayerDecision)
        && (choice_prefix::batch_among_effects(program)
            || program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEventWithResult {
                        kind: ProposalKind::ZoneMove,
                        ..
                    }
                )
            }))
        && !program
            .operations
            .iter()
            .any(choice_prefix::bypasses_cursor)
}

/// The engine commits the zone moves of a resolution before its library edits.
/// A program therefore keeps its order when one instruction moves, every
/// shuffle follows it and no later instruction reads what they changed. A
/// change of life and produced mana touch no library. Work is linear in the
/// program.
pub(in super::super) fn moves_then_shuffles(program: &Program) -> bool {
    let mut moved = false;
    let mut shuffled = false;
    for operation in &program.operations {
        if matches!(
            operation,
            Operation::Return
                | Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    ..
                }
                | Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    ..
                }
        ) {
            continue;
        }
        // The engine commits a move with a result before it goes on, so the
        // instructions that follow read the state after that move.
        if !moved
            && !shuffled
            && matches!(
                operation,
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        {
            continue;
        }
        let Some(edit) = edits(operation) else {
            return false;
        };
        // A second move could select from what the first one changed.
        if edit.moves && (moved || edit.shuffles || shuffled) {
            return false;
        }
        // A later read would see the state from before the moves.
        let reads_late = (moved || shuffled)
            && !edit.moves
            && !edit.shuffles
            && !matches!(
                operation,
                Operation::ConstInt { .. }
                    | Operation::ConstBool { .. }
                    | Operation::Select {
                        selector: SelectorKind::PlayersInTurnOrder,
                        ..
                    }
            );
        if reads_late {
            return false;
        }
        moved |= edit.moves;
        shuffled |= edit.shuffles;
    }
    moved && shuffled
}

/// The engine plans a spell's library edits after its bottom placements and
/// before its draws. The instruction cursor runs an ability that draws after
/// its shuffle, so that order also holds there.
pub(in super::super) fn resumable_shuffle(program: &Program) -> bool {
    let operations = program.operations.as_slice();
    shuffles_in_order(operations)
        || followed_card_shuffle(operations)
        || shuffles_last(operations)
        || shuffles_after_a_walk(operations)
}

/// A shuffle of a whole library that no later instruction can precede: only
/// reads, reveals and changes of life come before it, and only a delayed
/// ability follows it (rule 608.2c).
fn shuffles_last(operations: &[Operation]) -> bool {
    fn quiet(operation: &Operation) -> bool {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return then_operations.iter().chain(else_operations).all(quiet);
        }
        choice_prefix::read_only(operation)
            || matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal | ProposalKind::LifeChange,
                    ..
                }
            )
    }
    let Some(at) = operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                ..
            }
        )
    }) else {
        return false;
    };
    operations[..at].iter().all(quiet)
        && operations[at + 1..].iter().all(|operation| {
            choice_prefix::read_only(operation)
                || matches!(
                    operation,
                    Operation::Return
                        | Operation::ConstScheduleBoundary { .. }
                        | Operation::ApplyAction {
                            kind: ActionKind::ScheduleProgram,
                            ..
                        }
                )
        })
}

/// The shuffle ends a body that walked a library. The walk reads the committed
/// order, so the moves before it are committed, and the engine commits the
/// moves of the walked cards before the shuffle. Work is linear in the body.
fn shuffles_after_a_walk(operations: &[Operation]) -> bool {
    let mut walked = false;
    let mut shuffled = false;
    for operation in operations {
        walked |= matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::TopObjectsThroughMatch,
                ..
            }
        );
        if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                ..
            }
        ) {
            shuffled = walked;
        } else if shuffled
            && !choice_prefix::read_only(operation)
            && !matches!(operation, Operation::Return)
        {
            return false;
        }
    }
    shuffled
}

/// The shuffle of a card that may have left its zone (rule 701.24c): one zone
/// test after the reads, whose first branch moves the card and shuffles and
/// whose other branch only shuffles.
fn followed_card_shuffle(operations: &[Operation]) -> bool {
    let Some(at) = operations
        .iter()
        .position(|operation| matches!(operation, Operation::If { .. }))
    else {
        return false;
    };
    let (before, rest) = operations.split_at(at);
    let [
        Operation::If {
            then_operations,
            else_operations,
            ..
        },
        after @ ..,
    ] = rest
    else {
        return false;
    };
    before.iter().all(reads_only)
        && shuffles_in_order(then_operations)
        && matches!(
            else_operations.as_slice(),
            [Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                ..
            }]
        )
        && after
            .iter()
            .all(|operation| matches!(operation, Operation::Return))
}

fn shuffles_in_order(operations: &[Operation]) -> bool {
    let Some(at) = operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::PlaceTargetAtLibraryBottom,
                ..
            }
        )
    }) else {
        return false;
    };
    let (before, rest) = operations.split_at(at);
    let [
        _,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            ..
        },
        after @ ..,
    ] = rest
    else {
        return false;
    };
    before.iter().all(reads_only)
        && after.iter().all(|operation| {
            reads_only(operation)
                || matches!(operation, Operation::Return)
                || matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw
                            | ProposalKind::LifeChange
                            | ProposalKind::CreateToken,
                        ..
                    }
                )
        })
}
