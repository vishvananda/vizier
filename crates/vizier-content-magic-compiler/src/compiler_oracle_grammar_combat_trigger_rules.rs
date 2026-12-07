//! Continuous rule changes tied to an announced combat event.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectCondition, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    TriggerConditionSpec, compiler_triggers,
};

use super::{
    Lowered, conditions, first_target, single_operation, single_target, spell_program, unannounced,
};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        Change, Duration, EffectEvaluation, EventSpec, ObjectAction, ObjectFilter, ObjectRef,
        ObjectSet,
    };
    if !unannounced(announcement) {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration,
        evaluation,
    } = operation
    else {
        return None;
    };
    match (changes.as_slice(), objects, duration, evaluation) {
        (
            [
                Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
                Change::GrantKeyword(ir::Keyword::Trample),
            ],
            ObjectSet::One(ObjectRef::Source),
            Duration::EndOfTurn,
            EffectEvaluation::Snapshot,
        ) if both_damaged_creature_block_pairs(event) => Some(
            compiler_triggers::combat_relation::damaged_combat_pump(*power, *toughness),
        ),
        (
            [Change::Rule(ir::RuleChange::Prohibit(ObjectAction::Regenerate))],
            ObjectSet::One(ObjectRef::BlockPair(ir::BlockRole::Other)),
            Duration::EndOfTurn,
            EffectEvaluation::LiveObjects,
        ) if both_creature_block_pairs(event) => {
            Some(compiler_triggers::regeneration_prohibition())
        }
        (
            [
                Change::Rule(ir::RuleChange::Prohibit(ObjectAction::Attack(
                    ir::AttackDefenders::Any,
                ))),
            ],
            ObjectSet::One(ObjectRef::BlockPair(ir::BlockRole::Other)),
            Duration::DuringNextTurn(ir::PlayerRef::ControllerOf(controller)),
            EffectEvaluation::LiveObjects,
        ) if matches!(
            controller.as_ref(),
            ObjectRef::BlockPair(ir::BlockRole::Other)
        ) && creature_block_pair(event, ir::PairEvent::Blocks) =>
        {
            Some(crate::compiler::combat_restrictions::combat_block_cant_attack_next_turn())
        }
        (
            [Change::LosesAbility(operand)],
            ObjectSet::One(ObjectRef::Source),
            Duration::Indefinite,
            EffectEvaluation::Snapshot,
        ) if super::activated_keywords::keyword_term(operand) == Some("Defender")
            && matches!(
                event,
                EventSpec::Object {
                    event: ir::ObjectEvent::Blocks,
                    objects: ObjectFilter::SameObject(ObjectRef::Source)
                }
            ) =>
        {
            Some(crate::compiler::combat_restrictions::source_blocks_remove_defender())
        }
        (
            [Change::GrantKeyword(keyword)],
            ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ObjectFilter::AllOf(filters),
            },
            Duration::EndOfTurn,
            EffectEvaluation::Snapshot,
        ) if matches!(
            event,
            EventSpec::Object {
                event: ir::ObjectEvent::Attacks,
                objects: ObjectFilter::SameObject(ObjectRef::Source)
            }
        ) && matches!(
            filters.as_slice(),
            [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::BandedWith(ObjectRef::Source)
            ] | [
                ObjectFilter::BandedWith(ObjectRef::Source),
                ObjectFilter::CardType(CardType::Creature)
            ]
        ) =>
        {
            Some(compiler_triggers::source_attacks_bandmates_keyword(
                super::super::keywords::granted_flag(keyword)?,
            ))
        }
        _ => None,
    }
}

fn both_damaged_creature_block_pairs(event: &ir::EventSpec) -> bool {
    use ir::{EventSpec, ObjectFilter, ObjectRef, PairEvent};
    let EventSpec::AnyOf(events) = event else {
        return false;
    };
    let [first, second] = events.as_slice() else {
        return false;
    };
    let qualified = |event: &EventSpec, expected: PairEvent| {
        let EventSpec::Pair {
            event,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
            others: ObjectFilter::AllOf(filters),
        } = event
        else {
            return false;
        };
        std::mem::discriminant(event) == std::mem::discriminant(&expected)
            && matches!(filters.as_slice(),
                [ObjectFilter::CardType(CardType::Creature), ObjectFilter::Condition(condition)]
                | [ObjectFilter::Condition(condition), ObjectFilter::CardType(CardType::Creature)]
                if candidate_damage_history(condition))
    };
    (qualified(first, PairEvent::Blocks) && qualified(second, PairEvent::BecomesBlockedBy))
        || (qualified(first, PairEvent::BecomesBlockedBy) && qualified(second, PairEvent::Blocks))
}

fn candidate_damage_history(condition: &ir::Condition) -> bool {
    use ir::{Comparison, Condition, EventSpec, Expr, NumberTest, ObjectFilter, ObjectRef};
    matches!(condition, Condition::Compare {
        left: Expr::EventHistory {
            event,
            window: ir::HistoryWindow::ThisTurn,
            measure: ir::HistoryMeasure::Occurrences,
        },
        test: NumberTest::Compare {
            comparison: Comparison::GreaterOrEqual,
            value: Expr::Constant(1),
        },
    } if matches!(event.as_ref(), EventSpec::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Any,
        sources: ObjectFilter::Any,
        recipients: ir::DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Candidate)),
        kind: ir::DamageKind::Any,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    })))
}

fn both_creature_block_pairs(event: &ir::EventSpec) -> bool {
    use ir::PairEvent::{BecomesBlockedBy, Blocks};
    let ir::EventSpec::AnyOf(events) = event else {
        return false;
    };
    let [first, second] = events.as_slice() else {
        return false;
    };
    (creature_block_pair(first, Blocks) && creature_block_pair(second, BecomesBlockedBy))
        || (creature_block_pair(first, BecomesBlockedBy) && creature_block_pair(second, Blocks))
}

fn creature_block_pair(event: &ir::EventSpec, expected: ir::PairEvent) -> bool {
    matches!(event, ir::EventSpec::Pair {
        event,
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        others: ir::ObjectFilter::CardType(CardType::Creature),
    } if std::mem::discriminant(event) == std::mem::discriminant(&expected))
}

pub(super) fn empty_hand_source_death(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Change, EventZone, Expr::Constant, ObjectFilter, ObjectRef};
    let guard @ EffectCondition::SourceControllerHandEmpty = conditions::lower(condition)? else {
        return None;
    };
    if !matches!(
        event,
        ir::EventSpec::ZoneChange {
            from: Some(EventZone::Battlefield),
            to: EventZone::Graveyard,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        }
    ) {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(body)?
    else {
        return None;
    };
    let [
        Change::Pump {
            power: Constant(power),
            toughness: Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if !first_target(objects) {
        return None;
    }
    let target = spell_program::creature_filter(single_target(announcement)?)?;
    let mut ast = compiler_triggers::source_death_trigger_ast(EffectSpec::Pump {
        power: NumberExpr::Constant(*power),
        toughness: NumberExpr::Constant(*toughness),
        recipient: EffectRecipient::Target,
    });
    let AbilityAst::TriggeredEffects {
        trigger,
        targets,
        duration,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![guard]));
    targets.push(crate::ability_spec::one(target));
    *duration = Some(EffectDuration::UntilEndOfTurn);
    Some((ast, "trigger.hellbent", "hellbent.trigger"))
}
