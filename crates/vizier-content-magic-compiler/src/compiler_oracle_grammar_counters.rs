//! Fixed counter quantities, destinations and costs carried by the Oracle AST.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{one, step_trigger_ast, trigger_ast};
use crate::{
    AbilityAst, AbilityZone, CounterChangeAmount, CounterKind, EffectPrimitive, EffectRecipient,
    EffectSpec, PermanentType, ResolutionNumberExpression, SourceCounterCostSpec,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerStep, TriggerSubject,
};

use super::{
    Lowered, Source, activation, aura, creature_permanent, creature_target, first_target,
    is_source_entry, permanents::counter, single_operation, single_target, spell_program,
    target_domain, tokens, unannounced, unrestricted_activation,
};

#[path = "compiler_oracle_grammar_counter_sets.rs"]
mod sets;
pub(super) use sets::{
    activated_set, counter_colorless_creatures, object_set_spell, source_entry_set,
    upkeep_per_creature,
};

#[path = "compiler_oracle_grammar_entry_counter_targets.rs"]
mod entry_targets;

#[path = "compiler_oracle_grammar_step_counters.rs"]
mod step_counters;
pub(super) use step_counters::lower as fixed_step;

#[path = "compiler_oracle_grammar_controlled_entry_counters.rs"]
mod controlled_entry;
pub(super) use controlled_entry::{
    lower as controlled_entry, observation as controlled_entry_filter,
};

#[path = "compiler_oracle_grammar_departure_counters.rs"]
mod departure;
pub(super) use departure::lower as departure;
pub(super) use departure::{draw as draw_on_death, place_counters as place_on_departure};

#[path = "compiler_oracle_grammar_counter_distribution.rs"]
mod distribution;
pub(super) use distribution::{
    distribute_departed_counters, distribute_for_deaths, distributed_chosen_x,
};

pub(super) fn untapped_end_step_destroy_and_damage(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, ObjectFilter as Filter, ObjectRef::Source, Operation};

    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                point: ir::TurnPoint::EndStepBegins,
            }
        )
        || !matches!(condition, ir::Condition::ObjectMatches {
            object: Source, filter: Filter::Not(tapped),
        } if matches!(tapped.as_ref(), Filter::Tapped))
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Destroy {
                    objects: ir::ObjectSet::One(Source),
                    regeneration: true,
                },
            ..
        },
        Effect {
            operation:
                Operation::DealDamage {
                    source: Source,
                    recipients:
                        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
                    amount,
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
    Some(
        crate::compiler_source_counters::end_step_destroy_and_damage(
            crate::ability_spec::step_trigger_spec(
                TriggerStep::End,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Untapped,
            ),
            source_counter_count(amount)?,
            true,
        ),
    )
}

// {T}: This source deals damage to any target equal to its counter count.
// The existing source-reference query preserves its last known counters.
pub(super) fn tap_source_counter_damage(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::DamageRecipient)
        || !matches!(target.filter, ir::ObjectFilter::Any)
        || !super::base_activation_limits(limits, false)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
    {
        return None;
    }
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Targets(ir::TargetSlot(0)),
        amount,
        preventable: true,
        rider: None,
        additional,
    } = single_operation(body)?
    else {
        return None;
    };
    if !additional.is_empty() {
        return None;
    }
    let counter = source_counter_count(amount)?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    if additional.is_some() {
        return None;
    }
    Some((
        crate::ability_spec::activated_effects(
            activation,
            vec![one(TargetSpecPredicate::Any)],
            vec![EffectSpec::SourceCounterDamage {
                counter,
                recipient: EffectRecipient::Target,
            }],
            None,
        ),
        "activated.source_counter_damage_to_target",
        "counter.source_count_target_damage",
    ))
}

pub(super) fn target_damage_with_counter_cost(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::DamageRecipient)
        || !matches!(target.filter, ir::ObjectFilter::Any)
        || !super::base_activation_limits(limits, false)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol]
            if matches!(symbols.as_slice(), [ir::ManaSymbol::X, ir::ManaSymbol::X]))
    {
        return None;
    }
    let [
        ir::Change::ActivationRule(ir::ActivationRule::XIs(ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value,
        })),
    ] = limits.modifiers.as_slice()
    else {
        return None;
    };
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Targets(ir::TargetSlot(0)),
        amount,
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
    let cost_counter = source_counter_count(value)?;
    (cost_counter == source_counter_count(amount)?)
        .then(|| crate::compiler_source_counters::target_damage_with_counter_cost(cost_counter))
}

fn source_counter_count(expression: &ir::Expr) -> Option<CounterKind> {
    let ir::Expr::CountCounters {
        kind: Some(kind),
        recipients,
        information: ir::Information::CurrentOrLastKnown,
    } = expression
    else {
        return None;
    };
    if !matches!(
        recipients.as_ref(),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) {
        return None;
    }
    counter(kind)
}

