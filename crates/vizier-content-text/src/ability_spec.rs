//! Game-independent normalization of the structured ability envelope.
use crate::{AbilityAst, AbilityVocabulary};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AbilityKind {
    Spell,
    Activated,
    Triggered,
    Static,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilitySpec<G: AbilityVocabulary> {
    pub kind: AbilityKind,
    pub active_zones: Vec<G::Zone>,
    pub activation: Option<G::Activation>,
    pub additional_costs: Vec<G::AdditionalCost>,
    pub targets: Vec<G::Target>,
    pub mode_choice: Option<G::ModeChoice>,
    pub trigger: Option<G::Trigger>,
    pub effects: Vec<G::Effect>,
    pub duration: Option<G::Duration>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellParts<G: AbilityVocabulary> {
    pub active_zones: Vec<G::Zone>,
    pub additional_costs: Vec<G::AdditionalCost>,
    pub targets: Vec<G::Target>,
    pub mode_choice: Option<G::ModeChoice>,
    pub effects: Vec<G::Effect>,
    pub duration: Option<G::Duration>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticParts<G: AbilityVocabulary> {
    pub active_zones: Vec<G::Zone>,
    pub effects: Vec<G::Effect>,
    pub duration: Option<G::Duration>,
}
/// Source-relative grant metadata borrowed while the game builds its effect.
pub struct GrantedAbility<'a, G: AbilityVocabulary> {
    pub condition: &'a Option<G::Condition>,
    pub selector: &'a G::Selector,
    pub granted: &'a AbilityAst<G>,
    pub syntax: &'static str,
    pub mechanic: &'static str,
    pub ordinal: u32,
}
/// Only game-dependent decisions in the common normalization pass.
pub trait NormalizationVocabulary: AbilityVocabulary + Sized {
    fn activation_zones(activation: &Self::Activation) -> Vec<Self::Zone>;
    fn spell_parts(spell: &Self::Spell) -> SpellParts<Self>;
    fn grant_parts(grant: &GrantedAbility<'_, Self>) -> StaticParts<Self>;
}
impl<G: NormalizationVocabulary> AbilitySpec<G> {
    /// Flatten one structured ability while preserving order and typed operands.
    /// This is normalization, not rule validation or program verification.
    #[must_use]
    pub fn from_ast(ast: &AbilityAst<G>) -> Self {
        match ast {
            AbilityAst::ActivatedEffects {
                activation,
                additional_costs,
                targets,
                mode_choice,
                effects,
                duration,
            } => Self {
                kind: AbilityKind::Activated,
                active_zones: G::activation_zones(activation),
                activation: Some(activation.clone()),
                additional_costs: additional_costs.clone(),
                targets: targets.clone(),
                mode_choice: mode_choice.clone(),
                trigger: None,
                effects: effects.clone(),
                duration: duration.clone(),
            },
            AbilityAst::TriggeredEffects {
                trigger,
                active_zones,
                targets,
                mode_choice,
                effects,
                duration,
            } => Self {
                kind: AbilityKind::Triggered,
                active_zones: active_zones.clone(),
                activation: None,
                additional_costs: Vec::new(),
                targets: targets.clone(),
                mode_choice: mode_choice.clone(),
                trigger: Some(trigger.as_ref().clone()),
                effects: effects.clone(),
                duration: duration.clone(),
            },
            AbilityAst::SpellEffects(spell) => {
                let parts = G::spell_parts(spell);
                Self {
                    kind: AbilityKind::Spell,
                    active_zones: parts.active_zones,
                    activation: None,
                    additional_costs: parts.additional_costs,
                    targets: parts.targets,
                    mode_choice: parts.mode_choice,
                    trigger: None,
                    effects: parts.effects,
                    duration: parts.duration,
                }
            }
            AbilityAst::StaticEffects {
                active_zones,
                effects,
                duration,
            } => Self {
                kind: AbilityKind::Static,
                active_zones: active_zones.clone(),
                activation: None,
                additional_costs: Vec::new(),
                targets: Vec::new(),
                mode_choice: None,
                trigger: None,
                effects: effects.clone(),
                duration: duration.clone(),
            },
            AbilityAst::StaticGrantAbility {
                condition,
                selector,
                granted,
                granted_syntax,
                granted_mechanic,
                granted_ability_ordinal,
            } => {
                let parts = G::grant_parts(&GrantedAbility {
                    condition,
                    selector,
                    granted,
                    syntax: granted_syntax,
                    mechanic: granted_mechanic,
                    ordinal: *granted_ability_ordinal,
                });
                Self {
                    kind: AbilityKind::Static,
                    active_zones: parts.active_zones,
                    activation: None,
                    additional_costs: Vec::new(),
                    targets: Vec::new(),
                    mode_choice: None,
                    trigger: None,
                    effects: parts.effects,
                    duration: parts.duration,
                }
            }
        }
    }
}
