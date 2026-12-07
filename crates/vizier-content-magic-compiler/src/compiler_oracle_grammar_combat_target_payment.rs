//! Optional alternative payments for each targeted attacking creature.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::super::{Lowered, lone_target_slot, single_operation};
use ir::{
    Announcement, Condition, Cost, CostPart, Count, DamageEvent, DamageGrouping, DamageKind,
    DamageRecipients, DamageSubject, DelayedStart, Duration, EventChange, EventSpec, Expr,
    Instruction::{Effect, ForEachObject, If},
    LoopBinding, ManaSymbol, ObjectDomain, ObjectFilter as Filter, ObjectKind, ObjectRef,
    ObjectSet, Operation, PlayerRef, PlayerSet, Program, ReplacementEvent, ReplacementLimit,
    TargetKind, TurnPoint,
};

pub(super) fn lower(announcement: &Announcement, body: &Program) -> Option<Lowered> {
    let target = lone_target_slot(announcement)?;
    if target.players.is_some()
        || target.kind != TargetKind::Object(ObjectDomain::permanent())
        || !matches!(target.count, Count::Exactly(Expr::AnnouncedX))
        || !matches!(&target.filter, Filter::AllOf(filters) if matches!(filters.as_slice(),
            [Filter::CardType(CardType::Creature), Filter::Attacking]
                | [Filter::Attacking, Filter::CardType(CardType::Creature)]))
    {
        return None;
    }
    let [
        ForEachObject {
            objects: ObjectSet::Targets(slot),
            binding,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if slot.0 != target.slot.0 {
        return None;
    }
    let [
        Effect {
            result,
            operation:
                Operation::PayCost {
                    player: PlayerRef::ControllerOf(paid_for),
                    cost,
                    optional: true,
                },
        },
        If {
            condition: Condition::Not(unpaid),
            then: destroy,
            otherwise: no_destruction,
        },
        If {
            condition:
                Condition::PaymentAlternative {
                    result: paid,
                    index: 0,
                },
            then: prevent,
            otherwise: no_prevention,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !bound_object(paid_for, binding)
        || !matches!(unpaid.as_ref(), Condition::PaymentChosen(id) if id.0 == result.0)
        || paid.0 != result.0
        || !no_destruction.instructions.is_empty()
        || !no_prevention.instructions.is_empty()
        || !end_of_combat_destroy(destroy, binding)
        || !this_combat_prevention(prevent, binding)
    {
        return None;
    }
    let [CostPart::Choice(alternatives)] = cost.parts.as_slice() else {
        return None;
    };
    let [partial, full] = alternatives.as_slice() else {
        return None;
    };
    let (partial, full) = (generic_mana(partial)?, generic_mana(full)?);
    (full > partial).then(|| {
        crate::compiler_combat_modification::attacking_creature_payment_spell(full, partial)
    })
}

fn generic_mana(cost: &Cost) -> Option<i64> {
    let [CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    let [ManaSymbol::Generic(amount)] = symbols.as_slice() else {
        return None;
    };
    (*amount > 0).then(|| i64::from(*amount))
}

fn bound_object(object: &ObjectRef, binding: &LoopBinding) -> bool {
    matches!(object, ObjectRef::Bound(bound) if bound.0 == binding.0)
}

fn end_of_combat_destroy(body: &Program, binding: &LoopBinding) -> bool {
    let Some(Operation::CreateDelayedTrigger {
        event,
        start: DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    }) = single_operation(body)
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        EventSpec::Turn {
            point: TurnPoint::CombatEnds,
            players: PlayerSet::All
        }
    ) && matches!(single_operation(body), Some(Operation::Destroy {
            objects: ObjectSet::One(object), regeneration: true,
        }) if bound_object(object, binding))
}

fn this_combat_prevention(body: &Program, binding: &LoopBinding) -> bool {
    let Some(Operation::CreateReplacement {
        event: ReplacementEvent::Either(events),
        limit: ReplacementLimit::UntilExpired,
        duration: Duration::EndOfCombat,
        body,
    }) = single_operation(body)
    else {
        return false;
    };
    let [
        ReplacementEvent::Damage(first),
        ReplacementEvent::Damage(second),
    ] = events.as_slice()
    else {
        return false;
    };
    matches!(
        single_operation(body),
        Some(Operation::ModifyEvent {
            change: EventChange::PreventDamage(ir::DamagePrevention::All)
        })
    ) && ((incoming(first, binding) && outgoing(second, binding))
        || (incoming(second, binding) && outgoing(first, binding)))
}

fn incoming(event: &DamageEvent, binding: &LoopBinding) -> bool {
    matches!(event, DamageEvent {
        source_kind: ObjectKind::Any,
        sources: Filter::Any,
        recipients: DamageRecipients::Objects(Filter::SameObject(recipient)),
        kind: DamageKind::Combat,
        grouping: DamageGrouping::SourceRecipient,
        subject: DamageSubject::Recipient,
    } if bound_object(recipient, binding))
}

fn outgoing(event: &DamageEvent, binding: &LoopBinding) -> bool {
    matches!(event, DamageEvent {
        source_kind: ObjectKind::Permanent,
        sources: Filter::SameObject(source),
        recipients: DamageRecipients::Any,
        kind: DamageKind::Combat,
        grouping: DamageGrouping::SourceRecipient,
        subject: DamageSubject::Recipient,
    } if bound_object(source, binding))
}
