//! Match a checked win-count consumer of the most recent called series.

use oracle_ir_grammar::model::ir;

use super::super::{Lowered, is_source_entry, permanents::counter, unannounced};
use crate::{BinaryBranchKind, EffectSpec};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement) || !is_source_entry(event) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::FlipCoinSeries {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    protocol: ir::CoinProtocol::Called,
                    repetition: ir::CoinRepetition::Until(ir::CoinStop::Lose),
                },
            result,
        },
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind,
            amount:
                ir::Expr::CountCoinOutcomes {
                    source,
                    outcome: ir::CoinOutcome::Won,
                },
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    if !(matches!(source, ir::CoinCountSource::Latest)
        || matches!(source, ir::CoinCountSource::Receipt(bound) if bound.0 == result.0))
    {
        return None;
    }
    let counter = counter(kind)?;
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::BinaryBranch {
                kind: BinaryBranchKind::CalledUntilLossCounters { counter },
                success: Vec::new(),
                failure: Vec::new(),
            }],
        ),
        "trigger.source_enters_called_until_loss_counters",
        "random.called_until_loss_counters",
    ))
}
