//! Lower explicit mana productions to the existing resource programs.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;

use crate::ability_spec::{spell_effects, uniform_mana_outputs};
use crate::{
    AbilityAst, ActivationSourceDisposition, AdditionalCostExtension, AdditionalCostSpec,
    EffectPrimitive, EffectRecipient, EffectSpec, ManaColor, ManaSpendRestrictionSpec, NumberExpr,
    ResourceRecipient,
};

use super::{Lowered, activation, color, single_operation, spell_program::bounded_count};

pub(super) fn chosen_color(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    body: &ir::Program,
    entry_choices: &[crate::EntryValueKind],
) -> Option<Lowered> {
    use ir::{
        Expr::Constant,
        ManaColor::Chosen,
        ManaProduction::{Amount, ChooseOne},
    };

    let (production, None) = controller_mana(single_operation(body)?)? else {
        return None;
    };
    if !matches!(
        cost.parts.as_slice(),
        [ir::CostPart::TapSymbol
            | ir::CostPart::Mana(_)
            | ir::CostPart::Sacrifice {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None
            }]
            | [ir::CostPart::Mana(_), ir::CostPart::TapSymbol]
    ) || super::entry_values::color_count(entry_choices) > 1
    {
        return None;
    }
    let activation = activation::fixed_activation(cost, limits)?;
    match production {
        Amount {
            color: Chosen,
            amount: Constant(1),
        } => Some(crate::compiler_mana::chosen_color::produce(activation)),
        ChooseOne(alternatives) => {
            let ([
                Amount {
                    color: fixed,
                    amount: Constant(1),
                },
                Amount {
                    color: Chosen,
                    amount: Constant(1),
                },
            ]
            | [
                Amount {
                    color: Chosen,
                    amount: Constant(1),
                },
                Amount {
                    color: fixed,
                    amount: Constant(1),
                },
            ]) = alternatives.as_slice()
            else {
                return None;
            };
            Some(crate::compiler_mana::chosen_color_choice::produce(
                activation,
                color(fixed)?,
            ))
        }
        _ => None,
    }
}

