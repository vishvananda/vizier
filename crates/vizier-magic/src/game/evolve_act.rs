//! The record of a keyword act that the resolution of an ability completes: a
//! creature evolved or trained (rules 702.100b and 702.149c) when the
//! resolution puts one or more +1/+1 counters on it, and a Vehicle became
//! crewed when a crew ability of it resolves (rule 702.122e).
//!
//! Work: none unless an ability of the pack watches an act. Else up to three
//! tests of the resolving ability and one pass over its own changes.

use vizier_content_magic::{CounterKind, TotalPowerCost};

use super::MagicEngine;
use crate::state::{MagicEventKind, ObjectReference, PerformedKeywordAction, StackAbilityState};

pub(super) fn resolved(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    changes: &[MagicEventKind],
) -> Option<MagicEventKind> {
    if !engine.pack.watches_object_acts() {
        return None;
    }
    let catalog = engine.pack.catalog();
    let definition = catalog.ability(ability.definition)?;
    if matches!(
        catalog.total_power_cost(definition),
        Some(TotalPowerCost::Crew(_))
    ) {
        let ObjectReference::Live(vehicle) = ability.source else {
            return None;
        };
        return super::object_act_triggers::performed(
            engine,
            PerformedKeywordAction::Crew,
            vehicle,
        );
    }
    let action = if vizier_content_magic::is_evolve_keyword(catalog, definition) {
        PerformedKeywordAction::Evolve
    } else if vizier_content_magic::is_training_keyword(catalog, definition) {
        PerformedKeywordAction::Train
    } else {
        return None;
    };
    let plus_one =
        super::source_counter::kind_id_from_runtime_tag(CounterKind::PlusOnePlusOne.runtime_tag())?;
    let creature = changes.iter().find_map(|change| {
        let MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            ..
        } = change
        else {
            return None;
        };
        (*kind == plus_one && after > before).then_some(*object)
    })?;
    // A counter that can't be put is planned here and dropped at its commit.
    if !super::forbidden_change::can_receive(engine.rules_query(), creature, plus_one) {
        return None;
    }
    super::object_act_triggers::performed(engine, action, creature)
}
