//! The record that a creature evolved (rule 702.100b): the resolution of an
//! evolve ability puts one or more +1/+1 counters on it.
//!
//! Work: none unless an ability of the pack watches an act. Else one test of the
//! resolving ability and one pass over its own changes.

use vizier_content_magic::CounterKind;

use super::MagicEngine;
use crate::state::{MagicEventKind, PerformedKeywordAction, StackAbilityState};

pub(super) fn evolved(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    changes: &[MagicEventKind],
) -> Option<MagicEventKind> {
    if !engine.pack.watches_object_acts() {
        return None;
    }
    let catalog = engine.pack.catalog();
    let definition = catalog.ability(ability.definition)?;
    if !vizier_content_magic::is_evolve_keyword(catalog, definition) {
        return None;
    }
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
    super::object_act_triggers::performed(engine, PerformedKeywordAction::Evolve, creature)
}