pub(super) fn placement(operation: &ir::Operation) -> Option<(&ir::ObjectSet, CounterKind, i64)> {
    let (objects, kind, count) = fixed_object_placement_operands(operation)?;
    Some((objects, counter(kind)?, count))
}

fn fixed_object_placement_operands(
    operation: &ir::Operation,
) -> Option<(&ir::ObjectSet, &oracle_ir::counter::CounterKind, i64)> {
    let ir::Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: ir::Recipients::Objects(objects),
            kind,
            amount: ir::Expr::Constant(amount),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    let count = u32::try_from(*amount).ok()?;
    (count > 0).then_some((objects, kind, i64::from(count)))
}

pub(super) fn support_amount(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    exclude_source: bool,
) -> Option<u16> {
    support_slot_amount(
        super::lone_target_slot(announcement)?,
        operation,
        exclude_source,
    )
}

pub(super) fn support_slot_amount(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
    exclude_source: bool,
) -> Option<u16> {
    use ir::{ObjectFilter as Filter, ObjectRef};

    let (objects, kind, amount) = placement(operation)?;
    if !matches!(objects, ir::ObjectSet::Targets(slot) if slot.0 == target.slot.0)
        || kind != CounterKind::PlusOnePlusOne
        || amount != 1
    {
        return None;
    }
    let ir::Count::UpTo(ir::Expr::Constant(maximum)) = target.count else {
        return None;
    };
    if target.players.is_some()
        || target.distribute.is_some()
        || !target.constraints.is_empty()
        || target.chooser.is_some()
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let valid = if exclude_source {
        let Filter::AllOf(filters) = &target.filter else {
            return None;
        };
        matches!(
            filters.as_slice(),
            [Filter::CardType(CardType::Creature), Filter::Not(excluded)]
            | [Filter::Not(excluded), Filter::CardType(CardType::Creature)]
                if matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::Source))
        )
    } else {
        matches!(target.filter, Filter::CardType(CardType::Creature))
    };
    valid.then_some(())?;
    if maximum == 0 {
        Some(0)
    } else {
        spell_program::bounded_count(maximum)
    }
}

pub(super) fn tapped_source_step(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    if source_type != Some(PermanentType::Land)
        || !unannounced(announcement)
        || !matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::Tapped,
            }
        )
    {
        return None;
    }
    let ir::EventSpec::Turn {
        point,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
    } = event
    else {
        return None;
    };
    let step = match point {
        ir::TurnPoint::UpkeepBegins => TriggerStep::Upkeep,
        ir::TurnPoint::DrawStepBegins => TriggerStep::Draw,
        _ => return None,
    };
    let (objects, kind, amount) = placement(super::single_operation(body)?)?;
    if amount != 1 || !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        return None;
    }
    Some((
        step_trigger_ast(
            step,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Tapped,
            source_change(kind, amount),
        ),
        "trigger.step_add_source_counter",
        "counter.change_source",
    ))
}

pub(super) fn effect(counter: CounterKind, amount: i64, recipient: EffectRecipient) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(counter),
        amount: CounterChangeAmount::Fixed(amount),
        recipient,
    })
}

pub(super) fn source_change(counter: CounterKind, amount: i64) -> EffectSpec {
    EffectSpec::ChangeSourceCounters {
        counter,
        amount: ResolutionNumberExpression::Constant(amount),
        maximum: None,
    }
}

pub(super) fn remove_source(
    operation: &ir::Operation,
) -> Option<(CounterKind, &ir::CounterAmount)> {
    let ir::Operation::RemoveCounters { removals } = operation else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind: Some(kind),
            amount,
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    Some((counter(kind)?, amount))
}

