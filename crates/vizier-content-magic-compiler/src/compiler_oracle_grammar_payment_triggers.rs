//! Payments that bind their own result, including nested optional actions.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    ResolutionPaymentOutcome::{Declined, Paid},
    TargetSpecPredicate,
    compiler_triggers::{attached_combat_sacrifice_destroy, kinship, unblocked_sacrifice},
};

use super::{
    Lowered, aura, first_target, mechanics, payment, single_operation, single_target,
    spell_program::bounded_count, target_domain, unannounced,
};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};

    let (payer, cost, outcome, branch) = payment::optional_payment(&body.instructions)?;
    match (event, payer, outcome) {
        (
            EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::AbilityController),
            },
            PlayerRef::AbilityController,
            Paid,
        ) if unannounced(announcement) => kinship_program(cost, branch),
        (
            EventSpec::Object {
                event: ObjectEvent::AttacksAndIsNotBlocked,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            PlayerRef::AbilityController,
            Paid,
        ) if sacrifices_source(cost) => unblocked_payoff(announcement, single_operation(branch)?),
        (
            EventSpec::Damage(ir::DamageEvent {
                grouping: ir::DamageGrouping::SourceRecipient,
                kind: ir::DamageKind::Combat,
                recipients: ir::DamageRecipients::Players(PlayerSet::All),
                sources: ObjectFilter::SameObject(ObjectRef::AttachedTo(host)),
                source_kind: ir::ObjectKind::Permanent,
                subject: ir::DamageSubject::Source,
            }),
            PlayerRef::AbilityController,
            Paid,
        ) if matches!(host.as_ref(), ObjectRef::Source)
            && aura_host.is_some_and(aura::Host::creature)
            && sacrifices_source(cost) =>
        {
            aura_sacrifice_payoff(announcement, single_operation(branch)?)
        }
        (
            EventSpec::Object {
                event: ObjectEvent::BecomesTapped,
                objects: ObjectFilter::SameObject(ObjectRef::AttachedTo(host)),
            },
            PlayerRef::ControllerOf(payer_object),
            Declined,
        ) if matches!(host.as_ref(), ObjectRef::Source)
            && matches!(payer_object.as_ref(), ObjectRef::EventSubject)
            && aura_host.is_some_and(aura::Host::creature)
            && unannounced(announcement) =>
        {
            attached_tap_payoff(cost, single_operation(branch)?)
        }
        _ => None,
    }
}

fn sacrifices_source(cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            choose: None,
        }]
    )
}

fn unblocked_payoff(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    if let ir::Operation::Destroy {
        objects,
        regeneration: false,
    } = operation
    {
        let target = single_target(announcement)?;
        return (first_target(objects) && defending_player_creature(target))
            .then(unblocked_sacrifice::destroy);
    }
    let ir::Operation::Discard {
        amount: ir::Expr::Constant(count),
        players: ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(attacker)),
        random: false,
    } = operation
    else {
        return None;
    };
    if !unannounced(announcement) || !matches!(attacker.as_ref(), ir::ObjectRef::Source) {
        return None;
    }
    Some(unblocked_sacrifice::discard(bounded_count(*count)?.into()))
}

fn defending_player_creature(target: &ir::TargetSpec) -> bool {
    use ir::{ObjectFilter, ObjectRef, PlayerRef, PlayerSet};

    let ObjectFilter::AllOf(filters) = &target.filter else {
        return false;
    };
    let creature =
        |filter: &ObjectFilter| matches!(filter, ObjectFilter::CardType(CardType::Creature));
    let defender = |filter: &ObjectFilter| {
        matches!(filter, ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::DefendingPlayerOf(attacker)))
            if matches!(attacker.as_ref(), ObjectRef::Source))
    };
    let [first, second] = filters.as_slice() else {
        return false;
    };
    target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && ((creature(first) && defender(second)) || (defender(first) && creature(second)))
}

