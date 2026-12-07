//! Lower combat-target effects that track which creatures that target damages.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{
    Lowered, activation, first_target, single_operation, single_target, spell_program, unannounced,
};
use ir::{
    Change, Condition, DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject,
    Duration, EffectEvaluation, EffectSubjects, EventSpec, EventZone, Expr, Expr::Constant,
    Instruction::Effect, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, Operation,
};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = spell_program::creature_filter(single_target(announcement)?)?;
    let [
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(pumped),
                    changes,
                    duration: Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
        Effect {
            operation: delayed, ..
        },
        Effect {
            operation: regeneration,
            ..
        },
        Effect {
            operation: death, ..
        },
    ] = body.instructions.as_slice()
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
    if !first_target(pumped)
        || !sacrifices_source_when_target_leaves(delayed)
        || !prohibits_regeneration(regeneration)
        || !exiles_creatures_instead_of_dying(death)
    {
        return None;
    }
    Some(
        crate::compiler_delayed_keyword::target_damage_history_rules(
            activation::fixed_activation(cost, limits)?,
            target,
            *power,
            *toughness,
        ),
    )
}

fn sacrifices_source_when_target_leaves(operation: &Operation) -> bool {
    let Operation::CreateTrigger {
        event,
        duration: Duration::EndOfTurn,
        announcement,
        body,
        once: false,
        intervening_if: None,
    } = operation
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        EventSpec::Object {
            event: ir::ObjectEvent::LeavesBattlefield,
            objects: ObjectFilter::SameObject(ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }),
        }
    ) && unannounced(announcement)
        && matches!(
            single_operation(body),
            Some(Operation::Sacrifice {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: ObjectSet::One(ObjectRef::Source),
                choose: None,
            })
        )
}

fn prohibits_regeneration(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::CreateContinuousEffect {
            source: ObjectRef::Source,
            affected: EffectSubjects::Objects(ObjectSet::Zone {
                filter,
                kind: ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(EventZone::Battlefield),
            }),
            changes,
            duration: Duration::EndOfTurn,
            evaluation: EffectEvaluation::LiveObjects,
        } if matches!(changes.as_slice(), [Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Regenerate))])
            && creature_matching(filter, damaged_as_creature)
    )
}

fn exiles_creatures_instead_of_dying(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::CreateReplacement {
            event: ir::ReplacementEvent::ZoneChange {
                objects,
                from: Some(EventZone::Battlefield),
                to: EventZone::Graveyard,
            },
            limit: ir::ReplacementLimit::UntilExpired,
            duration: Duration::EndOfTurn,
            body,
        } if creature_matching(objects, damaged_as_creature)
            && matches!(
                single_operation(body),
                Some(Operation::ModifyEvent {
                    change: ir::EventChange::SetDestination(ir::Destination::Exile),
                })
            )
    )
}

fn damaged_as_creature(filter: &ObjectFilter) -> bool {
    let ObjectFilter::Condition(condition) = filter else {
        return false;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Constant(1),
            },
    } = condition.as_ref()
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        EventSpec::Damage(DamageEvent {
            source_kind: ObjectKind::Permanent,
            sources: ObjectFilter::SameObject(ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }),
            recipients: DamageRecipients::Objects(recipients),
            kind: DamageKind::Any,
            grouping: DamageGrouping::SourceRecipient,
            subject: DamageSubject::Recipient,
        }) if creature_matching(recipients, |filter| {
            matches!(filter, ObjectFilter::SameObject(ObjectRef::Candidate))
        })
    )
}

fn creature_matching(filter: &ObjectFilter, predicate: impl Fn(&ObjectFilter) -> bool) -> bool {
    let creature =
        |filter: &ObjectFilter| matches!(filter, ObjectFilter::CardType(CardType::Creature));
    matches!(
        filter,
        ObjectFilter::AllOf(filters)
            if matches!(filters.as_slice(), [left, right]
                if creature(left) && predicate(right) || creature(right) && predicate(left))
    )
}
