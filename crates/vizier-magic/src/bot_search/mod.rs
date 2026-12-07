//! Bounded search over independently materialized production-engine positions.
//!
//! Search algorithms and learned evaluators share this interface. A position is
//! a declared hypothesis, never an authoritative hidden match checkpoint.

mod belief;
mod composition;
pub mod context;
mod decision;
mod engine;
mod evaluation;
mod feature_artifact;
pub mod features;
mod linear;
pub mod material_features;
pub mod material_weights;
mod objective;
mod policy;
mod residual;
mod search_memo;
#[cfg(test)]
mod search_memo_tests;
pub use belief::{SamplingError, sample_hypothesis};
pub use composition::{COMPOSITION_BUCKETS, CompositionSummary, Evidence, ShapeCounts};
pub use context::{BotMatchContext, ContextError, DeckDisclosure};
pub use decision::{DecisionPosition, set_scheduled_completion, set_target_pruning};
pub use evaluation::MaterialEvaluator;
pub use feature_artifact::{FEATURE_SCHEMA_VERSION, FeatureArtifactPins};
pub use linear::{
    LinearEvaluator, LinearModel, LinearModelError, SCORE_PER_LOGIT, WEIGHT_SCALE, WeightBuffer,
};
pub use material_features::MaterialFeatures;
pub use material_weights::{MATERIAL_SCALE, MaterialTerm, MaterialWeights, MaterialWeightsError};
pub use objective::{ObjectivePosition, TurnObjective};
pub use policy::PrototypePolicyPosition;
pub use residual::ResidualEvaluator;
pub use search_memo::{MemoTables, SearchMemo};
pub use vizier_search::{
    BeliefActionValue, BeliefSearchReport, belief_minimax, belief_minimax_after,
    static_belief_choice,
};
pub use vizier_search::{
    ProofLimits, ProofReport, ProofTable, ProofValue, prove, prove_with_table,
};
pub use vizier_search::{set_forced_continuations, take_edge_census};

pub use vizier_search::{
    Deadline, PROBABILITY_UNITS, QuietWidth, SearchActions, SearchError, SearchEvaluator,
    SearchLimits, SearchPosition, SearchReport, SearchScore, SearchStats, SearchTransition,
    belief_mcts, mcts_steps_selected, minimax, set_mcts, set_quiet_width,
};
mod step_search;
pub use step_search::belief_mcts_steps;
