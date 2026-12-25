//! Trusted initialization of a newly owned engine. This is not a recipient
//! format or an API for importing private match records.
use super::{CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, EventApplyError, EventTransaction, MagicEventKind, RuleTag, RulesSource,
    validate_pinned_content,
};
use vizier_core::{ActorId, ClientCommandId};

#[path = "semantic_setup_attraction.rs"]
mod attraction;
#[path = "semantic_setup_combat.rs"]
mod combat;
#[path = "semantic_setup_commander.rs"]
mod commander;

#[path = "semantic_setup_cards.rs"]
mod cards;

#[path = "semantic_setup_sideboard.rs"]
mod sideboard;

pub(in crate::game) const MAX_SEMANTIC_SETUP_EVENTS: usize = 16_384;
const SETUP_BOUNDARY_SLICES: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum SemanticSetupError {
    NotFresh,
    Limit,
    InvalidState(EventApplyError),
    Content,
    Boundary,
    Poisoned,
}

pub(in crate::game) struct SemanticSetup {
    engine: MagicEngine,
    staged: usize,
    failed: bool,
}

impl SemanticSetup {
    pub(in crate::game) fn new(mut engine: MagicEngine) -> Result<Self, SemanticSetupError> {
        if engine.in_flight.is_some()
            || engine.boundary_work.is_some()
            || !engine.batches.is_empty()
            || !engine.idempotency.is_empty()
            || engine.state != *engine.initial_state()
        {
            return Err(SemanticSetupError::NotFresh);
        }
        engine.committed_hash = None;
        Ok(Self {
            engine,
            staged: 0,
            failed: false,
        })
    }

    pub(in crate::game) fn engine(&self) -> &MagicEngine {
        &self.engine
    }

    /// Continue authoring after a verified ordinary action. Carry the prior
    /// setup budget forward and charge the action's emitted events as well.
    /// The replacement must already be a fresh, completed engine root.
    pub(in crate::game) fn continue_after_gameplay(
        &mut self,
        engine: MagicEngine,
    ) -> Result<(), SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        let result = (|| {
            let events = engine
                .state
                .next_event
                .0
                .checked_sub(self.engine.state.next_event.0)
                .and_then(|events| usize::try_from(events).ok())
                .ok_or(SemanticSetupError::Limit)?;
            let staged = self
                .staged
                .checked_add(events)
                .filter(|count| *count <= MAX_SEMANTIC_SETUP_EVENTS)
                .ok_or(SemanticSetupError::Limit)?;
            let mut next = Self::new(engine)?;
            next.staged = staged;
            Ok(next)
        })();
        match result {
            Ok(next) => {
                *self = next;
                Ok(())
            }
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }

    /// Reserves `count` ordered timestamps before any record refers to them, so
    /// anchors retained by another root keep their relative order. Each
    /// reservation commits an empty checked transaction; no event is staged,
    /// and the reservations count toward the setup event limit.
    pub(in crate::game) fn reserve_timestamps(
        &mut self,
        count: usize,
    ) -> Result<crate::state::Timestamp, SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        let first = self.engine.state.next_timestamp;
        let result = self
            .staged
            .checked_add(count)
            .filter(|staged| *staged <= MAX_SEMANTIC_SETUP_EVENTS)
            .ok_or(SemanticSetupError::Limit)
            .and_then(|staged| {
                for _ in 0..count {
                    EventTransaction::new(&mut self.engine.state, 1)
                        .commit()
                        .map_err(SemanticSetupError::InvalidState)?;
                }
                self.staged = staged;
                Ok(first)
            });
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    /// Reserves `count` ordered event anchors, one no-op priority change each,
    /// so retained event references keep their relative order. The change
    /// spends and refunds nothing.
    pub(in crate::game) fn reserve_events(
        &mut self,
        count: usize,
    ) -> Result<Vec<vizier_core::EventSeq>, SemanticSetupError> {
        let mut events = Vec::with_capacity(count);
        for _ in 0..count {
            events.push(self.engine.state.next_event);
            let priority = self.engine.active_flow().priority.clone();
            self.stage(vec![MagicEventKind::PriorityChanged {
                game: self.engine.state.active_game_id(),
                flow: self.engine.active_flow_id(),
                before: priority.clone(),
                after: priority,
            }])?;
        }
        Ok(events)
    }

