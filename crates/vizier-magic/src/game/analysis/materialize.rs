//! Fresh semantic setup. All cards come from the validated hypothesis, never a
//! live checkpoint. Reducer events here describe local setup, not match history.

use crate::game::semantic_setup::SemanticSetup;
use std::collections::BTreeMap;
use std::sync::Arc;

use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId, ValidateDomain};

use crate::state::{
    DamageState, GameInt, MagicEventKind, ObjectRole, PermanentState, RegionPlacement, RuleTag,
    RulesSource, TopologyDescriptor, TurnId, ZoneChangeRequest, ZoneKind,
};
use crate::{
    AnalysisHandle, AnalysisIdentity, CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome,
};

use super::{
    HypotheticalPosition, ObservedSimulationPosition, SimulationError, SimulationHypothesis,
    SimulationPermanent,
};

#[derive(Clone)]
struct Placement {
    owner: PlayerId,
    definition: vizier_content_magic::CardDefId,
    zone: ZoneKind,
    zone_owner: Option<PlayerId>,
    handle: Option<AnalysisHandle>,
    permanent: Option<SimulationPermanent>,
}

impl ObservedSimulationPosition {
    /// Creates a complete, independently owned production rules instance under
    /// the explicit hypothesis. Its results are conditional on that hypothesis.
    ///
    /// # Errors
    /// Rejects inconsistent assumptions or unsupported knowledge semantics.
    pub fn materialize(
        &self,
        hypothesis: &SimulationHypothesis,
    ) -> Result<HypotheticalPosition, SimulationError> {
        let topology = self.bootstrap_topology();
        self.materialize_with_topology(hypothesis, &topology)
    }

