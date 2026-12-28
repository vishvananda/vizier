//! Permitted semantic facts and bindings owned by one observation export.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};

use crate::game::{
    AnalysisHandle, AnalysisKnownCard, MagicEngine, SimulationError, SimulationKnowledgeAdmission,
    SimulationKnownPosition, SimulationObservation, SimulationPermanent, SimulationPlayer,
    SimulationStackEntry, SimulationStackKind, SimulationTiming, SimulationZoneKnowledge,
    ViewerProjection,
};
use crate::state::{
    KnowledgeMask, PriorityState, RegionOrder, RegionScope, VisibilityPolicy, ZoneKind,
};

pub(in crate::game) struct SimulationExport {
    pub observation: SimulationObservation,
    pub bindings: BTreeMap<AnalysisHandle, ObjectId>,
}

impl MagicEngine {
    /// Exports permitted simulation inputs without transferring trusted state.
    ///
    /// # Errors
    /// Rejects invalid viewers and public contexts without an active player.
    pub fn observe_for_simulation(
        &self,
        viewer: PlayerId,
    ) -> Result<SimulationObservation, SimulationError> {
        self.simulation_export(viewer)
            .map(|export| export.observation)
    }

    pub(in crate::game) fn simulation_export(
        &self,
        viewer: PlayerId,
    ) -> Result<SimulationExport, SimulationError> {
        self.simulation_export_profile(viewer, crate::SimulationProfileId::PrintedCombatV1)
    }