    /// Staging uses the real reducer and structural checks without turn,
    /// trigger or state-based processing. No intermediate engine is returned.
    /// Any failure poisons the whole construction, even if the caller ignores it.
    pub(in crate::game) fn stage(
        &mut self,
        mutations: Vec<MagicEventKind>,
    ) -> Result<(), SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        let result = self.stage_checked(mutations);
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    fn stage_checked(&mut self, mutations: Vec<MagicEventKind>) -> Result<(), SemanticSetupError> {
        let count = self
            .staged
            .checked_add(mutations.len())
            .filter(|count| *count <= MAX_SEMANTIC_SETUP_EVENTS)
            .ok_or(SemanticSetupError::Limit)?;
        if mutations.is_empty() {
            return Ok(());
        }
        let mut transaction =
            EventTransaction::new(&mut self.engine.state, mutations.len() * 3 + 1);
        for kind in mutations {
            let event = super::command::boundary_event(
                transaction.state(),
                RulesSource::Rule(crate::state::SEMANTIC_SETUP_RULE),
                CauseRef::Rule(crate::state::SEMANTIC_SETUP_RULE),
                None,
                kind,
            );
            transaction
                .stage(&event)
                .map_err(SemanticSetupError::InvalidState)?;
        }
        transaction
            .commit()
            .map_err(SemanticSetupError::InvalidState)?;
        self.staged = count;
        Ok(())
    }

