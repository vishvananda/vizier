//! Trusted authoritative checkpoint seeding. This deliberately does not claim
//! primitive reconstruction: native compact state supplies checkpoint truth.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::Arc;

use super::{HistorySourceError, MagicEngine, RecipientHistoryBindings, ViewerProjection};
use crate::recipient::history::{
    HistoryCheckpoint, HistoryCoverage, HistoryFlowCheckpoint, HistoryStart, HistoryUnknown,
    MAX_HISTORY_FACTS, RulesHistoryFold, StreamHistoryFact, StreamRulesHistory,
};
use crate::recipient::{ObservationCursor, Position};
use crate::state::{HistoryFact, HistorySpan, RulesHistoryFamily};
use vizier_core::Hash256;

impl RecipientHistoryBindings {
    pub(in crate::game) fn native_checkpoint(
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
    ) -> Result<(Self, RulesHistoryFold), HistorySourceError> {
        let mut staged = projection.clone();
        staged.begin_projection(engine.hidden_identity_epochs());
        let mut bindings = Self::new(engine, &staged)?;
        let flow = engine.active_flow_id();
        let current = engine.active_flow().turn.turn;
        let native = engine
            .active_game()
            .rules_history
            .facts
            .iter()
            .filter(|fact| {
                fact.flow == flow && (fact.span == HistorySpan::Game || fact.turn == current)
            })
            .take(MAX_HISTORY_FACTS + 1)
            .collect::<Vec<_>>();
        if native.len() > MAX_HISTORY_FACTS {
            return Err(HistorySourceError::Bound);
        }
        let disclosure = super::GraphHistoryDisclosure::new(engine, staged.viewer());
        // Allocate chronological stream anchors, not native values/gaps or
        // the graph's current-first traversal-local turn numbering.
        for turn in native
            .iter()
            .map(|fact| fact.turn)
            .chain(std::iter::once(current))
            .collect::<BTreeSet<_>>()
        {
            bindings.bind_turn(flow, turn)?;
        }
        let facts = native
            .into_iter()
            .map(|fact| bindings.checkpoint_fact(engine, &mut staged, &disclosure, fact))
            .collect::<Result<Vec<_>, _>>()?;
        // A midgame checkpoint does not assert observation of game start.
        // The authoritative compact summary establishes its explicit coverage.
        let baseline = bindings.baseline(
            engine,
            &staged,
            HistoryStart::Unknown(HistoryUnknown::AbsentBaseline),
        )?;
        let cursor = ObservationCursor::new(
            bindings.stream_scope().0,
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .map_err(|_| HistorySourceError::Scope)?;
        let fold = RulesHistoryFold::restore(HistoryCheckpoint {
            cursor,
            projection_epoch: staged.epoch(),
            players: baseline.players.clone(),
            flows: vec![HistoryFlowCheckpoint {
                baseline,
                coverage: RulesHistoryFamily::ALL.map(|_| HistoryCoverage::Complete),
                summary: StreamRulesHistory {
                    facts: Arc::new(facts),
                },
            }],
        })
        .map_err(|_| HistorySourceError::Coverage)?;
        *projection = staged;
        Ok((bindings, fold))
    }

    fn checkpoint_fact(
        &mut self,
        engine: &MagicEngine,
        projection: &mut ViewerProjection,
        disclosure: &super::GraphHistoryDisclosure,
        fact: &HistoryFact,
    ) -> Result<StreamHistoryFact, HistorySourceError> {
        let turn = self
            .turn(fact.flow, fact.turn)
            .ok_or(HistorySourceError::UnknownBinding)?;
        let flow = self.bind_flow(fact.flow)?;
        let error = Cell::new(None);
        let known = fact.map_known(
            |reference| {
                if !disclosure.visible(engine, reference) {
                    return None;
                }
                match self.bind_reference(engine, projection, reference) {
                    Ok(bound) => Some(bound),
                    Err(HistorySourceError::UnavailableEvidence) => None,
                    Err(failure) => {
                        error.set(Some(failure));
                        None
                    }
                }
            },
            |_| Some(turn),
            |_| Some(flow),
        );
        if let Some(error) = error.get() {
            return Err(error);
        }
        // Losing a required identity cannot manufacture complete zero facts.
        known.ok_or(HistorySourceError::UnavailableEvidence)
    }
}
