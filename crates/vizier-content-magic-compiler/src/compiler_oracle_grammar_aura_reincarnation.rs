//! An attached creature's death returns the exact Aura visit as one of two forms.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{Lowered, aura_after_host, single_operation};
use ir::{
    Ability, BattlefieldArrival, BattlefieldState, Change, Comparison, Condition, Count, Duration,
    EffectEvaluation, EffectSubjects, EntryController, EventSpec, EventZone, Expr,
    Instruction::{Effect, If},
    MovementDestination, NumberTest, ObjectFilter as Filter, ObjectPhase, ObjectRef, ObjectSet,
    Operand, Operation, PlayerRef, PlayerSet, Recipients, ResultId, TurnPoint,
};

pub(super) fn lower(body: &ir::Program) -> Option<Lowered> {
    let [
        Effect {
            result,
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::ControllerOf(chooser),
                    objects,
                    count: Count::AsManyAsCan(Expr::Constant(1)),
                    constraints,
                },
        },
        If {
            condition:
                Condition::Compare {
                    left: Expr::CountObjects(selected),
                    test:
                        NumberTest::Compare {
                            comparison: Comparison::Greater,
                            value: Expr::Constant(0),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !constraints.is_empty()
        || !matches!(chooser.as_ref(), ObjectRef::EventSubject)
        || !matches!(selected.as_ref(), ObjectSet::Selected(id) if id.0 == result.0)
        || !enchantable_creatures(objects)
        || !matches!(
            return_arrival(single_operation(then)?)?.states.as_slice(),
            [BattlefieldState::AttachedTo(ObjectRef::Result {
                result: host_choice, phase: ObjectPhase::After, index: 0,
            })] if host_choice.0 == result.0
        )
    {
        return None;
    }
    Some(
        crate::compiler_aura_reincarnation::return_as_aura_or_enchantment(non_aura_damage(
            otherwise,
        )?),
    )
}

fn enchantable_creatures(objects: &ObjectSet) -> bool {
    let Some(Filter::AllOf(filters)) = objects.battlefield_filter() else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [Filter::CardType(CardType::Creature), Filter::CouldBeEnchantedBy(aura)]
            | [Filter::CouldBeEnchantedBy(aura), Filter::CardType(CardType::Creature)]
            if aura_after_host(aura)
    )
}

fn return_arrival(operation: &Operation) -> Option<&BattlefieldArrival> {
    let Operation::Move {
        objects: ObjectSet::One(aura),
        destination:
            MovementDestination::Battlefield {
                controller: EntryController::Player(PlayerRef::AbilityController),
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    (aura_after_host(aura)
        && qualifiers.is_empty()
        && arrival.controller.is_none()
        && !arrival.tapped
        && arrival.counters.is_empty())
    .then_some(arrival)
}

fn non_aura_damage(body: &ir::Program) -> Option<i64> {
    let [
        Effect {
            result,
            operation: movement,
        },
        Effect {
            operation:
                Operation::NotePlayerFor {
                    object: noted,
                    player: PlayerRef::ControllerOf(remembered),
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::One(affected)),
                    changes,
                    duration: Duration::Indefinite,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        return_arrival(movement)?.states.as_slice(),
        [BattlefieldState::NotAnAura]
    ) || !matches!(remembered.as_ref(), ObjectRef::EventSubject)
        || !same_arrival(noted, result)
        || !same_arrival(affected, result)
    {
        return None;
    }
    let [Change::LosesAbility(lost), Change::GrantAbility(granted)] = changes.as_slice() else {
        return None;
    };
    if !matches!(
        lost.as_ref(),
        Operand::Term { family, form, operands }
            if family == "CheckHasable" && form == "Enchant"
                && matches!(operands.as_slice(), [Operand::Objects(objects)]
                    if matches!(objects.battlefield_filter(), Some(Filter::CardType(CardType::Creature))))
    ) {
        return None;
    }

    upkeep_damage(granted)
}

fn same_arrival(object: &ObjectRef, moved: &ResultId) -> bool {
    matches!(
        object,
        ObjectRef::MoveArrivalAt { result, zone: EventZone::Battlefield } if result.0 == moved.0
    )
}

fn upkeep_damage(granted: &Ability) -> Option<i64> {
    let Ability::Triggered {
        event:
            EventSpec::Turn {
                point: TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::NotedFor(enchantment)),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = granted
    else {
        return None;
    };
    let Operation::DealDamage {
        source: ObjectRef::Source,
        recipients: Recipients::Players(PlayerSet::One(PlayerRef::EventSubject)),
        amount: Expr::Constant(amount),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = single_operation(body)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (matches!(enchantment.as_ref(), ObjectRef::Source)
        && super::unannounced(announcement)
        && *amount > 0)
        .then_some(*amount)
}
