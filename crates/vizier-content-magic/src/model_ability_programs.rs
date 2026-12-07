#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AbilityPrograms {
    pub condition: Option<ProgramId>,
    pub cost: Option<ProgramId>,
    pub resolution: Option<ProgramId>,
    pub replacement: Option<ProgramId>,
    pub continuous: Vec<ProgramId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntwineDefinition {
    pub mana_cost: CostExprId,
    pub additional_costs: Vec<AdditionalCostDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwakenDefinition {
    pub mana_cost: CostExprId,
    pub amount: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleaveDefinition {
    pub mana_cost: CostExprId,
    /// The cleaved branch may have a different rendering shape.
    pub mechanic: MechanicId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeChoiceDefinition {
    /// At casting, controlling a commander permits both of the two modes.
    pub commander_both: bool,
    pub allow_repetition: bool,
    /// Spree additional mana costs, in printed mode order; empty otherwise.
    pub spree_costs: Vec<CostExprId>,
    /// Cleave casting forms: mode 2 removes all bracketed words and pays this cost.
    pub cleave: Option<CleaveDefinition>,
    /// Overload casting forms: mode 1 uses the printed cost and targets; mode 2
    /// pays this alternative cost and executes the targetless each program.
    /// Mode 2 pays this cost and awakens an additional target land.
    pub awaken: Option<AwakenDefinition>,
    pub overload: Option<CostExprId>,
    /// Selecting all modes instead of the ordinary cardinality pays this cost.
    pub entwine: Option<EntwineDefinition>,
    /// Additional cost paid once for each selected mode beyond the first.
    pub escalate: Option<EntwineDefinition>,
    pub minimum: u16,
    pub maximum: u16,
    pub modes: Vec<ModeDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeDefinition {
    pub continuous_programs: Vec<ProgramId>,
    pub token_definitions: Vec<TokenDefId>,
    pub ordinal: u32,
    pub targets: Vec<TargetGroupDefinition>,
    pub resolution_object_choice: Option<Box<crate::ResolutionObjectChoiceDefinition>>,
    pub program: ProgramId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbilityLinkRole {
    Exiler,
    LinkedReference,
    Imprint,
    Pair,
    Custom(u16),
}

/// Role of a delayed ability that a scheduled payload arms while it resolves.
///
/// A link group holds one [`AbilityLinkRole::Pair`] payload, so a payload that
/// creates a further delayed ability names it by this role.
pub const DELAYED_FOLLOWUP_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbilityLink {
    pub group: u32,
    pub role: AbilityLinkRole,
}
