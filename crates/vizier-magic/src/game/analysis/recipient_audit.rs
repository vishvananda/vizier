//! Offline diagnostic construction with the production recipient binder.
use super::{
    HypotheticalPosition, SemanticReferenceGraph, SemanticRootHypothesis, SimulationError,
};
use crate::CardPack;
use vizier_core::{MatchId, PlayerId};

impl SemanticReferenceGraph {
    /// A validated recipient graph that intentionally offers no executable
    /// continuation while another player answers a private decision.
    #[must_use]
    pub fn is_private_wait_for(&self, viewer: PlayerId) -> bool {
        self.pending
            && self.pending_continuation_count() == 0
            && self
                .decision_control
                .is_some_and(|control| control.authority != viewer)
    }
}

impl HypotheticalPosition {
    /// Build a diagnostic root without searching or losing recipient handles.
    /// This uses the same constructor as recipient search. A truth hypothesis
    /// supplied by an offline audit is a reference oracle, never a bot fallback.
    ///
    /// # Errors
    /// Refuses facts or continuations the independent constructor cannot admit.
    pub fn from_recipient_graph(
        pack: CardPack,
        graph: &SemanticReferenceGraph,
        hypothesis: &SemanticRootHypothesis,
        seed: [u8; 32],
    ) -> Result<Self, SimulationError> {
        let mut identity = [0; 16];
        identity.copy_from_slice(&seed[..16]);
        let (engine, bindings) = crate::MagicEngine::from_semantic_graph_with_bindings(
            MatchId(identity),
            seed,
            pack,
            graph,
            hypothesis,
        )?;
        Ok(Self::new(engine, 0, bindings))
    }

    /// Re-export this root using its original recipient labels.
    ///
    /// # Errors
    /// Refuses an unsupported or inconsistent reconstructed state.
    pub fn recipient_graph(
        &self,
        viewer: PlayerId,
    ) -> Result<SemanticReferenceGraph, SimulationError> {
        let (context, _) = super::simulation_actions::Context::semantic_seed(
            &self.engine,
            &self.root_bindings,
            viewer,
        )?;
        super::semantic_references::export(&self.engine, &context)
    }
}

impl crate::MagicEngine {
    /// Supply exact visible, hidden and retired successors to an offline root audit.
    /// This witness is not exported in `PlayerView` and is never a bot fallback.
    ///
    /// # Errors
    /// Refuses mismatched captures or a successor outside the supported root domains.
    pub fn recipient_audit_successors(
        &self,
        projection: &crate::ViewerProjection,
        view: &crate::PlayerView,
    ) -> Result<crate::SemanticRootHypothesis, SimulationError> {
        super::semantic_references::audit_successors(self, projection, view)
    }
}
