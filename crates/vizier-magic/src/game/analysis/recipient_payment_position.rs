//! Private payment positions cannot be returned as search states/checkpoints.
//! Transitions still use the shared production command and payment owners.
use std::collections::BTreeMap;
use std::sync::Arc;

use super::simulation_actions::Context;
use super::{
    HypotheticalPosition, PaymentOutcomeScope, RecipientPaymentRoot, SemanticSearchRequest,
    SimulationAction, SimulationActions, SimulationError, SimulationTransition,
};
use crate::{AnalysisHandle, CardPack, MagicEngine, ViewerProjection, VisibleTerminal};
use vizier_core::{MatchId, ObjectId, PlayerId};

#[derive(Clone)]
pub(super) struct PaymentPosition {
    native: HypotheticalPosition,
}

#[expect(
    clippy::large_enum_variant,
    reason = "completed payment branches retain the existing in-place transition path without another allocation per candidate"
)]
pub(super) enum PaymentTransition {
    Complete {
        position: PaymentPosition,
        work_used: u32,
    },
    WorkLimit {
        work_used: u32,
    },
    Illegal {
        work_used: u32,
    },
}

impl PaymentPosition {
    pub(super) fn from_request(
        pack: &CardPack,
        request: &SemanticSearchRequest<'_>,
        scope: PaymentOutcomeScope,
    ) -> Result<Self, SimulationError> {
        let root = match scope {
            PaymentOutcomeScope::CostBoundary => request.hypothesis_source.payment_root(
                pack,
                request.graph,
                request.knowledge,
                request.rights,
                request.seed,
            )?,
            PaymentOutcomeScope::TriggerForecast => {
                RecipientPaymentRoot::Hypothesis(Box::new(request.hypothesis_source.sample_root(
                    pack,
                    request.graph,
                    request.knowledge,
                    request.rights,
                    request.seed,
                )?))
            }
        };
        let mut identity = [0; 16];
        identity.copy_from_slice(&request.seed[..16]);
        let (engine, bindings) = match root {
            RecipientPaymentRoot::Hypothesis(hypothesis) => {
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId(identity),
                    request.seed,
                    pack.clone(),
                    request.graph,
                    &hypothesis,
                )?
            }
            RecipientPaymentRoot::Facts(facts) => {
                // A blind top's cost is not a recipient fact. Announce through
                // the host first; its public payment prompt can then be planned.
                if request.prefix.iter().any(|action| {
                    request.graph.library_cast_sources.iter().any(|source| {
                        matches!(action.kind, crate::SimulationActionKind::Cast(handle)
                    | crate::SimulationActionKind::PlayBackFace(handle) if source.handle == handle)
                    })
                }) {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                MagicEngine::from_payment_facts_with_bindings(
                    MatchId(identity),
                    request.seed,
                    pack.clone(),
                    request.graph,
                    &facts,
                )?
            }
        };
        engine.validate_cost_query_regions()?;
        Ok(Self::new(engine, 0, bindings))
    }

    pub(super) fn new(
        engine: MagicEngine,
        id: u64,
        bindings: BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Self {
        Self {
            native: HypotheticalPosition::new(engine, id, bindings),
        }
    }

    #[cfg(test)]
    pub(super) fn from_engine(engine: MagicEngine) -> Self {
        Self::new(engine, 0, BTreeMap::new())
    }

    pub(super) fn engine(&self) -> &MagicEngine {
        &self.native.engine
    }

    pub(super) fn engine_mut(&mut self) -> &mut MagicEngine {
        &mut self.native.engine
    }

    pub(super) fn root_bindings(&self) -> &BTreeMap<AnalysisHandle, ObjectId> {
        &self.native.root_bindings
    }

    pub(super) fn hypothesis_id(&self) -> u64 {
        self.native.hypothesis_id()
    }

    pub(super) fn actor(&self) -> PlayerId {
        self.native.actor()
    }

    pub(super) fn payer(&self) -> PlayerId {
        self.engine()
            .in_flight
            .as_ref()
            .map_or_else(|| self.actor(), |cursor| cursor.decision_player)
    }

    pub(super) fn terminal(&self) -> Option<VisibleTerminal> {
        self.native.terminal()
    }

    pub(super) fn kept_priority_in(&self, after: &Self) -> bool {
        self.native.kept_priority_in(&after.native)
    }

    pub(super) fn context(&self) -> Result<Arc<Context>, SimulationError> {
        Context::new(&self.native, self.actor())
    }

    pub(super) fn preview_context(
        &self,
        projection: ViewerProjection,
    ) -> Result<Context, SimulationError> {
        Context::for_preview(&self.native, projection)
    }

    pub(super) fn legal_actions(&self, limit: usize) -> Result<SimulationActions, SimulationError> {
        self.native.legal_actions(limit)
    }

    pub(super) fn fork_after(
        &self,
        action: &SimulationAction,
        budget: u32,
    ) -> Result<PaymentTransition, SimulationError> {
        Ok(match self.native.fork_after(action, budget)? {
            SimulationTransition::Complete {
                mut position,
                work_used,
                ..
            } => {
                position
                    .engine
                    .accept_cost_library_cast(&self.native.engine)?;
                position.engine.validate_cost_query_regions()?;
                PaymentTransition::Complete {
                    position: Self { native: position },
                    work_used,
                }
            }
            SimulationTransition::WorkLimit { work_used } => {
                PaymentTransition::WorkLimit { work_used }
            }
            SimulationTransition::Illegal { work_used } => PaymentTransition::Illegal { work_used },
        })
    }

    pub(super) fn staged(
        &self,
        action: &SimulationAction,
    ) -> Result<Option<Self>, SimulationError> {
        let next = self.native.staged(action)?;
        if let Some(next) = &next {
            next.engine.validate_cost_query_regions()?;
        }
        Ok(next.map(|native| Self { native }))
    }

    pub(super) fn staged_auto_floating(&self) -> (Self, Vec<u32>) {
        let (native, floating) = self.native.staged_auto_floating();
        (Self { native }, floating)
    }

    pub(super) fn payment_part(
        &self,
        action: &SimulationAction,
    ) -> Result<crate::game::PaymentPart, SimulationError> {
        self.native.payment_part(action)
    }

    pub(super) fn payment_action(
        &self,
        player: PlayerId,
        parts: &[crate::game::PaymentPart],
    ) -> Result<SimulationAction, SimulationError> {
        self.native.payment_action(player, parts)
    }
}