pub(super) fn upkeep_remove_then_sacrifice(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Expr::Constant, Instruction, ObjectFilter, ObjectRef::Source, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: One(AbilityController),
            }
        )
    {
        return None;
    }
    let [
        Instruction::Effect {
            operation: removal, ..
        },
        Instruction::If {
            condition:
                ir::Condition::ObjectMatches {
                    object: Source,
                    filter:
                        ObjectFilter::Counters {
                            kind: Some(kind),
                            comparison: ir::Comparison::Equal,
                            value: Constant(0),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (removed, ir::CounterAmount::Count(ir::Count::Exactly(Constant(1)))) =
        remove_source(removal)?
    else {
        return None;
    };
    if counter(kind)? != removed
        || !otherwise.instructions.is_empty()
        || !matches!(
            single_operation(then)?,
            Operation::Sacrifice {
                players: One(AbilityController),
                objects: ObjectSet::One(Source),
                choose: None,
            }
        )
    {
        return None;
    }
    let trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    Some(crate::compiler_source_counters::remove_source_counter_then_sacrifice(trigger, removed))
}

pub(super) fn activated_source_removal(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{Change, Condition, ObjectRef, PlayerRef, PlayerSet};
    if !unannounced(announcement)
        || limits.sorcery
        || limits.once
        || limits.once_each_turn
        || limits.keyword.is_some()
    {
        return None;
    }
    let (counter, ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1)))) =
        remove_source(operation)?
    else {
        return None;
    };
    let (activation, syntax) = match (
        cost.parts.as_slice(),
        limits.condition.as_ref(),
        &limits.activators,
        limits.modifiers.as_slice(),
    ) {
        (
            [ir::CostPart::Mana(_)] | [ir::CostPart::Mana(_), ir::CostPart::TapSymbol],
            Some(Condition::Window(ir::TurnWindow::Upkeep)),
            Some(PlayerSet::All),
            [],
        ) => (
            activation::fixed_activation(cost, limits)?,
            "activated.any_player_any_upkeep_change_source_counter",
        ),
        (
            [ir::CostPart::ManaCostOf(object)],
            None,
            None,
            [
                Change::ActivationRule(ir::ActivationRule::OnlyBy(PlayerSet::One(
                    PlayerRef::ControllerOf(controller),
                ))),
            ],
        ) if aura_host.is_some_and(aura::Host::creature)
            && matches!(object, ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source))
            && matches!(controller.as_ref(), ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source)) =>
        {
            let mut activation = crate::ability_spec::ordinary_activation(
                crate::ManaCostExpr {
                    symbols: Vec::new(),
                },
                false,
            );
            activation.mana_cost = None;
            activation.dynamic_mana_cost = Some(crate::ActivationManaCost::AttachedObjectManaCost);
            activation.authority = crate::ActivationAuthority::AttachedController;
            (activation, "activated.attached_mana_cost_counter_change")
        }
        _ => return None,
    };
    Some((
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![source_change(counter, -1)],
            None,
        ),
        syntax,
        "counter.change_source",
    ))
}

pub(super) fn token_source_activation(ability: &ir::Ability) -> Option<AbilityAst> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let (ir::ObjectSet::One(ir::ObjectRef::Source), kind, amount) =
        placement(single_operation(body)?)?
    else {
        return None;
    };
    if !unannounced(announcement) || !unrestricted_activation(limits) {
        return None;
    }
    Some(crate::ability_spec::activated_effects(
        activation::fixed_activation(cost, limits)?,
        Vec::new(),
        vec![source_change(kind, amount)],
        None,
    ))
}

pub(super) fn paid_source_counters(parts: &[ir::CounterRemoval]) -> Option<SourceCounterCostSpec> {
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind: Some(kind),
            amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(amount))),
            selection: None,
        },
    ] = parts
    else {
        return None;
    };
    let count = u32::try_from(*amount).ok().filter(|count| *count > 0)?;
    Some(SourceCounterCostSpec {
        counter: counter(kind)?,
        count,
    })
}

pub(super) fn target_filter(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    if target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && let ir::ObjectFilter::Subtype(kind) = &target.filter
    {
        return Some(TargetSpecPredicate::PermanentSubtype(
            tokens::creature_subtype(kind)?.to_owned(),
        ));
    }
    spell_program::creature_filter(target)
}

pub(super) fn targeted_spell(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let (objects, kind, amount) = placement(operation)?;
    first_target(objects).then_some(())?;
    Some(crate::compiler_revealed_creature::target_counters(
        target_filter(target)?,
        kind,
        CounterChangeAmount::Fixed(amount),
    ))
}

