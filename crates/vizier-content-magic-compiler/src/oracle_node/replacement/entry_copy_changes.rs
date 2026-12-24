//! What an optional entry does besides the copy. Each instruction after the
//! copy is read by itself: tapping, counters under a fact of the copied
//! object, and haste until end of turn.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_content_magic::{EntryCopyChanges, EntryCopyCondition, EntryCopyCounter};

use super::super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::super::vocabulary;

/// Read the instructions after the copy. `copy` names the result of the copy
/// instruction, which the conditions and counters read.
pub(super) fn read(
    lowering: &mut Lowering,
    changes: &mut EntryCopyChanges,
    copy: &ir::ResultId,
    instructions: &[ir::Instruction],
) -> Lowered<()> {
    for instruction in instructions {
        if let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        {
            let Some(when) = copied_fact(condition, copy) else {
                return Err(lowering.refuse(
                    "Condition",
                    condition,
                    NodeCapability::Engine("no entry copy change under this condition"),
                ));
            };
            if !otherwise.instructions.is_empty() {
                return Err(refuse(lowering, instruction));
            }
            for instruction in &then.instructions {
                change(lowering, changes, copy, instruction, when)?;
            }
        } else {
            change(
                lowering,
                changes,
                copy,
                instruction,
                EntryCopyCondition::Always,
            )?;
        }
    }
    Ok(())
}

fn refuse(lowering: &mut Lowering, instruction: &ir::Instruction) -> Refused {
    lowering.refuse(
        "Instruction",
        instruction,
        NodeCapability::Engine("no change of an entry copy but tapping, counters and haste"),
    )
}

/// "If it's a creature" asks about the copy, and "if you control that
/// creature" about the copied object.
fn copied_fact(condition: &ir::Condition, copy: &ir::ResultId) -> Option<EntryCopyCondition> {
    let ir::Condition::Compare { left, test } = condition else {
        return None;
    };
    let ir::NumberTest::Compare {
        comparison: ir::Comparison::GreaterOrEqual,
        value: ir::Expr::Constant(1),
    } = test
    else {
        return None;
    };
    let ir::Expr::CountObjects(objects) = left else {
        return None;
    };
    let ir::ObjectSet::Matching { objects, filter } = objects.as_ref() else {
        return None;
    };
    if !matches!(objects.as_ref(), ir::ObjectSet::Recorded(result) if result.0 == copy.0) {
        return None;
    }
    if let ir::ObjectFilter::CardType(CardType::Creature) = filter {
        Some(EntryCopyCondition::Creature)
    } else if let ir::ObjectFilter::CardType(CardType::Planeswalker) = filter {
        Some(EntryCopyCondition::Planeswalker)
    } else {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        .then_some(EntryCopyCondition::ControlledCopied)
    }
}

fn change(
    lowering: &mut Lowering,
    changes: &mut EntryCopyChanges,
    copy: &ir::ResultId,
    instruction: &ir::Instruction,
    when: EntryCopyCondition,
) -> Lowered<()> {
    let Some(change) = super::modification(instruction) else {
        let capability = if matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::ReflexiveTrigger { .. },
                ..
            }
        ) {
            "no reflexive trigger of an entry copy"
        } else {
            "no change of an entry copy but tapping, counters and haste"
        };
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(capability),
        ));
    };
    if let ir::EventChange::AddCounters { kind, amount } = change {
        let kind = vocabulary::counter_kind(lowering, kind)?;
        let amount = if let ir::Expr::Constant(count) = amount
            && let Ok(count) = u32::try_from(*count)
        {
            Some(count)
        } else if let ir::Expr::CastX(ir::ObjectRef::Source) = amount {
            None
        } else {
            return Err(lowering.refuse(
                "Expr",
                amount,
                NodeCapability::Engine("no counted counters on an entry copy"),
            ));
        };
        changes
            .counters
            .push(EntryCopyCounter { kind, amount, when });
        return Ok(());
    }
    if when != EntryCopyCondition::Always {
        return Err(refuse(lowering, instruction));
    }
    match change {
        ir::EventChange::SetTapped(true) => changes.tapped = true,
        ir::EventChange::Entry(ir::BattlefieldState::CountersOf {
            object: ir::ObjectRef::Recorded { result, by: None },
            one_of_each: false,
        }) if result.0 == copy.0 => changes.copied_counters = true,
        ir::EventChange::Entry(ir::BattlefieldState::ChangesUntil {
            changes: granted,
            duration: ir::Duration::EndOfTurn,
        }) if matches!(
            granted.as_slice(),
            [ir::Change::GrantKeyword(ir::Keyword::Haste)]
        ) =>
        {
            changes.haste_until_end_of_turn = true;
        }
        ir::EventChange::SetTapped(..)
        | ir::EventChange::AddCounters { .. }
        | ir::EventChange::SetController(..)
        | ir::EventChange::PreventDamage(..)
        | ir::EventChange::Cancel
        | ir::EventChange::SetAmount(..)
        | ir::EventChange::RedirectDamage { .. }
        | ir::EventChange::SetDestination(..)
        | ir::EventChange::Entry(..)
        | ir::EventChange::AddMana(..)
        | ir::EventChange::ReplaceMana { .. }
        | ir::EventChange::ReplaceTokens { .. }
        | ir::EventChange::RollExtraDie(..)
        | ir::EventChange::SearchTop(..)
        | ir::EventChange::Repeats(..)
        | ir::EventChange::AddCopy { .. }
        | ir::EventChange::FlipExtraCoin
        | ir::EventChange::DamageAsInfect
        | ir::EventChange::IgnoreCounters(..)
        | ir::EventChange::Then(..)
        | ir::EventChange::ExchangeDieResult { .. }
        | ir::EventChange::LeaveLoyalty(..)
        | ir::EventChange::ReplaceManaChoices(..)
        | ir::EventChange::SetShuffledLibraryDestination(..)
        | ir::EventChange::PhysicalEntry { .. } => return Err(refuse(lowering, instruction)),
    }
    Ok(())
}
