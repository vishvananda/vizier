use super::{AbilitySource, RulesTextToken, TokenBuilder, object_subject};

pub(super) fn source_symbol(activation: &crate::ActivationDefinition) -> Option<RulesTextToken> {
    if activation.untaps_source {
        Some(RulesTextToken::UntapSymbol)
    } else {
        activation.taps_source.then_some(RulesTextToken::TapSymbol)
    }
}

pub(super) fn source_disposition_after_additional_costs(
    source_disposition: crate::ActivationSourceDisposition,
    has_source_counter_cost: bool,
    additional_costs: &[crate::AdditionalCostDefinition],
) -> bool {
    !has_source_counter_cost
        && source_disposition == crate::ActivationSourceDisposition::Sacrifice
        && matches!(
            additional_costs,
            [crate::AdditionalCostDefinition::DiscardChosenCard
                | crate::AdditionalCostDefinition::Blight(_)
                | crate::AdditionalCostDefinition::PayLife(_)
                | crate::AdditionalCostDefinition::PayPlayerCounters { .. }]
        )
}

pub(super) fn append_source_disposition(
    catalog: &crate::DefinitionCatalog,
    face: AbilitySource<'_>,
    source_disposition: crate::ActivationSourceDisposition,
    source_zone: Option<crate::AbilityZone>,
    output: &mut TokenBuilder,
    separator: &mut &str,
) {
    match source_disposition {
        crate::ActivationSourceDisposition::None => {}
        crate::ActivationSourceDisposition::Sacrifice => {
            output.text(*separator);
            output.text("Sacrifice ");
            output.extend(object_subject(catalog, face, false));
            *separator = ", ";
        }
        crate::ActivationSourceDisposition::Exile => {
            output.text(*separator);
            if source_zone == Some(crate::AbilityZone::Graveyard) {
                output.text("Exile this card from your graveyard");
            } else {
                output.text("Exile ");
                output.extend(object_subject(catalog, face, false));
            }
            *separator = ", ";
        }
        crate::ActivationSourceDisposition::Discard | crate::ActivationSourceDisposition::Cycle => {
            output.text(*separator);
            output.text("Discard this card");
            *separator = ", ";
        }
    }
}