pub(super) fn is_fixed_untap_mana(body: &ir::Program) -> bool {
    let Some((ir::ManaProduction::ChooseOne(alternatives), None)) =
        single_operation(body).and_then(controller_mana)
    else {
        return false;
    };
    let Some(outputs) = choice_outputs(alternatives, 1) else {
        return false;
    };
    outputs.len() == ManaColor::ALL.len()
        && ManaColor::ALL
            .iter()
            .all(|color| outputs.iter().any(|output| output == &[*color]))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    body: &ir::Program,
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, Operation};
    if let Some(lowered) = threshold_sacrifice(cost, limits, body)
        .or_else(|| delayed_opponent_control(cost, limits, body))
        .or_else(|| replace_land_mana_kind(cost, limits, body))
    {
        return Some(lowered);
    }
    if super::unrestricted_activation(limits)
        && let Some(lowered) =
            counter_mana(cost, body).or_else(|| mana_and_source_counter(cost, body))
    {
        return Some(lowered);
    }
    if matches!(
        cost.parts.as_slice(),
        [ir::CostPart::TapSymbol] | [ir::CostPart::Mana(_), ir::CostPart::TapSymbol]
    ) && let Some(lowered) = measured_mana(cost, limits, body)
    {
        return Some(lowered);
    }
    if let Some(lowered) = conditional(cost, limits, body) {
        return Some(lowered);
    }
    let (operation, damage, next_untap, delayed_draw) = match body.instructions.as_slice() {
        [Effect { operation, .. }] => (operation, None, false, false),
        [
            Effect { operation, .. },
            Effect {
                operation:
                    Operation::DealDamage {
                        source: ir::ObjectRef::Source,
                        recipients:
                            ir::Recipients::Players(ir::PlayerSet::One(
                                ir::PlayerRef::AbilityController,
                            )),
                        amount: ir::Expr::Constant(amount),
                        preventable: true,
                        rider: None,
                        additional: additional_damage,
                    },
                ..
            },
        ] if additional_damage.is_empty() && *amount > 0 => {
            (operation, Some(*amount), false, false)
        }
        [
            Effect { operation, .. },
            Effect {
                operation: rider, ..
            },
        ] if matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
            && super::untap::source_next(rider) =>
        {
            (operation, None, true, false)
        }
        [
            Effect { operation, .. },
            Effect {
                operation: rider, ..
            },
        ] if super::unrestricted_activation(limits)
            && super::spell_program::next_upkeep_draw(rider) =>
        {
            (operation, None, false, true)
        }
        _ => return None,
    };
    let (production, restriction) = controller_mana(operation)?;
    if damage.is_none()
        && !next_untap
        && !delayed_draw
        && let Some(lowered) = tap_for_colors(cost, limits, production, restriction)
    {
        return Some(lowered);
    }
    if damage.is_none()
        && !next_untap
        && !delayed_draw
        && restriction.is_none()
        && let Some(lowered) = special_production(cost, limits, production)
    {
        return Some(lowered);
    }
    let choices = match production {
        ir::ManaProduction::ChooseOne(alternatives) => choice_outputs(alternatives, 1)?,
        ir::ManaProduction::Repeat {
            amount: ir::Expr::Constant(amount),
            production,
            choice: ir::ManaChoiceTiming::Once,
        } => {
            let ir::ManaProduction::ChooseOne(alternatives) = production.as_ref() else {
                return None;
            };
            choice_outputs(alternatives, bounded_count(*amount)?)?
        }
        _ => vec![fixed_output(production)?],
    };
    let choices = printed_output_order(choices, clause.and_then(printed_mana_expression));
    let kinds = if choices.len() > 1 {
        let kinds = choices
            .iter()
            .map(|choice| choice.first().copied())
            .collect::<Option<Vec<_>>>()?;
        // The activating player selects an output using its first mana kind.
        if kinds.iter().copied().collect::<BTreeSet<_>>().len() != kinds.len() {
            return None;
        }
        kinds
    } else {
        Vec::new()
    };
    let (base_cost, life_cost) = match cost.parts.split_last()? {
        (ir::CostPart::Life(ir::Expr::Constant(amount)), base) if *amount > 0 => (
            base,
            Some(AdditionalCostSpec::PayLife(NumberExpr::Constant(
                i64::from(u32::try_from(*amount).ok()?),
            ))),
        ),
        _ => (cost.parts.as_slice(), None),
    };
    let (mut activation, additional_cost) =
        if let Some(activation) = activation::fixed_activation_parts(base_cost, limits) {
            (activation, life_cost)
        } else if life_cost.is_none() && damage.is_none() && restriction.is_none() {
            let (activation, cost) = activation::fixed_additional_cost(cost, limits)?;
            supported_mana_payment(&cost).then_some(())?;
            if activation.source_disposition.leaves_battlefield() {
                return None;
            }
            (activation, Some(cost))
        } else {
            return None;
        };
    activation.mana_ability = true;
    activation.mana_kind_choices = kinds;
    if activation
        .mana_cost
        .as_ref()
        .is_some_and(|cost| cost.symbols.is_empty())
    {
        activation.mana_cost = None;
    }
    if let Some(restriction) = restriction {
        if next_untap {
            return None;
        }
        activation.mana_spend_restrictions = vec![spend_restriction(restriction)?];
    }

    let tap_only = activation.taps_source
        && activation.mana_cost.is_none()
        && activation.source_disposition == ActivationSourceDisposition::None;
    let has_separate_mana_payment = additional_cost.as_ref().is_some_and(|cost| {
        !matches!(
            cost,
            AdditionalCostSpec::Extension(AdditionalCostExtension::ExertSource)
        )
    });
    let (syntax, mechanic) = if limits
        .condition
        .as_ref()
        .and_then(activation::creature_power_floor)
        .is_some()
    {
        ("activated.ferocious", "ferocious.activation")
    } else if has_separate_mana_payment
        && additional_cost.as_ref().is_some_and(supported_mana_payment)
    {
        (
            "activated.additional_sacrifice_add_mana",
            "mana.add_counted",
        )
    } else if damage.is_some() {
        (
            "activated.mana_and_controller_damage",
            "mana.and_controller_damage",
        )
    } else if let Some((colors, amount)) = uniform_mana_outputs(&choices) {
        if colors == ManaColor::ALL {
            let syntax =
                if tap_only && (amount == 1 || restriction.is_some()) && !has_separate_mana_payment
                {
                    "activated.tap_add_mana_choice"
                } else {
                    "activated.paid_add_mana_choice"
                };
            (syntax, "mana.add_one_color_choice")
        } else if colors.len() == 1 {
            match (tap_only, amount) {
                (true, 1) => ("activated.tap_add_mana", "mana.add_one"),
                (true, _) => ("activated.tap_add_mana", "mana.add_counted"),
                _ => ("activated.paid_add_mana", "mana.add_counted"),
            }
        } else {
            ("activated.tap_add_mana_choices", "mana.add_choice_sequence")
        }
    } else if choices.len() == 1 {
        ("activated.tap_add_fixed_mana", "mana.add_counted")
    } else {
        ("activated.tap_add_mana_choices", "mana.add_choice_sequence")
    };

    let mut effects = vec![produce(choices, ResourceRecipient::ActivatingPlayer)];
    if let Some(amount) = damage {
        effects.push(EffectSpec::Primitive(EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::AbilityController,
        }));
    }
    let ast = AbilityAst::ActivatedEffects {
        activation,
        additional_costs: additional_cost.into_iter().collect(),
        targets: Vec::new(),
        mode_choice: None,
        effects,
        duration: None,
    };
    if next_untap {
        crate::compiler_mana::next_untap::with_next_untap(ast)
    } else if delayed_draw {
        crate::compiler_activated::schedule::append_delayed_draw(ast)
    } else {
        Some((ast, syntax, mechanic))
    }
}

