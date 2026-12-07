//! Match damage shares to the target slot and total chosen at announcement.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{spell_effects, trigger_ast_with_targets};
use crate::compiler_damage::divided_damage_components;
use crate::{
    NumberExpr, NumberVariable, PermanentType, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, ResolutionSacrificeSpec, TargetSpecPredicate,
    TriggerControllerScope, TriggerPlayer,
};

use super::{Lowered, is_source_entry, single_operation, target_domain};

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{Instruction::Effect, ObjectFilter, Operation, PlayerRef, PlayerSet};

    if let Some(lowered) = evenly_divided(announcement, body) {
        return Some(lowered);
    }
    if announcement.modes.is_some() {
        return None;
    }
    let (amount, predicate, life_gain) = match (
        announcement.targets.as_slice(),
        body.instructions.as_slice(),
    ) {
        ([target], [Effect { operation, .. }]) => {
            let (amount, predicate) = division(target, operation)?;
            (amount, predicate, None)
        }
        (
            [target, recipient],
            [
                Effect { operation, .. },
                Effect {
                    operation:
                        Operation::GainLife {
                            players:
                                PlayerSet::One(PlayerRef::Target {
                                    slot: ir::TargetSlot(1),
                                    index: 0,
                                }),
                            amount: ir::Expr::Constant(gain),
                        },
                    ..
                },
            ],
        ) if recipient.slot.0 == 1
            && matches!(recipient.kind, ir::TargetKind::Player)
            && matches!(recipient.count, ir::Count::Exactly(ir::Expr::Constant(1)))
            && matches!(recipient.filter, ObjectFilter::Any)
            && matches!(
                recipient.players,
                Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
            )
            && recipient.distribute.is_none()
            && recipient.chooser.is_none()
            && recipient.constraints.is_empty()
            && *gain > 0 =>
        {
            let (amount, predicate) = division(target, operation)?;
            (amount, predicate, Some(NumberExpr::Constant(*gain)))
        }
        _ => return None,
    };
    let (targets, effects) = divided_damage_components(amount, predicate, life_gain);
    Some((
        spell_effects(targets, effects, None),
        "spell.divided_damage",
        "damage.chosen_division",
    ))
}

fn evenly_divided(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
        ZoneScope,
    };
    let target = super::single_announced_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.filter, Filter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return None;
    }
    let Operation::DealDamage {
        source: ObjectRef::Source,
        amount: ir::Expr::AnnouncedX,
        recipients:
            ir::Recipients::Objects(ObjectSet::Zone {
                scope: ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ObjectKind::Permanent,
                filter: Filter::AllOf(filters),
            }),
        rider: Some(ir::DamageRider::DividedEvenly(ir::Rounding::Down)),
        preventable: true,
        additional: additional_damage,
    } = single_operation(body)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    let creature = |filter: &Filter| matches!(filter, Filter::CardType(CardType::Creature));
    let controlled = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }))
        )
    };
    (filters.len() == 2 && filters.iter().any(creature) && filters.iter().any(controlled))
        .then(crate::compiler_damage_targeted_set::damage_divided_among_opponents_creatures)
}

pub(super) fn trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    if !is_source_entry(event)
        || source_type != Some(PermanentType::Creature)
        || announcement.modes.is_some()
    {
        return None;
    }
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    let (operation, sacrifices_artifact) = if let Some(operation) = single_operation(body) {
        (operation, false)
    } else {
        (after_optional_artifact_sacrifice(body)?, true)
    };
    let (amount, predicate) = division(target, operation)?;
    if predicate != TargetSpecPredicate::Any || !matches!(amount, NumberExpr::Constant(_)) {
        return None;
    }
    let (targets, effects) = divided_damage_components(amount, predicate, None);
    let mut trigger =
        crate::compiler_triggers::entry_damage::entry_trigger(Some(PermanentType::Creature));
    let (syntax, mechanic) = if sacrifices_artifact {
        trigger.controller_scope = TriggerControllerScope::SourceController;
        trigger.resolution_sacrifice = Some(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact]),
            controller: TriggerPlayer::AbilityController,
            chooser: ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 0,
            effect_on: ResolutionSacrificeOutcome::Sacrificed,
        });
        (
            "trigger.enters_sacrifice_artifact_divided_damage",
            "trigger.optional_sacrifice_divided_damage",
        )
    } else {
        (
            "trigger.source_enters_target_damage",
            "trigger.source_entry_target_damage",
        )
    };
    Some((
        trigger_ast_with_targets(trigger, targets, effects),
        syntax,
        mechanic,
    ))
}

fn after_optional_artifact_sacrifice(body: &ir::Program) -> Option<&ir::Operation> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player: ir::PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
        },
        ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if paid.0 != result.0 || !otherwise.instructions.is_empty() {
        return None;
    }
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: ir::ObjectFilter::CardType(CardType::Artifact),
            },
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        },]
    )
    .then(|| single_operation(then))
    .flatten()
}

fn division(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
) -> Option<(NumberExpr, TargetSpecPredicate)> {
    use ir::{Count, Expr, ObjectFilter, ObjectSet, Recipients, TargetKind, TargetSlot};
    if target.slot.0 != 0
        || target.players.is_some()
        || target.chooser.is_some()
        || !target.constraints.is_empty()
    {
        return None;
    }
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients,
        amount: Expr::DistributedShare(TargetSlot(0)),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    let Count::UpTo(maximum) = &target.count else {
        return None;
    };
    let amount = total(target.distribute.as_ref()?)?;
    if amount != total(maximum)? {
        return None;
    }
    let predicate = match (&target.kind, &target.filter, recipients) {
        (TargetKind::DamageRecipient, ObjectFilter::Any, Recipients::Targets(TargetSlot(0))) => {
            TargetSpecPredicate::Any
        }
        (
            _,
            ObjectFilter::CardType(CardType::Creature),
            Recipients::Objects(ObjectSet::Targets(TargetSlot(0))),
        ) if target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ) =>
        {
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        }
        _ => return None,
    };
    Some((amount, predicate))
}

fn total(amount: &ir::Expr) -> Option<NumberExpr> {
    let chosen = NumberExpr::Variable(NumberVariable::ChosenX);
    match amount {
        ir::Expr::Constant(value) if *value > 0 => Some(NumberExpr::Constant(*value)),
        ir::Expr::AnnouncedX => Some(chosen),
        ir::Expr::Add(left, right) if matches!(left.as_ref(), ir::Expr::AnnouncedX) => {
            let ir::Expr::Constant(value) = right.as_ref() else {
                return None;
            };
            (*value > 0)
                .then(|| NumberExpr::Add(Box::new(chosen), Box::new(NumberExpr::Constant(*value))))
        }
        _ => None,
    }
}
