//! Static modifiers whose scale comes from a typed count.

use oracle_ir::counter::{CounterKind as GrammarCounter, CounterName};
use oracle_ir_grammar::model::ir;

use crate::{CounterKind, StaticPermanentSelector};

use super::{Lowered, attached_effects::scaled_stats, permanents};
use ir::{Expr, ObjectRef, ObjectSet, PlayerRef, PlayerSet, Recipients};

pub(super) fn source(changes: &[ir::Change]) -> Option<Lowered> {
    if let Some((power, toughness, counted)) = scaled_stats(changes, |expr| {
        let Expr::CountObjects(objects) = expr else {
            return None;
        };
        permanents::battlefield_selector(objects)
    }) {
        return crate::compiler_selected_count::other_controlled_subtype_pump(
            crate::compiler_count_scaled::source_creature_selector(),
            counted,
            power,
            toughness,
        );
    }
    let (power, toughness, counter) = scaled_stats(changes, |expr| {
        let (recipients, kind) = counted_counters(expr)?;
        if !matches!(
            recipients,
            Recipients::Players(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        ) {
            return None;
        }
        match kind {
            GrammarCounter::Named(CounterName::PoisonCounter) => Some(CounterKind::Poison),
            _ => None,
        }
    })?;
    Some(crate::compiler_opponent_counter_pump::opponent_counter_pump(counter, power, toughness))
}

pub(super) fn battlefield(
    selector: StaticPermanentSelector,
    changes: &[ir::Change],
    printed_clause: Option<&str>,
) -> Option<Lowered> {
    if let Some((power, toughness, color)) = scaled_stats(changes, |expr| {
        let Expr::CountManaSymbols { objects, colors } = expr else {
            return None;
        };
        let [color] = colors.as_slice() else {
            return None;
        };
        matches!(objects.as_ref(), ObjectSet::One(ObjectRef::Affected)).then_some(())?;
        super::color(color)
    }) {
        return Some(crate::compiler_chroma::subject_mana_cost_pump(
            selector,
            color,
            power,
            toughness,
            printed_clause.is_some_and(|clause| clause.starts_with("Chroma — ")),
        ));
    }
    if selector != crate::compiler_static_selected::global_creature_selector() {
        return None;
    }
    let (power, toughness, counter) = scaled_stats(changes, |expr| {
        let (recipients, kind) = counted_counters(expr)?;
        matches!(
            recipients,
            Recipients::Objects(ObjectSet::One(ObjectRef::Source))
        )
        .then_some(())?;
        permanents::counter(kind)
    })?;
    Some(
        crate::compiler_static_power_toughness::global_source_counter_pump(
            counter, power, toughness,
        ),
    )
}

fn counted_counters(expr: &Expr) -> Option<(&Recipients, &GrammarCounter)> {
    let Expr::CountCounters {
        recipients,
        kind: Some(kind),
        information: ir::Information::CurrentOrLastKnown,
    } = expr
    else {
        return None;
    };
    Some((recipients, kind))
}