fn threshold_sacrifice(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Condition, Expr, Instruction, NumberTest, ObjectRef, ObjectSet, Operation, PlayerRef,
        PlayerSet,
    };

    let [
        Instruction::Effect {
            operation: mana, ..
        },
        Instruction::If {
            condition:
                Condition::Compare {
                    left: Expr::TimesActivatedThisTurn,
                    test:
                        NumberTest::Compare {
                            comparison: ir::Comparison::GreaterOrEqual,
                            value: Expr::Constant(threshold),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !matches!(
            super::delayed_events::next_end_step(single_operation(then)?)
                .and_then(single_operation)?,
            Operation::Sacrifice {
                players: PlayerSet::One(PlayerRef::AbilityController),
                objects: ObjectSet::One(ObjectRef::Source),
                choose: None,
            }
        )
    {
        return None;
    }
    let (production, None) = controller_mana(mana)? else {
        return None;
    };
    let threshold = u32::try_from(*threshold)
        .ok()
        .filter(|threshold| *threshold > 0)?;
    let mut activation = activation::fixed_activation(cost, limits)?;
    activation.mana_ability = true;
    let ast = crate::ability_spec::activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::Primitive(EffectPrimitive::ProduceResources {
            choices: vec![fixed_output(production)?],
            recipient: ResourceRecipient::ActivatingPlayer,
            stored_kind: None,
            dynamic_count: None,
            validation: false,
        })],
        None,
    );
    crate::compiler_activated::threshold::append_delayed_source_sacrifice(ast, threshold)
}

fn tap_for_colors(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    mana: &ir::ManaProduction,
    restriction: Option<&ir::ManaUse>,
) -> Option<Lowered> {
    let ir::ManaProduction::Repeat {
        amount: ir::Expr::Constant(amount),
        choice: ir::ManaChoiceTiming::EachUnit,
        production,
    } = mana
    else {
        return None;
    };
    let ir::ManaProduction::ChooseOne(colors) = production.as_ref() else {
        return None;
    };
    if !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
        || !super::unrestricted_activation(limits)
        || colors.len() != 5
        || colors
            .iter()
            .map(fixed_mana_unit)
            .collect::<Option<BTreeSet<_>>>()?
            != BTreeSet::from([
                ManaColor::White,
                ManaColor::Blue,
                ManaColor::Black,
                ManaColor::Red,
                ManaColor::Green,
            ])
    {
        return None;
    }
    let restriction = match restriction {
        None => None,
        Some(value) => Some(spend_restriction(value)?),
    };
    crate::compiler_mana::any_combination::tap_for_colors(u32::try_from(*amount).ok()?, restriction)
}

fn replace_land_mana_kind(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{EventChange, ObjectFilter, PlayerRef::AbilityController, PlayerSet::One};
    use oracle_ir_grammar::model::mtg_types::CardType;
    if !super::unrestricted_activation(limits)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(_)])
    {
        return None;
    }
    let ir::Operation::CreateReplacement {
        event,
        duration: ir::Duration::EndOfTurn,
        limit: ir::ReplacementLimit::UntilExpired,
        body,
    } = single_operation(body)?
    else {
        return None;
    };
    let ir::ReplacementEvent::ProduceMana {
        sources: ObjectFilter::AllOf(filters),
        by: Some(AbilityController),
    } = event
    else {
        return None;
    };
    let land = |filter: &ObjectFilter| matches!(filter, ObjectFilter::CardType(CardType::Land));
    let controlled = |filter: &ObjectFilter| {
        matches!(filter, ObjectFilter::ControlledBy(One(AbilityController)))
    };
    if filters.len() != 2 || !filters.iter().any(land) || !filters.iter().any(controlled) {
        return None;
    }
    let ir::Operation::ModifyEvent {
        change:
            EventChange::ReplaceMana {
                units: ir::ManaUnitFilter::All,
                replacement: ir::ManaUnitReplacement::Production(mana),
            },
    } = single_operation(body)?
    else {
        return None;
    };
    Some(crate::compiler_mana_replacement::temporary_land_mana_kind(
        activation::fixed_activation(cost, limits)?,
        fixed_mana_unit(mana)?,
    ))
}

fn mana_and_source_counter(cost: &ir::Cost, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Expr::Constant, Instruction::Effect, ManaProduction, ObjectRef, ObjectSet, Operation,
        PlayerRef, PlayerSet,
    };
    let [
        Effect {
            operation:
                Operation::AddMana {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    mana: ManaProduction::ChooseOne(choices),
                    restriction: None,
                },
            ..
        },
        Effect { operation: put, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ManaProduction::Amount {
            color: first,
            amount: Constant(1),
        },
        ManaProduction::Amount {
            color: second,
            amount: Constant(1),
        },
    ] = choices.as_slice()
    else {
        return None;
    };
    if first == second {
        return None;
    }
    let (ObjectSet::One(ObjectRef::Source), kind, 1) = super::counters::placement(put)? else {
        return None;
    };
    let [ir::CostPart::TapSymbol] = cost.parts.as_slice() else {
        return None;
    };
    Some(crate::compiler_activated::mana_and_source_counter(
        None,
        true,
        false,
        vec![color(first)?, color(second)?],
        kind,
    ))
}

