//! Layers 4, 5 and 7b of the perpetual record of one card. Each change
//! applies at its timestamp among the effects of its layer (rule 613.7).
//! Layer 6 reads the record beside the other grants of the rules, and layer
//! 7c beside the counters.
//!
//! Work is the rows of one record.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{DefinitionCatalog, ManaColor};
use vizier_core::ObjectId;

use super::type_change::{apply_type_line, remove_card_types};
use super::{CurrentCharacteristics, MagicState, Timestamp};
use crate::state::perpetual::{self, ColorChange, TypeChange};
use crate::state::{Color, ContinuousLayer, PowerToughnessLayer};
use vizier_content_magic::CardTypeChangeMode;

#[derive(Debug, Clone, Copy)]
enum Change {
    Types(TypeChange),
    Colors(ColorChange),
    BasePower(super::GameInt),
    BaseToughness(super::GameInt),
}

/// The changes that a derivation has not applied yet, the next one last.
pub(super) struct Pending(Vec<(ContinuousLayer, Timestamp, Change)>);

impl Pending {
    /// The type changes of the record.
    pub(super) fn types(state: &MagicState, object: ObjectId) -> Self {
        Self::new(rows(state, object).map_or_else(Vec::new, |rows| {
            perpetual::type_changes(rows)
                .into_iter()
                .map(|(time, change)| (ContinuousLayer::Type, time, Change::Types(change)))
                .collect()
        }))
    }

    /// The base power and toughness changes of the record.
    pub(super) fn base_power_toughness(state: &MagicState, object: ObjectId) -> Self {
        let layer = ContinuousLayer::PowerToughness(PowerToughnessLayer::Set);
        Self::new(rows(state, object).map_or_else(Vec::new, |rows| {
            perpetual::base_power(rows)
                .map(|(time, power)| (layer, time, Change::BasePower(power)))
                .into_iter()
                .chain(
                    perpetual::base_toughness(rows)
                        .map(|(time, value)| (layer, time, Change::BaseToughness(value))),
                )
                .collect()
        }))
    }

    /// Every change of the layers that this owner applies.
    pub(super) fn all(state: &MagicState, object: ObjectId) -> Self {
        let mut changes = Self::types(state, object).0;
        changes.extend(Self::base_power_toughness(state, object).0);
        if let Some(rows) = rows(state, object) {
            changes.extend(
                perpetual::color_changes(rows)
                    .into_iter()
                    .map(|(time, change)| (ContinuousLayer::Color, time, Change::Colors(change))),
            );
        }
        Self::new(changes)
    }

    fn new(mut changes: Vec<(ContinuousLayer, Timestamp, Change)>) -> Self {
        // A stable order keeps the set of one time before its additions.
        changes.sort_by_key(|(layer, time, _)| (*layer, *time));
        changes.reverse();
        Self(changes)
    }

    /// Apply each change that precedes this place in layer and timestamp
    /// order. No timestamp takes the whole layer. Returns whether a change
    /// applied.
    pub(super) fn apply_before(
        &mut self,
        layer: ContinuousLayer,
        timestamp: Option<Timestamp>,
        catalog: &DefinitionCatalog,
        current: &mut CurrentCharacteristics,
    ) -> bool {
        let mut applied = false;
        while let Some(&(next, time, change)) = self.0.last()
            && (next < layer || next == layer && timestamp.is_none_or(|limit| time <= limit))
        {
            self.0.pop();
            apply(change, catalog, current);
            applied = true;
        }
        applied
    }
}

fn rows(state: &MagicState, object: ObjectId) -> Option<&[crate::state::DesignationState]> {
    state
        .objects()
        .get(object)
        .map(|object| object.designations.as_slice())
}

fn apply(change: Change, catalog: &DefinitionCatalog, current: &mut CurrentCharacteristics) {
    match change {
        Change::Types(TypeChange::SetCardTypes(types)) => {
            let types = types.into_iter().flatten().collect::<Vec<_>>();
            let removed = current
                .type_line
                .card_types
                .iter()
                .copied()
                .filter(|card_type| !types.contains(card_type))
                .collect::<Vec<_>>();
            apply_type_line(
                &mut current.type_line,
                &types,
                None,
                CardTypeChangeMode::RetainExisting,
                false,
            );
            // Only the subtypes of the new card types stay (rule 205.1a).
            remove_card_types(catalog, &mut current.type_line, &removed);
        }
        Change::Types(TypeChange::AddCardType(card_type)) => {
            apply_type_line(
                &mut current.type_line,
                &[card_type],
                None,
                CardTypeChangeMode::RetainExisting,
                false,
            );
        }
        Change::Types(TypeChange::AddSubtype(subtype)) => {
            // Only a creature or a kindred card has creature types (rule
            // 205.3d).
            let holds = ["Creature", "Kindred"].into_iter().any(|name| {
                catalog
                    .registries
                    .card_types
                    .id_for(name)
                    .is_some_and(|id| current.type_line.card_types.contains(&id))
            });
            if holds {
                apply_type_line(
                    &mut current.type_line,
                    &[],
                    Some(subtype),
                    CardTypeChangeMode::RetainExisting,
                    false,
                );
            }
        }
        Change::Colors(change) => apply_colors(change, current),
        Change::BasePower(power) => current.power = Some(power),
        Change::BaseToughness(toughness) => current.toughness = Some(toughness),
    }
}

pub(super) fn apply_colors(change: ColorChange, current: &mut CurrentCharacteristics) {
    if change.set {
        current.colors = vizier_content_magic::ColorSet::default();
    }
    for (color, _) in Color::ALL
        .into_iter()
        .zip(change.colors)
        .filter(|(_, on)| *on)
    {
        current.colors.insert(match color {
            Color::White => ManaColor::White,
            Color::Blue => ManaColor::Blue,
            Color::Black => ManaColor::Black,
            Color::Red => ManaColor::Red,
            Color::Green => ManaColor::Green,
        });
    }
}
