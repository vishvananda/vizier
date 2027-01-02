//! Native source disclosure and stream bindings for the compact history fold.
//! This is not wire admission or a second player view. Callers capture trusted
//! primitives at the recorder's post-consequence boundary, before delivering
//! the next view. The registry is private and must never be serialized.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{MagicEngine, ViewerProjection};
use crate::recipient::history::{
    HistoryBatch, HistoryCapabilities, HistoryFlowBaseline, HistoryFlowHandle, HistoryRecord,
    HistoryReference, HistorySnapshotHandle, HistoryStart, HistoryTurnHandle, MAX_HISTORY_FLOWS,
    MAX_HISTORY_PLAYERS, MAX_HISTORY_RECORDS, StreamHistoryObservation,
};
use crate::state::{
    CommittedEvent, FlowId, GameInstanceId, HistoryObservation, HistoryObservationKind,
    LastKnownId, MagicEventKind, ObjectReference, TurnId,
};
use vizier_core::{Hash256, MatchId, PlayerId};

#[path = "recipient_history_checkpoint.rs"]
mod checkpoint;

/// The reference domain of the recipient rules graph. Libraries and other
/// hands stay sampled even when the UI can display their faces. Retained
/// snapshots still require disclosure checks at the binding owner.
pub(in crate::game) struct GraphHistoryDisclosure {
    own_hand: crate::state::ObjectLocation,
    hidden: Vec<crate::state::ObjectLocation>,
}

impl GraphHistoryDisclosure {
    /// Prepare once per export, not once per history reference in bot roots.
    pub(in crate::game) fn new(engine: &MagicEngine, viewer: PlayerId) -> Self {
        use crate::state::ZoneKind;
        let query = engine.rules_query();
        Self {
            own_hand: query.location(ZoneKind::Hand, Some(viewer)),
            hidden: query
                .active_game()
                .players
                .keys()
                .flat_map(|player| {
                    [ZoneKind::Hand, ZoneKind::Library]
                        .into_iter()
                        .map(|zone| query.location(zone, Some(*player)))
                })
                .collect(),
        }
    }

    pub(in crate::game) fn visible(
        &self,
        engine: &MagicEngine,
        reference: &ObjectReference,
    ) -> bool {
        let ObjectReference::Live(object) = reference else {
            return true;
        };
        engine
            .rules_query()
            .object(*object)
            .is_some_and(|object| !self.conceals(object.location))
    }

    /// Whether history leaves out which cards are here: a library or another
    /// player's hand, also when this recipient saw some of them.
    fn conceals(&self, location: crate::state::ObjectLocation) -> bool {
        location != self.own_hand && self.hidden.contains(&location)
    }
}