fn could_produce_land_shape(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    objects: &ir::ObjectSet,
    colors_only: bool,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::{CardType, SuperType};

    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    if !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
        || !super::unrestricted_activation(limits)
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Land)))
    {
        return None;
    }
    if colors_only
        && filters.len() == 2
        && filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
            )
        })
    {
        return crate::compiler_mana::opponent_land_mana();
    }
    if !filters.iter().any(|filter| {
        matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        )
    }) {
        return None;
    }
    let scope = match filters.len() {
        2 => vizier_rules::LandManaScope::Controller,
        3 if filters
            .iter()
            .any(|filter| matches!(filter, Filter::Supertype(SuperType::Basic))) =>
        {
            vizier_rules::LandManaScope::ControllerBasic
        }
        _ => return None,
    };
    Some(crate::compiler_mana::controller_land_mana(
        scope,
        colors_only,
    ))
}

fn special_production(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    production: &ir::ManaProduction,
) -> Option<Lowered> {
    if let ir::ManaProduction::CouldProduce {
        objects,
        colors_only,
    } = production
    {
        return could_produce_land_shape(cost, limits, objects, *colors_only);
    }
    if let ir::ManaProduction::ColorsAmong {
        objects,
        each: true,
    } = production
    {
        if super::unrestricted_activation(limits)
            && super::characteristics::controlled_permanents(objects)
        {
            let activation = activation::fixed_activation(cost, limits)?;
            return Some(crate::compiler_vivid::color_mana(activation));
        }
        return None;
    }
    let ir::ManaProduction::Repeat {
        amount,
        production,
        choice,
    } = production
    else {
        return None;
    };
    match (amount, production.as_ref(), choice) {
        (
            ir::Expr::Constant(amount),
            ir::ManaProduction::ChooseOne(kinds),
            ir::ManaChoiceTiming::EachUnit,
        ) => {
            let [first, second] = kinds.as_slice() else {
                return None;
            };
            let amount = u32::from(bounded_count(*amount)?);
            let mode_choice = crate::compiler_activation_mana::mana_combination(
                fixed_mana_unit(first)?,
                fixed_mana_unit(second)?,
                amount,
            )?;
            let (mut activation, additional_costs) =
                if let Some(activation) = activation::fixed_activation(cost, limits) {
                    (activation, Vec::new())
                } else {
                    let (activation, payment @ AdditionalCostSpec::Sacrifice(_)) =
                        activation::fixed_additional_cost(cost, limits)?
                    else {
                        return None;
                    };
                    if activation.source_disposition.leaves_battlefield() {
                        return None;
                    }
                    (activation, vec![payment])
                };
            activation.mana_ability = true;
            Some((
                AbilityAst::ActivatedEffects {
                    activation,
                    additional_costs,
                    targets: Vec::new(),
                    effects: mode_choice.modes.first()?.effects.clone(),
                    mode_choice: Some(mode_choice),
                    duration: None,
                },
                "activated.add_mana_combination",
                "mana.add_combination",
            ))
        }
        (
            ir::Expr::ObjectProperty {
                object: ir::ObjectRef::Query { objects, index: 0 },
                property: ir::Property::ManaValue,
                information: ir::Information::CurrentOrLastKnown,
            },
            production,
            ir::ManaChoiceTiming::Once,
        ) => {
            let ir::ObjectSet::CostObjects {
                payment: ir::PaymentRef::Activation,
                component,
                view: ir::CostObjectView::Inputs,
                phase: ir::ObjectPhase::Before,
            } = objects.as_ref()
            else {
                return None;
            };
            let component_index = u32::try_from(cost.parts.len().checked_sub(1)?).ok()?;
            if component.as_slice() != [component_index] {
                return None;
            }
            let (mut activation, payment @ AdditionalCostSpec::Sacrifice(_)) =
                activation::fixed_additional_cost(cost, limits)?
            else {
                return None;
            };
            if activation.source_disposition.leaves_battlefield() {
                return None;
            }
            activation.mana_ability = true;
            Some((
                AbilityAst::ActivatedEffects {
                    activation,
                    additional_costs: vec![payment],
                    targets: Vec::new(),
                    mode_choice: None,
                    effects: vec![EffectSpec::AddControllerManaFromObjectManaValue {
                        output: crate::ManaValueOutput::Fixed(fixed_mana_unit(production)?),
                        object_index: 0,
                        additional: 0,
                        spend_restrictions: Vec::new(),
                    }],
                    duration: None,
                },
                "activated.additional_sacrifice_add_mana_value",
                "cost.sacrifice_permanent_and_mana.add_mana_value",
            ))
        }
        _ => None,
    }
}

fn supported_mana_payment(cost: &AdditionalCostSpec) -> bool {
    matches!(
        cost,
        AdditionalCostSpec::Sacrifice(_)
            | AdditionalCostSpec::Exhaust(_)
            | AdditionalCostSpec::PutSourceCounters { .. }
            | AdditionalCostSpec::Extension(
                AdditionalCostExtension::DiscardChosenCard
                    | AdditionalCostExtension::ExertSource
                    | AdditionalCostExtension::SacrificeTokenSubtype(_)
            )
    )
}

