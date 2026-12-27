//! A choice among the types or colors that a permanent's text lists (CR
//! 607.2d). The modes are the listed values that the pack knows, with the
//! handles of the unrestricted choice of the same kind.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{BasicLandType, EntryValueKind, ListedTypes, SubtypeId};
use vizier_core::PlayerId;

use super::super::in_flight::InFlightAction;
use super::{MagicEngine, MagicOutcome, PendingModeDecision, card_type};
use crate::state::{Color, ModeId, TypedValue};

/// The printed words of the basic land types, in the order of their values.
const LAND_TYPES: [(&str, BasicLandType); 5] = [
    ("Plains", BasicLandType::Plains),
    ("Island", BasicLandType::Island),
    ("Swamp", BasicLandType::Swamp),
    ("Mountain", BasicLandType::Mountain),
    ("Forest", BasicLandType::Forest),
];

/// The printed words of the colors, in the order of `Color::ALL`.
const COLORS: [&str; 5] = ["White", "Blue", "Black", "Red", "Green"];

/// The listed words of a fixed vocabulary, with one handle for each value.
fn vocabulary(
    words: impl Iterator<Item = &'static str>,
    list: ListedTypes,
) -> Vec<(ModeId, String)> {
    (1..)
        .zip(words)
        .filter(|(_, word)| list.words().contains(word))
        .map(|(mode, word)| (ModeId(mode), word.to_owned()))
        .collect()
}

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
        ListedTypes::SpellCardTypes
        | ListedTypes::NoncreatureSpellCardTypes
        | ListedTypes::NoncreatureCardTypes => card_type::options(engine)
            .into_iter()
            .filter(|(_, name)| listed(name))
            .collect(),
        ListedTypes::IslandOrSwamp => vocabulary(LAND_TYPES.iter().map(|(word, _)| *word), list),
        ListedTypes::BlackOrRed => vocabulary(COLORS.into_iter(), list),
    }
}

/// Whether the value is one of the listed types.
pub(super) fn admits(engine: &MagicEngine, list: ListedTypes, value: &TypedValue) -> bool {
    let catalog = engine.pack.catalog();
    if let TypedValue::BasicLandType(chosen) = value {
        return list.quality() == EntryValueKind::BasicLandType
            && LAND_TYPES
                .iter()
                .any(|(word, land)| land == chosen && list.words().contains(word));
    }
    if let TypedValue::Color(chosen) = value {
        return list.quality() == EntryValueKind::Color
            && Color::ALL
                .iter()
                .zip(COLORS)
                .any(|(color, word)| color == chosen && list.words().contains(&word));
    }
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
    let value = match list {
        ListedTypes::Tribes => TypedValue::CreatureType(SubtypeId::from_index(index)),
        ListedTypes::SpellCardTypes
        | ListedTypes::NoncreatureSpellCardTypes
        | ListedTypes::NoncreatureCardTypes => card_type::answer(engine, modes)?,
        ListedTypes::IslandOrSwamp => {
            TypedValue::BasicLandType(LAND_TYPES.get(usize::try_from(index).ok()?)?.1)
        }
        ListedTypes::BlackOrRed => {
            TypedValue::Color(*Color::ALL.get(usize::try_from(index).ok()?)?)
        }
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