fn activated_remove_all_target(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(target.filter, ir::ObjectFilter::Any)
    {
        return None;
    }
    let ir::Operation::RemoveCounters { removals } = operation else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients:
                ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                })),
            kind: None,
            amount: ir::CounterAmount::All,
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let activation = activation::fixed_activation(cost, limits)?;
    if activation.source_disposition != crate::ActivationSourceDisposition::Sacrifice {
        return None;
    }
    Some((
        crate::ability_spec::activated_effects(
            activation,
            vec![one(TargetSpecPredicate::Permanent)],
            vec![EffectSpec::Primitive(
                EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: None,
                    amount: CounterChangeAmount::RemoveAll,
                    recipient: EffectRecipient::Target,
                },
            )],
            None,
        ),
        "activated.sacrifice_source_remove_all_target_counters",
        "counter.remove_all_target",
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    aura_host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) = activated_remove_all_target(cost, limits, announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = paid_counters(cost, limits, announcement, operation, aura_host) {
        return Some(lowered);
    }
    let (objects, kind, amount) = placement(operation)?;
    if unannounced(announcement)
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        && let Some((activation, payment)) =
            super::activation_costs::fixed_permanent_sacrifice(cost, limits)
    {
        return Some((
            AbilityAst::ActivatedEffects {
                activation,
                additional_costs: vec![payment],
                targets: Vec::new(),
                mode_choice: None,
                effects: vec![source_change(kind, amount)],
                duration: None,
            },
            source_counter_syntax(source),
            "counter.source_change",
        ));
    }
    let (activation, additional_costs) =
        if let Some(activation) = activation::fixed_activation(cost, limits) {
            (activation, Vec::new())
        } else {
            let (activation, payment) = activation::fixed_additional_cost(cost, limits)?;
            (activation, vec![payment])
        };
    if let Some(maximum) = support_amount(announcement, operation, true) {
        return Some(crate::compiler_support::support_activation(
            activation,
            additional_costs,
            maximum,
        ));
    }
    let (targets, effect, syntax, mechanic) = if unannounced(announcement) {
        match objects {
            ir::ObjectSet::One(ir::ObjectRef::Source)
                if additional_costs
                    .iter()
                    .all(|cost| matches!(cost, crate::AdditionalCostSpec::PayLife(_))) =>
            {
                (
                    Vec::new(),
                    source_change(kind, amount),
                    source_counter_syntax(source),
                    "counter.source_change",
                )
            }
            ir::ObjectSet::One(ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment))
                if matches!(attachment.as_ref(), ir::ObjectRef::Source)
                    && aura_host.is_some_and(aura::Host::creature)
                    && amount == 1
                    && matches!(
                        kind,
                        CounterKind::PlusOnePlusOne | CounterKind::MinusOneMinusOne
                    )
                    && additional_costs.is_empty() =>
            {
                (
                    Vec::new(),
                    effect(kind, amount, EffectRecipient::AttachedObject),
                    "activated.attached_counter",
                    "counter.change_attached_object",
                )
            }
            _ => return None,
        }
    } else if first_target(objects) {
        let target = single_target(announcement)?;
        let (syntax, mechanic) = if amount > 1 && creature_permanent(target) {
            (
                "activated.target_counter_bundle",
                "counter.change_target_bundle",
            )
        } else {
            ("activated.target_counter", "counter.change_target")
        };
        (
            vec![one(target_filter(target)?)],
            effect(kind, amount, EffectRecipient::Target),
            syntax,
            mechanic,
        )
    } else {
        return None;
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets,
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

fn source_counter_syntax(source: Source<'_>) -> &'static str {
    match source_name_style(source) {
        SourceNameStyle::Generic => "activated.put_source_counter",
        SourceNameStyle::Full => "activated.put_source_counter_named",
        SourceNameStyle::Short => "activated.put_source_counter_short_named",
    }
}

fn paid_counters(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use crate::{ActivationSourceDisposition, AdditionalCostSpec};
    use ir::{Expr, ObjectRef, ObjectSet, Recipients};
    let ir::Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: Recipients::Objects(ObjectSet::One(recipient)),
            kind,
            amount,
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    let counter = counter(kind)?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    let (targets, effect, syntax, mechanic) = match (recipient, amount, &additional) {
        (
            ObjectRef::Source,
            Expr::Constant(amount),
            Some(AdditionalCostSpec::Exile(
                crate::TargetSpecPredicate::SourceControllerPermanentTypes(types),
            )),
        ) if unannounced(announcement)
            && types == &[PermanentType::Creature]
            && counter == CounterKind::Storage
            && *amount == 1 =>
        {
            (
                Vec::new(),
                source_change(counter, *amount),
                "activated.exile_creature_put_storage_counter",
                "counter.change_source",
            )
        }
        (ObjectRef::Source, Expr::Constant(amount), Some(AdditionalCostSpec::Sacrifice(_)))
            if unannounced(announcement) && host.is_some() && *amount > 0 =>
        {
            (
                Vec::new(),
                source_change(counter, *amount),
                "activated.additional_cost_put_source_counters",
                "counter.change_source",
            )
        }
        (
            ObjectRef::Source,
            Expr::ObjectProperty {
                object: ObjectRef::Query { objects, index: 0 },
                property: ir::Property::ManaValue,
                information: ir::Information::CurrentOrLastKnown,
            },
            Some(AdditionalCostSpec::Exile(
                crate::TargetSpecPredicate::SourceControllerZoneCards { zone, card_types },
            )),
        ) if unannounced(announcement)
            && *zone == crate::AbilityZone::Graveyard
            && card_types == &[PermanentType::Creature]
            && counter == CounterKind::PlusZeroPlusOne
            && matches!(objects.as_ref(), ObjectSet::CostObjects {
                payment: ir::PaymentRef::Activation, component, phase: ir::ObjectPhase::After, view: ir::CostObjectView::Performed,
            } if component.as_slice() == [0] && cost.parts.len() == 1) =>
        {
            (
                Vec::new(),
                EffectSpec::ChangeSourceCounters {
                    counter,
                    amount: ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
                    maximum: None,
                },
                "activated.exile_graveyard_creature_put_mana_value_counters",
                "counter.change_source_by_exiled_mana_value",
            )
        }
        (
            ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            },
            Expr::ObjectProperty {
                object:
                    ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0,
                    },
                property: ir::Property::ManaValue,
                information: ir::Information::CurrentOrLastKnown,
            },
            None,
        ) if activation.source_disposition == ActivationSourceDisposition::Sacrifice
            && counter == CounterKind::PlusZeroPlusOne =>
        {
            (
                vec![one(target_filter(single_target(announcement)?)?)],
                EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(counter),
                    amount: CounterChangeAmount::TargetManaValue,
                    recipient: EffectRecipient::Target,
                }),
                "activated.target_counter",
                "counter.change_target",
            )
        }
        _ => return None,
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets,
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

