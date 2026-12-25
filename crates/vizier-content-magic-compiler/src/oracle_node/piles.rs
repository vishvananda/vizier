//! Two piles of a set of objects (rule 700.3). One player separates them and
//! one player chooses a pile. The separation is an ordinary choice of any
//! number of the objects, and the choice of a pile is a choice between two
//! numbers. So both waits resume as every other choice of a resolution does.
//!
//! The chosen pile is the selection of the instruction, and the other pile is
//! what it did not select.
//!
//! Work: one pass over the set for each pile.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, DecisionKind, IntegerComparison, MAXIMUM_BOUNDED_ITEMS,
    ObjectPredicate, Operation, PILE_CHOSEN_CAPTURE, PILE_FACES_CAPTURE, PILE_OTHER_CAPTURE,
    Register, SelectorKind, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{card_sets, objects, operation, players};

/// What earlier pile instructions left, for the later ones.
#[derive(Debug, Default)]
pub(super) struct Receipts {
    /// The other pile, by the result that names the chosen one.
    other: BTreeMap<u32, Register>,
    /// Two piles whose choice is the next instruction.
    open: Option<Piles>,
    /// Another player looked at cards that the controller did not see.
    foreign: bool,
}

impl Receipts {
    /// Note a private look by a player who is not the controller.
    pub(super) fn seen_by_another(&mut self) {
        self.foreign = true;
    }

    /// Whether the controller cannot choose among the looked-at cards.
    pub(super) const fn another_looked(&self) -> bool {
        self.foreign
    }

    /// "The other pile" of the choice that the instruction `result` made.
    pub(super) fn other(&self, result: u32) -> Option<Register> {
        self.other.get(&result).copied()
    }
}

#[derive(Debug, Clone, Copy)]
struct Piles {
    first: Register,
    second: Register,
    /// Bit 0 for a first pile that is face down, bit 1 for the second.
    face_down: u8,
    /// Whether the objects are cards of a library.
    library: bool,
}

/// The roles that a pile instruction can name.
enum Seat<'a> {
    Controller,
    Opponent,
    Other(&'a ir::PlayerRef),
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::Operation,
) -> Lowered<()> {
    let resolves = match scope.resolution {
        Resolution::Spell | Resolution::Triggered => true,
        Resolution::Activated => lowering.stack_activation || scope.bindings.announces(),
        Resolution::Other => false,
    };
    if !resolves {
        return Err(refuse(
            lowering,
            printed,
            "no piles outside the resolution of a stack object",
        ));
    }
    if scope.loop_player.is_some() {
        return Err(refuse(lowering, printed, "no pile choice for each player"));
    }
    if let ir::Operation::SeparatePiles {
        separator,
        chooser,
        objects,
        visibility,
    } = printed
    {
        let face_down = visibility.map_or(0, |faces| {
            u8::from(matches!(faces.first, ir::PileVisibility::FaceDown))
                | u8::from(matches!(faces.second, ir::PileVisibility::FaceDown)) << 1
        });
        let piles = separate(
            lowering,
            scope,
            printed,
            &seat(separator),
            objects,
            face_down,
        )?;
        return choose(lowering, scope, printed, &seat(chooser), piles);
    }
    if let ir::Operation::Piles {
        actor,
        objects,
        count,
        names,
        chooser: None,
    } = printed
    {
        if !matches!(count, None | Some(ir::Expr::Constant(2))) {
            return Err(refuse(lowering, printed, "no more than two piles"));
        }
        let face_down = names
            .iter()
            .take(2)
            .enumerate()
            .filter(|(_, name)| name.as_str() == "face down")
            .fold(0_u8, |mask, (place, _)| mask | 1 << place);
        let ir::PlayerSet::One(actor) = actor else {
            return Err(refuse(lowering, printed, "no piles for each player"));
        };
        // "Choose an opponent. They separate": the node names "an opponent"
        // again, and a second choice could name another one.
        if matches!(seat(actor), Seat::Opponent) && chose_a_player(scope) {
            return Err(refuse(
                lowering,
                printed,
                "no record of the chosen opponent",
            ));
        }
        let piles = separate(lowering, scope, printed, &seat(actor), objects, face_down)?;
        scope.piles.open = Some(piles);
        return Ok(());
    }
    if let ir::Operation::ChoosePile {
        actor,
        from: None,
        random: false,
        names: _,
        object: None,
        then,
    } = printed
    {
        let Some(piles) = scope.piles.open.take() else {
            return Err(refuse(lowering, printed, "no piles of this instruction"));
        };
        let destination = match then {
            Some(then) => Some(
                destination(then)
                    .ok_or_else(|| refuse(lowering, printed, "no pile that moves to this place"))?,
            ),
            None => None,
        };
        // "An opponent chooses one of those piles."
        let actor = if opponents(actor) {
            Seat::Opponent
        } else if let ir::PlayerSet::One(actor) = actor {
            seat(actor)
        } else {
            return Err(refuse(lowering, printed, "no pile choice for each player"));
        };
        choose(lowering, scope, printed, &actor, piles)?;
        return match (destination, scope.result) {
            (Some(destination), Some(result)) => take(lowering, scope, result, destination),
            (Some(_), None) => Err(refuse(lowering, printed, "no result of this pile choice")),
            (None, _) => Ok(()),
        };
    }
    Err(refuse(
        lowering,
        printed,
        "no piles that chance or a player names",
    ))
}

