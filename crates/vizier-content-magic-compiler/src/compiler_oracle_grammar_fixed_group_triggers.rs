//! Bind fixed group modifiers to straightforward source triggers.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectDuration, EffectRecipient, MagicCharacteristicSetRelation,
    MagicCharacteristicSetSelection, NumberExpr, TargetSpecPredicate, TriggerControllerScope,
    compiler_temporary_pump,
};

use super::super::{Lowered, color, is_source_entry, target_move, zone_triggers};

pub(super) fn lower(
    event: &ir::EventSpec,
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<Lowered> {
    use ir::{Change, Expr::Constant, ObjectRef::Source};
    let owner = if matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(Source),
        }
    ) {
        Trigger::Attack
    } else if is_source_entry(event) {
        Trigger::Entry
    } else if zone_triggers::is_source_death(event) {
        Trigger::Death
    } else if matches!(
        event,
        ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            ..
        }
    ) {
        Trigger::Cast
    } else {
        return None;
    };
    let (values, keyword, mechanic) = match changes {
        [
            Change::Pump {
                power: Constant(power),
                toughness: Constant(toughness),
            },
        ] => (
            [*power, *toughness],
            None,
            "continuous.object_set_power_toughness_until_end_of_turn",
        ),
        [
            Change::Pump {
                power: Constant(power),
                toughness: Constant(toughness),
            },
            Change::GrantKeyword(keyword),
        ] => (
            [*power, *toughness],
            Some(super::super::super::keywords::granted_flag(keyword)?),
            "continuous.object_set_power_toughness_until_end_of_turn",
        ),
        [Change::GrantKeyword(keyword)] => (
            [0, 0],
            Some(super::super::super::keywords::granted_flag(keyword)?),
            "continuous.object_set_keyword_until_end_of_turn",
        ),
        _ => return None,
    };
    let effect = compiler_temporary_pump::object_set_effect(
        affected_group(objects)?,
        values.map(NumberExpr::Constant),
        keyword,
    );
    let (mut ast, syntax) = match owner {
        Trigger::Attack => (
            crate::ability_spec::trigger_ast_with_duration(
                crate::compiler_triggers::source_attack_draw::source_attack_trigger(),
                vec![effect],
                Some(EffectDuration::UntilEndOfTurn),
            ),
            "trigger.source_attack_object_set_eot",
        ),
        Trigger::Entry => (
            crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]),
            "trigger.source_entry_object_set_eot",
        ),
        Trigger::Death => (
            crate::compiler_triggers::source_death_trigger_ast(effect),
            "trigger.source_death_object_set_eot",
        ),
        Trigger::Cast => {
            let (filter, scope) = cast_filter(event)?;
            (
                crate::compiler_triggers::spell_cast_pump::until_end_of_turn(filter, scope, effect),
                "trigger.spell_cast_object_set_eot",
            )
        }
    };
    let AbilityAst::TriggeredEffects { duration, .. } = &mut ast else {
        return None;
    };
    *duration = Some(EffectDuration::UntilEndOfTurn);
    Some((ast, syntax, mechanic))
}

enum Trigger {
    Attack,
    Entry,
    Death,
    Cast,
}

fn cast_filter(event: &ir::EventSpec) -> Option<(TargetSpecPredicate, TriggerControllerScope)> {
    use ir::{EventSpec, ObjectFilter, ObjectRef, ObjectSet, PlayerRef, PlayerSet, Recipients};

    if let EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: PlayerSet::One(PlayerRef::AbilityController),
        spells: ObjectFilter::TargetsAny(targets),
    } = event
        && matches!(
            targets.as_ref(),
            Recipients::Objects(ObjectSet::One(ObjectRef::Source))
        )
    {
        return Some((
            TargetSpecPredicate::SpellTargetingSource,
            TriggerControllerScope::SourceController,
        ));
    }
    super::super::cast_observers::cast_filter(event)
}

fn affected_group(objects: &ir::ObjectSet) -> Option<MagicCharacteristicSetSelection> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let filters = match filter {
        Filter::AllOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let mut creature = false;
    let mut subtype = None;
    let mut controller = None;
    let mut filter_color = None;
    let mut attacking = false;
    let mut exclude_source = false;
    for filter in filters {
        match filter {
            Filter::CardType(CardType::Creature) if !creature => creature = true,
            Filter::Subtype(kind) if subtype.is_none() => {
                subtype = Some(target_move::permanent_subtype(kind)?);
            }
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                if controller.is_none() =>
            {
                controller = Some(EffectRecipient::AbilityController);
            }
            Filter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
                if controller.is_none() =>
            {
                controller = Some(EffectRecipient::OpponentsOfAbilityController);
            }
            Filter::Color(kind) if filter_color.is_none() => filter_color = Some(color(kind)?),
            Filter::Attacking if !attacking => attacking = true,
            Filter::Not(other)
                if !exclude_source
                    && matches!(other.as_ref(), Filter::SameObject(ObjectRef::Source)) =>
            {
                exclude_source = true;
            }
            _ => return None,
        }
    }
    if !creature && subtype.is_none() {
        return None;
    }
    let selector = if controller.is_some() || subtype.is_some() {
        let mut selector = compiler_temporary_pump::opponents_creatures_selector();
        if !creature {
            selector.permanent_types.clear();
        }
        selector.required_subtypes.extend(subtype);
        selector.controller = controller;
        Some(selector)
    } else {
        None
    };
    Some(MagicCharacteristicSetSelection {
        color: filter_color,
        attacking,
        blocking: false,
        exclude_source,
        selector,
        relation: MagicCharacteristicSetRelation::Any,
    })
}
