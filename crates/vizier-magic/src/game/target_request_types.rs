//! Native and recipient target group offers.

use super::{Target, VisibleTarget};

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
    pub prompt: String,
    /// If present, divide this total into positive shares for the chosen recipients.
    pub division_total: Option<i64>,
}