fn refuse(
    lowering: &mut Lowering,
    printed: &ir::Operation,
    gap: &'static str,
) -> super::context::Refused {
    lowering.refuse("Operation", printed, NodeCapability::Engine(gap))
}

/// Whether an earlier instruction of this program asked for a player.
fn chose_a_player(scope: &Scope) -> bool {
    scope.emitter.open_operations().any(|operation| {
        matches!(
            operation,
            Operation::Choose {
                kind: DecisionKind::Player,
                ..
            }
        )
    })
}

fn seat(player: &ir::PlayerRef) -> Seat<'_> {
    if matches!(player, ir::PlayerRef::AbilityController) {
        Seat::Controller
    } else if matches!(player, ir::PlayerRef::OneOf(set) if opponents(set)) {
        Seat::Opponent
    } else {
        Seat::Other(player)
    }
}

fn opponents(set: &ir::PlayerSet) -> bool {
    matches!(
        set,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    )
}

/// The player of one role. "An opponent" is the choice of the controller
/// where the instruction is (rule 608.2d).
fn player(lowering: &mut Lowering, scope: &mut Scope, seat: &Seat<'_>) -> Lowered<Register> {
    Ok(match seat {
        Seat::Controller => scope.controller(),
        Seat::Opponent => {
            let controller = scope.controller();
            ask(
                scope,
                controller,
                (SelectorKind::OpponentChoiceOptions, vec![]),
                (DecisionKind::Player, ValueType::Player),
            )
        }
        Seat::Other(player) => lowering.field("player", |lowering| {
            players::lower_player(lowering, scope, player)
        })?,
    })
}

fn ask(
    scope: &mut Scope,
    player: Register,
    (selector, inputs): (SelectorKind, Vec<Register>),
    (kind, value): (DecisionKind, ValueType),
) -> Register {
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let answer = scope.emitter.register(value);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::Choose {
        out: answer,
        player,
        options,
        kind,
        continuation_slot,
        maximum: 1,
    });
    answer
}

/// The separator takes any number of the objects as the first pile. The rest
/// is the second pile (rule 700.3a).
fn separate(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::Operation,
    separator: &Seat<'_>,
    printed_objects: &ir::ObjectSet,
    face_down: u8,
) -> Lowered<Piles> {
    if scope.piles.open.is_some() {
        return Err(refuse(
            lowering,
            printed,
            "no second separation before a choice",
        ));
    }
    let separator = player(lowering, scope, separator)?;
    let owner = card_sets::library_owner(scope, printed_objects);
    let candidates = lowering.field("objects", |lowering| {
        if let Some(cards) = card_sets::read(lowering, scope, printed_objects) {
            return cards.map(|cards| objects::Objects::Set(cards, MAXIMUM_BOUNDED_ITEMS));
        }
        // The cards of a graveyard can make piles as well (rule 700.3).
        if let Some((players, filter)) = super::object_domain::graveyard(printed_objects) {
            return objects::graveyard_cards(lowering, scope, players, filter)
                .map(|cards| objects::Objects::Set(cards, MAXIMUM_BOUNDED_ITEMS));
        }
        objects::lower_objects(lowering, scope, printed_objects)
    })?;
    let objects::Objects::Set(candidates, _) = candidates else {
        return Err(refuse(lowering, printed, "no piles of one object"));
    };
    let all = scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS));
    let (candidates, first) = if let Some(owner) = owner {
        let candidates =
            card_sets::in_zone(scope, vizier_rules::RegionKind::Library, owner, candidates);
        let selection = card_sets::Selection {
            chooser: separator,
            owner,
            candidates,
            amount: all,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            required: false,
            ordered: false,
            open: None,
            every: None,
            test: Vec::new(),
        };
        (candidates, card_sets::select(scope, &selection))
    } else {
        let chosen = super::choose::select_counted(scope, separator, candidates, all, false);
        (candidates, chosen)
    };
    let second = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out: second,
        objects: candidates,
        predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::InSet { input: 0 })),
        inputs: vec![first],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    // A face-up pile of cards that only some players saw becomes public, so
    // that the chooser knows its cards (rule 700.3).
    if owner.is_some() {
        if face_down & 1 == 0 {
            card_sets::show(scope, first);
        }
        if face_down & 2 == 0 {
            card_sets::show(scope, second);
        }
    }
    Ok(Piles {
        first,
        second,
        face_down,
        library: owner.is_some(),
    })
}