pub(super) fn scoped_target(
    activation: crate::ActivationSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::PutCounters { placements } = operation else {
        return None;
    };
    let target = single_target(announcement)?;
    let predicate = target_filter(target)?;
    // The caller binds this single placement operation after the source exile
    // cost. No other layer-6 change shares the placement's resolution.
    let keyword_counters = activation.active_zones.as_deref() == Some(&[AbilityZone::Graveyard])
        && activation.source_disposition == crate::ActivationSourceDisposition::Exile
        && activation.timing == crate::ActivationTiming::Sorcery
        && creature_permanent(target);
    let effects = placements
        .iter()
        .map(|placement| {
            let ir::CounterPlacement {
                recipients: ir::Recipients::Objects(objects),
                kind,
                amount: ir::Expr::Constant(amount),
                selection: None,
            } = placement
            else {
                return None;
            };
            first_target(objects).then_some(())?;
            let count = u32::try_from(*amount).ok().filter(|count| *count > 0)?;
            let counter = counter(kind).or_else(|| {
                if keyword_counters {
                    layer_six_keyword_counter(kind)
                } else {
                    None
                }
            })?;
            Some(effect(counter, i64::from(count), EffectRecipient::Target))
        })
        .collect::<Option<Vec<_>>>()?;
    let bundle = match effects.as_slice() {
        [] => return None,
        [
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                amount: CounterChangeAmount::Fixed(amount),
                ..
            }),
        ] => *amount > 1 && creature_permanent(target),
        _ => true,
    };
    let (syntax, mechanic) = if bundle {
        (
            "activated.target_counter_bundle",
            "counter.change_target_bundle",
        )
    } else {
        ("activated.target_counter", "counter.change_target")
    };
    Some((
        crate::ability_spec::activated_effects(activation, vec![one(predicate)], effects, None),
        syntax,
        mechanic,
    ))
}

pub(super) fn layer_six_keyword_counter(
    kind: &oracle_ir::counter::CounterKind,
) -> Option<CounterKind> {
    use oracle_ir::counter::{CounterKind::Named, CounterName};

    Some(match kind {
        Named(CounterName::DeathtouchCounter) => CounterKind::Deathtouch,
        Named(CounterName::FirstStrikeCounter) => CounterKind::FirstStrike,
        Named(CounterName::FlyingCounter) => CounterKind::Flying,
        Named(CounterName::HexproofCounter) => CounterKind::Hexproof,
        Named(CounterName::IndestructibleCounter) => CounterKind::Indestructible,
        Named(CounterName::MenaceCounter) => CounterKind::Menace,
        Named(CounterName::VigilanceCounter) => CounterKind::Vigilance,
        _ => return None,
    })
}

enum SourceNameStyle {
    Generic,
    Full,
    Short,
}

fn source_name_style(source: Source<'_>) -> SourceNameStyle {
    // Source identity was already proven in the AST. Preserve the legacy
    // rendering syntax only when this node's printed clause spells the name.
    let Some((_, subject)) = source
        .clause
        .and_then(|clause| clause.trim_end_matches('.').rsplit_once(" on "))
    else {
        return SourceNameStyle::Generic;
    };
    if subject == source.name {
        SourceNameStyle::Full
    } else if source
        .name
        .split_once(',')
        .is_some_and(|(short, _)| subject == short)
    {
        SourceNameStyle::Short
    } else {
        SourceNameStyle::Generic
    }
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    if is_source_entry(event)
        && let Some(maximum) = support_amount(announcement, operation, true)
    {
        return crate::compiler_support::support_entry(maximum);
    }
    if is_source_entry(event)
        && let Some((objects, kind, amount)) = fixed_object_placement_operands(operation)
        && first_target(objects)
        && let Some(target) = entry_targets::lower(single_target(announcement)?)
    {
        // A single mandatory placement resolves in its own trigger. No other
        // layer-6 change shares this placement's timestamp.
        let kind = counter(kind).or_else(|| layer_six_keyword_counter(kind))?;
        return Some(
            crate::compiler_triggers::entry_target_counter::entry_counter(
                vec![one(target)],
                effect(kind, amount, EffectRecipient::Target),
            ),
        );
    }
    let (objects, kind, amount) = placement(operation)?;
    if first_target(objects)
        && matches!(
            event,
            ir::EventSpec::Player {
                event: ir::PlayerEvent::Draws,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: None,
            }
        )
    {
        let trigger = crate::compiler_class::trigger(
            TriggerEventKind::DrawCard,
            TriggerControllerScope::SourceController,
            TriggerSubject::Any,
        );
        return Some((
            crate::ability_spec::trigger_ast_with_targets(
                trigger,
                vec![one(target_filter(single_target(announcement)?)?)],
                vec![effect(kind, amount, EffectRecipient::Target)],
            ),
            "trigger.draw_card",
            "trigger.draw_card",
        ));
    }
    if !unannounced(announcement) || !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        return None;
    }
    if let Some(lowered) = source_step(event, kind, amount, source) {
        return Some(lowered);
    }
    if let Some(lowered) = named_events(event, kind, amount, source) {
        return Some(lowered);
    }
    let effect = effect(kind, amount, EffectRecipient::Source);
    source_event(event, kind, amount, effect, source)
}