fn counter_mana(cost: &ir::Cost, body: &ir::Program) -> Option<Lowered> {
    use ir::Instruction::Effect;
    use ir::ManaProduction::{All, Repeat};
    let [
        ir::CostPart::TapSymbol,
        ir::CostPart::RemoveCounters { removals },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind: Some(counter),
            amount: ir::CounterAmount::Count(ir::Count::AnyNumber),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let (Effect { operation, .. }, earlier) = body.instructions.split_last()? else {
        return None;
    };
    let (mana, None) = controller_mana(operation)? else {
        return None;
    };
    let (base, repeated) = match (earlier, mana) {
        ([], All(parts)) => {
            let [base, repeated] = parts.as_slice() else {
                return None;
            };
            (Some(fixed_mana_unit(base)?), repeated)
        }
        ([], repeated) => (None, repeated),
        ([Effect { operation, .. }], repeated) => {
            let (base, None) = controller_mana(operation)? else {
                return None;
            };
            // Both productions belong to one mana activation. With matching kinds
            // and no intervening operation, its observed output is their sum.
            (Some(fixed_mana_unit(base)?), repeated)
        }
        _ => return None,
    };
    let Repeat {
        amount:
            ir::Expr::PaidCountersRemoved {
                payment: ir::PaymentRef::Activation,
                component,
            },
        production,
        choice: ir::ManaChoiceTiming::Once,
    } = repeated
    else {
        return None;
    };
    let color = fixed_mana_unit(production)?;
    if component.as_slice() != [1] || base.is_some_and(|base| base != color) {
        return None;
    }
    Some(crate::compiler_storage_counters::counters_to_mana(
        super::permanents::counter(counter)?,
        color,
        base.is_some(),
    ))
}

pub(super) fn counter_payment_convert(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Expr::Constant, Instruction::Effect, ObjectFilter, PlayerRef, PlayerSet};

    if !super::unrestricted_activation(limits) {
        return None;
    }
    let target = super::single_announced_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.players, Some(PlayerSet::All))
        || !matches!(target.filter, ObjectFilter::Any)
    {
        return None;
    }
    let [ir::CostPart::RemoveCounters { removals }] = cost.parts.as_slice() else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: PlayerRef::AbilityController,
            recipients:
                ir::Recipients::Objects(ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: ObjectFilter::AllOf(filters),
                }),
            kind: Some(counter),
            amount: ir::CounterAmount::AmongThem(ir::Count::AtLeast(Constant(1))),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let kind = match filters.as_slice() {
        [
            ObjectFilter::CardType(kind),
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        ]
        | [
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            ObjectFilter::CardType(kind),
        ] => super::target_move::permanent_type(kind)?,
        _ => return None,
    };
    let [
        Effect {
            operation:
                ir::Operation::AddMana {
                    players:
                        PlayerSet::One(PlayerRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        }),
                    mana:
                        ir::ManaProduction::Repeat {
                            amount:
                                ir::Expr::PaidCountersRemoved {
                                    payment: ir::PaymentRef::Activation,
                                    component,
                                },
                            production,
                            choice: ir::ManaChoiceTiming::Once,
                        },
                    restriction: Some(restriction),
                },
            ..
        },
        Effect {
            operation: conversion,
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if component.as_slice() != [0] || !super::transform::source_convert(conversion) {
        return None;
    }
    let restriction = spend_restriction(restriction)?;
    if !matches!(
        restriction,
        ManaSpendRestrictionSpec::CastSpellWithPermanentTypeOrNonSpellCosts(_)
    ) {
        return None;
    }
    Some(crate::compiler_counter_mana_convert::produce_then_convert(
        crate::ability_spec::ordinary_activation(
            crate::ManaCostExpr {
                symbols: Vec::new(),
            },
            false,
        ),
        vec![AdditionalCostSpec::RemoveCounters {
            selection: crate::TargetSpecPredicate::SourceControllerPermanentTypes(vec![kind]),
            counter: super::permanents::counter(counter)?,
            minimum: 1,
        }],
        crate::TargetSpecPredicate::Player,
        fixed_mana_unit(production)?,
        restriction,
    ))
}

pub(super) fn fixed_mana_unit(production: &ir::ManaProduction) -> Option<ManaColor> {
    let ir::ManaProduction::Amount {
        color: kind,
        amount: ir::Expr::Constant(1),
    } = production
    else {
        return None;
    };
    color(kind)
}

/// A fixed kind per unit leaves the measured quantity to the amount lowerer.
pub(super) fn measured_color(production: &ir::ManaProduction) -> Option<(ManaColor, &ir::Expr)> {
    match production {
        ir::ManaProduction::Amount {
            color: kind,
            amount,
        } => Some((color(kind)?, amount)),
        ir::ManaProduction::Repeat {
            amount, production, ..
        } => Some((fixed_mana_unit(production)?, amount)),
        _ => None,
    }
}

pub(super) fn source_counter_measure(amount: &ir::Expr) -> Option<crate::CounterKind> {
    let ir::Expr::CountCounters {
        recipients,
        kind: Some(counter),
        information: ir::Information::CurrentOrLastKnown,
    } = amount
    else {
        return None;
    };
    if !matches!(
        recipients.as_ref(),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) {
        return None;
    }
    super::permanents::counter(counter)
}

