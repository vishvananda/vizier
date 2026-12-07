use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, permanents::counter, single_operation};

/// The announced X sets both the maximum target count and the distributed total.
pub(in crate::compiler::oracle_grammar::lowering) fn distributed_chosen_x(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || target.slot.0 != 0
        || !matches!(target.count, ir::Count::UpTo(ir::Expr::AnnouncedX))
        || !matches!(target.distribute, Some(ir::Expr::AnnouncedX))
        || target.chooser.is_some()
        || target.players.is_some()
        || !target.constraints.is_empty()
        || target.kind != ir::TargetKind::Object(ir::ObjectDomain::permanent())
        || !matches!(
            target.filter,
            ir::ObjectFilter::CardType(CardType::Creature)
        )
    {
        return None;
    }
    let ir::Operation::PutCounters { placements } = single_operation(body)? else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: ir::Recipients::Objects(ir::ObjectSet::Targets(ir::TargetSlot(0))),
            kind,
            amount: ir::Expr::DistributedShare(ir::TargetSlot(0)),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    Some(crate::compiler_counter::distributed_chosen_x_counters(
        counter(kind)?,
        crate::PermanentType::Creature,
    ))
}

use super::super::unannounced;
use crate::{AbilityAst, EffectCondition, EffectSpec, TriggerConditionSpec};
use vizier_content_magic::counter_distribution::DistributionAmount;

pub(in crate::compiler::oracle_grammar::lowering) fn distribute_for_deaths(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                point: ir::TurnPoint::EndStepBegins,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            }
        )
        || !matches!(condition, ir::Condition::Compare {
            left,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
        } if creature_deaths(left))
    {
        return None;
    }

    let [
        ir::Instruction::Effect {
            result: bound,
            operation: ir::Operation::BindValue { value },
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::GainLife {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::BoundValue(gain),
                },
            ..
        },
        ir::Instruction::Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (kind, amount) = controlled_distribution(operation)?;
    if !creature_deaths(value)
        || gain.0 != bound.0
        || !matches!(amount, ir::Expr::BoundValue(slot) if slot.0 == bound.0)
    {
        return None;
    }

    let mut ast = crate::ability_spec::step_trigger_ast(
        crate::TriggerStep::End,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
        EffectSpec::DistributeCountersAtResolution {
            counter: kind,
            amount: DistributionAmount::CreatureDeathsWithLifeGain,
        },
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![
        EffectCondition::CreaturesDiedThisTurn,
    ]));
    let mechanic = "trigger.end_step_death_count_counter_distribution";
    Some((ast, mechanic, mechanic))
}

pub(in crate::compiler::oracle_grammar::lowering) fn distribute_departed_counters(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement) || !super::super::zone_triggers::is_source_death(event) {
        return None;
    }
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (kind, amount) = controlled_distribution(single_operation(body)?)?;
    let ir::Expr::CountCounters {
        recipients,
        kind: Some(donor_kind),
        information: ir::Information::CurrentOrLastKnown,
    } = amount
    else {
        return None;
    };
    if !matches!(
        recipients.as_ref(),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) || counter(donor_kind)? != kind
    {
        return None;
    }
    let ast = crate::compiler_triggers::source_death_trigger_ast(
        EffectSpec::DistributeCountersAtResolution {
            counter: kind,
            amount: DistributionAmount::DepartedSourceCounters,
        },
    );
    let mechanic = "trigger.source_death_counter_distribution";
    Some((ast, mechanic, mechanic))
}

fn creature_deaths(value: &ir::Expr) -> bool {
    matches!(
        value,
        ir::Expr::EventHistory {
            event,
            window: ir::HistoryWindow::ThisTurn,
            measure: ir::HistoryMeasure::Occurrences,
        } if matches!(event.as_ref(), ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects: ir::ObjectFilter::CardType(CardType::Creature),
        })
    )
}

fn controlled_distribution(operation: &ir::Operation) -> Option<(crate::CounterKind, &ir::Expr)> {
    let ir::Operation::DistributeCounters {
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        kind,
        amount,
        any_number: true,
        required: None,
    } = operation
    else {
        return None;
    };
    if !super::super::activation::controlled_creatures(filter) {
        return None;
    }
    Some((counter(kind)?, amount))
}