    pub(in crate::game) fn simulation_export_profile(
        &self,
        viewer: PlayerId,
        profile: crate::SimulationProfileId,
    ) -> Result<SimulationExport, SimulationError> {
        let fixed_damage = profile.supports_abilities();
        let mut base = self
            .observe_combat_for_analysis(viewer)
            .map_err(|_| SimulationError::InvalidObservation)?;
        let mut view_projection = ViewerProjection::new(viewer, 1);
        let view = self.project_with(&mut view_projection);
        if !(if fixed_damage {
            super::simulation_knowledge::context_supported_with_targets(&view)
        } else {
            super::simulation_knowledge::context_supported(&view)
        }) || base
            .players
            .iter()
            .any(|player| self.decision_authority(player.id) != Some(player.id))
        {
            base.profile = crate::CombatAnalysisProfileId::Unsupported;
        }
        let turn = &self.active_flow().turn;
        let active_player = turn
            .player
            .active()
            .ok_or(SimulationError::UnsupportedTiming)?;
        let selected_mana = self.simulation_selected_mana(&view);
        let mut roles = if fixed_damage {
            self.simulation_ability_roles(viewer, &view, &view_projection)
        } else {
            BTreeMap::new()
        };
        if profile == crate::SimulationProfileId::DeclaredTargetedSpellsV1 {
            self.simulation_target_roles(viewer, &view, &view_projection, &mut roles)?;
        }
        let mut bindings = BTreeMap::new();
        let mut facts = self
            .analysis_permanent_facts(viewer)
            .into_iter()
            .map(|(object, facts)| {
                let ready = self
                    .rules_query()
                    .continuously_controlled_since_controllers_turn(object, facts.controller);
                (facts, ready, object)
            })
            .collect::<Vec<_>>();
        facts.sort_by(|a, b| {
            (&a.0, a.1, selected_mana.get(&a.2), roles.get(&a.2)).cmp(&(
                &b.0,
                b.1,
                selected_mana.get(&b.2),
                roles.get(&b.2),
            ))
        });
        let battlefield = facts
            .into_iter()
            .map(
                |(facts, controlled_since_turn_start, object)| SimulationPermanent {
                    handle: bind(&mut bindings, object),
                    facts,
                    controlled_since_turn_start,
                },
            )
            .collect();
        let mut knowledge = SimulationKnowledgeAdmission::Complete;
        let zones = self.simulation_zones(
            viewer,
            &mut bindings,
            &mut knowledge,
            self.simulation_cast_source(&view),
            fixed_damage,
        )?;
        let payment = self
            .simulation_payment(&view, &bindings)
            .unwrap_or_else(|_| {
                base.profile = crate::CombatAnalysisProfileId::Unsupported;
                None
            });
        let target_choice = if fixed_damage {
            self.simulation_target_choice(viewer, &view, &view_projection, &bindings)?
        } else {
            None
        };
        let opening_bottom = self.simulation_opening(&view, &view_projection, &bindings)?;
        let cleanup =
            Self::simulation_cleanup(&view, &view_projection, &bindings).unwrap_or_else(|_| {
                base.profile = crate::CombatAnalysisProfileId::Unsupported;
                None
            });
        let mut projection = ViewerProjection::new(viewer, 1);
        let players = self.simulation_players(viewer)?;
        let (priority_holder, passed) = match &self.active_flow().priority {
            PriorityState::Window { holder, passed, .. } => (Some(*holder), passed.clone()),
            PriorityState::Unavailable | PriorityState::TriggerPlacement { .. } => {
                (None, Vec::new())
            }
        };
        let combat = self.simulation_combat(viewer, &bindings)?;
        let projected_stack = self.project_stack(viewer, &mut projection);
        if !fixed_damage
            && projected_stack.iter().any(|card| {
                card.object_kind != Some(crate::VisibleStackObjectKind::Spell)
                    || card.face_down
                    || !card.targets.is_empty()
                    || !card.variables.is_empty()
            })
        {
            base.profile = crate::CombatAnalysisProfileId::Unsupported;
        }
        let past = if profile == crate::SimulationProfileId::DeclaredTargetedSpellsV1 {
            self.simulation_past_objects(viewer, &view, &view_projection, &bindings)?
        } else if fixed_damage {
            self.simulation_past_permanents(viewer, &view, &view_projection)?
        } else {
            super::simulation_past::SimulationPastProjection {
                spells: Vec::new(),
                permanents: Vec::new(),
                handles: BTreeMap::new(),
            }
        };
        let stack = if fixed_damage {
            self.simulation_fixed_stack(&view, &view_projection, &mut bindings, &past.handles)?
        } else {
            projected_stack
                .iter()
                .map(|card| {
                    let handle = projection
                        .resolve(card.handle)
                        .and_then(|object| {
                            bindings
                                .iter()
                                .find_map(|(handle, bound)| (*bound == object).then_some(*handle))
                        })
                        .unwrap_or(AnalysisHandle(0));
                    SimulationStackEntry {
                        handle,
                        controller: card.controller,
                        kind: SimulationStackKind::Spell {
                            card: handle,
                            targets: Vec::new(),
                        },
                    }
                })
                .collect()
        };
        let mut exported = SimulationExport {
            observation: SimulationObservation {
                profile: match base.profile {
                    crate::CombatAnalysisProfileId::PrintedCombatV1 => {
                        crate::SimulationProfileId::PrintedCombatV1
                    }
                    crate::CombatAnalysisProfileId::Unsupported => {
                        crate::SimulationProfileId::Unsupported
                    }
                },
                cardpack_hash: base.cardpack_hash,
                viewer,
                players,
                battlefield,
                combat,
                stack,
                past_permanents: past.permanents,
                past_spells: past.spells,
                target_choice,
                payment,
                cleanup,
                opening_bottom,
                memory_basis: crate::SimulationMemoryBasis::StandardMulliganOnly,
                declared_decks: Vec::new(),
                zones,
                timing: SimulationTiming {
                    ordinal: turn.ordinal,
                    active_player,
                    phase: turn.phase,
                    step: turn.step,
                    priority_holder,
                    passed,
                    stack_count: projected_stack
                        .len()
                        .try_into()
                        .map_err(|_| SimulationError::InvalidObservation)?,
                    combat_active: self.active_flow().combat.is_some(),
                },
                ante: self
                    .active_game()
                    .regions
                    .iter()
                    .any(|(_, region)| region.kind == ZoneKind::Ante),
                knowledge,
            },
            bindings,
        };
        exported.observation.memory_basis = exported.observation.memory_basis_from_public_facts();
        Ok(exported)
    }

    fn simulation_players(
        &self,
        viewer: PlayerId,
    ) -> Result<Vec<SimulationPlayer>, SimulationError> {
        let mut projection = ViewerProjection::new(viewer, 1);
        let turn = &self.active_flow().turn;
        let known_mana_order = self.simulation_known_mana_order(viewer)?;
        Ok(self
            .project_players(viewer, &mut projection)
            .into_iter()
            .map(|player| {
                let usage = &self.player(player.id).expect("projected player").turn_usage;
                let current = usage.turn == turn.turn;
                SimulationPlayer {
                    id: player.id,
                    opening_hand: self
                        .project_opening_hand_state(player.id)
                        .expect("projected player"),
                    life: player.life,
                    lands_played: if current { usage.lands_played.get() } else { 0 },
                    cards_drawn: if current { usage.cards_drawn.get() } else { 0 },
                    spells_cast: if current { usage.spells_cast.get() } else { 0 },
                    attacks_declared: if current {
                        usage.attacks_declared.get()
                    } else {
                        0
                    },
                    known_mana_order: (player.id == viewer).then(|| known_mana_order.clone()),
                    floating_mana: [
                        player.mana.white,
                        player.mana.blue,
                        player.mana.black,
                        player.mana.red,
                        player.mana.green,
                        player.mana.colorless,
                    ],
                }
            })
            .collect())
    }

