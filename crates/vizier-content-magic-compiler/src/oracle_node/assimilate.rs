//! "Assimilate [card]": the card enters under your control with a +1/+1
//! counter. It is a Borg artifact creature and loses all other creature
//! types for as long as it is on the battlefield.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir::counter::CounterKind;
use oracle_ir::mtg_types::{CardType, CreatureType};
use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::body;
use super::context::{Lowered, Lowering};

/// The move that the action stands for, so that it is lowered as when a card
/// prints it. The types are entry changes of the arrival, so they apply as
/// the card enters and entry triggers see them (rule 611.2e).
///
/// Work: one move and one continuous effect.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    arrive(lowering, scope, ir::ObjectSet::One(object.clone()))
}

/// "For each opponent, assimilate up to one target card from that player's
/// graveyard": the targets are at most one of each opponent, so the visits
/// are the one move of all of them. `None` for any other loop.
pub(super) fn of_each_opponent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    action:
                        ir::KeywordAction::Assimilate {
                            object: ir::ObjectRef::Query { objects, index: 0 },
                        },
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ir::ObjectSet::Matching {
        objects: targets,
        filter: ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::Bound(owner))),
    } = objects.as_ref()
    else {
        return None;
    };
    let ir::ObjectSet::Targets(slot) = targets.as_ref() else {
        return None;
    };
    (owner.0 == binding.0 && scope.bindings.one_per_opponent_groups.contains(&slot.0))
        .then(|| arrive(lowering, scope, targets.as_ref().clone()))
}

/// "For each of those cards, assimilate it" over at most one card is the move
/// of the set, so it needs no loop. `None` for any other loop.
pub(super) fn each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    action: ir::KeywordAction::Assimilate { object },
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let named = matches!(object, ir::ObjectRef::Bound(bound) if bound.0 == binding);
    (named && super::performed::takes_one(scope, objects))
        .then(|| arrive(lowering, scope, objects.clone()))
}

fn arrive(lowering: &mut Lowering, scope: &mut Scope, objects: ir::ObjectSet) -> Lowered<()> {
    let borg = vec![
        ir::Change::AddCardType(CardType::Artifact),
        ir::Change::AddCardType(CardType::Creature),
        ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(
            vec![CreatureType::Borg],
        ))),
    ];
    let enters = ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::Battlefield {
            controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
            arrival: ir::BattlefieldArrival {
                controller: None,
                tapped: false,
                counters: vec![(CounterKind::PowerToughness(1, 1), ir::Expr::Constant(1))],
                states: vec![ir::BattlefieldState::Changes(borg)],
            },
        },
        qualifiers: Vec::new(),
    };
    let program = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(u32::MAX),
            operation: enters,
        }],
    };
    body::lower_program(lowering, scope, &program)
}
