//! Source-blind recognition of the canonical boast activation contract.
use super::fragments::{TokenBuilder, append_activation_timing};
use crate::{
    AbilitySource, ActivationConditionValue, ActivationDefinition, ActivationTracking,
    DefinitionCatalog,
};

/// Whether the activation is that of a boast ability (rule 702.142a).
#[must_use]
pub fn is_boast(activation: &ActivationDefinition) -> bool {
    activation.tracking == ActivationTracking::OnceEachTurn
        && activation.conditions.iter().any(|condition| {
            condition.value == ActivationConditionValue::SourceAttackedThisTurn
                && condition.comparison == vizier_rules::IntegerComparison::GreaterThanOrEqual
                && condition.operand == 1
        })
}

/// Boast supplies its count restriction while retaining any additional window.
pub(super) fn append_timing(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    activation: &ActivationDefinition,
) {
    if is_boast(activation) {
        let mut window = activation.clone();
        window.tracking = ActivationTracking::None;
        append_activation_timing(output, catalog, face, &window);
    } else {
        append_activation_timing(output, catalog, face, activation);
    }
}
