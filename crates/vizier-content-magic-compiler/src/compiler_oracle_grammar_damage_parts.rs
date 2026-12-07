//! Lower one damage event with independently bound recipients or amounts.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::ability_spec::{activated_effects, one, ordinary_activation, spell_effects};
use crate::{
    BasicLandType, EffectPrimitive, EffectRecipient, EffectSpec, ManaCostExpr, ManaSymbol,
    NumberExpr, NumberVariable, TargetChooser, TargetSpec, TargetSpecPredicate,
};

use super::{Lowered, activation, damage, lone_target_slot, single_announced_target};

pub(super) fn spell(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    if let Some(lowered) = two_targets(announcement, operation) {
        return Some(lowered);
    }
    let [first, second] = parts(operation)?;
    if !ability_controller(second.recipients) {
        return None;
    }
    let target = single_announced_target(announcement)?;
    let predicate = damage::target(target, first.recipients)
        .or_else(|| attacked_this_turn(target, first.recipients))?;
    if let (Some(first), Some(second)) = (constant(first.amount), constant(second.amount)) {
        return Some(crate::compiler::numeric_effect::targeted_damage(
            first,
            predicate,
            Some(second),
        ));
    }
    let land_type = controlled_basic_land_count(first.amount)?;
    let numerator = divided_by_two(second.amount, true)?;
    if predicate != TargetSpecPredicate::OpponentPlayerOrPlaneswalker
        || controlled_basic_land_count(numerator)? != land_type
    {
        return None;
    }
    Some((
        spell_effects(
            vec![one(predicate)],
            vec![
                EffectSpec::ControlledBasicLandDamage {
                    land_type,
                    recipient: EffectRecipient::Target,
                    rounding: None,
                },
                EffectSpec::ControlledBasicLandDamage {
                    land_type,
                    recipient: EffectRecipient::AbilityController,
                    rounding: Some(vizier_rules::IntegerDivisionRounding::Ceiling),
                },
            ],
            None,
        ),
        "spell.controlled_basic_land_damage_split",
        "damage.controlled_basic_land_count_split",
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let [first, second] = parts(operation)?;
    if let Some((targets, effect)) = opponent_chosen(announcement, &first, &second) {
        return Some((
            activated_effects(
                activation::fixed_activation(cost, limits)?,
                targets,
                vec![effect],
                None,
            ),
            "activated.opponent_chosen_target_damage",
            "damage.multi_target_distinct_choosers",
        ));
    }
    let predicate = damage::target(single_announced_target(announcement)?, first.recipients)?;
    if matches!(first.amount, ir::Expr::Divide { .. }) {
        return half_x_activation(cost, limits, predicate, &first, &second);
    }
    let (recipient, syntax, mechanic) = match second.recipients {
        recipients if ability_controller(recipients) => (
            EffectRecipient::AbilityController,
            "activated.targeted_and_controller_damage",
            "damage.targeted_and_controller_numeric",
        ),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
            if predicate == TargetSpecPredicate::Any =>
        {
            (
                EffectRecipient::Source,
                "activated.target_and_source_damage",
                "damage.target_and_source_numeric",
            )
        }
        _ => return None,
    };
    Some((
        activated_effects(
            activation::fixed_activation(cost, limits)?,
            vec![one(predicate)],
            vec![
                damage_effect(
                    NumberExpr::Constant(constant(first.amount)?),
                    EffectRecipient::Target,
                ),
                damage_effect(NumberExpr::Constant(constant(second.amount)?), recipient),
            ],
            None,
        ),
        syntax,
        mechanic,
    ))
}

struct DamageGroup<'a> {
    recipients: &'a ir::Recipients,
    amount: &'a ir::Expr,
}

fn parts(operation: &ir::Operation) -> Option<[DamageGroup<'_>; 2]> {
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients,
        amount,
        rider: None,
        additional,
        preventable: true,
    } = operation
    else {
        return None;
    };
    let [
        ir::DamagePart {
            recipients: second_recipients,
            amount: second_amount,
            rider: None,
        },
    ] = additional.as_slice()
    else {
        return None;
    };
    Some([
        DamageGroup { recipients, amount },
        DamageGroup {
            recipients: second_recipients,
            amount: second_amount,
        },
    ])
}

fn two_targets(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    let target = lone_target_slot(announcement)?;
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Targets(ir::TargetSlot(0)),
        amount,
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
    if !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(2))) || !any_target(target) {
        return None;
    }
    Some((
        spell_effects(
            vec![TargetSpec {
                minimum: 2,
                maximum: 2,
                ..one(TargetSpecPredicate::Any)
            }],
            vec![damage_effect(
                NumberExpr::Constant(constant(amount)?),
                EffectRecipient::Target,
            )],
            None,
        ),
        "spell.multi_target_damage",
        "damage.multi_target_numeric",
    ))
}

