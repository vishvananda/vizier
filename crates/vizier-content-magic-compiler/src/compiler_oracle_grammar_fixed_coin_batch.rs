//! Match a fixed count and consume only that procedure's typed receipt.

use oracle_ir_grammar::model::ir;

use crate::{BinaryBranchKind, EffectRecipient, EffectSpec, TriggerEventKind};

use super::super::{Lowered, single_operation, unannounced};

pub(in crate::compiler::oracle_grammar::lowering) fn fixed_attack_batch(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Object {
                event: ir::ObjectEvent::Attacks,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            }
        )
    {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::FlipCoins {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    count: ir::Expr::Constant(count),
                    protocol: ir::CoinProtocol::Uncalled,
                },
            result,
        },
        heads,
        tails,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let count = u16::try_from(*count).ok()?;
    if !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&count) {
        return None;
    }
    let effect = EffectSpec::BinaryBranch {
        kind: BinaryBranchKind::FixedCoinBatch { count },
        success: vec![face_keyword(heads, result, i64::from(count))?],
        failure: vec![face_keyword(tails, result, 0)?],
    };
    let (ast, syntax, _) = crate::compiler_random::source_combat_trigger(
        TriggerEventKind::AttackersDeclared,
        "trigger.source_attacks_fixed_coin_batch",
        effect,
    );
    Some((ast, syntax, "random.fixed_coin_batch"))
}

fn is_receipt(source: &ir::CoinCountSource, result: &ir::ResultId) -> bool {
    matches!(source, ir::CoinCountSource::Receipt(bound) if bound.0 == result.0)
}

fn face_keyword(
    instruction: &ir::Instruction,
    result: &ir::ResultId,
    count: i64,
) -> Option<EffectSpec> {
    let ir::Instruction::If {
        condition:
            ir::Condition::Compare {
                left:
                    ir::Expr::CountCoinOutcomes {
                        source,
                        outcome: ir::CoinOutcome::Heads,
                    },
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::Equal,
                        value: ir::Expr::Constant(value),
                    },
            },
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    if *value != count || !is_receipt(source, result) || !otherwise.instructions.is_empty() {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
        changes,
    } = single_operation(then)?
    else {
        return None;
    };
    let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() else {
        return None;
    };
    Some(EffectSpec::GrantKeyword {
        recipient: EffectRecipient::Source,
        keyword: super::super::super::keywords::granted_flag(keyword)?,
    })
}
