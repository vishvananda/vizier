//! "As this enters, ... It enters with a +1/+1 counter on it for each ...":
//! one instruction gives a number without a question, and the change of the
//! entering event reads it (rules 614.1c and 614.12).

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{CounterKind, EntryResult};
use vizier_rules::Program;

use super::super::vocabulary;

/// The instruction that gives the number and the one that reads it.
pub(super) fn program(body: &ir::Program) -> Option<Program> {
    let [
        ir::Instruction::Effect { operation, result },
        ir::Instruction::Effect {
            operation:
                ir::Operation::ModifyEvent {
                    change: ir::EventChange::AddCounters { kind, amount },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if vocabulary::resolved_counter(kind) != Some(CounterKind::PlusOnePlusOne) {
        return None;
    }
    let (each, amount) = if let ir::Expr::Multiply(each, number) = amount
        && let ir::Expr::Constant(each) = each.as_ref()
    {
        (
            u32::try_from(*each).ok().filter(|each| *each > 0)?,
            number.as_ref(),
        )
    } else {
        (1, amount)
    };
    Some(crate::compiler_devour::result_program(
        number(operation, result.0, amount)?,
        each,
    ))
}

/// The number that `operation` gives, when `amount` is that number.
fn number(operation: &ir::Operation, result: u32, amount: &ir::Expr) -> Option<EntryResult> {
    if let ir::Operation::RemoveCounters { removals } = operation
        && let [removal] = removals.as_slice()
        && matches!(amount, ir::Expr::CountersRemoved(of) if of.0 == result)
    {
        return removes_every_counter(removal).then_some(EntryResult::CountersRemovedFromAll);
    }
    if let ir::Operation::Keyword {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action:
            ir::KeywordAction::RollDie {
                sides,
                times: Some(ir::Expr::CastX(ir::ObjectRef::Source)),
            },
    } = operation
        && matches!(amount, ir::Expr::Dice(ir::DiceMeasure::Total))
        && *sides > 0
    {
        return Some(EntryResult::DiceTotal { sides: *sides });
    }
    None
}

/// Every counter of every permanent, with no choice.
fn removes_every_counter(removal: &ir::CounterRemoval) -> bool {
    let ir::CounterRemoval {
        player: _,
        recipients,
        kind,
        amount,
        selection,
    } = removal;
    kind.is_none()
        && selection.is_none()
        && matches!(amount, ir::CounterAmount::All)
        && matches!(
            recipients,
            ir::Recipients::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::Any,
            })
        )
}