/// The chooser takes one of the two piles.
fn choose(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::Operation,
    chooser: &Seat<'_>,
    piles: Piles,
) -> Lowered<()> {
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return Err(refuse(lowering, printed, "no result of this pile choice"));
    };
    let chooser = player(lowering, scope, chooser)?;
    let two = scope.emitter.constant(2);
    let faces = scope.emitter.constant(i64::from(piles.face_down));
    let number = ask(
        scope,
        chooser,
        (SelectorKind::BranchOptions, vec![two]),
        (DecisionKind::Branch, ValueType::Int),
    );
    let zero = scope.emitter.constant(0);
    let takes_first = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: takes_first,
        left: number,
        right: zero,
        comparison: IntegerComparison::Equal,
    });
    for (tag, value_type) in [
        (PILE_CHOSEN_CAPTURE, ValueType::ObjectSet),
        (PILE_OTHER_CAPTURE, ValueType::ObjectSet),
        (PILE_FACES_CAPTURE, ValueType::Int),
    ] {
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type,
        });
    }
    let taken = |chosen, other| {
        vec![
            Operation::Capture {
                capture_tag: PILE_CHOSEN_CAPTURE,
                value: chosen,
            },
            Operation::Capture {
                capture_tag: PILE_OTHER_CAPTURE,
                value: other,
            },
            Operation::Capture {
                capture_tag: PILE_FACES_CAPTURE,
                value: faces,
            },
        ]
    };
    scope.emitter.push(Operation::If {
        condition: takes_first,
        then_operations: taken(piles.first, piles.second),
        else_operations: taken(piles.second, piles.first),
    });
    let mut pile = |tag| {
        let out = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::LoadCapture {
            out,
            capture_tag: tag,
        });
        out
    };
    let chosen = pile(PILE_CHOSEN_CAPTURE);
    let other = pile(PILE_OTHER_CAPTURE);
    scope
        .selections
        .insert(result, (chosen, MAXIMUM_BOUNDED_ITEMS));
    scope.piles.other.insert(result, other);
    if piles.library {
        card_sets::chose(scope, result);
    }
    Ok(())
}

fn destination(then: &ir::Destination) -> Option<ir::MovementDestination> {
    let card = || ir::CardArrival {
        counters: Vec::new(),
        states: Vec::new(),
    };
    Some(match then {
        ir::Destination::OwnersHand => ir::MovementDestination::OwnersHand(card()),
        ir::Destination::OwnersGraveyard => ir::MovementDestination::OwnersGraveyard(card()),
        ir::Destination::Exile => ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival: ir::ExileArrival {
                counters: Vec::new(),
                states: Vec::new(),
            },
        },
        ir::Destination::OwnersLibraryTop
        | ir::Destination::OwnersLibraryBottom
        | ir::Destination::Battlefield(_)
        | ir::Destination::OwnersBattlefield
        | ir::Destination::OwnersLibraryShuffled
        | ir::Destination::OwnersLibraryFromTop(_)
        | ir::Destination::OwnersLibraryBottomRandom
        | ir::Destination::OwnersLibraryTopOrBottom
        | ir::Destination::Hand(_)
        | ir::Destination::CommandZone
        | ir::Destination::Ante
        | ir::Destination::OwnersPlanarDeck(_) => return None,
    })
}

/// "Put that pile into your hand" is a move of the chosen pile.
fn take(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: u32,
    destination: ir::MovementDestination,
) -> Lowered<()> {
    let movement = ir::Operation::Move {
        objects: ir::ObjectSet::Selected(ir::ResultId(result)),
        destination,
        qualifiers: Vec::new(),
    };
    operation::lower_operation(lowering, scope, &movement)
}