fn measured_mana(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    body: &ir::Program,
) -> Option<Lowered> {
    use crate::ResolutionNumberExpression;
    use ir::{EventZone, ObjectFilter, ObjectKind, ObjectSet, PlayerRef, PlayerSet, ZoneScope};
    let (production, None) = controller_mana(single_operation(body)?)? else {
        return None;
    };
    let (color, amount) = measured_color(production)?;
    let (count, syntax, mechanic) = if let Some(counter) = source_counter_measure(amount) {
        (
            ResolutionNumberExpression::SourceCounterCount { counter },
            "activated.add_mana_for_source_counter",
            "mana.add_for_source_counter",
        )
    } else {
        match amount {
            ir::Expr::CountObjects(objects) => {
                use oracle_ir_grammar::model::mtg_types::CardType;
                let ObjectSet::Zone {
                    scope: ZoneScope::Shared(EventZone::Battlefield),
                    kind: ObjectKind::Permanent,
                    filter: ObjectFilter::AllOf(filters),
                } = objects.as_ref()
                else {
                    return None;
                };
                if !matches!(
                    filters.as_slice(),
                    [
                        ObjectFilter::CardType(CardType::Artifact),
                        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                    ] | [
                        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                        ObjectFilter::CardType(CardType::Artifact)
                    ]
                ) {
                    return None;
                }
                (
                    ResolutionNumberExpression::SourceCharacteristicCount {
                        count: crate::CharacteristicCount::SourceControllerArtifacts,
                    },
                    "activated.add_mana_for_artifact",
                    "mana.add_for_artifact_count",
                )
            }
            _ => return None,
        }
    };
    let mut activation = activation::fixed_activation(cost, limits)?;
    // Keep paid symbols: counted mana abilities such as a Planet's
    // threshold ability may cost mana as well as tapping the source.
    if activation
        .mana_cost
        .as_ref()
        .is_some_and(|cost| cost.symbols.is_empty())
    {
        activation.mana_cost = None;
    }
    activation.mana_ability = true;
    let effect = EffectSpec::Primitive(EffectPrimitive::ProduceResources {
        choices: vec![vec![color]],
        recipient: ResourceRecipient::ActivatingPlayer,
        stored_kind: None,
        dynamic_count: Some(count),
        validation: false,
    });
    Some((
        crate::ability_spec::activated_effects(activation, Vec::new(), vec![effect], None),
        syntax,
        mechanic,
    ))
}

fn conditional(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Condition, Instruction, ObjectFilter, PlayerRef};
    if !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol]) {
        return None;
    }
    let [
        Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let branches = |body: &ir::Program| {
        let (production, None) = controller_mana(single_operation(body)?)? else {
            return None;
        };
        let ir::ManaProduction::Amount {
            color: kind,
            amount: ir::Expr::Constant(count),
        } = production
        else {
            return None;
        };
        let count = bounded_count(*count)?;
        Some(produce(
            vec![vec![color(kind)?; usize::from(count)]],
            ResourceRecipient::ActivatingPlayer,
        ))
    };
    let parts = match condition {
        Condition::AllOf(parts) => parts.as_slice(),
        one => std::slice::from_ref(one),
    };
    let conditions = parts
        .iter()
        .map(|part| {
            let Some((PlayerRef::AbilityController, filter, 1)) = control_count(part) else {
                return None;
            };
            let filters = match filter {
                ObjectFilter::AllOf(filters) => filters.as_slice(),
                one => std::slice::from_ref(one),
            };
            let mut subtypes = filters
                .iter()
                .map(|filter| {
                    let ObjectFilter::Subtype(subtype) = filter else {
                        return None;
                    };
                    Some(super::mechanics::land_label(subtype)?.to_owned())
                })
                .collect::<Option<Vec<_>>>()?;
            if let Some(urza) = subtypes.iter().position(|name| name == "Urza's") {
                subtypes[..=urza].rotate_right(1);
            }
            crate::compiler_mana::controlled_land(subtypes)
        })
        .collect::<Option<Vec<_>>>()?;
    if conditions.is_empty() {
        return None;
    }
    let effect =
        crate::compiler_mana::resource_branches(conditions, &branches(otherwise)?, branches(then)?);
    let mut activation = activation::fixed_activation(cost, limits)?;
    activation.mana_cost = None;
    activation.mana_ability = true;
    Some((
        crate::ability_spec::activated_effects(activation, Vec::new(), vec![effect], None),
        "activated.conditional_effects",
        "mana.conditional",
    ))
}

pub(super) fn spell(operation: &ir::Operation, clause: Option<&str>) -> Option<Lowered> {
    if let Some(lowered) = temporary_land_mana(operation) {
        return Some(lowered);
    }
    let (production, None) = controller_mana(operation)? else {
        return None;
    };
    if let ir::ManaProduction::Repeat {
        amount: ir::Expr::CountObjects(objects),
        choice: ir::ManaChoiceTiming::Once,
        production,
    } = production
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Graveyard,
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::CardType(
                    oracle_ir_grammar::model::mtg_types::CardType::Creature
                ),
            }
        )
    {
        return Some(
            crate::compiler_resolution_selection::mana_for_each_controller_graveyard_creature(
                fixed_mana_unit(production)?,
            ),
        );
    }
    Some((
        spell_effects(
            Vec::new(),
            vec![produce(
                printed_output_order(
                    vec![fixed_output(production)?],
                    clause.and_then(printed_mana_expression),
                ),
                ResourceRecipient::AbilityController,
            )],
            None,
        ),
        "spell.add_controller_mana",
        "mana.add_counted",
    ))
}