    pub(super) fn materialize_with_topology(
        &self,
        hypothesis: &SimulationHypothesis,
        topology: &TopologyDescriptor,
    ) -> Result<HypotheticalPosition, SimulationError> {
        self.validate_hypothesis(hypothesis)?;
        let mut setup = super::simulation_combat_root::bootstrap(self);
        let mut setup_hypothesis = hypothesis.clone();
        super::simulation_past_root::prepare(&mut setup, &mut setup_hypothesis)?;
        super::simulation_stack_root::prepare(&mut setup)?;
        super::simulation_payment_root::prepare(&mut setup);
        super::simulation_ability_stack_root::prepare(&mut setup, &self.observation);
        let players = [
            self.observation.players[0].id,
            self.observation.players[1].id,
        ];
        let placements = placements(&setup, &setup_hypothesis)?;
        let decks = players
            .into_iter()
            .map(|player| {
                (
                    player,
                    placements
                        .iter()
                        .filter(|p| p.owner == player)
                        .map(|p| p.definition)
                        .collect(),
                )
            })
            .collect();
        let mut identity = [0_u8; 16];
        identity[..8].copy_from_slice(&hypothesis.id.to_le_bytes());
        let opening = super::simulation_opening_root::initial_states(&self.observation);
        let engine = MagicEngine::new_with_semantic_opening(
            MatchId(identity),
            hypothesis.independent_seed,
            self.pack.clone(),
            topology,
            decks,
            &opening,
        )
        .map_err(|_| SimulationError::Construction)?;
        let mut construction =
            SemanticSetup::new(engine).map_err(|_| SimulationError::Construction)?;
        let mut bindings = place_all(&mut construction, &placements, players)?;
        let mut past_objects = super::simulation_past_root::objects(hypothesis, &bindings)?;
        install_public_state(&mut construction, &setup, &bindings)?;
        super::simulation_memory::install(&mut construction, &self.observation)?;
        let mut engine = construction
            .finish()
            .map_err(|_| SimulationError::Construction)?;
        if super::simulation_opening_root::active(&self.observation) {
            engine.in_flight = None;
        }
        let pool = super::simulation_mana_root::witness(
            &engine,
            &self.observation,
            hypothesis,
            &bindings,
        )?;
        let reserved = pool
            .values()
            .flatten()
            .map(|source| source.source)
            .collect();
        if self.observation.profile == super::SimulationProfileId::DeclaredTargetedSpellsV1 {
            let mut before_stack = self.observation.clone();
            before_stack.stack.clear();
            before_stack.timing.stack_count = 0;
            before_stack.target_choice = None;
            before_stack.payment = None;
            super::simulation_combat_root::replay(&mut engine, &before_stack, &bindings)?;
            super::simulation_spell_stack_root::replay(
                &mut engine,
                &self.observation,
                &mut bindings,
                &mut past_objects,
                &reserved,
                hypothesis,
            )?;
        } else {
            super::simulation_stack_root::replay(
                &mut engine,
                &self.observation,
                &mut bindings,
                &reserved,
            )?;
            let before_abilities =
                super::simulation_ability_stack_root::before_abilities(&self.observation);
            super::simulation_combat_root::replay(&mut engine, &before_abilities, &bindings)?;
            super::simulation_ability_stack_root::replay(
                &mut engine,
                &self.observation,
                &mut bindings,
                &past_objects,
            )?;
        }
        super::simulation_block_status_root::restore_tapped_blockers(
            &mut engine,
            &self.observation,
            &bindings,
        )?;
        super::simulation_past_root::retire(
            &mut engine,
            &self.observation,
            hypothesis,
            &past_objects,
            &mut bindings,
        )?;
        if !self.observation.past_spells.is_empty() {
            super::simulation_past_spells_root::retire(
                &mut engine,
                &self.observation,
                hypothesis,
                &past_objects,
                &mut bindings,
            )?;
            super::simulation_past_root::restore_graveyard_order(
                &mut engine,
                &self.observation,
                &bindings,
            )?;
        }
        super::simulation_mana_root::replay(&mut engine, &pool)?;
        super::simulation_payment_root::replay(&mut engine, &self.observation, &bindings)?;
        super::simulation_cleanup_root::replay(&mut engine, &self.observation)?;
        super::simulation_activation_root::replay(&mut engine, &self.observation, &bindings)?;
        let semantic_pending =
            super::simulation_opening_root::finalize(&mut engine, &self.observation)?;
        engine
            .state
            .validate()
            .map_err(|_| SimulationError::Construction)?;
        crate::state::validate_pinned_content(&engine.state, &self.pack)
            .map_err(|_| SimulationError::ContentMismatch)?;
        let rebuilt = if self.observation.declared_decks.is_empty() {
            engine.observe_for_simulation(self.observation.viewer)?
        } else {
            engine.observe_for_simulation_with_profile(
                self.observation.viewer,
                &self.observation.declared_decks,
                self.observation.profile,
            )?
        };
        if rebuilt != self.observation {
            return Err(SimulationError::Construction);
        }
        // This is a new hypothetical root. The local semantic setup operations
        // do not masquerade as the unavailable historical game transcript.
        engine.batches.clear();
        if engine.in_flight.is_none() {
            engine.idempotency.clear();
        }
        engine.initial_state = crate::game::share_state(engine.state.clone());
        let mut position = HypotheticalPosition::new(engine, hypothesis.id, bindings);
        if semantic_pending {
            position.semantic_pending = position
                .engine
                .in_flight
                .as_ref()
                .map(crate::game::in_flight::InFlightAction::resolved_resume_hash);
        }
        position.planning_certified = true;
        position.profile = self.observation.profile;
        position.declared_decks = Arc::new(self.observation.declared_decks.clone());
        position.prior_commitment = self.observation.declared_prior_commitment();
        Ok(position)
    }
    // Frozen V8 bootstrap semantics. Generic native construction supplies the
    // separately observed starting resources before calling the shared builder.
    pub(super) fn bootstrap_topology(&self) -> TopologyDescriptor {
        let players = [
            self.observation.players[0].id,
            self.observation.players[1].id,
        ];
        let mut topology = TopologyDescriptor::standard_two_player(players, GameInt::new(20));
        topology.active_player = self.observation.timing.active_player;
        for player in &mut topology.players {
            player.starting_life = GameInt::new(
                self.observation
                    .players
                    .iter()
                    .find(|observed| observed.id == player.player)
                    .expect("validated player")
                    .life,
            );
        }
        if self.observation.ante {
            topology.enabled_shared_zones.insert(ZoneKind::Ante);
        }
        topology
    }
}

