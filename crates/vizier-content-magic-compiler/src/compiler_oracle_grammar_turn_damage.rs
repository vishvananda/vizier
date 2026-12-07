//! Bind turn damage totals and damage-source observers to their recorded events.
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use super::{Lowered, damage, first_target, single_operation, single_target, unannounced};
use ir::{
    DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, EventSpec, Expr,
    Instruction::Effect, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, Operation,
    PlayerRef, PlayerRef::AbilityController, PlayerSet::One, Recipients,
};

pub(super) fn tap_land_damage(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::PlayerRef::EventSubject;

    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                players: ir::PlayerSet::All,
                point: ir::TurnPoint::EndStepBegins,
            }
        )
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects:
                        ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ObjectKind::Permanent,
                            filter: Filter::AllOf(filters),
                        },
                    tapped: true,
                },
            result,
        },
        Effect {
            operation:
                Operation::DealDamage {
                    source: ObjectRef::Source,
                    recipients: Recipients::Players(One(EventSubject)),
                    preventable: true,
                    amount: Expr::CountObjects(count),
                    rider: None,
                    additional: additional_damage,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    if !matches!(count.as_ref(), ObjectSet::Transition {
        result: tapped, phase: ir::ObjectPhase::Before,
    } if tapped.0 == result.0)
    {
        return None;
    }
    let [
        Filter::Subtype(subtype),
        Filter::ControlledBy(One(EventSubject)),
        Filter::Not(tapped),
    ] = filters.as_slice()
    else {
        return None;
    };
    if !matches!(tapped.as_ref(), Filter::Tapped) {
        return None;
    }
    let land_type = match subtype {
        SubType::Plains => crate::BasicLandType::Plains,
        SubType::Island => crate::BasicLandType::Island,
        SubType::Swamp => crate::BasicLandType::Swamp,
        SubType::Mountain => crate::BasicLandType::Mountain,
        SubType::Forest => crate::BasicLandType::Forest,
        _ => return None,
    };
    Some(crate::compiler_triggers::end_step_tap_lands_and_damage(
        land_type,
    ))
}

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    match body.instructions.as_slice() {
        [
            Effect {
                operation:
                    Operation::GainLife {
                        players: One(AbilityController),
                        amount,
                    },
                ..
            },
        ] if unannounced(announcement) => {
            let Expr::Multiply(left, right) = amount else {
                return None;
            };
            let ((Expr::Constant(2), count) | (count, Expr::Constant(2))) =
                (left.as_ref(), right.as_ref())
            else {
                return None;
            };
            matches!(
                controller_turn_damage(count)?,
                (ObjectKind::Permanent, Filter::CardType(CardType::Artifact))
            )
            .then(crate::compiler_turn_damage::gain_twice_artifact_damage)
        }
        [
            Effect {
                operation:
                    Operation::GainLife {
                        players: One(AbilityController),
                        amount,
                    },
                ..
            },
            Effect { operation, .. },
        ] => {
            let target = single_target(announcement)?;
            if !super::target_domain(target, &ObjectKind::Permanent, ir::EventZone::Battlefield)
                || !super::activation::controlled_creatures(&target.filter)
                || !matches!(
                    controller_turn_damage(amount)?,
                    (ObjectKind::Any, Filter::Any)
                )
            {
                return None;
            }
            let (Recipients::Objects(objects), dealt) = damage::from_source(operation)? else {
                return None;
            };
            (first_target(objects)
                && matches!(
                    controller_turn_damage(dealt)?,
                    (ObjectKind::Any, Filter::Any)
                ))
            .then(crate::compiler_turn_damage::gain_then_damage)
        }
        _ => None,
    }
}

fn controller_turn_damage(amount: &Expr) -> Option<(&ObjectKind, &Filter)> {
    let Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::TotalAmount,
    } = amount
    else {
        return None;
    };
    let EventSpec::Damage(DamageEvent {
        source_kind,
        sources,
        recipients: DamageRecipients::Players(One(AbilityController)),
        kind: DamageKind::Any,
        grouping: DamageGrouping::SourceRecipient,
        subject: DamageSubject::Recipient,
    }) = event.as_ref()
    else {
        return None;
    };
    Some((source_kind, sources))
}

pub(super) fn colored_source(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    let EventSpec::AnyOf(events) = event else {
        return None;
    };
    let [first, second] = events.as_slice() else {
        return None;
    };
    let (first_kind, first_filter) = colored_source_filter(first)?;
    let (second_kind, second_filter) = colored_source_filter(second)?;
    let ((
        (ObjectKind::Permanent, Filter::AllOf(creature)),
        (ObjectKind::Spell, Filter::Color(spell)),
    )
    | (
        (ObjectKind::Spell, Filter::Color(spell)),
        (ObjectKind::Permanent, Filter::AllOf(creature)),
    )) = ((first_kind, first_filter), (second_kind, second_filter))
    else {
        return None;
    };
    let ([Filter::Color(color), Filter::CardType(CardType::Creature)]
    | [Filter::CardType(CardType::Creature), Filter::Color(color)]) = creature.as_slice()
    else {
        return None;
    };
    let color = super::color(color)?;
    let (Recipients::Players(One(PlayerRef::ControllerOf(dealer))), Expr::EventAmount) =
        damage::from_source(single_operation(body)?)?
    else {
        return None;
    };
    if super::color(spell)? != color
        || color == crate::ManaColor::Colorless
        || !matches!(dealer.as_ref(), ObjectRef::EventSubject)
    {
        return None;
    }
    Some((
        crate::compiler_triggers::colored_source_damage_controller_damage(color),
        "trigger.colored_source_deals_damage_to_controller",
        "trigger.damage_amount_source_controller_damage",
    ))
}

fn colored_source_filter(event: &EventSpec) -> Option<(&ObjectKind, &Filter)> {
    let EventSpec::Damage(DamageEvent {
        source_kind,
        sources,
        recipients: DamageRecipients::Any,
        kind: DamageKind::Any,
        grouping: DamageGrouping::Source,
        subject: DamageSubject::Source,
    }) = event
    else {
        return None;
    };
    Some((source_kind, sources))
}