fn temporary_land_mana(operation: &ir::Operation) -> Option<Lowered> {
    use ir::{EventSpec, ObjectFilter, PlayerEvent, PlayerRef, PlayerSet};
    let ir::Operation::CreateTrigger {
        event,
        intervening_if: None,
        duration: ir::Duration::EndOfTurn,
        once: false,
        announcement,
        body,
    } = operation
    else {
        return None;
    };
    let EventSpec::Player {
        event: PlayerEvent::TapsForMana,
        players: PlayerSet::All,
        objects: Some(ObjectFilter::Subtype(subtype)),
    } = event.as_ref()
    else {
        return None;
    };
    if !super::unannounced(announcement) {
        return None;
    }
    let ir::Operation::AddMana {
        players: PlayerSet::One(PlayerRef::EventSubject),
        mana,
        restriction: None,
    } = single_operation(body)?
    else {
        return None;
    };
    let name = super::mechanics::basic_land_label(subtype)?;
    let land_type = crate::BasicLandType::ALL
        .into_iter()
        .find(|kind| kind.oracle_name() == name)?;
    Some(
        crate::compiler_mana_replacement::temporary_basic_land_mana_addition(
            land_type,
            fixed_mana_unit(mana)?,
        ),
    )
}

pub(super) fn entry_effect(operation: &ir::Operation, clause: Option<&str>) -> Option<EffectSpec> {
    let (production, None) = controller_mana(operation)? else {
        return None;
    };
    // The typed production supplies the mana. Preserve the order of printed
    // symbols only after checking that both readings contain the same units.
    let expression = clause.and_then(|text| text.rsplit_once(", add ").map(|(_, mana)| mana));
    Some(produce(
        printed_output_order(vec![fixed_output(production)?], expression),
        ResourceRecipient::AbilityController,
    ))
}

fn delayed_opponent_control(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::Instruction::Effect;
    if !super::unrestricted_activation(limits)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
    {
        return None;
    }
    let [
        Effect {
            operation: mana, ..
        },
        Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (ir::ManaProduction::ChooseOne(alternatives), None) = controller_mana(mana)? else {
        return None;
    };
    let colors = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    let outputs = choice_outputs(alternatives, 1)?;
    if outputs.len() != colors.len()
        || !colors
            .iter()
            .all(|color| outputs.iter().any(|output| output == &[*color]))
    {
        return None;
    }
    let payload = super::delayed_events::next_end_step(delayed)?;
    let ir::Operation::GiveControl {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        until: None,
    } = single_operation(payload)?
    else {
        return None;
    };
    Some(crate::compiler_activated::schedule::mana_and_schedule_opponent_control())
}

fn controller_mana(
    operation: &ir::Operation,
) -> Option<(&ir::ManaProduction, Option<&ir::ManaUse>)> {
    let ir::Operation::AddMana {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        mana,
        restriction,
    } = operation
    else {
        return None;
    };
    Some((mana, restriction.as_ref()))
}

fn produce(choices: Vec<Vec<ManaColor>>, recipient: ResourceRecipient) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::ProduceResources {
        choices,
        recipient,
        stored_kind: None,
        dynamic_count: None,
        validation: false,
    })
}

fn fixed_output(production: &ir::ManaProduction) -> Option<Vec<ManaColor>> {
    let parts = match production {
        ir::ManaProduction::All(parts) => parts.as_slice(),
        single => std::slice::from_ref(single),
    };
    let mut output = Vec::new();
    for part in parts {
        let ir::ManaProduction::Amount {
            color: kind,
            amount: ir::Expr::Constant(amount),
        } = part
        else {
            return None;
        };
        let total = output.len() + usize::from(bounded_count(*amount)?);
        if total > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        output.resize(total, color(kind)?);
    }
    (!output.is_empty()).then_some(output)
}

fn choice_outputs(
    alternatives: &[ir::ManaProduction],
    repeats: u16,
) -> Option<Vec<Vec<ManaColor>>> {
    if !(2..=ManaColor::ALL.len() + 1).contains(&alternatives.len()) {
        return None;
    }
    alternatives
        .iter()
        .map(|alternative| {
            let output = fixed_output(alternative)?;
            bounded_count(i64::try_from(output.len()).ok()? * i64::from(repeats))?;
            Some(output.repeat(usize::from(repeats)))
        })
        .collect()
}

fn printed_mana_expression(clause: &str) -> Option<&str> {
    let body = clause.split_once(": ").map_or(clause, |(_, body)| body);
    let (verb, expression) = body.split_once(' ')?;
    (verb == "Add").then_some(expression)
}

