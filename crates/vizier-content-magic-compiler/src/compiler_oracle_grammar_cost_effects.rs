//! Activated effects tied to an announced discard, sacrifice, or attachment.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use super::{
    Lowered, activation, attached_effects::resolution_host, aura::Host, damage,
    single_announced_target, single_operation, spell_program::bounded_count, unannounced,
};
use crate::{
    AbilityAst, ActivationSpec, AdditionalCostExtension as Extension, AdditionalCostSpec,
    EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberQuery, TargetSpecPredicate,
};

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: Option<Host>,
) -> Option<Lowered> {
    if let Some(lowered) = discarded_land_damage(cost, limits, announcement, body)
        .or_else(|| discard_colored_then_discard_from_draw(cost, limits, announcement, body))
        .or_else(|| sacrifice_subtype_bonus(cost, limits, announcement, body))
        .or_else(|| sacrificed_power_damage_and_exile(cost, limits, announcement, body))
    {
        return Some(lowered);
    }
    let operation = single_operation(body)?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    if additional.is_none()
        && activation.source_disposition.is_sacrifice()
        && unannounced(announcement)
        && host.is_some_and(Host::creature)
        && destroys_attached_creature_blockers(operation)
    {
        return Some(crate::compiler_destroy_related_blockers::destroy_blockers(
            activation,
        ));
    }
    if unannounced(announcement)
        && let Some(additional) = additional
    {
        return paid_effect(activation, additional, cost, operation, host);
    }
    if let Some(ref payment) = additional
        && let Some(lowered) =
            half_paid_power(activation.clone(), payment, cost, announcement, operation)
    {
        return Some(lowered);
    }
    let ir::Operation::DealDamage {
        source,
        recipients,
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
    if !host.is_some_and(Host::creature) || !resolution_host(source) || *amount <= 0 {
        return None;
    }
    let predicate = damage::target(single_announced_target(announcement)?, recipients)?;
    Some((
        effects(
            activation,
            additional,
            Some(predicate),
            EffectSpec::Primitive(EffectPrimitive::AttachedObjectDamage {
                amount: NumberExpr::Constant(*amount),
                recipient: EffectRecipient::Target,
            }),
        ),
        "activated.targeted_damage",
        "damage.targeted_numeric",
    ))
}

fn discard_colored_then_discard_from_draw(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Count, EventZone, Expr, Instruction::Effect, ObjectPhase, ObjectSet, Operation};
    use ir::{PlayerRef::AbilityController, PlayerSet::One};
    if !unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            result: drawn,
            operation:
                Operation::Draw {
                    players: One(AbilityController),
                    amount: Expr::Constant(draw_count),
                },
        },
        Effect {
            result: choice,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::InZone {
                            objects,
                            zone: EventZone::Hand,
                        },
                    count: Count::AsManyAsCan(Expr::Constant(discard_count)),
                    constraints,
                },
        },
        Effect {
            operation:
                Operation::DiscardObjects {
                    objects: ObjectSet::Selected(selected),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if choice.0 != selected.0
        || !constraints.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::Transition { result, phase: ObjectPhase::After } if result.0 == drawn.0)
    {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    let additional = additional?;
    if !matches!(
        additional,
        AdditionalCostSpec::Extension(Extension::DiscardCard {
            nonmatching: false,
            ..
        })
    ) {
        return None;
    }
    Some((
        effects(
            activation,
            Some(additional),
            None,
            EffectSpec::Primitive(EffectPrimitive::DrawThenDiscardChosen {
                only_if_drawn: true,
                optional: false,
                draw_count: bounded_count(*draw_count)?,
                discard_count: bounded_count(*discard_count)?,
                recipient: EffectRecipient::AbilityController,
            }),
        ),
        "activated.discard_colored_then_draw_discard",
        "card_flow.draw_then_discard_chosen",
    ))
}

fn destroys_attached_creature_blockers(operation: &ir::Operation) -> bool {
    use ir::{ObjectFilter as Filter, Operation};
    let Operation::Destroy {
        objects,
        regeneration: true,
    } = operation
    else {
        return false;
    };
    let Some(Filter::AllOf(filters)) = objects.battlefield_filter() else {
        return false;
    };
    filters.len() == 3
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        && filters.iter().any(|filter| {
            matches!(filter, Filter::Not(inner)
            if matches!(inner.as_ref(), Filter::Subtype(SubType::Wall)))
        })
        && filters.iter().any(|filter| {
            matches!(filter, Filter::BlockingObject(attacker)
            if resolution_host(attacker))
        })
}

fn sacrificed_power_damage_and_exile(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{CostPart, Expr, Instruction, ObjectRef::Source, ObjectSet, Operation};
    let [
        CostPart::TapSymbol,
        CostPart::Sacrifice {
            choose: None,
            objects: ObjectSet::One(Source),
        },
        CostPart::Sacrifice {
            choose: Some(ir::Count::AnyNumber),
            objects:
                ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter,
                },
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !activation::controlled_creatures(filter) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::DealDamage {
                    source: Source,
                    preventable: true,
                    amount:
                        Expr::Aggregate {
                            aggregation: ir::Aggregation::Sum,
                            property: ir::Property::Power,
                            objects: sacrificed,
                        },
                    recipients,
                    rider: None,
                    additional: additional_damage,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: to_exile,
                    destination:
                        ir::MovementDestination::Exile {
                            arrival,
                            visibility: ir::ExileVisibility::FaceUp,
                        },
                    qualifiers,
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
    if !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
        || !sacrifice_receipts(sacrificed, true)
        || !sacrifice_receipts(to_exile, false)
        || damage::target(single_announced_target(announcement)?, recipients)?
            != TargetSpecPredicate::Any
    {
        return None;
    }
    Some(
        crate::compiler_activated::additional_cost::sacrificed_power_damage_and_exile(
            activation::fixed_activation_parts(&cost.parts[..2], limits)?,
        ),
    )
}

fn sacrifice_receipts(objects: &ir::ObjectSet, before: bool) -> bool {
    use ir::{CostObjectView, ObjectPhase, ObjectSet, PaymentRef};
    let ObjectSet::Union(sets) = objects else {
        return false;
    };
    let [first, second] = sets.as_slice() else {
        return false;
    };
    let is_receipt = |set: &ObjectSet, index| {
        matches!(set, ObjectSet::CostObjects {
            payment: PaymentRef::Activation,
            view: CostObjectView::Performed,
            component,
            phase,
        } if component.as_slice() == [index] && matches!((phase, before),
            (ObjectPhase::Before, true) | (ObjectPhase::After, false)))
    };
    (is_receipt(first, 1) && is_receipt(second, 2))
        || (is_receipt(first, 2) && is_receipt(second, 1))
}

fn sacrifice_subtype_bonus(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Comparison, Condition, Expr, Instruction, NumberTest, ObjectFilter, ObjectRef, ObjectSet,
    };
    if !unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            operation: removal, ..
        },
        Instruction::If {
            condition:
                Condition::Compare {
                    left: Expr::CountObjects(matching),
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
    let ObjectSet::Matching {
        objects,
        filter: ObjectFilter::Subtype(subtype),
    } = matching.as_ref()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::CostObjects {
            payment: ir::PaymentRef::Activation,
            component,
            phase: ir::ObjectPhase::Before,
            view: ir::CostObjectView::Performed,
        } if component.as_slice() == [0])
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Sacrifice { .. }])
    {
        return None;
    }
    let (removed, ir::CounterAmount::Count(ir::Count::Exactly(Expr::Constant(1)))) =
        super::counters::remove_source(removal)?
    else {
        return None;
    };
    let (ObjectSet::One(ObjectRef::Source), bonus, 1) =
        super::counters::placement(single_operation(then)?)?
    else {
        return None;
    };
    let (activation, payment) = activation::fixed_additional_cost(cost, limits)?;
    let AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(types)) = payment else {
        return None;
    };
    if types.as_slice() != [crate::PermanentType::Creature] {
        return None;
    }
    Some(
        crate::compiler_activated::additional_cost::sacrifice_creature_counter_subtype_bonus(
            activation,
            removed,
            super::target_move::permanent_subtype(subtype)?,
            bonus,
        ),
    )
}

