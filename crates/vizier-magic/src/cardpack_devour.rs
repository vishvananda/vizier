//! Collect each separate printed devour instance from typed replacement programs.
use super::CardPack;
use vizier_content_magic::{
    AbilityDefId, DevourQuality, EntryExiledCards, EntryResult, StaticOperation,
};

/// What one replacement ability takes with the choice it asks as a permanent
/// enters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryTake {
    /// Sacrifice permanents for counters. A `multiplier` of `None` is the
    /// number of permanents that the ability took.
    Devour {
        multiplier: Option<u32>,
        quality: DevourQuality,
    },
    /// Reveal cards from the hand for counters.
    Amplify { multiplier: u32 },
    /// Exile cards from the graveyard, one or any number.
    Exile { cards: EntryExiledCards, one: bool },
}
impl CardPack {
    /// The numbers that entry operations of these abilities give without a
    /// question, with the counters for each unit.
    pub(crate) fn entry_results(&self, abilities: &[AbilityDefId]) -> Vec<(EntryResult, u32)> {
        abilities
            .iter()
            .filter_map(|id| {
                let ability = self.catalog.ability(*id)?;
                if let Some(StaticOperation::EntersCountingResult { result, each }) =
                    self.replacement_operation(ability)
                {
                    Some((result, each))
                } else {
                    None
                }
            })
            .collect()
    }

    /// The sacrifice and exile choices of the entry of a permanent with these
    /// abilities, in printed order.
    pub(crate) fn entry_takes(&self, abilities: &[AbilityDefId]) -> Vec<EntryTake> {
        abilities
            .iter()
            .filter_map(|id| {
                let ability = self.catalog.ability(*id)?;
                match self.replacement_operation(ability)? {
                    StaticOperation::Devour {
                        multiplier,
                        quality,
                    } => Some(EntryTake::Devour {
                        multiplier: Some(multiplier),
                        quality,
                    }),
                    StaticOperation::DevourPerDevoured => Some(EntryTake::Devour {
                        multiplier: None,
                        quality: DevourQuality::Creature,
                    }),
                    StaticOperation::EntersExilingCards { cards, one } => {
                        Some(EntryTake::Exile { cards, one })
                    }
                    _ => None,
                }
            })
            .collect()
    }
}
