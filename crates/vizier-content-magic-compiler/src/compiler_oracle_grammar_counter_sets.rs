//! Uniform counter placement on battlefield populations.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, permanents, spell_program};
use super::placement;
use crate::{
    EffectPrimitive, EffectRecipient, EffectSpec, MagicCounterSetSelection,
    ability_spec::spell_effects,
};
use ir::{
    EventZone, Expr::Constant, ObjectFilter, ObjectKind, ObjectSet, Operation,
    PlayerRef::AbilityController, PlayerSet, ZoneScope,
};

pub(in crate::compiler::oracle_grammar::lowering) fn object_set_spell(
    operation: &ir::Operation,
) -> Option<Lowered> {
    if let Some(effect) = counter_colorless_creatures(operation) {
        return Some(counter_spell(effect));
    }
    let (objects, counter, amount) = placement(operation)?;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let selection = all_creatures_matching(filter)?;
    Some(counter_spell(EffectSpec::Primitive(
        EffectPrimitive::PlaceCountersOnSet {
            counter,
            amount,
            selection: selection.into(),
        },
    )))
}

pub(in crate::compiler::oracle_grammar::lowering) fn source_entry_set(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<Lowered> {
    if !super::super::is_source_entry(event) || !super::super::unannounced(announcement) {
        return None;
    }
    Some((
        crate::compiler_triggers::entry_target_counter::source_entry_effect(
            Vec::new(),
            simple_creature_set(operation)?,
        ),
        "trigger.source_entry_set_counters",
        "counter.object_set",
    ))
}

pub(in crate::compiler::oracle_grammar::lowering) fn activated_set(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<Lowered> {
    if !super::super::unannounced(announcement) {
        return None;
    }
    let effect =
        simple_creature_set(operation).or_else(|| controlled_creatures_with_keyword(operation))?;
    let activation = super::super::activation::fixed_activation(cost, limits)?;
    Some((
        crate::ability_spec::activated_effects(activation, Vec::new(), vec![effect], None),
        "activated.object_set_counters",
        "counter.object_set",
    ))
}

fn simple_creature_set(operation: &Operation) -> Option<EffectSpec> {
    let (
        ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter,
        },
        counter @ (crate::CounterKind::PlusOnePlusOne | crate::CounterKind::MinusOneMinusOne),
        amount,
    ) = placement(operation)?
    else {
        return None;
    };
    let selection = if let Some((mut selection, true)) = spell_program::controlled_pump_set(filter)
    {
        selection.exclude_source = true;
        selection
    } else {
        let selection = all_creatures_matching(filter)?;
        if selection.color.is_some() {
            return None;
        }
        selection
    };
    Some(EffectSpec::Primitive(EffectPrimitive::PlaceCountersOnSet {
        counter,
        amount,
        selection: selection.into(),
    }))
}

fn controlled_creatures_with_keyword(operation: &Operation) -> Option<EffectSpec> {
    let (
        ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: ObjectFilter::AllOf(filters),
        },
        counter @ (crate::CounterKind::PlusOnePlusOne | crate::CounterKind::MinusOneMinusOne),
        amount,
    ) = placement(operation)?
    else {
        return None;
    };
    if filters.len() != 3 {
        return None;
    }
    let mut creature = false;
    let mut controlled = false;
    let mut required_keyword = None;
    for filter in filters {
        match filter {
            ObjectFilter::CardType(CardType::Creature) if !creature => creature = true,
            ObjectFilter::ControlledBy(PlayerSet::One(AbilityController)) if !controlled => {
                controlled = true;
            }
            ObjectFilter::HasKeyword(keyword) if required_keyword.is_none() => {
                required_keyword = Some(super::super::super::keywords::granted_flag(keyword)?);
            }
            _ => return None,
        }
    }
    if !creature || !controlled || required_keyword.is_none() {
        return None;
    }
    let mut selector = crate::compiler_temporary_pump::opponents_creatures_selector();
    selector.controller = Some(EffectRecipient::AbilityController);
    Some(EffectSpec::Primitive(EffectPrimitive::PlaceCountersOnSet {
        counter,
        amount,
        selection: MagicCounterSetSelection {
            selector,
            required_keyword,
            explicit_simultaneous: false,
        },
    }))
}

fn all_creatures_matching(filter: &ObjectFilter) -> Option<crate::ObjectSetSelector> {
    let (selection, false, false) = spell_program::global_creatures(filter)? else {
        return None;
    };
    let selection = selection.unwrap_or_else(|| {
        let mut selection = crate::compiler_temporary_pump::opponents_creatures_selector();
        selection.controller = None;
        selection
    });
    (selection.controller != Some(EffectRecipient::OpponentsOfAbilityController))
        .then_some(selection)
}

fn counter_spell(effect: EffectSpec) -> Lowered {
    (
        spell_effects(Vec::new(), vec![effect], None),
        "spell.object_set_counters",
        "counter.object_set",
    )
}

pub(in crate::compiler::oracle_grammar::lowering) fn counter_colorless_creatures(
    operation: &Operation,
) -> Option<EffectSpec> {
    let Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients:
                ir::Recipients::Objects(ObjectSet::Zone {
                    scope: ZoneScope::Shared(EventZone::Battlefield),
                    kind: ObjectKind::Permanent,
                    filter: ObjectFilter::AllOf(filters),
                }),
            kind,
            amount: Constant(amount),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    if *amount <= 0
        || filters.len() != 3
        || !filters
            .iter()
            .any(|f| matches!(f, ObjectFilter::CardType(CardType::Creature)))
        || !filters.iter().any(|f| {
            matches!(
                f,
                ObjectFilter::ControlledBy(PlayerSet::One(AbilityController))
            )
        })
        || !filters.iter().any(|f| matches!(f, ObjectFilter::Colorless))
    {
        return None;
    }
    Some(EffectSpec::Primitive(
        crate::EffectPrimitive::PlaceCountersOnSet {
            counter: permanents::counter(kind)?,
            amount: *amount,
            selection: crate::compiler_temporary_pump::color_selector(
                crate::ManaColor::Colorless,
                false,
                Some(EffectRecipient::AbilityController),
            )
            .into(),
        },
    ))
}

pub(in crate::compiler::oracle_grammar::lowering) fn upkeep_per_creature(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if !super::super::unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::One(AbilityController),
            }
        )
    {
        return None;
    }
    let Operation::PutCountersEach {
        objects:
            ObjectSet::Zone {
                scope: ZoneScope::Shared(EventZone::Battlefield),
                kind: ObjectKind::Permanent,
                filter,
            },
        kind,
        amount:
            ir::Expr::ObjectProperty {
                object: ir::ObjectRef::Affected,
                property: ir::Property::Toughness,
                information: ir::Information::CurrentOrLastKnown,
            },
        up_to: false,
    } = operation
    else {
        return None;
    };
    let (mut selection, true) = spell_program::controlled_pump_set(filter)? else {
        return None;
    };
    selection.exclude_source = true;
    Some((
        crate::ability_spec::step_trigger_ast(
            crate::TriggerStep::Upkeep,
            crate::TriggerControllerScope::SourceController,
            crate::SourceTapCondition::Any,
            EffectSpec::PlaceCountersByObjectValue {
                counter: permanents::counter(kind)?,
                amount: crate::ObjectNumericValue::Toughness,
                selection,
            },
        ),
        "trigger.upkeep_per_creature_counters",
        "counter.per_object_value",
    ))
}
