//! Companion eligibility reads starting-deck definitions, never live zones.

use std::collections::BTreeSet;

use vizier_content_magic::{
    AbilityKind, CardDefId, CardNameId, CardTypeId, CompanionCondition, Layout, ManaSymbol,
    SubtypeId,
};

use super::CardPack;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionDeckError {
    InvalidDefinition(CardDefId),
    InvalidCharacteristics(CardDefId),
    DeckSizeOverflow,
}

struct DeckCard<'a> {
    names: BTreeSet<CardNameId>,
    types: BTreeSet<CardTypeId>,
    subtypes: BTreeSet<SubtypeId>,
    symbols: Vec<&'a ManaSymbol>,
    mana_value: i64,
    activated: bool,
}

impl CardPack {
    /// Test one printed companion condition against the complete starting main
    /// deck. Supply the format's minimum size, not the submitted deck's size.
    ///
    /// This does not choose or reveal a companion, or consume its special
    /// action. Callers must validate eligibility before revealing a choice.
    ///
    /// # Errors
    ///
    /// Rejects unknown definitions, incomplete catalog characteristics, and
    /// overflow in the format minimum plus an additional-card requirement.
    pub fn companion_deck_satisfies(
        &self,
        condition: &CompanionCondition,
        starting_main: &[CardDefId],
        format_minimum: usize,
    ) -> Result<bool, CompanionDeckError> {
        let cards = starting_main
            .iter()
            .map(|id| self.companion_deck_card(*id))
            .collect::<Result<Vec<_>, _>>()?;
        let nonlands = || {
            cards.iter().filter(|card| {
                !self
                    .core_types
                    .land
                    .is_some_and(|land| card.types.contains(&land))
            })
        };
        let permanent = |card: &&DeckCard<'_>| {
            self.core_types
                .permanent
                .iter()
                .flatten()
                .any(|kind| card.types.contains(kind))
        };
        Ok(match condition {
            CompanionCondition::EvenManaValues => cards.iter().all(|card| card.mana_value % 2 == 0),
            CompanionCondition::NoRepeatedManaSymbol => cards.iter().all(|card| {
                card.symbols.iter().enumerate().all(|(index, symbol)| {
                    !card.symbols[..index]
                        .iter()
                        .any(|earlier| same_symbol(earlier, symbol))
                })
            }),
            CompanionCondition::CreatureSubtypes => cards.iter().all(|card| {
                !self
                    .core_types
                    .creature
                    .is_some_and(|kind| card.types.contains(&kind))
                    || self
                        .core_types
                        .companion_creature_subtypes
                        .iter()
                        .flatten()
                        .any(|kind| card.subtypes.contains(kind))
            }),
            CompanionCondition::MinimumNonlandManaValue(minimum) => {
                nonlands().all(|card| card.mana_value >= i64::from(*minimum))
            }
            CompanionCondition::MaximumPermanentManaValue(maximum) => cards
                .iter()
                .filter(permanent)
                .all(|card| card.mana_value <= i64::from(*maximum)),
            CompanionCondition::DistinctNonlandNames => {
                let mut names = BTreeSet::new();
                nonlands().all(|card| card.names.iter().all(|name| names.insert(*name)))
            }
            CompanionCondition::OddNonlandManaValues => {
                nonlands().all(|card| card.mana_value % 2 == 1)
            }
            CompanionCondition::CommonNonlandCardType => {
                let mut nonlands = nonlands();
                match nonlands.next() {
                    None => true,
                    Some(first) => {
                        let mut common = first.types.clone();
                        for card in nonlands {
                            common.retain(|kind| card.types.contains(kind));
                        }
                        !common.is_empty()
                    }
                }
            }
            CompanionCondition::AdditionalStartingCards(extra) => {
                let extra =
                    usize::try_from(*extra).map_err(|_| CompanionDeckError::DeckSizeOverflow)?;
                let minimum = format_minimum
                    .checked_add(extra)
                    .ok_or(CompanionDeckError::DeckSizeOverflow)?;
                starting_main.len() >= minimum
            }
            CompanionCondition::PermanentsHaveActivatedAbilities => {
                cards.iter().filter(permanent).all(|card| card.activated)
            }
        })
    }

    fn companion_deck_card(&self, id: CardDefId) -> Result<DeckCard<'_>, CompanionDeckError> {
        let invalid = || CompanionDeckError::InvalidCharacteristics(id);
        let card = self
            .catalog
            .card(id)
            .ok_or(CompanionDeckError::InvalidDefinition(id))?;
        let faces = if card.layout == Layout::Split {
            self.split_halves(id).ok_or_else(invalid)?.to_vec()
        } else {
            vec![card.default_face]
        };
        let mut result = DeckCard {
            names: BTreeSet::new(),
            types: BTreeSet::new(),
            subtypes: BTreeSet::new(),
            symbols: Vec::new(),
            mana_value: 0,
            activated: false,
        };
        for id in faces {
            let face = self.catalog.face(id).ok_or_else(invalid)?;
            result.names.insert(face.name);
            let mut type_line = face.type_line.clone();
            vizier_content_magic::apply_changeling(&self.catalog, &mut type_line, &face.keywords);
            vizier_content_magic::apply_defined_subtypes(
                &self.catalog,
                &face.abilities,
                &mut type_line,
            );
            result.types.extend(type_line.card_types);
            result.subtypes.extend(type_line.subtypes);
            result.symbols.extend(
                &self
                    .catalog
                    .cost(face.mana_cost)
                    .ok_or_else(invalid)?
                    .symbols,
            );
            result.mana_value = result
                .mana_value
                .checked_add(
                    self.catalog
                        .face_mana_value(face.id, 0)
                        .ok_or_else(invalid)?,
                )
                .ok_or_else(invalid)?;
            result.activated |= face.abilities.iter().any(|ability| {
                self.catalog
                    .ability(*ability)
                    .is_some_and(|ability| ability.kind == AbilityKind::Activated)
            });
        }
        Ok(result)
    }
}

// The two orientations of one hybrid symbol denote the same mana symbol.
fn same_symbol(left: &ManaSymbol, right: &ManaSymbol) -> bool {
    match (left, right) {
        (ManaSymbol::Hybrid(a, b), ManaSymbol::Hybrid(c, d)) => {
            (a == c && b == d) || (a == d && b == c)
        }
        _ => left == right,
    }
}

#[cfg(test)]
#[path = "cardpack_companion_tests.rs"]
pub(super) mod tests;
