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