fn source_step(
    event: &ir::EventSpec,
    kind: CounterKind,
    amount: i64,
    source: Source<'_>,
) -> Option<Lowered> {
    if matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::All,
        }
    ) {
        return Some(upkeep_counter(kind, amount, false));
    }
    let ir::EventSpec::Turn {
        point,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
    } = event
    else {
        return None;
    };
    let (step, syntax) = match point {
        ir::TurnPoint::UpkeepBegins if amount == 1 => {
            (TriggerStep::Upkeep, "trigger.step_add_source_counter")
        }
        ir::TurnPoint::DrawStepBegins if amount == 1 => {
            (TriggerStep::Draw, "trigger.step_add_source_counter")
        }
        ir::TurnPoint::EndStepBegins => (
            TriggerStep::End,
            match source_name_style(source) {
                SourceNameStyle::Generic => "trigger.step_add_source_counter",
                SourceNameStyle::Full => "trigger.step_add_source_counter_named",
                SourceNameStyle::Short => "trigger.step_add_source_counter_short_named",
            },
        ),
        _ => return None,
    };
    Some((
        step_trigger_ast(
            step,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
            source_change(kind, amount),
        ),
        syntax,
        "counter.change_source",
    ))
}

pub(super) fn optional_upkeep(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            }
        )
    {
        return None;
    }
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (objects, kind, amount) = placement(super::single_operation(body)?)?;
    matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        .then(|| upkeep_counter(kind, amount, true))
}

fn upkeep_counter(kind: CounterKind, amount: i64, optional: bool) -> Lowered {
    let (scope, syntax) = if optional {
        (
            TriggerControllerScope::SourceController,
            "trigger.upkeep_optional_source_counter",
        )
    } else {
        (TriggerControllerScope::Any, "trigger.upkeep_source_counter")
    };
    (
        step_trigger_ast(
            TriggerStep::Upkeep,
            scope,
            SourceTapCondition::Any,
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                optional,
                counter: Some(kind),
                amount: CounterChangeAmount::Fixed(amount),
                recipient: EffectRecipient::Source,
            }),
        ),
        syntax,
        "counter.change_source",
    )
}

