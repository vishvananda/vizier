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

/// The casting fact that selects between the two modes of a branching spell
/// (rule 601.2b): mode 1 is the spell without it, mode 2 the spell with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CastingBranchSpec {
    Kicker,
    Gift,
    Teamwork,
    /// Mode 2 follows the madness instruction, with X from that cost.
    Madness,
    /// Teamwork opens both of two modes.
    TeamworkBoth,
    /// A kicked spell may choose any number of its printed modes.
    KickerModes,
    /// Mode 2 pays the bargain cost of the face.
    Bargain,
    /// An optional additional cost that mode 2 pays.
    AdditionalCost(EntwineCostSpec),
}

/// The test that changes the bounds of a mode choice, the least number while
/// it holds and the greatest number while it does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeCountSpec {
    pub test: ModeCountTestSpec,
    pub minimum: u16,
    pub otherwise: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModeCountTestSpec {
    Chooser(vizier_rules::Program),
    SourceKicked,
    PaidTimes(u16),
    Value {
        program: vizier_rules::Program,
        register: u16,
    },
}

impl ModeCountSpec {
    /// The program that the test reads.
    pub(crate) fn program(&self) -> Option<&vizier_rules::Program> {
        match &self.test {
            ModeCountTestSpec::Chooser(program) | ModeCountTestSpec::Value { program, .. } => {
                Some(program)
            }
            ModeCountTestSpec::SourceKicked | ModeCountTestSpec::PaidTimes(_) => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModeChoiceExtension {
    /// The two modes are the branches of one casting fact.
    pub branch: Option<CastingBranchSpec>,
    /// Ordered token bindings for each node program. Empty if no mode
    /// creates tokens. A token-free mode retains its position in the list.
    pub tokens: Vec<Vec<crate::TokenSpec>>,
    /// Resolution choices in printed mode order. Empty when every mode
    /// resolves without a separate object selection.
    pub object_choices: Vec<Option<Box<crate::ResolutionObjectChoiceSpec>>>,
    /// The ability chooses a branch after its announced targets are checked.
    pub choose_on_resolution: bool,
    /// Only a mode that the ability has not chosen is legal.
    pub unchosen: Option<crate::ModeHistory>,
    /// At casting, controlling a commander permits both of the two modes.
    pub commander_both: bool,
    /// Each chosen mode targets a different player.
    pub distinct_players: bool,
    pub chooser: vizier_content_magic::ModeChooser,
    /// The maximum holds only while the condition of this does.
    pub maximum_condition: Option<ModeCountSpec>,
    /// Spree additional mana costs, in printed mode order; empty otherwise.
    pub spree_costs: Vec<crate::ManaCostExpr>,
    /// The weight of each mode under a budget; empty otherwise.
    pub weights: Vec<u16>,
    pub awaken: Option<AwakenSpec>,
    pub cleave: Option<CleaveCostSpec>,
    pub overload: Option<crate::ManaCostExpr>,
    /// Additional cost paid once for each selected mode beyond the first.
    pub escalate: Option<EntwineCostSpec>,
    pub entwine: Option<EntwineCostSpec>,
}

impl ModeChoiceExtension {
    /// The costs beside the mana cost that a choice of modes can add.
    pub(crate) fn optional_costs(&self) -> impl Iterator<Item = &EntwineCostSpec> {
        let branch = match &self.branch {
            Some(CastingBranchSpec::AdditionalCost(cost)) => Some(cost),
            Some(
                CastingBranchSpec::Kicker
                | CastingBranchSpec::Gift
                | CastingBranchSpec::Madness
                | CastingBranchSpec::Teamwork
                | CastingBranchSpec::TeamworkBoth
                | CastingBranchSpec::KickerModes
                | CastingBranchSpec::Bargain,
            )
            | None => None,
        };
        [self.entwine.as_ref(), self.escalate.as_ref(), branch]
            .into_iter()
            .flatten()
    }
}

pub type ModeChoiceSpec = vizier_content_text::mode::ModeChoiceSpec<ModeSpec, ModeChoiceExtension>;
pub type ModeSpec =
    vizier_content_text::mode::ModeSpec<Vec<TargetSpec>, Vec<EffectSpec>, Option<EffectDuration>>;