fn aura_sacrifice_payoff(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::Destroy {
        objects,
        regeneration: true,
    } = operation
    else {
        return None;
    };
    let target = single_target(announcement)?;
    let kind = match target.filter {
        ir::ObjectFilter::CardType(CardType::Artifact) => PermanentType::Artifact,
        ir::ObjectFilter::CardType(CardType::Enchantment) => PermanentType::Enchantment,
        _ => return None,
    };
    (first_target(objects)
        && target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ))
    .then(|| {
        attached_combat_sacrifice_destroy::destroy(TargetSpecPredicate::PermanentTypes(vec![kind]))
    })
}

fn attached_tap_payoff(cost: &ir::Cost, operation: &ir::Operation) -> Option<Lowered> {
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients:
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(recipient_object))),
        amount: ir::Expr::Constant(amount),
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
    if *amount <= 0 || !matches!(recipient_object.as_ref(), ir::ObjectRef::EventSubject) {
        return None;
    }
    Some((
        crate::ability_spec::attached_controller_damage_unless_paid(
            *amount,
            mechanics::fixed_mana(cost)?,
        ),
        "trigger.attached_permanent_becomes_tapped_damage_controller_unless_paid",
        "trigger.attached_tap_controller_damage_unless_paid",
    ))
}

fn kinship_program(cost: &ir::Cost, looked: &ir::Program) -> Option<Lowered> {
    use ir::{Condition, Instruction, ObjectFilter, ObjectRef, Operation, PlayerRef};

    let Operation::LookAt {
        player: PlayerRef::AbilityController,
        objects,
    } = controller_action(cost)?
    else {
        return None;
    };
    let [
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object:
                        ObjectRef::Query {
                            objects: tested,
                            index: 0,
                        },
                    filter:
                        ObjectFilter::Shares {
                            property: ir::DistinctProperty::CreatureTypes,
                            with: ObjectRef::Source,
                        },
                },
            then,
            otherwise,
        },
    ] = looked.instructions.as_slice()
    else {
        return None;
    };
    if !controller_library_top(objects)
        || !controller_library(tested)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let (PlayerRef::AbilityController, reveal_cost, Paid, revealed) =
        payment::optional_payment(&then.instructions)?
    else {
        return None;
    };
    let Operation::Reveal { objects } = controller_action(reveal_cost)? else {
        return None;
    };
    if !controller_library_top(objects) {
        return None;
    }
    Some(kinship::lower(
        vec![kinship_payoff(single_operation(revealed)?)?],
        None,
    ))
}

fn controller_action(cost: &ir::Cost) -> Option<&ir::Operation> {
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    single_operation(body)
}

fn controller_library_top(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Take {
            objects,
            count: ir::Expr::Constant(1),
            from: ir::SequenceEnd::Top,
        } if controller_library(objects)
    )
}

fn controller_library(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Library,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }
    )
}

fn kinship_payoff(operation: &ir::Operation) -> Option<EffectSpec> {
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet};

    let opponents = EffectRecipient::OpponentsOfAbilityController;
    let effect = match operation {
        Operation::Mill {
            players: PlayerSet::OpponentsOf(AbilityController),
            amount: Constant(count),
        } => EffectPrimitive::Mill {
            count: NumberExpr::Constant(bounded_count(*count)?.into()),
            recipient: opponents,
        },
        Operation::Discard {
            players: PlayerSet::OpponentsOf(AbilityController),
            amount: Constant(count),
            random: false,
        } => EffectPrimitive::ChosenDiscard {
            count: NumberExpr::Constant(bounded_count(*count)?.into()),
            player: opponents,
            chooser: opponents,
        },
        Operation::GainLife {
            players: PlayerSet::One(AbilityController),
            amount: Constant(amount),
        } if *amount > 0 => EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(*amount),
            recipient: EffectRecipient::AbilityController,
        },
        Operation::LoseLife {
            players: PlayerSet::OpponentsOf(AbilityController),
            amount: Constant(amount),
        } if *amount > 0 => {
            return Some(EffectSpec::LoseLife {
                amount: NumberExpr::Constant(*amount),
                recipient: opponents,
            });
        }
        _ => return None,
    };
    Some(EffectSpec::Primitive(effect))
}