// A receipt identifies a single card. An observer who did not draw it
// keeps only the corresponding redacted draw observation.
fn private_draw_receipt(
    kind: &HistoryObservationKind,
    engine: &MagicEngine,
    viewer: PlayerId,
) -> bool {
    use crate::state::Happening;
    match kind {
        HistoryObservationKind::Happened { object, happening } => match happening {
            Happening::RetainedDraw => match object {
                ObjectReference::Live(id) => {
                    let query = engine.rules_query();
                    let hand = query.location(crate::state::ZoneKind::Hand, Some(viewer));
                    query.object(*id).is_none_or(|card| card.location != hand)
                }
                ObjectReference::LastKnown(_) => true,
            },
            Happening::Targeted
            | Happening::Tapped
            | Happening::TurnedFaceUp
            | Happening::NoncombatDamaged
            | Happening::Milled
            | Happening::Discarded
            | Happening::CountersPut(_)
            | Happening::AttackedPlayer(_)
            | Happening::CountersPutBy { .. }
            | Happening::ExcessDamaged(_)
            | Happening::TargetedBy(_) => false,
        },
        HistoryObservationKind::FriendlyTargeted { .. }
        | HistoryObservationKind::PermanentAcquired { .. }
        | HistoryObservationKind::CardDiscarded { .. }
        | HistoryObservationKind::NonlandPermanentLeft
        | HistoryObservationKind::SpellWarped
        | HistoryObservationKind::Damage { .. }
        | HistoryObservationKind::CreatureDied { .. }
        | HistoryObservationKind::Moved { .. }
        | HistoryObservationKind::Paired { .. }
        | HistoryObservationKind::PermanentLeft { .. }
        | HistoryObservationKind::LifeGained { .. }
        | HistoryObservationKind::Tallied { .. }
        | HistoryObservationKind::NonlandPermanentEntered { .. }
        | HistoryObservationKind::CardsDrawn { .. }
        | HistoryObservationKind::AbilityCostTapped { .. }
        | HistoryObservationKind::TurnBegan { .. }
        | HistoryObservationKind::CombatEnded
        | HistoryObservationKind::Departed { .. } => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistorySourceError {
    Scope,
    Epoch,
    Position,
    Coverage,
    Bound,
    UnsupportedFlow,
    UnavailableEvidence,
    UnknownBinding,
    Engine,
}

/// Private native-to-recipient bindings. Public tokens are allocated only from
/// admitted evidence, not engine allocator values, lineage or journal gaps.
/// Clone shares unchanged registries; allocation and projection changes commit
/// together only after the entire capture succeeds.
#[derive(Clone, PartialEq, Eq)]
pub struct RecipientHistoryBindings {
    match_id: MatchId,
    game: GameInstanceId,
    viewer: PlayerId,
    epoch: u64,
    rules: Hash256,
    content: Hash256,
    flows: Arc<BTreeMap<FlowId, HistoryFlowHandle>>,
    turns: Arc<BTreeMap<(FlowId, TurnId), HistoryTurnHandle>>,
    snapshots: Arc<BTreeMap<LastKnownId, HistorySnapshotHandle>>,
}

impl RecipientHistoryBindings {
    /// Starts a registry in the single projection's current identity epoch.
    /// The caller must supply a fresh recipient stream scope after an epoch
    /// rotation; old bindings cannot be carried through concealment.
    ///
    /// # Errors
    /// Rejects a nonparticipant or zero projection epoch.
    pub fn new(
        engine: &MagicEngine,
        projection: &ViewerProjection,
    ) -> Result<Self, HistorySourceError> {
        if engine.rules_query().player(projection.viewer()).is_none() {
            return Err(HistorySourceError::Scope);
        }
        if projection.epoch() == 0 {
            return Err(HistorySourceError::Epoch);
        }
        Ok(Self {
            match_id: engine.match_id(),
            game: engine.state.active_game_id(),
            viewer: projection.viewer(),
            epoch: projection.epoch(),
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            flows: Arc::default(),
            turns: Arc::default(),
            snapshots: Arc::default(),
        })
    }

    /// Declares a source baseline. `start` is the trusted adapter's coverage
    /// claim, not something inferred from a current snapshot. A midgame first
    /// snapshot must use an unknown baseline or a separately trusted checkpoint.
    ///
    /// # Errors
    /// Rejects scope/epoch changes and exhausted binding bounds.
    pub fn baseline(
        &mut self,
        engine: &MagicEngine,
        projection: &ViewerProjection,
        start: HistoryStart,
    ) -> Result<HistoryFlowBaseline, HistorySourceError> {
        self.check_scope(engine, projection)?;
        if engine.active_game().players.is_empty()
            || engine.active_game().players.len() > MAX_HISTORY_PLAYERS
        {
            return Err(HistorySourceError::Bound);
        }
        let mut staged = self.clone();
        let flow = engine.active_flow_id();
        let result = HistoryFlowBaseline {
            flow: staged.bind_flow(flow)?,
            turn: staged.bind_turn(flow, engine.active_flow().turn.turn)?,
            players: engine.active_game().players.keys().copied().collect(),
            // History summarizes the rules carried by the pinned catalog.
            // An unused acquisition family has no pertinent facts to rebuild.
            capabilities: HistoryCapabilities::ALL,
            start,
        };
        *self = staged;
        Ok(result)
    }

    /// Captures a trusted primitive at the same post-consequence boundary as
    /// `turn_history::record`. Never pass a final board in place of that state.
    /// Damage classification additionally requires a recipient-visible source,
    /// even when the compact observation does not retain its identity.
    ///
    /// # Errors
    /// Rejects unavailable mandatory evidence, unsupported enclosing-flow
    /// inputs, scope/epoch changes and bounds without allocating any bindings
    /// or live handles. This refusal must become an unavailable history
    /// capability, not a complete empty summary.
    pub fn capture_event(
        &mut self,
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
        event: &MagicEventKind,
    ) -> Result<HistoryBatch, HistorySourceError> {
        let excess = super::turn_history::Excess::new();
        self.capture_with_excess(engine, projection, (event, &excess))
    }

    /// As `capture_event`, with the excess damage that was read before the
    /// event. The event itself does not keep it.
    pub(in crate::game) fn capture_with_excess(
        &mut self,
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
        (event, excess): (&MagicEventKind, &super::turn_history::Excess),
    ) -> Result<HistoryBatch, HistorySourceError> {
        self.check_scope(engine, projection)?;
        if let MagicEventKind::DamageDealt(damage) = event {
            for assignment in &damage.assignments {
                if !self.reference_visible(engine, &assignment.source) {
                    return Err(HistorySourceError::UnavailableEvidence);
                }
            }
        }
        let observed = super::turn_history::observations_with_excess(
            &engine.state,
            engine.card_pack(),
            &engine.characteristic_rules,
            (event, excess),
        )
        .map_err(|_| HistorySourceError::Engine)?;
        self.bind_observations(engine, projection, observed)
    }

    pub(in crate::game) fn bind_observations(
        &mut self,
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
        observed: BTreeMap<GameInstanceId, Vec<HistoryObservation>>,
    ) -> Result<HistoryBatch, HistorySourceError> {
        self.check_scope(engine, projection)?;
        if observed
            .keys()
            .any(|game| *game != engine.state.active_game_id())
        {
            return Err(HistorySourceError::UnsupportedFlow);
        }
        let mut staged = self.clone();
        let mut staged_projection = projection.clone();
        let mut records = Vec::new();
        for observation in observed.into_values().flatten() {
            if private_draw_receipt(&observation.kind, engine, self.viewer) {
                continue;
            }
            if records.len() >= MAX_HISTORY_RECORDS {
                return Err(HistorySourceError::Bound);
            }
            records.push(HistoryRecord::Observed(staged.bind_observation(
                engine,
                &mut staged_projection,
                &observation,
            )?));
        }
        *self = staged;
        *projection = staged_projection;
        Ok(HistoryBatch {
            projection_epoch: self.epoch,
            records,
        })
    }

    /// Captures a committed journal's marker before applying that marker. Its
    /// ancestry identifies the primitive; intervening release consequences are
    /// already staged in `engine`. Neither marker fact vector supplies evidence.
    /// Single-active-flow admission is deliberate: enclosing-flow input needs a
    /// scoped disclosure owner before it can be admitted here.
    ///
    /// # Errors
    /// Rejects malformed marker ancestry and the same unavailable inputs as
    /// `capture_event`. The journal and staged engine are trusted native input;
    /// this method does not authenticate an externally supplied transcript.
    pub fn capture_marker(
        &mut self,
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
        events: &[CommittedEvent],
        index: usize,
    ) -> Result<HistoryBatch, HistorySourceError> {
        self.check_scope(engine, projection)?;
        if !matches!(
            events.get(index).map(|event| &event.kind),
            Some(
                MagicEventKind::RulesHistoryChanged { game, .. }
                    | MagicEventKind::RulesHistoryAppended { game, .. }
            ) if *game == engine.state.active_game_id()
        ) {
            return Err(HistorySourceError::UnsupportedFlow);
        }
        let source = super::rules_history_source_event::source_for_marker(
            (
                &engine.state,
                engine.card_pack(),
                &engine.characteristic_rules,
            ),
            events,
            index,
        )
        .ok_or(HistorySourceError::UnavailableEvidence)?;
        self.capture_event(engine, projection, &source.kind)
    }

    /// Captures primitive departures immediately after their zone mutation.
    /// An unseen old incarnation has no recipient facts to rebind. A seen old
    /// incarnation must have a permitted retained snapshot; no successor or
    /// physical-card lineage is exported.
    ///
    /// # Errors
    /// Rejects unavailable retained evidence and unsupported flows atomically.
    pub fn capture_departures(
        &mut self,
        engine: &MagicEngine,
        projection: &ViewerProjection,
        event: &MagicEventKind,
    ) -> Result<HistoryBatch, HistorySourceError> {
        self.check_scope(engine, projection)?;
        let mut staged = self.clone();
        let mut records = Vec::new();
        if let MagicEventKind::ZoneChanged(batch)
        | MagicEventKind::CardsDrawn { cards: batch, .. } = event
        {
            // A simultaneous batch's private request order must not assign
            // public snapshot identities or order departure observations.
            let mut observed = Vec::new();
            let disclosure = GraphHistoryDisclosure::new(engine, self.viewer);
            for transition in &batch.transitions {
                // A card that was shown in another player's hand can leave it
                // with a private snapshot. No fact names a card there, so
                // nothing has to follow it.
                if disclosure.conceals(transition.from.location)
                    && engine
                        .recipient_retained_state(self.viewer, transition.last_known.id)
                        .is_none()
                {
                    continue;
                }
                if let Some(old) = projection.issued_handle(transition.old_object) {
                    if observed.len() >= MAX_HISTORY_RECORDS {
                        return Err(HistorySourceError::Bound);
                    }
                    observed.push((old, transition));
                }
            }
            observed.sort_by_key(|(old, _)| *old);
            for (old, transition) in observed {
                if transition.last_known.game != engine.state.active_game_id() {
                    return Err(HistorySourceError::UnsupportedFlow);
                }
                if records.len() >= MAX_HISTORY_RECORDS {
                    return Err(HistorySourceError::Bound);
                }
                let snapshot = staged.bind_snapshot(engine, transition.last_known.id)?;
                let flow = engine.active_flow_id();
                records.push(HistoryRecord::Observed(StreamHistoryObservation {
                    flow: staged.bind_flow(flow)?,
                    turn: staged.bind_turn(flow, engine.active_flow().turn.turn)?,
                    kind: HistoryObservationKind::Departed {
                        old: HistoryReference::Present(old),
                        snapshot: HistoryReference::Snapshot(snapshot),
                    },
                }));
            }
        }
        *self = staged;
        Ok(HistoryBatch {
            projection_epoch: self.epoch,
            records,
        })
    }

    /// Looks up an already admitted anchor; it never allocates from a summary.
    #[must_use]
    pub fn flow(&self, flow: FlowId) -> Option<HistoryFlowHandle> {
        self.flows.get(&flow).copied()
    }

    #[must_use]
    pub fn turn(&self, flow: FlowId, turn: TurnId) -> Option<HistoryTurnHandle> {
        self.turns.get(&(flow, turn)).copied()
    }

    #[must_use]
    pub fn snapshot(&self, snapshot: LastKnownId) -> Option<HistorySnapshotHandle> {
        self.snapshots.get(&snapshot).copied()
    }

    pub(in crate::game) fn stream_scope(&self) -> (crate::recipient::StreamScope, u64) {
        (
            crate::recipient::StreamScope {
                session: self.match_id.0,
                recipient: self.viewer,
                rules: self.rules,
                content: self.content,
                schema: crate::recipient::CURSOR_SCHEMA,
            },
            self.epoch,
        )
    }

    pub(in crate::game) fn check_scope(
        &self,
        engine: &MagicEngine,
        projection: &ViewerProjection,
    ) -> Result<(), HistorySourceError> {
        if self.match_id != engine.match_id()
            || self.viewer != projection.viewer()
            || self.rules != engine.card_pack().ruleset().hash()
            || self.content != engine.card_pack().canonical_hash()
            || engine.rules_query().player(self.viewer).is_none()
        {
            return Err(HistorySourceError::Scope);
        }
        if self.epoch != projection.epoch() {
            return Err(HistorySourceError::Epoch);
        }
        if self.game != engine.state.active_game_id() {
            return Err(HistorySourceError::UnsupportedFlow);
        }
        Ok(())
    }

    pub(in crate::game) fn check_position(
        &self,
        position: crate::recipient::history::HistoryPosition,
    ) -> Result<(), HistorySourceError> {
        let (scope, epoch) = self.stream_scope();
        if position.projection_epoch != epoch {
            return Err(HistorySourceError::Epoch);
        }
        if position.cursor.record().scope != scope {
            return Err(HistorySourceError::Scope);
        }
        Ok(())
    }

    fn reference_visible(&self, engine: &MagicEngine, reference: &ObjectReference) -> bool {
        match reference {
            ObjectReference::Live(object) => {
                engine.rules_query().object(*object).is_some_and(|state| {
                    state.location.container.is_none()
                        && engine
                            .retained_region_objects(state.location.region, self.viewer)
                            .contains(object)
                })
            }
            ObjectReference::LastKnown(id) => {
                engine.recipient_retained_state(self.viewer, *id).is_some()
            }
        }
    }

    fn bind_reference(
        &mut self,
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
        reference: &ObjectReference,
    ) -> Result<HistoryReference, HistorySourceError> {
        if !self.reference_visible(engine, reference) {
            return Err(HistorySourceError::UnavailableEvidence);
        }
        match reference {
            ObjectReference::Live(object) => {
                Ok(HistoryReference::Present(projection.handle(*object)))
            }
            ObjectReference::LastKnown(id) => {
                Ok(HistoryReference::Snapshot(self.bind_snapshot(engine, *id)?))
            }
        }
    }

    fn bind_observation(
        &mut self,
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
        observation: &HistoryObservation,
    ) -> Result<StreamHistoryObservation, HistorySourceError> {
        if observation.flow != engine.active_flow_id() {
            return Err(HistorySourceError::UnsupportedFlow);
        }
        let mut disclosed = observation.clone();
        if let HistoryObservationKind::CardsDrawn { player, cards } = &mut disclosed.kind {
            for card in cards {
                if *player != self.viewer
                    || card
                        .as_ref()
                        .is_some_and(|card| !self.reference_visible(engine, card))
                {
                    *card = None;
                }
            }
        }
        // A move keeps its public characteristics without an identity the
        // recipient was not shown, or that a view does not name.
        if let HistoryObservationKind::Moved { object, .. } = &mut disclosed.kind
            && object.as_ref().is_some_and(|object| {
                !self.reference_visible(engine, object)
                    || !GraphHistoryDisclosure::new(engine, self.viewer).visible(engine, object)
            })
        {
            *object = None;
        }
        let flow = self.bind_flow(observation.flow)?;
        let turn = self.bind_turn(observation.flow, observation.turn)?;
        let ending = if let HistoryObservationKind::TurnBegan { ending, .. } = disclosed.kind {
            Some((ending, self.bind_turn(observation.flow, ending)?))
        } else {
            None
        };
        disclosed.try_map(
            |reference| self.bind_reference(engine, projection, reference),
            |value| {
                if *value == observation.turn {
                    Ok(turn)
                } else {
                    ending
                        .filter(|(native, _)| native == value)
                        .map(|(_, handle)| handle)
                        .ok_or(HistorySourceError::UnknownBinding)
                }
            },
            |_| Ok(flow),
        )
    }

    fn bind_flow(&mut self, flow: FlowId) -> Result<HistoryFlowHandle, HistorySourceError> {
        bind(&mut self.flows, flow, MAX_HISTORY_FLOWS, HistoryFlowHandle)
    }

    fn bind_turn(
        &mut self,
        flow: FlowId,
        turn: TurnId,
    ) -> Result<HistoryTurnHandle, HistorySourceError> {
        bind(
            &mut self.turns,
            (flow, turn),
            MAX_HISTORY_RECORDS,
            HistoryTurnHandle,
        )
    }

    fn bind_snapshot(
        &mut self,
        engine: &MagicEngine,
        id: LastKnownId,
    ) -> Result<HistorySnapshotHandle, HistorySourceError> {
        engine
            .recipient_retained_state(self.viewer, id)
            .ok_or(HistorySourceError::UnavailableEvidence)?;
        bind(
            &mut self.snapshots,
            id,
            MAX_HISTORY_RECORDS,
            HistorySnapshotHandle,
        )
    }
}

impl std::fmt::Debug for RecipientHistoryBindings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RecipientHistoryBindings")
            .field("viewer", &self.viewer)
            .field("epoch", &self.epoch)
            .field("flows", &self.flows.len())
            .field("turns", &self.turns.len())
            .field("snapshots", &self.snapshots.len())
            .finish_non_exhaustive()
    }
}

fn bind<K: Ord + Clone, V: Copy>(
    registry: &mut Arc<BTreeMap<K, V>>,
    key: K,
    bound: usize,
    wrap: impl FnOnce(u64) -> V,
) -> Result<V, HistorySourceError> {
    if let Some(handle) = registry.get(&key) {
        return Ok(*handle);
    }
    if registry.len() >= bound {
        return Err(HistorySourceError::Bound);
    }
    let handle = wrap(registry.len() as u64 + 1);
    Arc::make_mut(registry).insert(key, handle);
    Ok(handle)
}
