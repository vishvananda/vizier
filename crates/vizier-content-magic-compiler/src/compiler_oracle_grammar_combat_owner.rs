//! Resolution snapshots and effects that refer to the source's owner.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{EffectSpec, ManaCostExpr, ManaSymbol, ability_spec::ordinary_activation};

use super::{
    Lowered, activation, base_activation_limits, generic_cost, single_operation, single_target,
    target_domain, unannounced,
};

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if let ir::Operation::ChangeCombat { change } = operation {
        return swap_blocks(cost, limits, announcement, change);
    }
    if !base_activation_limits(limits, false) {
        return None;
    }
    let amount = generic_cost(cost)?;
    let mana_cost = ManaCostExpr {
        symbols: (amount != 0)
            .then_some(ManaSymbol::Generic(amount))
            .into_iter()
            .collect(),
    };
    match limits.modifiers.as_slice() {
        [] => {
            let offset = combatant_toughness(single_target(announcement)?, operation)?;
            Some(
                crate::compiler_activated::base_power_toughness::source_toughness_from_combatant(
                    ordinary_activation(mana_cost, false),
                    offset,
                ),
            )
        }
        [ir::Change::ActivationRule(ir::ActivationRule::OnlyBy(ir::PlayerSet::One(owner)))]
            if source_owner(owner) && unannounced(announcement) =>
        {
            Some(crate::compiler_prevention::owner_damage_shield(
                mana_cost,
                false,
                owner_shield(operation)?,
            ))
        }
        _ => None,
    }
}

fn swap_blocks(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    change: &ir::CombatChange,
) -> Option<Lowered> {
    use ir::ObjectFilter as Filter;
    let ir::CombatChange::SwapBlocks {
        attacking,
        first:
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            },
        second:
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 1,
            },
    } = change
    else {
        return None;
    };
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    if announcement.modes.is_some()
        || target.slot.0 != 0
        || target.chooser.is_some()
        || target.players.is_some()
        || target.distribute.is_some()
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(2)))
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || filters.len() != 3
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
    {
        return None;
    }
    let qualifiers_match = if *attacking {
        target.constraints.is_empty()
            && filters
                .iter()
                .any(|filter| matches!(filter, Filter::Attacking))
            && filters
                .iter()
                .any(|filter| matches!(filter, Filter::State(ir::ObjectState::Blocked)))
    } else {
        matches!(
            target.constraints.as_slice(),
            [ir::SelectionConstraint::CommonProperty(
                ir::DistinctProperty::Controllers
            )]
        ) && filters
            .iter()
            .any(|filter| matches!(filter, Filter::Blocking))
            && filters.iter().any(|filter| {
                matches!(
                    filter,
                    Filter::ControlledBy(ir::PlayerSet::OpponentsOf(
                        ir::PlayerRef::AbilityController
                    ))
                )
            })
    };
    qualifiers_match.then_some(())?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    if *attacking
        && activation.timing
            != crate::ActivationTiming::during_step(crate::TriggerStep::DeclareBlockers, false)
    {
        return None;
    }
    Some(crate::compiler_combat_assignment::swap_blocks(
        activation,
        additional.into_iter().collect(),
        *attacking,
    ))
}

pub(super) fn reassign_defending_blocker(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef::AbilityController, PlayerSet};
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([
        Filter::CardType(CardType::Creature),
        Filter::ControlledBy(players),
    ]
    | [
        Filter::ControlledBy(players),
        Filter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    let PlayerSet::Matching { binding, condition } = players else {
        return None;
    };
    if !matches!(condition.as_ref(), ir::Condition::PlayerState {
        player: ir::PlayerRef::Bound(player),
        state: ir::PlayerState::PossibleDefender,
    } if player.0 == binding.0)
    {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    actor: PlayerSet::One(AbilityController),
                    action: ir::KeywordAction::RemoveFromCombatUnblocking { object },
                },
            ..
        },
        ir::Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ir::Operation::ChangeCombat {
        change: ir::CombatChange::Block { blocker, attackers },
    } = single_operation(body)?
    else {
        return None;
    };
    let announced = |object: &ObjectRef| {
        matches!(
            object,
            ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }
        )
    };
    let Some(Filter::AllOf(attackers)) = attackers.battlefield_filter() else {
        return None;
    };
    (announced(object)
        && announced(blocker)
        && matches!(
            attackers.as_slice(),
            [Filter::CardType(CardType::Creature), Filter::Attacking]
                | [Filter::Attacking, Filter::CardType(CardType::Creature)]
        ))
    .then(crate::compiler_combat_assignment::reassign_defending_blocker)
}

