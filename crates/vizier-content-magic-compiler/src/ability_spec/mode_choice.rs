use crate::{EffectDuration, EffectSpec, TargetSpec};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntwineCostSpec {
    pub mana_cost: crate::ManaCostExpr,
    pub additional_costs: Vec<crate::AdditionalCostSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwakenSpec {
    pub mana_cost: crate::ManaCostExpr,
    pub amount: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleaveCostSpec {
    pub mana_cost: crate::ManaCostExpr,
    pub mechanic: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModeChoiceExtension {
    /// The ability chooses a branch after its announced targets are checked.
    pub choose_on_resolution: bool,
    /// At casting, controlling a commander permits both of the two modes.
    pub commander_both: bool,
    /// Spree additional mana costs, in printed mode order; empty otherwise.
    pub spree_costs: Vec<crate::ManaCostExpr>,
    pub awaken: Option<AwakenSpec>,
    pub cleave: Option<CleaveCostSpec>,
    pub overload: Option<crate::ManaCostExpr>,
    /// Additional cost paid once for each selected mode beyond the first.
    pub escalate: Option<EntwineCostSpec>,
    pub entwine: Option<EntwineCostSpec>,
}

pub type ModeChoiceSpec = vizier_content_text::mode::ModeChoiceSpec<ModeSpec, ModeChoiceExtension>;
pub type ModeSpec =
    vizier_content_text::mode::ModeSpec<Vec<TargetSpec>, Vec<EffectSpec>, Option<EffectDuration>>;
