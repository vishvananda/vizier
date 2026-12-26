//! Native and recipient target group offers.

use super::{Target, VisibleTarget};
pub use vizier_engine::mode_selection::WeightBudget;
pub use vizier_engine::target_relation::{TargetGroupRelation, TargetGroupRule};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTargetGroup {
    pub id: u32,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub allow_repeated: bool,
    pub legal_targets: Vec<Target>,
    /// All selected targets must come from a single set when sets are present.
    pub candidate_partitions: Vec<Vec<Target>>,
    /// What the chosen targets must hold together.
    pub relations: Vec<TargetGroupRelation<Target>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetGroupRequest {
    pub id: u32,
    pub occurrence_id: u64,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub allow_repeated: bool,
    pub candidates: Vec<VisibleTarget>,
    /// Disjoint subsets of candidates. A nonempty choice must use one subset.
    pub candidate_partitions: Vec<Vec<VisibleTarget>>,
    /// What the chosen targets must hold together.
    pub relations: Vec<TargetGroupRelation<VisibleTarget>>,
    pub prompt: String,
    /// If present, divide this total into positive shares for the chosen recipients.
    pub division_total: Option<i64>,
    /// The shares may add up to less than `division_total`.
    pub division_at_most: bool,
}