    fn simulation_zones(
        &self,
        viewer: PlayerId,
        bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
        admission: &mut SimulationKnowledgeAdmission,
        cast_source: Option<ObjectId>,
        physical_stack: bool,
    ) -> Result<Vec<SimulationZoneKnowledge>, SimulationError> {
        let mut regions = self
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
                        | ZoneKind::Stack
                ) {
                    return None;
                }
                let owner = match region.scope {
                    RegionScope::Player(player) => Some(player),
                    RegionScope::Shared => None,
                    RegionScope::Flow(flow)
                        if region.kind == ZoneKind::Stack && flow == self.active_flow_id() =>
                    {
                        None
                    }
                    RegionScope::Team(_) | RegionScope::Flow(_) => return None,
                };
                Some((region.kind, owner, region))
            })
            .collect::<Vec<_>>();
        regions.sort_by_key(|(kind, owner, _)| (*kind, *owner));
        regions
            .into_iter()
            .map(|(kind, owner, region)| {
                let objects = region
                    .loose_objects
                    .iter()
                    .copied()
                    .filter(|object| {
                        !physical_stack
                            || kind != ZoneKind::Stack
                            || self.rules_query().object(*object).is_some_and(|state| {
                                matches!(state.role, crate::state::ObjectRole::Spell(_))
                            })
                    })
                    .collect::<Vec<_>>();
                let count = u32::try_from(objects.len())
                    .map_err(|_| SimulationError::InvalidObservation)?;
                let public_order = region.visibility == VisibilityPolicy::Public
                    && region.order != RegionOrder::Unordered;
                let region_order = self.region_order_known(viewer, region);
                let mut known = self
                    .retained_region_objects(region.id, viewer)
                    .into_iter()
                    .filter_map(|object| {
                        if self
                            .rules_query()
                            .object(object)?
                            .representation
                            .card_like()?
                            .face
                            .face_down
                            .is_some()
                        {
                            return None;
                        }
                        let definition = self.card_definition(object)?;
                        let card_owner = self.owner(object)?;
                        let positional = self.object_knowledge(viewer, object);
                        if kind == ZoneKind::Library
                            && !region_order
                            && positional.contains(KnowledgeMask::ORDER)
                            && *admission == SimulationKnowledgeAdmission::Complete
                        {
                            *admission = SimulationKnowledgeAdmission::UnsupportedPositionTracking;
                        }
                        if kind == ZoneKind::Library
                            && positional.contains(KnowledgeMask::POSITION)
                            && !self.simulation_position_lifetime_supported(viewer, object)
                        {
                            *admission = SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime;
                        }
                        if !self.simulation_knowledge_lifetime_supported(viewer, object, region) {
                            *admission = SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime;
                        }
                        let raw = objects
                            .iter()
                            .position(|value| *value == object)
                            .expect("region member");
                        let index = if region.order == RegionOrder::TopAtStart {
                            objects.len() - 1 - raw
                        } else {
                            raw
                        };
                        let top_public = (region.visibility == VisibilityPolicy::TopPublic
                            || (kind == ZoneKind::Library
                                && crate::game::library_top_permission::visible_top(
                                    self, viewer, object,
                                )))
                            && index + 1 == objects.len();
                        let position = (public_order
                            || region_order
                            || top_public
                            || (kind == ZoneKind::Library
                                && positional.contains(KnowledgeMask::POSITION)))
                        .then_some(
                            u32::try_from(index).expect("index within checked region count"),
                        );
                        Some((definition, card_owner, position, object))
                    })
                    .collect::<Vec<_>>();
                known.sort_by_key(|(definition, owner, position, object)| {
                    (*definition, *owner, *position, Some(*object) == cast_source)
                });
                let mut positions = Vec::new();
                let known = known
                    .into_iter()
                    .map(|(definition, owner, position, object)| {
                        let handle = bind(bindings, object);
                        if let Some(index) = position {
                            positions.push(SimulationKnownPosition {
                                index,
                                card: handle,
                            });
                        }
                        AnalysisKnownCard {
                            handle,
                            definition,
                            owner,
                        }
                    })
                    .collect();
                positions.sort_by_key(|position| position.index);
                Ok(SimulationZoneKnowledge {
                    kind,
                    owner,
                    count,
                    known,
                    positions,
                    allowed_unknown_owners: if matches!(kind, ZoneKind::Hand | ZoneKind::Library) {
                        owner.into_iter().collect()
                    } else {
                        Vec::new()
                    },
                })
            })
            .collect()
    }
}

pub(super) fn bind(
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
    object: ObjectId,
) -> AnalysisHandle {
    let handle = AnalysisHandle(bindings.len() as u64 + 1);
    bindings.insert(handle, object);
    handle
}
