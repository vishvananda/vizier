//! Locate the primitive captured by a history marker. Marker payloads are not
//! primitive evidence. Production links them through staged release events to
//! the original event; replay must capture after those releases, not earlier.

#![forbid(clippy::wildcard_enum_match_arm)]
use crate::recipient::history::MAX_HISTORY_RECORDS;
use crate::state::{
    CauseRef, CharacteristicRules, CommittedEvent, MagicEventKind, MagicState, RulesSource,
};

/// The event whose facts the marker at `index` carries. The state stands before
/// the marker and after every release of that event.
pub(super) fn source_for_marker<'events>(
    content: (&MagicState, &crate::CardPack, &CharacteristicRules),
    events: &'events [CommittedEvent],
    index: usize,
) -> Option<&'events CommittedEvent> {
    let marker = events.get(index)?;
    if !matches!(
        marker.kind,
        MagicEventKind::RulesHistoryChanged { .. } | MagicEventKind::RulesHistoryAppended { .. }
    ) || marker.provenance.source != RulesSource::Rule(super::turn_history::RULES_HISTORY)
        || !events[..=index]
            .windows(2)
            .all(|pair| pair[0].sequence < pair[1].sequence)
    {
        return None;
    }
    let mut current = marker;
    for _ in 0..MAX_HISTORY_RECORDS {
        let parent = current
            .provenance
            .parent
            .or(match current.provenance.cause {
                CauseRef::Event(sequence) => Some(sequence),
                CauseRef::Command(_) | CauseRef::Rule(_) | CauseRef::Action(_) => None,
            })?;
        if parent >= current.sequence {
            return None;
        }
        let position = events[..index]
            .binary_search_by_key(&parent, |event| event.sequence)
            .ok()?;
        current = &events[position];
        if current.provenance.transaction != marker.provenance.transaction {
            return None;
        }
        if records_history(content, &current.kind) {
            return Some(current);
        }
    }
    None
}

/// Whether the event writes history at this state. The producer answers, so a
/// new kind of fact cannot be missing here.
pub(super) fn records_history(
    (state, pack, rules): (&MagicState, &crate::CardPack, &CharacteristicRules),
    event: &MagicEventKind,
) -> bool {
    super::turn_history::observations(state, pack, rules, event)
        .is_ok_and(|observed| !observed.is_empty())
}