fn opponent_chosen(
    announcement: &ir::Announcement,
    first: &DamageGroup<'_>,
    second: &DamageGroup<'_>,
) -> Option<(Vec<TargetSpec>, EffectSpec)> {
    let [own, other] = announcement.targets.as_slice() else {
        return None;
    };
    let amount = constant(first.amount)?;
    if announcement.modes.is_some()
        || own.slot.0 != 0
        || other.slot.0 != 1
        || !any_target(own)
        || !any_target(other)
        || !matches!(own.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || !matches!(other.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || own.chooser.is_some()
        || !matches!(&other.chooser, Some(ir::PlayerRef::OneOf(chooser))
            if matches!(chooser.as_ref(), ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
        || !matches!(first.recipients, ir::Recipients::Targets(ir::TargetSlot(0)))
        || !matches!(
            second.recipients,
            ir::Recipients::Targets(ir::TargetSlot(1))
        )
        || constant(second.amount)? != amount
    {
        return None;
    }
    Some((
        vec![
            one(TargetSpecPredicate::Any),
            TargetSpec {
                chooser: TargetChooser::OpponentChosenByAbilityController,
                ..one(TargetSpecPredicate::Any)
            },
        ],
        damage_effect(NumberExpr::Constant(amount), EffectRecipient::Target),
    ))
}

fn half_x_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    predicate: TargetSpecPredicate,
    first: &DamageGroup<'_>,
    second: &DamageGroup<'_>,
) -> Option<Lowered> {
    let [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol] = cost.parts.as_slice() else {
        return None;
    };
    if !matches!(symbols.as_slice(), [ir::ManaSymbol::X])
        || !super::unrestricted_activation(limits)
        || predicate != TargetSpecPredicate::Any
        || !ability_controller(second.recipients)
        || !matches!(divided_by_two(first.amount, false)?, ir::Expr::AnnouncedX)
        || !matches!(divided_by_two(second.amount, true)?, ir::Expr::AnnouncedX)
    {
        return None;
    }
    let amount = NumberExpr::Variable(NumberVariable::ChosenX);
    Some((
        activated_effects(
            ordinary_activation(
                ManaCostExpr {
                    symbols: vec![ManaSymbol::Variable],
                },
                true,
            ),
            vec![one(predicate)],
            vec![
                damage_effect(amount.clone(), EffectRecipient::Target),
                damage_effect(amount, EffectRecipient::AbilityController),
            ],
            None,
        ),
        "activated.half_chosen_x_target_and_controller_damage",
        "damage.half_chosen_x_target_and_controller",
    ))
}

fn divided_by_two(amount: &ir::Expr, round_up: bool) -> Option<&ir::Expr> {
    let ir::Expr::Divide {
        numerator,
        denominator,
        rounding,
    } = amount
    else {
        return None;
    };
    (matches!(denominator.as_ref(), ir::Expr::Constant(2))
        && matches!(
            (round_up, rounding),
            (true, ir::Rounding::Up) | (false, ir::Rounding::Down)
        ))
    .then_some(numerator.as_ref())
}

fn controlled_basic_land_count(amount: &ir::Expr) -> Option<BasicLandType> {
    use ir::{ObjectFilter, ObjectSet};
    let ir::Expr::CountObjects(objects) = amount else {
        return None;
    };
    let ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let [
        ObjectFilter::Subtype(kind),
        ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
    ] = filters.as_slice()
    else {
        return None;
    };
    match kind {
        SubType::Plains => Some(BasicLandType::Plains),
        SubType::Island => Some(BasicLandType::Island),
        SubType::Swamp => Some(BasicLandType::Swamp),
        SubType::Mountain => Some(BasicLandType::Mountain),
        SubType::Forest => Some(BasicLandType::Forest),
        _ => None,
    }
}

fn attacked_this_turn(
    target: &ir::TargetSpec,
    recipients: &ir::Recipients,
) -> Option<TargetSpecPredicate> {
    let Some(ir::PlayerSet::Matching { binding, condition }) = &target.players else {
        return None;
    };
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.filter, ir::ObjectFilter::Any)
        || !matches!(
            recipients,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }))
        )
    {
        return None;
    }
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    matches!(event.as_ref(), ir::EventSpec::Player {
        event: ir::PlayerEvent::Attacks,
        players: ir::PlayerSet::One(ir::PlayerRef::Bound(attacker)),
        objects: None,
    } if attacker.0 == binding.0)
    .then_some(TargetSpecPredicate::PlayerAttackedThisTurn)
}

fn any_target(target: &ir::TargetSpec) -> bool {
    matches!(target.kind, ir::TargetKind::DamageRecipient)
        && matches!(target.filter, ir::ObjectFilter::Any)
        && target.players.is_none()
        && target.distribute.is_none()
        && target.constraints.is_empty()
}

pub(super) fn unpreventable_creature_damage(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Instruction::Effect, ObjectFilter as Filter, ObjectRef::Source, ObjectSet, Operation,
    };

    if !any_target(super::single_announced_target(announcement)?) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::EffectOn {
                    subject: ir::EffectSubject::Objects(ObjectSet::One(Source)),
                    effects,
                    until: None,
                },
            ..
        },
        Effect {
            operation:
                Operation::DealDamage {
                    source: Source,
                    amount: ir::Expr::AnnouncedX,
                    recipients: ir::Recipients::Targets(ir::TargetSlot(0)),
                    preventable: true,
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
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects.as_slice()
    else {
        return None;
    };
    (family == "SpellEffect"
        && form == "DamageToPermanentsCantBePreventedOrRedirected"
        && matches!(
            operands.as_slice(),
            [ir::Operand::Objects(ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: Filter::CardType(CardType::Creature),
            })]
        ))
    .then(crate::compiler::numeric_effect::unpreventable_creature_damage)
}

fn constant(amount: &ir::Expr) -> Option<i64> {
    match amount {
        ir::Expr::Constant(amount) if *amount > 0 => Some(*amount),
        _ => None,
    }
}

fn ability_controller(recipients: &ir::Recipients) -> bool {
    matches!(
        recipients,
        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    )
}

fn damage_effect(amount: NumberExpr, recipient: EffectRecipient) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::DealDamage {
        kind: (),
        amount,
        recipient,
    })
}
