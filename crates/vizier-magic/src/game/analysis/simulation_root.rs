//! Trusted, short-lived translation of a semantic root action. This object
//! stays with the live host; only `observation()` may enter a simulation worker.

use std::collections::BTreeMap;

use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, ObjectId, PlayerId, StateRevision};

use crate::{AnalysisHandle, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine};

use super::simulation_actions::{Context, context_actions, context_command};
use super::{
    MAX_SIMULATION_ACTIONS, ObservedSimulationPosition, SimulationAction, SimulationError,
    SimulationObservation,
};

pub struct SimulationRoot {
    match_id: MatchId,
    revision: StateRevision,
    state_fence: Hash256,
    decision_fence: Option<Hash256>,
    observation: SimulationObservation,
    bindings: BTreeMap<AnalysisHandle, ObjectId>,
}

impl MagicEngine {
    /// Captures an admitted observation with trusted, snapshot-local bindings.
    /// The caller must retain this root beside the authoritative match.
    ///
    /// # Errors
    /// Rejects unsupported observations and viewers who do not own this choice.
    pub fn simulation_root(&self, viewer: PlayerId) -> Result<SimulationRoot, SimulationError> {
        self.capture_simulation_root(viewer, None, super::SimulationProfileId::PrintedCombatV1)
    }

    /// Captures an independently executable root under explicit, public decklist
    /// priors. No authoritative hidden deck or draw order is read for admission.
    ///
    /// # Errors
    /// Rejects unsupported priors/observations and viewers without this choice.
    pub fn simulation_root_with_decks(
        &self,
        viewer: PlayerId,
        decks: &[super::SimulationDecklist],
    ) -> Result<SimulationRoot, SimulationError> {
        self.capture_simulation_root(
            viewer,
            Some(decks),
            super::SimulationProfileId::DeclaredPrintedCombatV1,
        )
    }

    /// Captures a root under an explicit versioned declared-inventory profile.
    ///
    /// # Errors
    /// Rejects unsupported profiles, observations and viewers without this choice.
    pub fn simulation_root_with_profile(
        &self,
        viewer: PlayerId,
        decks: &[super::SimulationDecklist],
        profile: super::SimulationProfileId,
    ) -> Result<SimulationRoot, SimulationError> {
        if !profile.is_declared() {
            return Err(SimulationError::UnsupportedProfile);
        }
        self.capture_simulation_root(viewer, Some(decks), profile)
    }

    fn capture_simulation_root(
        &self,
        viewer: PlayerId,
        decks: Option<&[super::SimulationDecklist]>,
        profile: super::SimulationProfileId,
    ) -> Result<SimulationRoot, SimulationError> {
        if super::hypothetical::decision_actor(self) != viewer {
            return Err(SimulationError::InvalidAction);
        }
        let exported = if let Some(decks) = decks {
            self.simulation_export_with_profile(viewer, decks, profile)?
        } else {
            self.simulation_export(viewer)?
        };
        let admitted = ObservedSimulationPosition::import(self.pack.clone(), exported.observation)?;
        Ok(SimulationRoot {
            match_id: self.match_id(),
            revision: self.state.revision,
            state_fence: self.state.canonical_hash(),
            decision_fence: self
                .in_flight
                .as_ref()
                .map(super::super::in_flight::InFlightAction::resolved_resume_hash),
            observation: admitted.observation().clone(),
            bindings: exported.bindings,
        })
    }
}

impl SimulationRoot {
    #[must_use]
    pub const fn observation(&self) -> &SimulationObservation {
        &self.observation
    }

    /// Prepares a fenced command while preserving a suspended transaction's
    /// original command identity and base revision. Authentication and durable
    /// submission remain the caller's ordinary host responsibility.
    ///
    /// # Errors
    /// Rejects the same stale or unoffered actions as `command`.
    pub fn prepare_dispatch(
        &self,
        engine: &MagicEngine,
        action: &SimulationAction,
        identity: (ActorId, ClientCommandId),
    ) -> Result<(MagicCommandMeta, MagicCommand), SimulationError> {
        let command = self.command(engine, action)?;
        let mut meta = MagicCommandMeta {
            match_id: engine.match_id(),
            player: self.observation.viewer,
            actor: identity.0,
            command_id: identity.1,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        if let Some(pending) = engine.in_flight.as_ref() {
            meta.command_id = pending.meta.command_id;
            meta.base_revision = pending.meta.base_revision;
        }
        Ok((meta, command))
    }

    /// Translates only a currently offered root action. This does not submit or
    /// authorize the command: the host must still use its ordinary authenticated
    /// command metadata, revision check and durable command submission boundary.
    /// Keep translation and submission within the same host match transaction.
    ///
    /// # Errors
    /// Rejects stale matches/revisions/decision continuations, wrong actors,
    /// unknown handles and actions outside the bounded legal root enumeration.
    pub fn command(
        &self,
        engine: &MagicEngine,
        action: &SimulationAction,
    ) -> Result<MagicCommand, SimulationError> {
        if engine.pack.canonical_hash() != self.observation.cardpack_hash
            || engine.match_id() != self.match_id
            || engine.state.revision != self.revision
            || engine.state.canonical_hash() != self.state_fence
            || engine
                .in_flight
                .as_ref()
                .map(super::super::in_flight::InFlightAction::resolved_resume_hash)
                != self.decision_fence
            || action.player != self.observation.viewer
            || super::hypothetical::decision_actor(engine) != action.player
        {
            return Err(SimulationError::InvalidAction);
        }
        let context = Context::from_engine(engine, &self.bindings, action.player)?;
        let legal = context_actions(&context, action.player, MAX_SIMULATION_ACTIONS)?;
        // A whole payment is never enumerated; each part it names must be.
        let offered = match &action.kind {
            super::SimulationActionKind::Pay(selection) => {
                let is_offered = |kind| {
                    legal.actions.contains(&SimulationAction {
                        player: action.player,
                        kind,
                    })
                };
                selection.sources.iter().all(|source| {
                    is_offered(super::SimulationActionKind::PaySource {
                        source: source.source,
                        ordinal: source.ordinal,
                        mana: source.mana,
                        accepted: selection.triggered_mana.get(&source.source).cloned(),
                        sacrifice: source.sacrifice,
                        counters_removed: None,
                    })
                }) && selection
                    .special_sources
                    .iter()
                    .all(|effect| is_offered(super::SimulationActionKind::PaySpecial(*effect)))
                    && selection
                        .floating
                        .iter()
                        .all(|unit| is_offered(super::SimulationActionKind::SpendFloating(*unit)))
                    && selection.sacrifices.iter().all(|handle| {
                        is_offered(super::SimulationActionKind::SacrificeForPayment(*handle))
                    })
                    && selection.counters.iter().all(|offer| {
                        is_offered(super::SimulationActionKind::RemoveCounterForPayment(*offer))
                    })
                    && selection.triggered_mana.keys().all(|handle| {
                        selection
                            .sources
                            .iter()
                            .any(|source| source.source == *handle)
                    })
                    && engine.pending_payment().is_some()
            }
            _ => legal.actions.contains(action),
        };
        if !offered {
            return Err(SimulationError::InvalidAction);
        }
        context_command(&context, action)
    }
}
