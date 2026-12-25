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
    let borg = vec![
        ir::Change::AddCardType(CardType::Artifact),
        ir::Change::AddCardType(CardType::Creature),
        ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(
            vec![CreatureType::Borg],
        ))),
    ];
    let enters = ir::Operation::Move {
        objects: ir::ObjectSet::One(object.clone()),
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