fn named_events(
    event: &ir::EventSpec,
    kind: CounterKind,
    amount: i64,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectFilter, ObjectRef, PlayerEvent, PlayerRef, PlayerSet};
    match event {
        EventSpec::Player {
            event: PlayerEvent::EntersUnderControl,
            players: PlayerSet::All,
            objects: Some(ObjectFilter::AllOf(filters)),
        } if super::pump_triggers::other_controlled_creatures(filters) => {
            let syntax = "trigger.other_controlled_creature_entry";
            Some((
                crate::compiler_triggers::alliance::entry_trigger(
                    Vec::new(),
                    vec![effect(kind, amount, EffectRecipient::Source)],
                    None,
                ),
                syntax,
                if source
                    .clause
                    .is_some_and(|clause| clause.starts_with("Alliance — "))
                {
                    "trigger.alliance"
                } else {
                    syntax
                },
            ))
        }
        EventSpec::NthEachTurn {
            event,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::Equal,
                    value: ir::Expr::Constant(2),
                },
        } if matches!(
            event.as_ref(),
            EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: PlayerSet::One(PlayerRef::AbilityController),
                spells: ObjectFilter::Any,
            }
        ) =>
        {
            let syntax = "trigger.controller_second_spell";
            Some((
                observation_trigger(
                    TriggerEventKind::SpellCast,
                    Some(TriggerObservationCondition::SpellCastOrdinal(2)),
                    effect(kind, amount, EffectRecipient::Source),
                ),
                syntax,
                if source
                    .clause
                    .is_some_and(|clause| clause.starts_with("Flurry — "))
                {
                    "trigger.flurry"
                } else {
                    syntax
                },
            ))
        }
        EventSpec::Player {
            event: PlayerEvent::Draws,
            players: PlayerSet::One(PlayerRef::AbilityController),
            objects: None,
        } => Some((
            observation_trigger(
                TriggerEventKind::DrawCard,
                None,
                source_change(kind, amount),
            ),
            "trigger.draw_card",
            "trigger.draw_card",
        )),
        EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: PlayerSet::One(PlayerRef::AbilityController),
            spells: ObjectFilter::TargetsAny(targets),
        } if matches!(
            targets.as_ref(),
            ir::Recipients::Objects(ir::ObjectSet::One(ObjectRef::Source))
        ) =>
        {
            Some((
                crate::compiler_triggers::spell_cast_trigger_ast(
                    TargetSpecPredicate::SpellTargetingSource,
                    TriggerControllerScope::SourceController,
                    None,
                    effect(kind, amount, EffectRecipient::Source),
                ),
                "trigger.cast_targeting_source",
                if source
                    .clause
                    .is_some_and(|clause| clause.starts_with("Heroic — "))
                {
                    "trigger.heroic"
                } else {
                    "trigger.cast_targeting_source"
                },
            ))
        }
        EventSpec::Object {
            event: ir::ObjectEvent::BecomesUntapped,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        } => {
            let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
                None,
                None,
                vec![effect(kind, amount, EffectRecipient::Source)],
            );
            let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
                return None;
            };
            trigger.event = TriggerEventKind::BecomesUntapped;
            trigger.to_zone = None;
            trigger.controller_scope = TriggerControllerScope::SourceController;
            Some((
                ast,
                "trigger.source_becomes_untapped",
                if source
                    .clause
                    .is_some_and(|clause| clause.starts_with("Inspired — "))
                {
                    "trigger.inspired"
                } else {
                    "trigger.source_becomes_untapped"
                },
            ))
        }
        EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players,
            spells,
        } if amount == 1 && !matches!(spells, ObjectFilter::Any) => {
            let controller = match players {
                PlayerSet::All => TriggerControllerScope::Any,
                PlayerSet::OpponentsOf(PlayerRef::AbilityController) => {
                    TriggerControllerScope::OpponentOfSourceController
                }
                _ => return None,
            };
            Some((
                crate::compiler_triggers::spell_cast_trigger_ast(
                    cast_filter(spells)?,
                    controller,
                    None,
                    effect(kind, amount, EffectRecipient::Source),
                ),
                "trigger.spell_cast_counter_source",
                "trigger.spell_cast_source_counter",
            ))
        }
        EventSpec::ZoneChange {
            objects: ObjectFilter::AllOf(filters),
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
        } if amount == 1 && kind == CounterKind::PlusOnePlusOne && damaged_creature(filters) => {
            Some((
                crate::compiler_triggers::damage_history_counter(),
                "trigger.creature_damaged_by_source_dies",
                "trigger.damage_history_counter_source",
            ))
        }
        _ => None,
    }
}

fn damaged_creature(filters: &[ir::ObjectFilter]) -> bool {
    damage_history(filters).is_some_and(|source| matches!(source, ir::ObjectRef::Source))
}

pub(super) fn damage_history(filters: &[ir::ObjectFilter]) -> Option<&ir::ObjectRef> {
    use ir::{Condition, EventSpec, Expr, NumberTest, ObjectFilter, ObjectRef};
    let [
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::Condition(condition),
    ] = filters
    else {
        return None;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    let EventSpec::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Permanent,
        sources: ObjectFilter::SameObject(source),
        recipients: ir::DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Candidate)),
        kind: ir::DamageKind::Any,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    }) = event.as_ref()
    else {
        return None;
    };
    Some(source)
}

