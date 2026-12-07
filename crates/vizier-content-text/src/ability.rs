//! The shared ability envelope; a game owns every rules-vocabulary leaf.
use std::fmt::Debug;

/// Typed vocabulary supplied by an authoring package. This trait carries no
/// parser callbacks, runtime state or strings used to select game behavior.
pub trait AbilityVocabulary: Debug + Clone + PartialEq + Eq {
    type Activation: Debug + Clone + PartialEq + Eq;
    type AdditionalCost: Debug + Clone + PartialEq + Eq;
    type Target: Debug + Clone + PartialEq + Eq;
    type ModeChoice: Debug + Clone + PartialEq + Eq;
    type Effect: Debug + Clone + PartialEq + Eq;
    type Duration: Debug + Clone + PartialEq + Eq;
    type Trigger: Debug + Clone + PartialEq + Eq;
    type Zone: Debug + Clone + PartialEq + Eq;
    type Spell: Debug + Clone + PartialEq + Eq;
    type Condition: Debug + Clone + PartialEq + Eq;
    type Selector: Debug + Clone + PartialEq + Eq;
}

/// Structured authoring shared by every game. Program verification is a later
/// compiler stage; constructing this AST alone does not establish executability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbilityAst<G: AbilityVocabulary> {
    ActivatedEffects {
        activation: G::Activation,
        additional_costs: Vec<G::AdditionalCost>,
        targets: Vec<G::Target>,
        mode_choice: Option<G::ModeChoice>,
        effects: Vec<G::Effect>,
        duration: Option<G::Duration>,
    },
    TriggeredEffects {
        trigger: Box<G::Trigger>,
        active_zones: Vec<G::Zone>,
        targets: Vec<G::Target>,
        mode_choice: Option<G::ModeChoice>,
        effects: Vec<G::Effect>,
        duration: Option<G::Duration>,
    },
    SpellEffects(G::Spell),
    StaticEffects {
        active_zones: Vec<G::Zone>,
        effects: Vec<G::Effect>,
        duration: Option<G::Duration>,
    },
    StaticGrantAbility {
        condition: Option<G::Condition>,
        selector: G::Selector,
        granted: Box<Self>,
        granted_syntax: &'static str,
        granted_mechanic: &'static str,
        granted_ability_ordinal: u32,
    },
}
