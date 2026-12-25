//! A choice among the types that a permanent's text lists (CR 607.2d). The
//! modes are the listed creature types or card types that the pack knows,
//! with the handles of the unrestricted choice of the same kind.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{EntryValueKind, ListedTypes, SubtypeId};
use vizier_core::PlayerId;

use super::super::in_flight::InFlightAction;
use super::{MagicEngine, MagicOutcome, PendingModeDecision, card_type};
use crate::state::{ModeId, TypedValue};

/// The offered modes and their printed words.
///
/// Work: one visit of the types of the pack, each against the list.
pub(in crate::game) fn options(engine: &MagicEngine, list: ListedTypes) -> Vec<(ModeId, String)> {
    let listed = |name: &str| list.words().contains(&name);
    match list {
        ListedTypes::Tribes => engine
            .pack
            .creature_types
            .iter()
            .filter_map(|id| {
                let entry = engine.pack.catalog().registries.subtypes.get(*id)?;
                listed(&entry.external_id)
                    .then(|| (ModeId(id.index() + 1), entry.external_id.clone()))
            })
            .collect(),
        ListedTypes::SpellCardTypes | ListedTypes::NoncreatureSpellCardTypes => {
            card_type::options(engine)
                .into_iter()
                .filter(|(_, name)| listed(name))
                .collect()
        }
    }
}

/// Whether the value is one of the listed types.
pub(super) fn admits(engine: &MagicEngine, list: ListedTypes, value: &TypedValue) -> bool {
    let catalog = engine.pack.catalog();
    let name = if let TypedValue::CreatureType(subtype) = value
        && list.quality() == EntryValueKind::CreatureType
    {
        catalog.registries.subtypes.get(*subtype)
    } else if let TypedValue::CardType(card_type) = value
        && list.quality() == EntryValueKind::CardType
    {
        catalog.registries.card_types.get(*card_type)
    } else {
        None
    };
    name.is_some_and(|entry| list.words().contains(&entry.external_id.as_str()))
}

pub(super) fn answer(
    engine: &MagicEngine,
    list: ListedTypes,
    modes: &[ModeId],
) -> Option<TypedValue> {
    let [mode] = modes else {
        return None;
    };
    let index = mode.0.checked_sub(1)?;
    let value = if list.quality() == EntryValueKind::CardType {
        card_type::answer(engine, modes)?
    } else {
        TypedValue::CreatureType(SubtypeId::from_index(index))
    };
    admits(engine, list, &value).then_some(value)
}

pub(super) fn pending(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    authority: PlayerId,
    list: ListedTypes,
) -> MagicOutcome {
    MagicOutcome::SuspendedModes(PendingModeDecision {
        allow_repetition: false,
        budget: None,
        id: cursor.decision,
        player: cursor.decision_player,
        authority,
        spell: cursor.subject.object(),
        expected_revision: cursor.decision_revision,
        minimum: 1,
        maximum: 1,
        modes: options(engine, list)
            .into_iter()
            .map(|(mode, _)| mode)
            .collect(),
    })
}