fn combatant_toughness(target: &ir::TargetSpec, operation: &ir::Operation) -> Option<i64> {
    use ir::ObjectFilter::{AllOf, AnyOf, BlockedByObject, BlockingObject, CardType as Type};
    let AllOf(filters) = &target.filter else {
        return None;
    };
    let [Type(CardType::Creature), AnyOf(relations)] = filters.as_slice() else {
        return None;
    };
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(
        relations.as_slice(),
        [
            BlockedByObject(ir::ObjectRef::Source),
            BlockingObject(ir::ObjectRef::Source)
        ] | [
            BlockingObject(ir::ObjectRef::Source),
            BlockedByObject(ir::ObjectRef::Source)
        ]
    ) {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [
        ir::Change::SetBasePowerToughness {
            power: None,
            toughness: Some(ir::Expr::Add(offset, power)),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if !matches!(
        power.as_ref(),
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            },
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        }
    ) {
        return None;
    }
    let ir::Expr::Constant(offset) = offset.as_ref() else {
        return None;
    };
    Some(*offset)
}

fn owner_shield(operation: &ir::Operation) -> Option<i64> {
    let ir::Operation::CreateReplacement {
        event:
            ir::ReplacementEvent::Damage(ir::DamageEvent {
                source_kind: ir::ObjectKind::Any,
                sources: ir::ObjectFilter::Any,
                recipients:
                    ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(ir::ObjectRef::Source)),
                kind: ir::DamageKind::Any,
                grouping: ir::DamageGrouping::SourceRecipient,
                subject: ir::DamageSubject::Recipient,
            }),
        limit: ir::ReplacementLimit::TotalDamage(ir::Expr::Constant(amount)),
        duration: ir::Duration::EndOfTurn,
        body,
    } = operation
    else {
        return None;
    };
    match single_operation(body)? {
        ir::Operation::ModifyEvent {
            change:
                ir::EventChange::RedirectDamage {
                    recipients: ir::Recipients::Players(ir::PlayerSet::One(owner)),
                    amount: ir::DamageRedirectAmount::All,
                },
        } if *amount > 0 && source_owner(owner) => Some(*amount),
        _ => None,
    }
}

pub(super) fn death(event: &ir::EventSpec, operation: &ir::Operation) -> Option<Lowered> {
    if !matches!(
        event,
        ir::EventSpec::ZoneChange {
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
        }
    ) {
        return None;
    }
    let ir::Operation::LoseLife {
        players: ir::PlayerSet::One(owner),
        amount:
            ir::Expr::Divide {
                numerator,
                denominator,
                rounding: ir::Rounding::Up,
            },
    } = operation
    else {
        return None;
    };
    if !source_owner(owner) || !matches!(denominator.as_ref(), ir::Expr::Constant(2)) {
        return None;
    }
    let ir::Expr::PlayerNumber {
        player,
        number: ir::PlayerNumber::Life,
    } = numerator.as_ref()
    else {
        return None;
    };
    source_owner(player).then(|| {
        (
            crate::compiler_triggers::source_death_trigger_ast(
                EffectSpec::SourceOwnerLosesHalfLifeRoundedUp,
            ),
            "trigger.source_dies_owner_loses_half_life",
            "trigger.source_death_owner_life_loss",
        )
    })
}

fn source_owner(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::OwnerOf(object) if matches!(object.as_ref(), ir::ObjectRef::Source))
}