fn source_event(
    event: &ir::EventSpec,
    kind: CounterKind,
    amount: i64,
    effect: EffectSpec,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectFilter, ObjectRef, PlayerEvent, PlayerRef, PlayerSet};
    match event {
        EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: PlayerSet::One(PlayerRef::AbilityController),
            spells,
        } if amount == 1 => {
            let predicate = cast_filter(spells)?;
            Some((
                crate::compiler_triggers::spell_cast_trigger_ast(
                    predicate,
                    TriggerControllerScope::SourceController,
                    None,
                    effect,
                ),
                "trigger.spell_cast_counter_source",
                "trigger.spell_cast_source_counter",
            ))
        }
        EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: ObjectFilter::SameObject(ObjectRef::Source),
            recipients: ir::DamageRecipients::Players(PlayerSet::All),
            kind: ir::DamageKind::Combat,
            grouping: ir::DamageGrouping::SourceRecipient,
            subject: ir::DamageSubject::Source,
        }) if amount == 1 && kind.source_name().starts_with('+') => Some((
            crate::compiler_triggers::damage_trigger_ast(
                TriggerSubject::SourceCombatDamage,
                Some(TargetSpecPredicate::Player),
                effect,
            ),
            "trigger.source_combat_damage_player_counter",
            "trigger.source_combat_damage_source_counter",
        )),
        EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Any,
            sources: ObjectFilter::Any,
            recipients: ir::DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Source)),
            kind: ir::DamageKind::Any,
            grouping: ir::DamageGrouping::Recipient,
            subject: ir::DamageSubject::Recipient,
        }) if amount == 1 && kind == CounterKind::PlusOnePlusOne => Some((
            crate::compiler_triggers::damage_trigger_ast(
                TriggerSubject::DamageRecipientSource,
                None,
                EffectSpec::TriggerPlayerChange {
                    effect: crate::TriggerEffect::PutPlusOneCounterOnSource,
                },
            ),
            "trigger.source_is_dealt_damage",
            if source
                .clause
                .is_some_and(|clause| clause.starts_with("Enrage — "))
            {
                "trigger.damage_recipient_ability_word"
            } else {
                "trigger.damage_recipient_counter_source"
            },
        )),
        EventSpec::Player {
            event: PlayerEvent::GainsLife,
            players: PlayerSet::One(PlayerRef::AbilityController),
            objects: None,
        } if amount == 1
            && matches!(
                kind,
                CounterKind::PlusOnePlusOne | CounterKind::PlusTwoPlusTwo
            ) =>
        {
            let syntax = match source_name_style(source) {
                SourceNameStyle::Generic => "trigger.life_gain_source_counter",
                SourceNameStyle::Full => "trigger.life_gain_named_source_counter",
                SourceNameStyle::Short => "trigger.life_gain_short_named_source_counter",
            };
            Some((
                observation_trigger(TriggerEventKind::LifeGain, None, effect),
                syntax,
                "trigger.life_gain_source_counter",
            ))
        }
        event
            if amount == 1
                && kind.source_name().starts_with('+')
                && super::draw_triggers::controller_second_draw(event) =>
        {
            Some((
                observation_trigger(
                    TriggerEventKind::DrawCard,
                    Some(TriggerObservationCondition::DrawOrdinal(2)),
                    effect,
                ),
                "trigger.second_draw_source_counter",
                "trigger.second_draw_source_counter",
            ))
        }
        EventSpec::ZoneChange {
            objects: ObjectFilter::AllOf(filters),
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
        } if super::pump_triggers::other_controlled_creatures(filters) => {
            let mut ast = crate::compiler_triggers::source_zone_change_effect_ast(
                Some(AbilityZone::Battlefield),
                Some(AbilityZone::Graveyard),
                effect,
            );
            let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
                return None;
            };
            trigger.subject = TriggerSubject::Any;
            trigger.object_filter = Some(creature_target());
            trigger.controller_scope = TriggerControllerScope::SourceController;
            trigger.exclude_source = true;
            Some((
                ast,
                "trigger.other_controlled_creature_dies_counter",
                "trigger.other_controlled_creature_dies_counter",
            ))
        }
        _ => None,
    }
}

pub(super) fn observation_trigger(
    event: TriggerEventKind,
    condition: Option<TriggerObservationCondition>,
    effect: EffectSpec,
) -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.event = event;
    trigger.step = None;
    trigger.subject = TriggerSubject::Any;
    trigger.observation_condition = condition;
    trigger_ast(trigger, vec![effect])
}

fn cast_filter(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter;
    match filter {
        ObjectFilter::Any => Some(TargetSpecPredicate::Spell),
        ObjectFilter::Color(color) => Some(TargetSpecPredicate::SpellColor(super::color(color)?)),
        ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ObjectFilter::CardType(CardType::Creature)) =>
        {
            Some(TargetSpecPredicate::SpellNoncreature)
        }
        ObjectFilter::CardType(kind) if !matches!(kind, CardType::Land) => {
            Some(spell_program::counter_filter(filter)?.0)
        }
        _ => None,
    }
}

#[cfg(test)]
mod kilnmouth_tests {
    #[test]
    fn printed_kilnmouth_amplify_and_source_counter_damage_roundtrip() {
        use vizier_rules::{Operation, ProposalKind, QueryKind};
        let source = include_str!("testdata/kilnmouth-dragon-official.jsonl").trim();
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_oracle_fixture(source, &rules).expect("exact printed card");
        let damage = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "counter.source_count_target_damage")
            .expect("counter damage");
        assert!(damage.spec.activation.as_ref().unwrap().taps_source);
        assert_eq!(
            damage
                .spec
                .activation
                .as_ref()
                .unwrap()
                .variable_mana_cost_counter,
            None
        );
        assert!(damage.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectReferenceCounterCount,
                ..
            }
        )));
        assert!(damage.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                ..
            }
        )));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            "Amplify 3\nFlying\n{T}: This creature deals damage equal to the number of +1/+1 counters on it to any target."
        );
    }
}