fn placements(
    position: &ObservedSimulationPosition,
    hypothesis: &SimulationHypothesis,
) -> Result<Vec<Placement>, SimulationError> {
    let mut placements = Vec::new();
    for card in &position.observation.battlefield {
        let AnalysisIdentity::Card(definition) = card.facts.identity else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        placements.push(Placement {
            owner: card.facts.owner,
            definition,
            zone: ZoneKind::Battlefield,
            zone_owner: None,
            handle: Some(card.handle),
            permanent: Some(card.clone()),
        });
    }
    // Canonical zone order makes object allocation independent of how a caller
    // orders its hypothesis envelope. Card sequence within each zone is retained.
    let mut zones = hypothesis.zones.iter().collect::<Vec<_>>();
    zones.sort_by_key(|zone| (zone.kind, zone.owner));
    for zone in zones {
        for card in &zone.cards {
            placements.push(Placement {
                owner: card.owner,
                definition: card.definition,
                zone: if zone.kind == ZoneKind::Stack {
                    ZoneKind::Hand
                } else {
                    zone.kind
                },
                zone_owner: if zone.kind == ZoneKind::Stack {
                    Some(card.owner)
                } else {
                    zone.owner
                },
                handle: card.known_handle,
                permanent: None,
            });
        }
    }
    Ok(placements)
}

fn place_all(
    construction: &mut SemanticSetup,
    placements: &[Placement],
    players: [PlayerId; 2],
) -> Result<BTreeMap<AnalysisHandle, ObjectId>, SimulationError> {
    let engine = construction.engine();
    let mut originals = Vec::new();
    for player in players {
        let objects = engine.objects_in(engine.location(ZoneKind::Library, Some(player)));
        originals.extend(
            placements
                .iter()
                .filter(|p| p.owner == player)
                .zip(objects.iter().copied()),
        );
    }
    let requests = originals
        .iter()
        .filter(|(placement, _)| placement.zone != ZoneKind::Library)
        .map(|(placement, object)| placement_request(engine, placement, *object))
        .collect::<Vec<_>>();
    let mut successors = BTreeMap::new();
    if !requests.is_empty() {
        let batch = engine
            .construction_batch(&requests)
            .map_err(|_| SimulationError::Construction)?;
        for transition in &batch.transitions {
            successors.insert(transition.old_object, transition.successors[0].object.id);
        }
        construction
            .stage(vec![MagicEventKind::ZoneChanged(batch)])
            .map_err(|_| SimulationError::Construction)?;
    }
    Ok(originals
        .into_iter()
        .filter_map(|(placement, object)| {
            placement
                .handle
                .map(|handle| (handle, successors.get(&object).copied().unwrap_or(object)))
        })
        .collect())
}

fn placement_request(
    engine: &MagicEngine,
    placement: &Placement,
    object: ObjectId,
) -> ZoneChangeRequest {
    let timestamp = engine.state.next_timestamp;
    let role = placement
        .permanent
        .as_ref()
        .map_or(ObjectRole::ZoneCard, |card| {
            ObjectRole::Permanent(PermanentState {
                base_controller: card.facts.controller,
                controlled_since: timestamp,
                tapped: card.facts.tapped,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: GameInt::new(card.facts.damage),
                    deathtouch_sources: Vec::new(),
                    last_marked_at: (card.facts.damage > 0).then_some(engine.state.next_event),
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            })
        });
    ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(placement.zone, placement.zone_owner),
        RegionPlacement::Top,
        role,
    )
}

