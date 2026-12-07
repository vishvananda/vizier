//! Cold origins for clauses that constrain another clause's spell ability.
use crate::{
    AbilityDefinition, AbilityKind, AbilitySpec, AbilityTrait, VariableDefinition, VariableMaximum,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbilityContextSubject {
    VariableMaximum(VariableMaximum),
    VariableDefinition(VariableDefinition),
}
impl AbilityContextSubject {
    pub(crate) fn matches_spec(self, spec: &AbilitySpec) -> bool {
        spec.kind == AbilityKind::Spell
            && match self {
                Self::VariableMaximum(value) => spec.variable_maximum == Some(value),
                Self::VariableDefinition(value) => spec.variable_definition == Some(value),
            }
    }
    pub(crate) fn matches_definition(self, definition: &AbilityDefinition) -> bool {
        definition.kind == AbilityKind::Spell
            && match self {
                Self::VariableMaximum(value) => definition.variable_maximum == Some(value),
                Self::VariableDefinition(
                    VariableDefinition::OpponentGraveyardArtifactOrCreatureCards,
                ) => definition
                    .traits
                    .contains(&AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount),
            }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilityContextSource {
    pub face_index: u32,
    pub clause_index: usize,
    /// Offset in the reminder-stripped, joined clause input used by diagnostics.
    pub source_start: usize,
    pub clause: String,
    pub subject: AbilityContextSubject,
}
pub type AbilityContextSyntax = vizier_content_text::syntax::Registered<AbilityContextSource>;
