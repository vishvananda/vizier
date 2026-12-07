//! Entry triggers whose condition reads the way the source entered or was cast.

use oracle_ir_grammar::model::ir;

use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec, TriggerConditionSpec};

use super::{
    Lowered, control, is_source_entry, observed_pump, single_operation, tokens, unannounced,
    zone_triggers,
};

pub(super) fn lower(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    clause: Option<&str>,
    equipment: bool,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    if matches!(condition, ir::Condition::GiftPromised(true)) {
        return super::gift::entry_rider(event, announcement, body, equipment);
    }
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::State(state),
    } = condition
    else {
        return None;
    };
    match state {
        ir::ObjectState::TributeNotPaid => tribute(event, announcement, body),
        ir::ObjectState::CostPaid(ir::CastCost::WebSlinging) if unannounced(announcement) => {
            web_slinging(body, clause)
        }
        ir::ObjectState::CostPaid(ir::CastCost::Spectacle) if unannounced(announcement) => {
            let ir::Operation::Discard {
                players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(count),
                random: false,
            } = single_operation(body)?
            else {
                return None;
            };
            Some(crate::compiler_entry_discard::opponents_discard(
                i64::from(super::spell_program::bounded_count(*count)?),
                Some(TriggerConditionSpec::SourceSpectaclePaid),
            ))
        }
        _ => None,
    }
}

fn tribute(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let operation = single_operation(body)?;
    let mut ast = if unannounced(announcement) {
        if matches!(operation, ir::Operation::GainLife {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(amount),
        } if *amount > 0)
        {
            zone_triggers::source_entry(event, operation)?.0
        } else {
            temporary_source_keyword(operation)?
        }
    } else if let Some((ast, _, _)) =
        zone_triggers::targeted_entry_destroy(event, announcement, operation)
    {
        ast
    } else {
        let (AbilityAst::SpellEffects(spell), _, _) =
            control::gain_target_control(announcement, body)?
        else {
            return None;
        };
        let mut ast = entry(spell.effects);
        let AbilityAst::TriggeredEffects {
            targets, duration, ..
        } = &mut ast
        else {
            return None;
        };
        *targets = spell.targets;
        *duration = spell.duration;
        ast
    };
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::SourceTributeNotPaid);
    Some((ast, "trigger.tribute_entry", "trigger.tribute_entry"))
}

fn temporary_source_keyword(operation: &ir::Operation) -> Option<AbilityAst> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() else {
        return None;
    };
    let mut ast = entry(vec![EffectSpec::GrantKeyword {
        keyword: super::super::keywords::granted_flag(keyword)?,
        recipient: EffectRecipient::Source,
    }]);
    let AbilityAst::TriggeredEffects { duration, .. } = &mut ast else {
        return None;
    };
    *duration = Some(EffectDuration::UntilEndOfTurn);
    Some(ast)
}

fn web_slinging(body: &ir::Program, clause: Option<&str>) -> Option<Lowered> {
    let [ir::Instruction::Effect { operation, .. }, rest @ ..] = body.instructions.as_slice()
    else {
        return None;
    };
    let mut effects = vec![observed_pump::controller_life(operation)?];
    match rest {
        [] => {}
        [ir::Instruction::Effect { operation, .. }] => {
            effects.push(tokens::creation(operation, clause)?.0);
        }
        _ => return None,
    }
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            Some(TriggerConditionSpec::SourceWasWebSlung),
            None,
            effects,
        ),
        "trigger.alternative_cast_entry_payoff",
        "trigger.alternative_cast_entry_payoff",
    ))
}

fn entry(effects: Vec<EffectSpec>) -> AbilityAst {
    crate::compiler_triggers::source_entry_trigger_ast(None, None, effects)
}
