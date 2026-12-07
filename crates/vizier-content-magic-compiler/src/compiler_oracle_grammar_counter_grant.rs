//! Put a counter on a permanent and give it a matching upkeep ability once.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::super::{
    Lowered, counters, first_target, payment, permanents, single_operation, single_target,
    target_domain, unannounced, unrestricted_activation,
};

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Change, EffectSubjects, Instruction, ObjectRef, Operation};
    if !unrestricted_activation(limits)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
    {
        return None;
    }
    let target = single_target(announcement)?;
    if !matches!(
        target.filter,
        ir::ObjectFilter::CardType(CardType::Creature)
    ) || !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let [
        Instruction::Effect {
            operation: place, ..
        },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(holder),
                    changes,
                    duration: ir::Duration::Indefinite,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (recipients, counter, 1) = counters::placement(place)? else {
        return None;
    };
    let [Change::GrantAbilityIfAbsent(grant)] = changes.as_slice() else {
        return None;
    };
    if counter != crate::CounterKind::Music
        || !first_target(holder)
        || !first_target(recipients)
        || !upkeep(grant, counter)
    {
        return None;
    }
    Some(crate::compiler_activated::granted_upkeep::grant_upkeep(
        super::fixed_activation(cost, limits)?,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
        "keyword.cumulative_upkeep",
        "upkeep.cumulative_payment",
    ))
}

fn upkeep(grant: &ir::Ability, counter: crate::CounterKind) -> bool {
    use ir::{Expr, ObjectRef::Source, ObjectSet, PlayerRef::AbilityController, PlayerSet::One};
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Turn {
                players: One(AbilityController),
                point: ir::TurnPoint::UpkeepBegins,
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = grant
    else {
        return false;
    };
    let Some((AbilityController, cost, crate::ResolutionPaymentOutcome::Declined, unpaid)) =
        payment::optional_payment(&body.instructions)
    else {
        return false;
    };
    unannounced(announcement)
        && matches!(cost.parts.as_slice(), [
            ir::CostPart::Repeated { part, times: Expr::CountCounters {
                recipients, kind: Some(kind), information: ir::Information::CurrentOrLastKnown,
            } }
        ] if matches!(part.as_ref(), ir::CostPart::Mana(symbols) if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(1)]))
            && permanents::counter(kind) == Some(counter)
            && matches!(recipients.as_ref(), ir::Recipients::Objects(ObjectSet::One(Source))))
        && matches!(
            single_operation(unpaid),
            Some(ir::Operation::Destroy {
                objects: ObjectSet::One(Source),
                regeneration: true
            })
        )
}