fn install_public_state(
    construction: &mut SemanticSetup,
    position: &ObservedSimulationPosition,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let engine = construction.engine();
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    let started_at = engine.state.next_timestamp;
    let before = engine.active_flow().turn.clone();
    // This is semantic initialization of the observed current part, not a
    // replay of unavailable earlier draws or combat. The admitted whole pack
    // has no step-history consumers or omitted damage-source capabilities.
    let mut after = crate::game::turn::with_part(
        &before,
        position.observation.timing.phase,
        position.observation.timing.step,
    )
    .map_err(|_| SimulationError::Construction)?;
    after.ordinal = position.observation.timing.ordinal;
    after.turn = TurnId(after.ordinal);
    after.started_at = started_at;
    // This older, explicitly admitted simulation profile carries each
    // permanent's readiness rather than historical turn timestamps. Give each
    // controller the same synthetic boundary; unready permanents are placed
    // after it below. Exact recipient reconstruction retains the actual map.
    after.player_turn_starts = position
        .observation
        .players
        .iter()
        .map(|player| (player.id, started_at))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into();
    let turn = after.turn;
    let mut events = vec![MagicEventKind::TurnChanged {
        game,
        flow,
        before,
        after,
    }];
    for observed in &position.observation.players {
        let life = engine.player(observed.id).expect("validated player").life;
        if life.get() != observed.life {
            events.push(MagicEventKind::LifeChanged {
                game,
                player: observed.id,
                before: life,
                after: GameInt::new(observed.life),
            });
        }
        let before = engine
            .player(observed.id)
            .expect("player")
            .turn_usage
            .clone();
        let mut after = before.clone();
        after.turn = turn;
        after.lands_played = GameInt::new(observed.lands_played);
        after.cards_drawn = GameInt::new(observed.cards_drawn);
        after.spells_cast = GameInt::new(observed.spells_cast);
        after.attacks_declared = GameInt::new(observed.attacks_declared);
        events.push(MagicEventKind::TurnUsageChanged {
            game,
            player: observed.id,
            before,
            after,
        });
    }
    for observed in &position.observation.battlefield {
        if observed.controlled_since_turn_start {
            continue;
        }
        let object = bindings[&observed.handle];
        let ObjectRole::Permanent(before) = &engine
            .rules_query()
            .object(object)
            .ok_or(SimulationError::Construction)?
            .role
        else {
            return Err(SimulationError::Construction);
        };
        let mut after = before.clone();
        after.controlled_since = crate::state::Timestamp(
            started_at
                .0
                .checked_add(1)
                .ok_or(SimulationError::Construction)?,
        );
        events.push(MagicEventKind::PermanentChanged {
            object,
            before: before.clone(),
            after,
            tapped_by: None,
        });
    }
    if let Some(event) =
        super::simulation_damage_root::initialize(engine, &position.observation, bindings)?
    {
        events.push(event);
    }
    construction
        .stage(events)
        .map_err(|_| SimulationError::Construction)
}

pub(super) fn setup_commit(
    engine: &mut MagicEngine,
    events: Vec<MagicEventKind>,
) -> Result<(), SimulationError> {
    let player = engine.active_flow().turn.player.id();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1),
        actor: ActorId(0),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    let mut outcome = engine.commit(meta, RulesSource::Rule(RuleTag(104)), events);
    for _ in 0..32 {
        if !matches!(outcome, MagicOutcome::WorkYield(_)) {
            break;
        }
        outcome = engine
            .resume_work_untracked()
            .ok_or(SimulationError::Construction)?
            .1;
    }
    if matches!(outcome, MagicOutcome::Committed(_)) {
        Ok(())
    } else {
        Err(SimulationError::Construction)
    }
}
