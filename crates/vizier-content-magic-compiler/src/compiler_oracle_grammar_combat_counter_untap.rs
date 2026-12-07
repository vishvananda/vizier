//! Apply an untap restriction and a counter-removal ability to noted combat opponents.

use oracle_ir_grammar::model::ir;

use super::super::{Lowered, single_operation, unannounced, unrestricted_activation};
use ir::{
    Change, Comparison, Duration, EffectEvaluation, EffectSubjects, EventSpec, Expr::Constant,
    Instruction::Effect, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
};

pub(in super::super) fn lower(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !matches!(
        event,
        EventSpec::Turn {
            players: PlayerSet::All,
            point: ir::TurnPoint::CombatEnds
        }
    ) {
        return None;
    }
    let [
        Effect {
            operation: Operation::NoteObjects { objects },
            result: noted,
        },
        Effect {
            operation: Operation::PutCounters { placements },
            ..
        },
        Effect {
            operation:
                Operation::SetTapped {
                    objects: ObjectSet::Selected(tapped),
                    tapped: true,
                },
            ..
        },
        Effect {
            operation: restriction,
            ..
        },
        Effect {
            operation: grant, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !super::combat_opponents(objects) || tapped.0 != noted.0 {
        return None;
    }
    let [placement] = placements.as_slice() else {
        return None;
    };
    let counter = super::super::permanents::counter(&placement.kind)?;
    if counter != crate::CounterKind::Paralyzation
        || placement.selection.is_some()
        || !matches!(placement.amount, Constant(1))
        || !matches!(&placement.recipients, ir::Recipients::Objects(ObjectSet::Selected(group)) if group.0 == noted.0)
        || !counter_bound_untap(restriction, noted, counter)
    {
        return None;
    }
    let cost = remove_counter_ability(grant, noted, counter)?;
    Some(crate::compiler_ice_combat::combat_related_counter_untap(
        counter, cost,
    ))
}

fn counter_bound_untap(
    operation: &Operation,
    noted: &ir::ResultId,
    counter: crate::CounterKind,
) -> bool {
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::Selected(group)),
        changes,
        duration:
            Duration::WhileMatches {
                object: ObjectRef::Affected,
                filter:
                    ObjectFilter::Counters {
                        kind: Some(required),
                        comparison: Comparison::Greater,
                        value: Constant(0),
                    },
            },
        evaluation: EffectEvaluation::LiveObjects,
    } = operation
    else {
        return false;
    };
    group.0 == noted.0
        && super::super::permanents::counter(required) == Some(counter)
        && matches!(changes.as_slice(), [Change::Rule(ir::RuleChange::UntapStep {
            players: PlayerSet::One(PlayerRef::ControllerOf(object)),
            behavior: ir::UntapBehavior::Skip,
        })] if matches!(object.as_ref(), ObjectRef::Affected))
}

fn remove_counter_ability(
    operation: &Operation,
    noted: &ir::ResultId,
    counter: crate::CounterKind,
) -> Option<crate::ManaCostExpr> {
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::Selected(group)),
        changes,
        duration: Duration::Indefinite,
        evaluation: EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [Change::GrantAbility(ability)] = changes.as_slice() else {
        return None;
    };
    let ir::Ability::Activated {
        cost,
        limits,
        announcement,
        body,
        origin: ir::ActivationOrigin::Ordinary,
    } = ability.as_ref()
    else {
        return None;
    };
    let [ir::CostPart::Mana(mana)] = cost.parts.as_slice() else {
        return None;
    };
    if group.0 != noted.0
        || !unrestricted_activation(limits)
        || !unannounced(announcement)
        || !matches!(mana.as_slice(), [ir::ManaSymbol::Generic(4)])
    {
        return None;
    }
    let Operation::RemoveCounters { removals } = single_operation(body)? else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
            kind: Some(removed),
            amount: ir::CounterAmount::Count(ir::Count::Exactly(Constant(1))),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    if super::super::permanents::counter(removed) != Some(counter) {
        return None;
    }
    super::super::mechanics::fixed_mana(cost)
}