fn discarded_land_damage(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Comparison, Condition, Expr, NumberTest, ObjectFilter, ObjectSet, Operation};
    let [
        ir::Instruction::If {
            condition:
                Condition::Compare {
                    left: Expr::CountObjects(matching),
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
    let ObjectSet::Matching {
        objects,
        filter: ObjectFilter::CardType(CardType::Land),
    } = matching.as_ref()
    else {
        return None;
    };
    if !matches!(objects.as_ref(), ObjectSet::CostObjects {
        payment: ir::PaymentRef::Activation, component,
        phase: ir::ObjectPhase::After, view: ir::CostObjectView::Performed,
    } if component.as_slice() == [0] && cost.parts.len() == 1)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients,
        amount: Expr::Constant(amount),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = single_operation(then)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    if *amount <= 0
        || damage::target(single_announced_target(announcement)?, recipients)?
            != TargetSpecPredicate::PlayerOrPlaneswalker
    {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    if additional != Some(AdditionalCostSpec::Extension(Extension::DiscardChosenCard)) {
        return None;
    }
    Some(crate::compiler_activated::additional_cost::discarded_land_damage(activation, *amount))
}

fn paid_effect(
    activation: ActivationSpec,
    cost: AdditionalCostSpec,
    all_costs: &ir::Cost,
    operation: &ir::Operation,
    host: Option<Host>,
) -> Option<Lowered> {
    if let Some(lowered) = paid_pump(activation.clone(), &cost, operation, host) {
        return Some(lowered);
    }
    let (effect, syntax, mechanic) = match (&cost, operation) {
        (
            AdditionalCostSpec::Extension(Extension::DiscardCard {
                color: crate::ManaColor::Black,
                nonmatching: false,
            }),
            ir::Operation::DrawThenDiscard {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                draw: ir::Expr::Constant(draw),
                discard: ir::Expr::Constant(discard),
            },
        ) => (
            EffectSpec::Primitive(EffectPrimitive::DrawThenDiscardChosen {
                only_if_drawn: false,
                optional: false,
                draw_count: bounded_count(*draw)?,
                discard_count: bounded_count(*discard)?,
                recipient: EffectRecipient::AbilityController,
            }),
            "activated.discard_colored_then_draw_discard",
            "card_flow.draw_then_discard_chosen",
        ),
        (
            AdditionalCostSpec::Extension(Extension::SacrificeAttachedCreature),
            ir::Operation::DealDamage {
                source: ir::ObjectRef::Source,
                amount,
                preventable: true,
                recipients: ir::Recipients::Objects(objects),
                rider: None,
                additional: additional_damage,
            },
        ) if additional_damage.is_empty()
            && host.is_some_and(Host::creature)
            && matches!(
                objects.battlefield_filter(),
                Some(ir::ObjectFilter::CardType(CardType::Creature))
            )
            && reads_paid_power(amount, all_costs) =>
        {
            (
                EffectSpec::Primitive(EffectPrimitive::MassDamage {
                    opponents_only: false,
                    exclude_source: false,
                    amount: NumberExpr::Extension(NumberQuery::AdditionalCostObjectPower),
                    permanent_types: vec![crate::PermanentType::Creature],
                    required_subtypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    keyword: None,
                    attacking: false,
                    players: false,
                }),
                "activated.attached_creature_power_mass_damage",
                "damage.mass_additional_cost_object_power",
            )
        }
        _ => return None,
    };
    Some((
        effects(activation, Some(cost), None, effect),
        syntax,
        mechanic,
    ))
}

fn paid_pump(
    activation: ActivationSpec,
    cost: &AdditionalCostSpec,
    operation: &ir::Operation,
    host: Option<Host>,
) -> Option<Lowered> {
    use ir::{
        Change, EffectSubjects, ObjectFilter as Filter, ObjectRef, ObjectSet, PlayerRef, PlayerSet,
    };
    if !host.is_some_and(Host::creature) {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [
        Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let (mut ast, syntax, mechanic) = match (cost, objects) {
        (
            AdditionalCostSpec::Sacrifice(TargetSpecPredicate::UntappedCreatureControlledBy(
                crate::TargetSpecControllerRelation::SourceController,
            )),
            ObjectSet::One(object),
        ) if resolution_host(object) => (
            crate::ability_spec::activated_effects(
                activation,
                Vec::new(),
                vec![EffectSpec::Pump {
                    power: NumberExpr::Constant(*power),
                    toughness: NumberExpr::Constant(*toughness),
                    recipient: EffectRecipient::AttachedObject,
                }],
                Some(crate::EffectDuration::UntilEndOfTurn),
            ),
            "activated.attached_creature_pump_until_end_of_turn",
            "continuous.pump_until_end_of_turn",
        ),
        (
            AdditionalCostSpec::Extension(Extension::SacrificeAttachedCreature),
            ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: Filter::AllOf(filters),
            },
        ) if matches!(
            filters.as_slice(),
            [
                Filter::CardType(CardType::Creature),
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            ] | [
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                Filter::CardType(CardType::Creature)
            ]
        ) =>
        {
            crate::compiler_activated::object_set_pump::object_set_pump(
                activation,
                [
                    NumberExpr::Constant(*power),
                    NumberExpr::Constant(*toughness),
                ],
                Some(crate::compiler_activated::object_set_pump::source_controller_creatures()),
                false,
                false,
            )
        }
        _ => return None,
    };
    let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    else {
        return None;
    };
    additional_costs.push(cost.clone());
    Some((ast, syntax, mechanic))
}

fn reads_paid_power(amount: &ir::Expr, cost: &ir::Cost) -> bool {
    let ir::Expr::ObjectProperty {
        object: ir::ObjectRef::Query { objects, index: 0 },
        property: ir::Property::Power,
        information: ir::Information::CurrentOrLastKnown,
    } = amount
    else {
        return false;
    };
    matches!(objects.as_ref(), ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Activation,
        component,
        view: ir::CostObjectView::Inputs,
        phase: ir::ObjectPhase::Before,
    } if component.as_slice() == [u32::try_from(cost.parts.len() - 1).unwrap_or(u32::MAX)])
}

fn effects(
    activation: ActivationSpec,
    cost: Option<AdditionalCostSpec>,
    target: Option<TargetSpecPredicate>,
    effect: EffectSpec,
) -> AbilityAst {
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: cost.into_iter().collect(),
        targets: target.map(crate::ability_spec::one).into_iter().collect(),
        mode_choice: None,
        effects: vec![effect],
        duration: None,
    }
}

fn half_paid_power(
    activation: ActivationSpec,
    payment: &AdditionalCostSpec,
    cost: &ir::Cost,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypeColors {
        card_types, ..
    }) = payment
    else {
        return None;
    };
    if card_types.as_slice() != [crate::PermanentType::Creature] {
        return None;
    }
    let (
        recipients,
        ir::Expr::Divide {
            numerator,
            denominator,
            rounding: ir::Rounding::Down,
        },
    ) = damage::from_source(operation)?
    else {
        return None;
    };
    if !matches!(denominator.as_ref(), ir::Expr::Constant(2)) || !reads_paid_power(numerator, cost)
    {
        return None;
    }
    let target = damage::target(single_announced_target(announcement)?, recipients)?;
    (target == TargetSpecPredicate::Any).then(|| {
        (
            effects(
                activation,
                Some(payment.clone()),
                Some(target),
                EffectSpec::ObjectValueChange {
                    object: EffectRecipient::AdditionalCostObject,
                    player: EffectRecipient::Target,
                    value: crate::ObjectNumericValue::Power,
                    proposal: crate::ProposalKind::Damage,
                    divisor: 2,
                },
            ),
            "activated.additional_sacrifice_half_power_damage",
            "damage.half_additional_cost_power",
        )
    })
}
