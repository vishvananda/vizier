//! Fixed counter proposals made at the start of the controller's steps.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{one, step_trigger_spec, trigger_ast, trigger_ast_with_targets};
use crate::{
    CounterKind, EffectPrimitive, EffectRecipient, EffectSpec, MagicCounterSetSelection,
    ObjectSetSelector, PlayerCounterRecipients, SourceTapCondition, TriggerControllerScope,
    TriggerStep,
};

use super::super::{Lowered, color, first_target, single_target, spell_program, unannounced};
use super::{
    effect, entry_targets, fixed_object_placement_operands, layer_six_keyword_counter,
    source_change,
};

pub(in crate::compiler::oracle_grammar::lowering) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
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
        ir::TurnPoint::CombatBegins => TriggerStep::BeginningOfCombat,
        ir::TurnPoint::EndStepBegins => TriggerStep::End,
        _ => return None,
    };
    let trigger = || {
        step_trigger_spec(
            step,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
        )
    };
    let step_ast = |effect| trigger_ast(trigger(), vec![effect]);
    if unannounced(announcement)
        && let Some(effect) = controller_poison(operation)
    {
        return Some((
            step_ast(effect),
            "trigger.step_controller_counters",
            "counter.fixed_step",
        ));
    }
    let (objects, counter, amount) = fixed_object_placement_operands(operation)?;
    let counter = super::counter(counter).or_else(|| layer_six_keyword_counter(counter))?;
    if first_target(objects) {
        let target = one(entry_targets::lower(single_target(announcement)?)?);
        return Some((
            trigger_ast_with_targets(
                trigger(),
                vec![target],
                vec![effect(counter, amount, EffectRecipient::Target)],
            ),
            "trigger.step_target_counters",
            "counter.fixed_step",
        ));
    }
    if !unannounced(announcement) {
        return None;
    }
    if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        return Some((
            step_ast(source_change(counter, amount)),
            "trigger.step_add_source_counter",
            "counter.change_source",
        ));
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let selection = creature_population(filter)?;
    Some((
        step_ast(EffectSpec::Primitive(EffectPrimitive::PlaceCountersOnSet {
            counter,
            amount,
            selection: MagicCounterSetSelection {
                selector: selection,
                required_keyword: None,
                explicit_simultaneous: true,
            },
        })),
        "trigger.step_set_counters",
        "counter.fixed_step_set",
    ))
}

fn controller_poison(operation: &ir::Operation) -> Option<EffectSpec> {
    use oracle_ir::counter::{CounterKind::Named, CounterName::PoisonCounter};

    let ir::Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients:
                ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            kind: Named(PoisonCounter),
            amount: ir::Expr::Constant(amount),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    (u32::try_from(*amount).ok()? > 0).then_some(EffectSpec::Primitive(
        EffectPrimitive::ApplyPlayerCounters {
            counter: CounterKind::Poison,
            amount: *amount,
            recipients: PlayerCounterRecipients::AbilityController,
        },
    ))
}

fn creature_population(filter: &ir::ObjectFilter) -> Option<ObjectSetSelector> {
    use ir::ObjectFilter as Filter;

    if let Some((mut selector, exclude_source)) = spell_program::controlled_pump_set(filter) {
        selector.exclude_source = exclude_source;
        return Some(selector);
    }
    if let Filter::AllOf(filters) = filter
        && let [
            Filter::CardType(CardType::Creature),
            Filter::Not(color_filter),
        ] = filters.as_slice()
        && let Filter::Color(excluded) = color_filter.as_ref()
    {
        return Some(crate::compiler_temporary_pump::color_selector(
            color(excluded)?,
            true,
            None,
        ));
    }
    let (selector, false, false) = spell_program::global_creatures(filter)? else {
        return None;
    };
    let selector = selector.unwrap_or_else(|| {
        let mut selector = crate::compiler_temporary_pump::opponents_creatures_selector();
        selector.controller = None;
        selector
    });
    if selector.controller == Some(EffectRecipient::NotAbilityController) {
        return None;
    }
    Some(selector)
}
