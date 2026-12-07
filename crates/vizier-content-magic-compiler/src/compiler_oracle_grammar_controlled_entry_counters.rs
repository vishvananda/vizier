//! A fixed source or target placement after a matching controlled entry.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{
    Lowered, Source, entry_matching::controlled_entry_qualifiers, first_target, single_operation,
    single_target, target_move, unannounced, without_presentation,
};
use crate::{
    AbilityAst, EffectRecipient, PermanentType, TargetSpecPredicate, TriggerControllerScope,
    TriggerSubject,
};

pub(in crate::compiler::oracle_grammar::lowering) fn lower(
    ability: &ir::Ability,
    source: Source<'_>,
) -> Option<Lowered> {
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = without_presentation(ability)
    else {
        return None;
    };
    let (exclude_source, qualifiers) = controlled_entry_qualifiers(event)?;
    let filter = observation(qualifiers)?;
    let mechanic = match source.label {
        None => "trigger.controlled_entry_counters",
        Some("Landfall")
            if !exclude_source
                && filter == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]) =>
        {
            "trigger.landfall_entry_counters"
        }
        Some("Alliance")
            if exclude_source
                && filter == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]) =>
        {
            "trigger.alliance_entry_counters"
        }
        _ => return None,
    };
    let (objects, counter, amount) =
        super::fixed_object_placement_operands(single_operation(body)?)?;
    let (targets, recipient, syntax) = if unannounced(announcement)
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
    {
        let syntax = match super::source_name_style(source) {
            super::SourceNameStyle::Generic => "trigger.controlled_entry_counter",
            super::SourceNameStyle::Full => "trigger.controlled_entry_counter_named",
            super::SourceNameStyle::Short => "trigger.controlled_entry_counter_short_named",
        };
        (Vec::new(), EffectRecipient::Source, syntax)
    } else if first_target(objects) {
        let target = super::entry_targets::lower(single_target(announcement)?)?;
        (
            vec![crate::ability_spec::one(target)],
            EffectRecipient::Target,
            "trigger.controlled_entry_target_counter",
        )
    } else {
        return None;
    };
    let kind = super::counter(counter).or_else(|| super::layer_six_keyword_counter(counter))?;
    let mut ast = crate::compiler_triggers::entry_target_counter::source_entry_effect(
        targets,
        super::effect(kind, amount, recipient),
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.subject = TriggerSubject::Any;
    trigger.object_filter = Some(filter);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.exclude_source = exclude_source;
    Some((ast, syntax, mechanic))
}

pub(in crate::compiler::oracle_grammar::lowering) fn observation<'a>(
    mut qualifiers: impl Iterator<Item = &'a ir::ObjectFilter>,
) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter as Filter;
    let first = qualifiers.next()?;
    let second = qualifiers.next();
    if qualifiers.next().is_some() {
        return None;
    }
    Some(match (first, second) {
        (Filter::CardType(kind), None) => {
            TargetSpecPredicate::PermanentTypes(vec![target_move::permanent_type(kind)?])
        }
        (Filter::Subtype(subtype), None) => {
            TargetSpecPredicate::PermanentSubtype(target_move::permanent_subtype(subtype)?)
        }
        (Filter::AnyOf(alternatives), None) if alternatives.len() > 1 => {
            let types = alternatives
                .iter()
                .map(|filter| match filter {
                    Filter::CardType(kind) => target_move::permanent_type(kind),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>();
            if let Some(types) = types {
                return Some(TargetSpecPredicate::PermanentTypes(types));
            }
            let subtypes = alternatives
                .iter()
                .map(|filter| match filter {
                    Filter::Subtype(subtype) => target_move::permanent_subtype(subtype),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            TargetSpecPredicate::PermanentSubtypes(subtypes)
        }
        (Filter::CardType(kind @ CardType::Creature), Some(Filter::Color(color)))
        | (Filter::Color(color), Some(Filter::CardType(kind @ CardType::Creature))) => {
            let color = super::super::color(color)?;
            if color == crate::ManaColor::Colorless {
                return None;
            }
            TargetSpecPredicate::PermanentTypeColors {
                card_types: vec![target_move::permanent_type(kind)?],
                colors: vec![color],
            }
        }
        _ => return None,
    })
}
