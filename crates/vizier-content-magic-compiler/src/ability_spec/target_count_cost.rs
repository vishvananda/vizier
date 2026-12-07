use crate::ManaCostExpr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetCountCostIncreaseSpec {
    pub free_targets: u16,
    pub cost: ManaCostExpr,
}