fn printed_output_order(
    choices: Vec<Vec<ManaColor>>,
    expression: Option<&str>,
) -> Vec<Vec<ManaColor>> {
    if choices
        .iter()
        .all(|choice| crate::ability_spec::single_mana_output(choice).is_some())
    {
        return choices;
    }
    // Bind the printed order to the same mana units as the admitted AST.
    let printed = expression.and_then(|text| {
        let (symbols, _) = text.split_once('.')?;
        symbols
            .split(" or ")
            .map(|output| {
                output
                    .strip_prefix('{')?
                    .strip_suffix('}')?
                    .split("}{")
                    .map(crate::compiler_numeric::parse_color)
                    .collect::<Option<Vec<_>>>()
            })
            .collect::<Option<Vec<_>>>()
    });
    match printed {
        Some(printed)
            if printed.len() == choices.len()
                && printed.iter().zip(&choices).all(|(printed, typed)| {
                    let mut printed = printed.clone();
                    let mut typed = typed.clone();
                    printed.sort_unstable();
                    typed.sort_unstable();
                    printed == typed
                }) =>
        {
            printed
        }
        _ => choices,
    }
}

fn spend_restriction(restriction: &ir::ManaUse) -> Option<ManaSpendRestrictionSpec> {
    use ManaSpendRestrictionSpec as Restriction;
    use ir::{ManaPurpose, ManaUse, ObjectFilter};
    Some(match restriction {
        ManaUse::CastSpell(ObjectFilter::Any) => Restriction::CastAnySpell,
        ManaUse::CastSpell(ObjectFilter::CardType(kind)) => {
            Restriction::CastSpellWithPermanentType(super::target_move::permanent_type(kind)?)
        }
        ManaUse::Not(use_)
            if matches!(use_.as_ref(), ManaUse::Purpose(ManaPurpose::GenericCost)) =>
        {
            Restriction::NotForGenericCosts
        }
        ManaUse::Not(use_) => {
            let ManaUse::CastSpell(ObjectFilter::Not(excluded)) = use_.as_ref() else {
                return None;
            };
            let ObjectFilter::CardType(kind) = excluded.as_ref() else {
                return None;
            };
            Restriction::CastSpellWithPermanentTypeOrNonSpellCosts(
                super::target_move::permanent_type(kind)?,
            )
        }
        ManaUse::ActivateAbility {
            sources: ObjectFilter::Any,
            permanents_only: false,
        } => Restriction::ActivateAbility,
        ManaUse::ActivateAbility {
            sources: ObjectFilter::CardType(kind),
            permanents_only: true,
        } => Restriction::ActivateAbilityOfPermanentType(super::target_move::permanent_type(kind)?),
        ManaUse::Purpose(ManaPurpose::CumulativeUpkeep) => Restriction::PayCumulativeUpkeep,
        ManaUse::Either(options)
            if matches!(
                options.as_slice(),
                [
                    ManaUse::CastSpell(ObjectFilter::Subtype(
                        oracle_ir_grammar::model::mtg_types::SubType::Equipment
                    )),
                    ManaUse::Purpose(ManaPurpose::AbilityKeyword(ir::AbilityKeyword::Equip))
                ] | [
                    ManaUse::Purpose(ManaPurpose::AbilityKeyword(ir::AbilityKeyword::Equip)),
                    ManaUse::CastSpell(ObjectFilter::Subtype(
                        oracle_ir_grammar::model::mtg_types::SubType::Equipment
                    ))
                ]
            ) =>
        {
            Restriction::CastEquipmentOrActivateEquip
        }
        _ => return None,
    })
}

#[cfg(test)]
mod paid_counted_mana_tests {
    use super::*;

    #[test]
    fn schema_239_uthros_stage_preserves_blue_tap_and_artifact_count() {
        // Exact activated stage from the pinned schema-239 Uthros face.
        let stage: ir::Ability = serde_json::from_str(r#"{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"mana":{"Repeat":{"amount":{"args":{"args":{"filter":{"args":[{"args":"Artifact","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"kind":"CountObjects"},"choice":"Once","production":{"Amount":{"amount":{"args":1,"kind":"Constant"},"color":"Blue"}}}},"players":{"args":{"kind":"AbilityController"},"kind":"One"},"restriction":null},"kind":"AddMana"},"result":4294967295},"kind":"Effect"}]},"cost":{"parts":[{"Mana":[{"Color":"Blue"}]},"TapSymbol"]},"limits":{"activators":null,"condition":null,"keyword":null,"modifiers":[],"once":false,"once_each_turn":false,"sorcery":false},"origin":"Ordinary"},"kind":"Activated"}"#).unwrap();
        let ir::Ability::Activated {
            cost,
            limits,
            announcement,
            body,
            ..
        } = stage
        else {
            panic!("activated station stage");
        };
        assert!(super::super::unannounced(&announcement));
        let (ast, _, _) = activated(&cost, &limits, &body, None).expect("paid counted mana");
        assert!(matches!(ast,
            crate::AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.mana_ability && activation.taps_source
                && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols == [crate::ManaSymbol::Kind(crate::ManaKind::Blue)])
                && matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                    dynamic_count: Some(crate::ResolutionNumberExpression::SourceCharacteristicCount {
                        count: crate::CharacteristicCount::SourceControllerArtifacts,
                    }), ..
                })])
        ));
        let mut wrong_cost = cost.clone();
        wrong_cost
            .parts
            .retain(|part| !matches!(part, ir::CostPart::TapSymbol));
        assert!(activated(&wrong_cost, &limits, &body, None).is_none());
    }
}