    /// Rebind the layer time after the root builder has replayed the counts
    /// from an earlier capture of the same object. The synthesized count
    /// events use the setup clock. This fresh root retains the recorded time.
    pub(in crate::game) fn rebind_keyword_counter_stamps(
        &mut self,
        object: vizier_core::ObjectId,
        stamps: crate::state::KeywordCounterStamps,
    ) -> Result<(), SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        let result = (|| {
            let state = &mut self.engine.state;
            let current = state
                .objects()
                .get(object)
                .ok_or(SemanticSetupError::Content)?;
            if stamps == current.keyword_counter_stamps {
                return Ok(());
            }
            if !crate::state::keyword_counter_stamps::valid_at(
                &stamps,
                &current.counters,
                &current.role,
                state.next_timestamp,
            ) {
                return Err(SemanticSetupError::Content);
            }
            let work = stamps.as_deref().map_or(1, std::collections::BTreeMap::len);
            self.staged = self
                .staged
                .checked_add(work)
                .filter(|count| *count <= MAX_SEMANTIC_SETUP_EVENTS)
                .ok_or(SemanticSetupError::Limit)?;
            state
                .objects_mut()
                .get_mut(object)
                .ok_or(SemanticSetupError::Content)?
                .keyword_counter_stamps = stamps;
            crate::state::forget_derived(state);
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    /// Give an opening emblem the time of the emblem that it rebuilds, so the
    /// layer order of its static abilities holds (rule 613.7).
    pub(in crate::game) fn rebind_emblem_timestamp(
        &mut self,
        object: vizier_core::ObjectId,
        time: crate::state::Timestamp,
    ) -> Result<(), SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        let result = (|| {
            let state = &mut self.engine.state;
            if time > state.next_timestamp {
                return Err(SemanticSetupError::Content);
            }
            self.staged = self
                .staged
                .checked_add(1)
                .filter(|count| *count <= MAX_SEMANTIC_SETUP_EVENTS)
                .ok_or(SemanticSetupError::Limit)?;
            let emblem = state
                .objects_mut()
                .get_mut(object)
                .filter(|object| matches!(object.role, crate::state::ObjectRole::Emblem { .. }))
                .ok_or(SemanticSetupError::Content)?;
            emblem.created_at = time;
            emblem.entered_location_at = time;
            crate::state::forget_derived(state);
            Ok(())
        })();
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    pub(in crate::game) fn finish(self) -> Result<MagicEngine, SemanticSetupError> {
        self.finish_with_modal_continuation(false)
    }

    /// Preserve an exported position at its observed boundary. Cost roots may
    /// have sparse libraries, while a state-based choice has not finished its
    /// boundary yet. The caller must restore and validate the proved pending
    /// continuation before exposing a suspended root.
    pub(in crate::game) fn finish_at_observed_boundary(
        mut self,
    ) -> Result<MagicEngine, SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        validate_pinned_content(&self.engine.state, &self.engine.pack)
            .map_err(|_| SemanticSetupError::Content)?;
        self.engine.initial_state = crate::game::share_state(self.engine.state.clone());
        Ok(self.engine)
    }

    /// A recipient root may already be suspended on the modal stack ability
    /// while settling its reconstructed boundary. The caller must then bind
    /// that exact production cursor to the graph's pending mode continuation.
    pub(in crate::game) fn finish_with_pending_modal(
        self,
    ) -> Result<MagicEngine, SemanticSetupError> {
        self.finish_with_modal_continuation(true)
    }

    fn finish_with_modal_continuation(
        mut self,
        allow_pending_modal: bool,
    ) -> Result<MagicEngine, SemanticSetupError> {
        if self.failed {
            return Err(SemanticSetupError::Poisoned);
        }
        validate_pinned_content(&self.engine.state, &self.engine.pack)
            .map_err(|_| SemanticSetupError::Content)?;
        // Initialization is a starting state, not an invented history of enters,
        // casts, damage or knowledge events. Future replay begins here.
        self.engine.initial_state = crate::game::share_state(self.engine.state.clone());
        let meta = MagicCommandMeta {
            match_id: self.engine.match_id(),
            command_id: ClientCommandId(
                self.engine
                    .state
                    .revision
                    .0
                    .checked_add(1)
                    .ok_or(SemanticSetupError::Limit)?,
            ),
            actor: ActorId(u64::from(self.engine.active_flow().turn.player.id().0).max(1)),
            player: self.engine.active_flow().turn.player.id(),
            base_revision: self.engine.state.revision,
            origin: CommandOrigin::System,
        };
        self.engine
            .set_work_budget(super::DEFAULT_WORK_BUDGET)
            .map_err(|_| SemanticSetupError::Boundary)?;
        // Setup staged its changes in earlier transactions. This cursor-only
        // anchor therefore cannot inherit the production optimization's usual
        // promise that the starting position is already settled. Check the
        // complete constructed baseline, then restore the caller's play mode.
        let execution_mode = self.engine.execution_mode;
        self.engine
            .set_execution_mode(super::ExecutionMode::Checked);
        let priority = self.engine.active_flow().priority.clone();
        let anchor = MagicEventKind::PriorityChanged {
            game: self.engine.state.active_game_id(),
            flow: self.engine.active_flow_id(),
            before: priority.clone(),
            after: priority,
        };
        let mut outcome = self
            .engine
            .commit(meta, RulesSource::Rule(RuleTag(104)), vec![anchor]);
        for _ in 1..SETUP_BOUNDARY_SLICES {
            if !matches!(outcome, MagicOutcome::WorkYield(_)) {
                break;
            }
            outcome = self
                .engine
                .resume_work_untracked()
                .ok_or(SemanticSetupError::Boundary)?
                .1;
        }
        match outcome {
            MagicOutcome::Committed(_) => {}
            MagicOutcome::SuspendedModes(_) if allow_pending_modal => {}
            _ => return Err(SemanticSetupError::Boundary),
        }
        self.engine.set_execution_mode(execution_mode);
        Ok(self.engine)
    }
}

#[cfg(test)]
#[path = "semantic_setup_tests.rs"]
mod tests;
