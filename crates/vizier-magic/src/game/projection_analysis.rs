//! Analysis facts reuse the production visibility owner without action previews.

use super::{MagicEngine, PlayerId, ViewerProjection};
use crate::VisiblePermanentDefinition;
use crate::game::analysis_observation::{
    AnalysisCardSlot, AnalysisHandle, AnalysisIdentity, AnalysisKnownCard, AnalysisObservation,
    AnalysisPermanent, AnalysisPermanentFacts, AnalysisPlayer, AnalysisTurn, AnalysisZone,
    InvalidAnalysisViewer,
};
use crate::state::{ObjectRole, RegionScope, ZoneKind};

impl MagicEngine {
    /// Exports incomplete viewer-visible facts with snapshot-scoped identities.
    /// No private checkpoint or action-preview data is copied into this value.
    ///
    /// # Errors
    /// Returns `InvalidAnalysisViewer` for a viewer outside the selected game.
    pub fn observe_for_analysis(
        &self,
        viewer: PlayerId,
    ) -> Result<AnalysisObservation, InvalidAnalysisViewer> {
        if self.player(viewer).is_none() {
            return Err(InvalidAnalysisViewer);
        }
        let mut projection = ViewerProjection::new(viewer, 1);
        let mut facts = self
            .analysis_permanent_facts(viewer)
            .into_iter()
            .map(|(_, facts)| facts)
            .collect::<Vec<_>>();
        // Canonicalize only allowed facts before issuing IDs. Arena allocation,
        // hidden cards and incidental projection handles cannot affect them.
        facts.sort_unstable();
        let mut next_handle = 0_u64;
        let battlefield = facts
            .into_iter()
            .map(|facts| AnalysisPermanent {
                handle: next(&mut next_handle),
                facts,
            })
            .collect();
        let zones = self.analysis_zones(viewer, &mut next_handle);
        let mut players = self
            .project_players(viewer, &mut projection)
            .into_iter()
            .map(|player| AnalysisPlayer {
                id: player.id,
                life: player.life,
            })
            .collect::<Vec<_>>();
        players.sort_by_key(|player| player.id);
        let turn = self.project_turn();
        Ok(AnalysisObservation {
            cardpack_hash: self.pack.canonical_hash(),
            viewer,
            turn: AnalysisTurn {
                ordinal: turn.ordinal,
                active_player: turn.active_player,
                phase: turn.phase,
                step: turn.step,
            },
            players,
            battlefield,
            zones,
        })
    }

    pub(in crate::game) fn analysis_permanent_facts(
        &self,
        viewer: PlayerId,
    ) -> Vec<(vizier_core::ObjectId, AnalysisPermanentFacts)> {
        let mut projection = ViewerProjection::new(viewer, 1);
        let mut query = self.characteristic_query();
        self.project_battlefield(viewer, &mut projection, &mut query)
            .into_iter()
            .filter_map(|card| {
                let object = projection.resolve(card.handle)?;
                Some((object, self.analysis_permanent_fact(object, &card)?))
            })
            .collect::<Vec<_>>()
    }

    /// Complete analysis facts for an already viewer-projected permanent. The
    /// caller resolves `object` through the same projection that produced `card`.
    pub(in crate::game) fn analysis_permanent_fact(
        &self,
        object: vizier_core::ObjectId,
        card: &crate::VisiblePermanent,
    ) -> Option<AnalysisPermanentFacts> {
        let state = self.rules_query().object(object)?;
        let ObjectRole::Permanent(permanent) = &state.role else {
            return None;
        };
        let mut counters: Vec<_> = state
            .counters
            .iter()
            .map(|(kind, amount)| (*kind, amount.get()))
            .collect();
        counters.sort_unstable();
        let mut colors = card.colors.clone();
        colors.sort_unstable();
        Some(AnalysisPermanentFacts {
            identity: match card.definition {
                VisiblePermanentDefinition::Card(id) => AnalysisIdentity::Card(id),
                VisiblePermanentDefinition::Token(id) => AnalysisIdentity::Token(id),
                VisiblePermanentDefinition::FaceDown => AnalysisIdentity::Unknown,
            },
            owner: card.owner,
            controller: card.controller,
            tapped: card.tapped,
            phased_out: permanent.phased_out,
            face_down: card.face_down,
            damage: card.damage,
            power: card.power,
            toughness: card.toughness,
            counters,
            colors,
        })
    }

    fn analysis_zones(&self, viewer: PlayerId, next_handle: &mut u64) -> Vec<AnalysisZone> {
        let mut zones = self
            .active_game()
            .regions
            .iter()
            .filter_map(|(_, region)| {
                if !matches!(
                    region.kind,
                    ZoneKind::Hand
                        | ZoneKind::Library
                        | ZoneKind::Graveyard
                        | ZoneKind::Exile
                        | ZoneKind::Ante
                ) {
                    return None;
                }
                let owner = match region.scope {
                    RegionScope::Player(player) => Some(player),
                    RegionScope::Shared => None,
                    RegionScope::Team(_) | RegionScope::Flow(_) => return None,
                };
                let mut known = self
                    .visible_region_objects(region.id, viewer)
                    .into_iter()
                    .filter_map(|object| {
                        let state = self.rules_query().object(object)?;
                        // V1 uniformly omits face-down zone identities, including
                        // owner-only knowledge; it does not invent a face-up card.
                        if state.representation.card_like()?.face.face_down.is_some() {
                            return None;
                        }
                        Some((self.card_definition(object)?, self.owner(object)?))
                    })
                    .collect::<Vec<_>>();
                known.sort_unstable();
                Some((region.kind, owner, known, region.loose_objects.len()))
            })
            .collect::<Vec<_>>();
        zones.sort_unstable();
        zones
            .into_iter()
            .map(|(kind, owner, known, count)| {
                let mut cards = known
                    .into_iter()
                    .map(|(definition, owner)| {
                        AnalysisCardSlot::Known(AnalysisKnownCard {
                            handle: next(next_handle),
                            definition,
                            owner,
                        })
                    })
                    .collect::<Vec<_>>();
                cards.resize(count, AnalysisCardSlot::Unknown);
                AnalysisZone { kind, owner, cards }
            })
            .collect()
    }
}

fn next(value: &mut u64) -> AnalysisHandle {
    *value += 1;
    AnalysisHandle(*value)
}

#[cfg(test)]
#[path = "analysis_observation_tests.rs"]
mod tests;
