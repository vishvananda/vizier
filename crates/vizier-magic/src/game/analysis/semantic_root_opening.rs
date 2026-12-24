//! Separate the synthetic opening's hidden cards, public witnesses and hands.
use std::collections::{BTreeMap, VecDeque};

use super::{HiddenConjuredCards, Row, SemanticRootHypothesis};
use crate::state::ZoneKind;
use crate::{MagicEngine, SimulationError};
use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

pub(super) struct OpeningWitnesses {
    pub(super) public: BTreeMap<PlayerId, VecDeque<ObjectId>>,
    pub(super) hands: Vec<(PlayerId, ObjectId)>,
}

pub(super) fn witnesses(
    engine: &MagicEngine,
    ids: &[PlayerId],
    rows: &[Row<'_>],
    spells: &[Row<'_>],
    hypothesis: &SemanticRootHypothesis,
    hidden_conjure: &HiddenConjuredCards,
) -> Result<OpeningWitnesses, SimulationError> {
    let mut result = OpeningWitnesses {
        public: BTreeMap::new(),
        hands: Vec::new(),
    };
    for &player in ids {
        let library = engine.objects_in(engine.location(ZoneKind::Library, Some(player)));
        let hidden = (0..hypothesis.libraries[&player].len())
            .filter(|index| !hidden_conjure.contains(player, ZoneKind::Library, *index))
            .count();
        let hand = (0..hypothesis.hands[&player].len())
            .filter(|index| !hidden_conjure.contains(player, ZoneKind::Hand, *index))
            .count();
        let public = rows
            .iter()
            .chain(spells)
            .filter(|row| row.owner == player)
            .map(|row| definitions(&engine.pack, row, hypothesis).map(|values| values.len()))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .sum::<usize>();
        result.public.insert(
            player,
            library[hidden..hidden + public].iter().copied().collect(),
        );
        result.hands.extend(
            library[hidden + public..hidden + public + hand]
                .iter()
                .map(|card| (player, *card)),
        );
    }
    Ok(result)
}

/// Each deck bottom to top: known library, public witnesses, then known hand.
pub(super) fn decks(
    pack: &crate::CardPack,
    ids: &[PlayerId],
    rows: &[Row<'_>],
    spells: &[Row<'_>],
    hypothesis: &SemanticRootHypothesis,
    hidden_conjure: &HiddenConjuredCards,
) -> Result<Vec<(PlayerId, Vec<CardDefId>)>, SimulationError> {
    ids.iter()
        .copied()
        .map(|player| {
            let mut deck = hypothesis.libraries[&player]
                .iter()
                .enumerate()
                .rev()
                .filter(|(index, _)| !hidden_conjure.contains(player, ZoneKind::Library, *index))
                .map(|(_, definition)| *definition)
                .collect::<Vec<_>>();
            for row in rows.iter().chain(spells).filter(|row| row.owner == player) {
                deck.extend(definitions(pack, row, hypothesis)?);
            }
            deck.extend(
                hypothesis.hands[&player]
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| !hidden_conjure.contains(player, ZoneKind::Hand, *index))
                    .map(|(_, definition)| *definition),
            );
            Ok((player, deck))
        })
        .collect()
}

/// A mutated row contains every printed physical face, not just the top card.
pub(super) fn definitions(
    pack: &crate::CardPack,
    row: Row<'_>,
    hypothesis: &SemanticRootHypothesis,
) -> Result<Vec<CardDefId>, SimulationError> {
    if let Some(pair) = super::melded::pair(pack, row)? {
        return Ok(pair.parts.to_vec());
    }
    if let Some(parts) = super::mutated::parts(row) {
        return parts
            .iter()
            .map(|part| {
                part.card_definition()
                    .ok_or(SimulationError::IncompleteKnowledge)
            })
            .collect();
    }
    // A token in a zone comes from no deck.
    if row.representation.is_token() {
        return Ok(Vec::new());
    }
    Ok(vec![
        row.representation
            .card_definition()
            .or_else(|| hypothesis.opaque_cards.get(&row.handle).copied())
            .ok_or(SimulationError::IncompleteKnowledge)?,
    ])
}
