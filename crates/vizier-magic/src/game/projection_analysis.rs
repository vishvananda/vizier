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
    ///
    /// # Panics
    /// Panics if the seat ring refers to a missing player or if memo verification
    /// finds a discrepancy with the reference projection.
    pub fn observe_for_analysis(
        &self,
        viewer: PlayerId,
    ) -> Result<AnalysisObservation, InvalidAnalysisViewer> {
        if self.player(viewer).is_none() {
            return Err(InvalidAnalysisViewer);
        }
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
        let ring = &self.active_game().player_ring;
        let mut players = Vec::with_capacity(ring.len());
        for &id in ring {
            let state = self.player(id).expect("player ring invariant");
            players.push(AnalysisPlayer {
                id,
                life: state.life.get(),
            });
        }
        players.sort_by_key(|player| player.id);
        let turn = self.project_turn();
        let obs = AnalysisObservation {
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
        };
        if crate::state::verifying_memos() {
            let mut slow_proj = ViewerProjection::new(viewer, 1);
            let mut slow_players = self
                .project_players(viewer, &mut slow_proj)
                .into_iter()
                .map(|p| AnalysisPlayer {
                    id: p.id,
                    life: p.life,
                })
                .collect::<Vec<_>>();
            slow_players.sort_by_key(|p| p.id);
            assert_eq!(obs.players, slow_players, "fast analysis players mismatch");
        }
        Ok(obs)
    }

    fn try_static_free_analysis_permanent_facts(
        &self,
    ) -> Option<Vec<(vizier_core::ObjectId, AnalysisPermanentFacts)>> {
        if self.in_flight.is_some() {
            return None;
        }
        let rules_query = self.rules_query();
        if !rules_query.has_static_free_battlefield() {
            return None;
        }
        let game = self.state.active_game_id();
        let pt_effects = crate::state::summarize_pure_layer7_pt_effects(
            &self.state,
            game,
            &self.characteristic_rules,
        )?;
        let anthems: smallvec::SmallVec<[crate::state::Layer7Anthem; 4]> =
            self.state.with_layer7_anthems(
                game,
                self.pack.catalog(),
                &self.characteristic_rules,
                smallvec::SmallVec::from_slice,
            )?;
        let battlefield = self.objects_in(self.location(ZoneKind::Battlefield, None));
        let mut out = Vec::with_capacity(battlefield.len());
        for &object in battlefield {
            let state = rules_query.object(object)?;
            let ObjectRole::Permanent(permanent) = &state.role else {
                continue;
            };
            if permanent.phased_out {
                return None;
            }
            let (face, _) = rules_query.plain_static_free_face(object)?;
            let (power, toughness) = match (&face.power, &face.toughness) {
                (
                    Some(vizier_content_magic::NumberExpr::Constant(p)),
                    Some(vizier_content_magic::NumberExpr::Constant(t)),
                ) => {
                    let mut p = *p;
                    let mut t = *t;
                    for anthem in &anthems {
                        if anthem.matches(
                            object,
                            permanent.base_controller,
                            &face.type_line,
                            face.colors,
                        ) {
                            p = p.checked_add(anthem.dp)?;
                            t = t.checked_add(anthem.dt)?;
                        }
                    }
                    for eff in &pt_effects {
                        if eff.target == object {
                            p = p.checked_add(eff.dp)?;
                            t = t.checked_add(eff.dt)?;
                        }
                    }
                    (Some(p), Some(t))
                }
                (None, None) => (None, None),
                _ => return None,
            };
            let mut colors = Vec::new();
            for color in [
                vizier_content_magic::ManaColor::White,
                vizier_content_magic::ManaColor::Blue,
                vizier_content_magic::ManaColor::Black,
                vizier_content_magic::ManaColor::Red,
                vizier_content_magic::ManaColor::Green,
            ] {
                if face.colors.contains(color) {
                    colors.push(color);
                }
            }
            colors.sort_unstable();
            out.push((
                object,
                AnalysisPermanentFacts {
                    identity: AnalysisIdentity::Card(face.card),
                    owner: self.owner(object)?,
                    controller: permanent.base_controller,
                    tapped: permanent.tapped,
                    phased_out: false,
                    face_down: false,
                    damage: permanent.damage.marked.get(),
                    power,
                    toughness,
                    counters: Vec::new(),
                    colors,
                },
            ));
        }
        Some(out)
    }

    pub(in crate::game) fn analysis_permanent_facts(
        &self,
        viewer: PlayerId,
    ) -> Vec<(vizier_core::ObjectId, AnalysisPermanentFacts)> {
        if let Some(fast) = self.try_static_free_analysis_permanent_facts() {
            if crate::state::verifying_memos() {
                let mut projection = ViewerProjection::new(viewer, 1);
                let mut query = self.characteristic_query();
                let slow = self
                    .project_battlefield(viewer, &mut projection, &mut query)
                    .into_iter()
                    .filter_map(|card| {
                        let object = projection.resolve(card.handle)?;
                        Some((object, self.analysis_permanent_fact(object, &card)?))
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    fast, slow,
                    "static-free analysis_permanent_facts disagreed with full projection"
                );
            }
            return fast;
        }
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
        let viewer_has_grants = self
            .active_game()
            .knowledge
            .viewers
            .get(&viewer)
            .is_some_and(|k| {
                !k.region_grants.is_empty()
                    || !k.object_grants.is_empty()
                    || !k.component_grants.is_empty()
            });
        let no_shown_card = crate::game::mode_chooser::shown_card(self, viewer).is_none();
        let regions = &self.active_game().regions;
        let mut zones = Vec::with_capacity(regions.len());
        for (_, region) in regions.iter() {
            if !matches!(
                region.kind,
                ZoneKind::Hand
                    | ZoneKind::Library
                    | ZoneKind::Graveyard
                    | ZoneKind::Exile
                    | ZoneKind::Ante
            ) {
                continue;
            }
            let owner = match region.scope {
                RegionScope::Player(player) => Some(player),
                RegionScope::Shared => None,
                RegionScope::Team(_) | RegionScope::Flow(_) => continue,
            };
            let definitely_hidden = !viewer_has_grants
                && no_shown_card
                && region.containers.is_empty()
                && ((region.kind == ZoneKind::Library
                    && region.visibility == crate::state::VisibilityPolicy::Hidden)
                    || (region.kind == ZoneKind::Hand
                        && region.visibility == crate::state::VisibilityPolicy::OwnerOnly
                        && owner.is_some_and(|o| !self.viewer_controls_player(viewer, o))));
            let mut known = if definitely_hidden || region.loose_objects.is_empty() {
                Vec::new()
            } else {
                self.visible_region_objects(region.id, viewer)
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
                    .collect::<Vec<_>>()
            };
            known.sort_unstable();
            zones.push((region.kind, owner, known, region.loose_objects.len()));
        }
        zones.sort_unstable();
        zones
            .into_iter()
            .map(|(kind, owner, known, count)| {
                let mut cards = Vec::with_capacity(count);
                for (definition, owner) in known {
                    cards.push(AnalysisCardSlot::Known(AnalysisKnownCard {
                        handle: next(next_handle),
                        definition,
                        owner,
                    }));
                }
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
